# 后端分层：Google Analytics 4（Loopback WebView 隔离）

`dailypaper-ga` 为 Google Analytics 4 接入提供隔离传输：`gtag.js` 运行在本地回环 HTTP 服务提供的独立页面中，而不是主 WebView 的 `tauri://` 源，事件通过 `gtag('event', ...)` 显式上报。本文件记录 crate 边界、隔离传输流程、身份持久化、前端上报入口与安全约束。

## Crate 与适配边界

- `dailypaper-ga` 是领域 crate，不依赖 Tauri 或 `dailypaper-api`，提供：
  - `GaConfig`/`validate_measurement_id`：校验 GA4 Measurement ID（`G-` 前缀）。
  - `GaEvent`/`GaTrackRequest`/`GaBatch`：事件与批次协议、字段白名单与大小上限。
  - `LoopbackServer`：绑定 `127.0.0.1:0` 的轻量 HTTP 服务、隔离页面资源和回调事件通道。
  - `load_or_create_client_id`/`load_client_id`：通过 `dailypaper-storage` 私有 JSON 持久化 GA `client_id`。
  - `wait_for_ready`/`wait_for_ack`：隔离页加载与事件确认等待，带超时与过期回调过滤。
  - `GaRateLimiter`：基于整数令牌桶的事件配额器，支持可控时钟测试；`dailypaper-api` 用它限制进程内事件速率。
- Tauri 适配位于 `dailypaper-api/src/ga.rs`：`GaRuntimeState` 持有配置、异步操作互斥锁与进程级 `GaRateLimiter`，创建隐藏 WebView、发送 `eval` 脚本并暴露 `ga_track_events` IPC；`src-tauri/src/lib.rs` 在启动时注册 `GaRuntimeState`。
- 默认启用 GA4 Measurement ID `G-HF70VPS5VB`。`DAILYPAPER_GA_MEASUREMENT_ID` 可覆盖为其他合法 `G-...` ID；设为空、`off` 或 `disabled` 时关闭 Analytics；非法值记录错误并按关闭处理。`DAILYPAPER_GA_DEBUG=1`/`true`/`TRUE` 会在隔离页加载 `gtag.js` 前向 `gtag('set', ...)` 与 `gtag('config', ...)` 注入 `debug_mode: true`。
- 前端入口位于 `src/services/analytics-instrumentation.ts`（自动采集）→ `src/services/analytics.ts`（600ms / 25 条批量队列、令牌桶与重复抑制）→ `src/services/desktop.ts::trackDesktopAnalytics` → `ga_track_events`。`src/main.ts` 在创建业务 store 前安装插桩、路由就绪后启动采集，并在非 PDF 窗口发送 `app_open`；页面、匿名交互与白名单业务动作自动补齐页上下文，失败吞并且不影响界面。前端细节见 [前端 Analytics 插桩](../frontend/analytics.md)。

## 隔离传输流程

1. 主 WebView 通过 `ga_track_events` 提交 `{ request: { events: [...] } }`；后端先校验请求，再向进程级事件令牌桶申请配额（容量 50、每 1000ms 补充 1 条）：零配额直接返回 `{ ok: true, status: "rate_limited" }` 且不创建窗口，部分配额截断事件后继续加载或生成持久化的 `client_id`。
2. `dailypaper-ga` 在 `127.0.0.1` 随机端口启动一次性 HTTP 服务，使用 256 位随机路径令牌 `/a/<token>/`，并返回带 `?cid=<client_id>` 的页面 URL。
3. `dailypaper-api` 创建不可见、无任务栏、1×1、`incognito` 的 `analytics-transport` WebView，导航锁定为该页面 URL，拒绝新窗口与下载。该窗口不在 `capabilities/` 中，没有 Tauri IPC 权限。
4. 隔离页先写入 `client_id` 相关 cookie，设置 `window['ga-disable-<measurementId>'] = true`，排入 `gtag('set', ...)`、`gtag('js')` 与 `gtag('config', ...)`，再加载 `gtag.js`；脚本加载成功后向 `/a/<token>/status` 回报 `ready`（失败回报 `load_failed`）。
5. 后端等待 ready 后，通过 `eval` 调用隔离页中的 `window.__DAILYPAPER_GA__.sendBatch(batch, requestId)`；隔离页临时解除 `ga-disable`，通过 `gtag('event', ...)` 发送每个事件，并设置 `send_to`、`event_callback` 与 5 秒 `event_timeout`；全部事件回调后重新设置 `ga-disable` 并向 `/a/<token>/ack/<requestId>` 回报 `processed`。
6. 后端等待确认成功后延迟 500ms 让信标发出，再关闭服务并销毁隐藏 WebView。正常超时为 ready 8s、ack 7s；事件回调超时为 5s；后端以异步互斥锁将并发调用串行化，同一时刻最多一个隐藏 WebView，前一批完成后继续下一批，避免主窗口与引导窗口同时上报时丢弃批次。

## 速率保护与无重试

- 前端入队令牌桶（突发 20、每 1000ms 补充 1）、1000ms 重复指纹抑制、1000ms 批次最小间隔与队列上限 100 共同约束 IPC 提交频率；具体实现见 [前端 Analytics 插桩](../frontend/analytics.md)。
- `ga_track_events` 在获取异步操作锁和创建回环服务、隐藏 WebView 之前，先从 `GaRuntimeState::rate_limiter` 申请与请求事件数相等的配额。部分配额会把请求截断到已获配额；零配额返回 `ok: true` 的 `rate_limited` 状态，不返回业务错误，也不触发任何窗口创建。
- 批次协议上限仍为 25 条事件、32 KiB；隐藏 WebView 串行创建并受 ready/ack/event 回调超时约束，失败直接返回并被前端静默吞掉，同一批次不会重试。`bootstrap.js` 的 `hasSentBatch`、`ga-disable` 与回调后重新禁用保证一次页面加载最多发送一个显式批次，不会产生自动或回环事件。
- `ga_track_events` 不读写业务 store、不派发前端事件；限流、超时与传输失败都只在 Analytics 链路内结束，不阻塞主 WebView 操作。

### 仅使用 `gtag.js` 与自动事件隔离

- 应用只加载 `https://www.googletagmanager.com/gtag/js?id=<measurementId>` 并调用 `gtag(...)`，不使用 `gtm.js` 容器代码或自定义 `dataLayer` 事件协议。
- 与 GA4 属性关联的 Google 标签可能由 GTM 容器增强并自带 `page_view`、`scroll`、`outbound_click` 等自动事件；仅设置 `send_page_view: false` 不能保证屏蔽这些命中。因此隔离页在加载阶段用 `ga-disable-<measurementId>` 暂停所有 GA 发送，只在显式事件批次发送期间临时解除，全部回调后立即恢复禁用。
- `gtag('set', ...)` 与 `gtag('config', ...)` 在加载脚本前固定 `client_id`、`send_page_view: false`、`allow_google_signals: false`、`allow_ad_personalization_signals: false`、`ignore_referrer: true` 与固定 `page_location`，避免隔离页产生页面浏览、广告个性化或来源信息。
- 若运行环境无法连接 Google Analytics 收集端点，`gtag.js` 的请求仍会超时并触发 `event_callback`，隔离页随后确认批次以保证应用不被阻塞；但 GA4 将收不到该事件，需要环境侧保证 `google-analytics.com` 可达。

回环服务只提供以下路由：

| 方法 | 路径 | 行为 |
| --- | --- | --- |
| `GET` | `/a/<token>/` | 返回内嵌 `analytics.html` |
| `GET` | `/a/<token>/bootstrap.js` | 返回替换 Measurement ID 后的内嵌 `bootstrap.js` |
| `POST` | `/a/<token>/status` | 仅接受精确字节 `ready` 或 `load_failed` |
| `POST` | `/a/<token>/ack/<32 位十六进制>` | 仅接受精确字节 `processed` |

服务器限制请求头不超过 8 KiB、回调体不超过 64 字节，拒绝 `Transfer-Encoding` 与非法路由；所有响应带 `Cache-Control: no-store`、`Referrer-Policy: no-referrer`、`X-Content-Type-Options: nosniff` 与严格 CSP。CSP 只允许同源资源、`googletagmanager.com` 脚本及 Google Analytics 的收集端点，页面无表单、无内联脚本、无 Tauri Bridge 调用。

## `client_id` 与 first_visit 误报

- 身份文件为数据目录下的 `analytics/client.json`，经 storage 私有文件接口原子读写：`{ "version": 1, "clientId": "<random>.<timestamp>" }`。格式为两个不超过 16 位的十进制数字段；文件缺失、损坏、版本不符或 ID 非法时重新生成。
- 同一进程内首次/并发获取由互斥锁串行化，避免多个批次得到不同 ID。
- 隔离页在加载 `gtag.js` 前，从页面 URL 读取 `cid`，种下 `_ga=GA1.1.<cid>` 与表示上一会话的 `_ga_<measurement-suffix>=GS1.1.<pastEpoch>.1.0.<pastEpoch>.0`，并在 `gtag('set', ...)` 与 `gtag('config', ...)` 中设置同一 `client_id`。`gtag.js` 因此将本次访问视为已有历史的老用户，不会每次启动都上报 `_fv=1` / `first_visit`；隐藏 WebView 使用 `incognito`，身份来源以持久化的 `client_id` 为准，不依赖浏览器 cookie 跨启动保存。
- `send_page_view: false`、`allow_google_signals: false`、`allow_ad_personalization_signals: false`、`ignore_referrer: true` 与固定 `page_location` 同样在脚本加载前生效，配合加载阶段的 `ga-disable` 确保不会自动发送页面浏览。

## 协议校验

- 一个 `GaTrackRequest` 最多 25 个事件，序列化后不超过 32 KiB。
- 事件名与参数名必须以 ASCII 字母开头，只含字母、数字、下划线，长度不超过 40；单事件最多 25 个参数。
- 参数值接受任意 JSON 值（含 GA4 `items` 数组），但限制对象/数组元素数不超过 100、嵌套深度不超过 8；批次总字节数受限。
- 保留参数 `send_to`、`event_callback`、`event_timeout` 由 `bootstrap.js` 强制填充，外部请求不得提供。
- 所有请求/批次类型启用 `deny_unknown_fields`；传入 `eval` 的 JSON 会额外转义 U+2028/U+2029。

## 测试与后续接入

- `tests/protocol.rs`：Measurement ID、client_id、事件批次/参数/保留字段/大小/深度与 JS JSON 转义。
- `tests/client_id.rs`：持久化、损坏/未来版本修复与并发单例。
- `tests/server.rs`：页面与 CSP、gtag bootstrap（含 `ga-disable`、预加载配置与 debug 注入）、回调路由、错误方法与无效回调、超大/畸形请求、背压与释放端口。
- `tests/transport.rs`：ready/ack 成功、失败、乱序、超时、通道关闭与令牌桶突发/补充。
- `dailypaper-api` 单元测试 `ga::tests::rate_limit_truncates_partial_requests_and_rejects_empty_quota`：部分配额截断与零配额拒绝。
- 前端 `tests/unit/services/analytics.test.ts` 覆盖 `ga_track_events` IPC 参数转发、空批次、失败隔离、600ms 批量、25 条拆分、串行 drain、失败后继续、突发令牌桶、重复抑制、批次间隔与队列上限。
- 前端 `tests/unit/services/analytics-instrumentation.test.ts` 覆盖路由 `page_view`、pool/onboarding 上下文、DOM 委托、Pinia 白名单、显式事件校验、禁用模式、`start()` 幂等、重复动作抑制与敏感信息不外传。
- 用户可见事件范围、页面映射与扩展方式见 [功能文档](../../features/analytics.md) 与 [前端 Analytics 插桩](../frontend/analytics.md)。
