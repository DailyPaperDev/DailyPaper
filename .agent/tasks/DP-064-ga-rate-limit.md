---
id: DP-064
title: GA4 上报防风暴限流与重复抑制
status: done
priority: P1
area: analytics
created: 2026-12-29
owner: dwpeng
branch: task/DP-064-ga-rate-limit
claimed_at: 2026-12-29
---

# DP-064 GA4 上报防风暴限流与重复抑制

## 目标

为 GA4 自动上报增加前后端双层速率保护与重复事件抑制，确保异常交互、死循环式触发或后端阻塞时不会产生高频 IPC、隐藏 WebView 反复创建或短时间大量网络请求，并且所有 Analytics 失败与限流都不能影响应用正常使用。

## 当前基线

- 前端仅有 600ms 批量延迟、每批 25 条、队列上限 100 条与串行 drain，没有跨批次的令牌桶、批次间隔或重复事件抑制；队列满时会在同一轮 drain 中连续发送多批。
- 后端 `ga_track_events` 通过异步互斥锁串行化隐藏 WebView，但每个 IPC 请求都会创建回环服务与隐藏 WebView，没有进程级事件速率上限。
- 现有启动链路与 `bootstrap.js` 的 `ga-disable`/单批发送逻辑没有发现递归调用或自触发死循环，但缺少显式的速率保护与回归测试。

## 范围与验收标准

- 前端事件队列增加令牌桶（突发容量与持续补充速率受限）、1 秒重复事件抑制、批次最小间隔；队列上限与串行 drain 保留，超限或限流事件静默丢弃，不向业务抛错。
- 后端增加进程级事件令牌桶，在创建回环服务和隐藏 WebView 前截断或拒绝超额事件；限流返回成功状态 `rate_limited`，不返回业务错误。
- 前后端继续保证单个隐藏 WebView 串行执行，失败静默；自动采集保持 `app_open` 单次、`start()` 幂等与 `page_view` 去重，不新增递归触发路径。
- 补充前端批处理限流/去重/批次间隔测试与 Rust 令牌桶边界测试，并同步 README、功能、前端/后端架构文档与任务索引。

## 计划修改的共享文件

- `src/services/analytics.ts`、`src-tauri/crates/dailypaper-ga/src/transport.rs`、`src-tauri/crates/dailypaper-api/src/ga.rs`
- `README.md`、`docs/features/analytics.md`、`docs/architecture/frontend/analytics.md`、`docs/architecture/backend/ga.md`、`.agent/tasks/README.md`

## 实现记录

- 前端 `src/services/analytics.ts` 增加令牌桶（突发 20 条、每 1000ms 补充 1 条）、1000ms 重复事件指纹抑制（事件名 + 顶层参数键排序）、1000ms 相邻批次最小间隔与不可序列化事件安全兜底；保留 600ms 合并、每批 25 条、队列上限 100 条、单 drain 串行与失败不重试。`src/services/analytics-instrumentation.ts` 透传限流选项。
- 后端 `dailypaper-ga/src/transport.rs` 新增可测试的 `GaRateLimiter`；`dailypaper-api/src/ga.rs` 在创建回环服务或隐藏 WebView 前先申请进程级配额（容量 50 条、每 1000ms 补充 1 条），部分配额截断事件，零配额直接返回 `ok: true, status: "rate_limited"`，并保留异步互斥锁串行执行、超时与清理。
- 补充前端突发/补充、重复抑制、批次间隔、队列上限、不可序列化事件、`start()` 幂等与重复 DOM 动作测试，以及 `GaRateLimiter` 与 `ga_track_events` 配额截断/拒绝测试。
- 同步 README、功能文档、前后端/数据安全/总览架构文档、前后端索引与任务索引。

## 验证结果

- 前端：`npm run typecheck`、`npm run build`、`npm test -- --testTimeout=15000`（83 文件 / 1199 项）与 `git diff --check` 通过。首次完整 `npm test` 在并行 Rust 编译负载下有一个既有 CSS 管线用例 5 秒超时，按仓库常用 15 秒超时复跑全量通过。
- Rust：`cargo fmt --all -- --check`、`cargo check --workspace --all-targets --offline --locked`、`cargo clippy --workspace --all-targets --offline --locked -- -D warnings` 与清除代理后的 `cargo test --workspace --offline --locked -- --test-threads=1` 全部通过；`dailypaper-ga` 20 项集成测试与 `dailypaper-api` `ga::tests::rate_limit_truncates_partial_requests_and_rejects_empty_quota` 均通过。
- 真实启动：使用 `npx tauri build --debug --no-bundle -- --offline --locked` 构建内置生产前端，设置全新数据目录与 `DAILYPAPER_GA_DEBUG=1` 后用 strace 观测 25 秒：生成 `analytics/client.json`，仅出现 1 个 Analytics 回环端口，Google 443 连接集中在启动后约 2 秒内完成，之后保持静默，未出现循环或持续高频上报。

## 待确认项

无。
