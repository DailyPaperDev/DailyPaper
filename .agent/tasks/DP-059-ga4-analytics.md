---
id: DP-059
title: GA4 Loopback WebView 上报与无侵入业务插桩
status: done
priority: P1
area: analytics
created: 2026-12-28
owner: dwpeng
branch: task/DP-059-ga4-analytics
claimed_at: 2026-12-28
---

# DP-059 GA4 Loopback 上报与无侵入业务插桩

## 目标与基线

1. Tauri 主 WebView 运行在 `tauri://` 源下，`gtag.js` 在非 HTTP 源缺少完整 cookie/页面上下文；需要让 `gtag.js` 在真正的 `http://127.0.0.1` 源中运行，同时不把业务数据暴露给隔离页。
2. 现有接入只发送 `app_open`，无法自动观察页面切换、交互与业务结果；逐页面/组件手动埋点会侵入业务代码并持续增加维护成本。
3. Google Analytics 4 需要可靠的持久化 `client_id`，避免每次启动被识别为新会话而产生 `first_visit` 误报。

## 范围与验收标准

- 新增 `dailypaper-ga` 领域 crate：一次性 `127.0.0.1` 随机端口回环服务、`gtag.js` 隔离页、严格 CSP、`client_id` 持久化、协议校验与 ready/ack 超时控制；默认启用 `G-HF70VPS5VB`，可用 `DAILYPAPER_GA_MEASUREMENT_ID` 覆盖或关闭，`DAILYPAPER_GA_DEBUG` 开启 debug mode。
- 新增 `ga_track_events` IPC 与隐藏 `incognito` WebView 适配；多窗口并发请求由异步互斥锁串行化，失败静默不影响业务。
- 前端实现批量队列（600ms、每批最多 25 条、队列上限 100 条、串行发送、失败不阻塞后续批次）与无侵入插桩：路由自动 `page_view`、全局 DOM 事件委托 `ui_action`、Pinia `$onAction` 白名单业务事件；所有事件补齐匿名页上下文，不发送真实 query、论文 ID、笔记、输入值、按钮文本、href 或错误详情。
- 主窗口/引导窗口自动切换 `onboarding` 上下文并上报 `app_open`；独立 PDF 窗口禁用 Analytics。
- 同步 README、功能/架构/数据文档与任务索引，补充 Rust crate、服务队列与插桩回归测试。

## 实现与验证

- 后端：`dailypaper-ga` 提供 `GaConfig`、`GaEvent`/`GaBatch` 校验、`LoopbackServer`、`client_id` 持久化与 ready/ack 超时；`dailypaper-api/src/ga.rs` 创建不可见 `analytics-transport` WebView、加载隔离页并调用 `sendBatch`，`ga_track_events` 校验请求后串行化执行；Tauri 启动时注册 `GaRuntimeState`。
- 前端：`src/services/analytics.ts` 实现批处理与 IPC 转发；`src/services/analytics-instrumentation.ts` 实现路由 `afterEach`、document 捕获阶段 `click`/`change`/`submit` 委托与 Pinia 白名单；`src/main.ts` 在业务 store 创建前安装插件，路由 ready 后启动并在挂载后发送 `app_open`。
- 隐私：页面地址固定为 `https://dailypaper.app/<page>`，事件仅含白名单字段；隔离页通过 `ga-disable-<measurementId>` 在加载阶段阻止自动命中，仅显式批次发送期间临时放行。
- 测试：新增 `src-tauri/crates/dailypaper-ga/tests/{client_id,protocol,server,transport}.rs`、`tests/unit/services/analytics.test.ts` 与 `tests/unit/services/analytics-instrumentation.test.ts`，覆盖批处理、失败隔离、路由/交互/业务白名单、敏感信息不外传与回环传输。
- 验证：`cargo fmt --all -- --check`、`cargo check --workspace --all-targets --offline --locked`、`cargo clippy --workspace --all-targets --offline --locked -- -D warnings`、`cargo test --workspace --offline --locked -- --test-threads=1`、`npm run typecheck`、`npm run build`、`npx vitest run --testTimeout=15000`（80 文件 / 1147 项）、`npm run test:css`（8 文件 / 138 项）与 `git diff --check` 均通过。
- 未完成项：未执行真实桌面端手工验收与联网 GA4 实时视图确认；若运行环境无法访问 `google-analytics.com`，GA4 仍会显示未收到数据。
