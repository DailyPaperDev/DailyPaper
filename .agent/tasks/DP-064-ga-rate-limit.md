---
id: DP-064
title: GA4 上报防风暴限流与重复抑制
status: in_progress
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

待实现。

## 验证结果

待验证。

## 待确认项

无。
