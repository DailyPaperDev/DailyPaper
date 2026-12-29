# Google Analytics 4 事件上报

应用通过 GA4 `gtag.js` 在隔离的 Loopback WebView 中上报产品事件；前端采用无侵入插桩自动采集启动、页面切换、匿名交互与白名单业务结果，不需要在业务页面或组件中逐个埋点。事件不采集论文、笔记、PDF 内容、搜索词、输入值或错误文本。

## 用户可见行为

- 默认启用 GA4 Measurement ID `G-HF70VPS5VB`。主窗口与引导窗口自动上报 `app_open`、`page_view`、`ui_action` 与业务白名单事件；独立 PDF 窗口整体不上报。
- 启动前设置 `DAILYPAPER_GA_MEASUREMENT_ID=off`、`disabled` 或空值可关闭 Analytics；设置其他合法 `G-...` Measurement ID 可覆盖默认值；非法值记录错误并按关闭处理。
- 设置 `DAILYPAPER_GA_DEBUG=1`、`true` 或 `TRUE` 会在隔离页的 `gtag` 初始化配置中开启 `debug_mode`。
- 上报在后台异步执行且失败静默：脚本加载失败、Google Analytics 域名不可达或超时不会阻塞界面，也不会向调用方抛出错误。
- `client_id` 持久化在数据目录 `analytics/client.json`，同一安装后续启动复用同一身份，避免每次启动被识别为新用户而产生 `first_visit` 误报。

## 自动采集范围

- 启动：`app_open`，参数 `window` 为 `main` 或 `onboarding`。
- 页面：`page_view` 随 hash 路由自动上报，逻辑页面为 `recommend`、`pool`、`favorites`、`library`、`settings`、`onboarding`；同一逻辑页面去重。上报地址固定为 `https://dailypaper.app/<page>`，不携带真实 query、日期、论文 ID 或本地路径。首次启动引导覆盖主页面或独立引导窗口时自动上报 `onboarding`。
- 交互：`ui_action` 通过全局 DOM 事件委托采集带 `data-action`/`data-analytics-action`/`data-tab`/`data-settings-section`/`data-view` 的控件、稳定 ID 白名单按钮/输入框/表单、下拉菜单选项与外链；参数只有 `action`、`page`、`target`、`window` 与页上下文。
- 业务结果：Pinia 白名单动作自动上报收藏、翻译与 AI 解读、采集、Library 导入/分组/标签/删除/恢复、PDF 下载与标注、AI provider 设置、评分档案与引导完成等结果，参数包含 `module`、`outcome`（`success`/`failed`）、`window`、可选 `page` 与固定业务字段，不包含调用参数或返回值。
- 批量与限流：事件先进入内存队列，600ms 后合并发送，每批最多 25 条，队列上限 100 条（队列溢出丢弃最旧事件）；前端突发上限 20 条、持续每 1 秒最多补充 1 条、1 秒内相同事件只发送一次、相邻批次至少间隔 1 秒。超限或重复的新事件静默丢弃，不重试、不抛错；后端在创建隐藏 WebView 前另有进程级速率上限（突发 50 条、每秒补充 1 条），超出配额时截断事件或返回 `ok: true, status: "rate_limited"`。

## 实现边界

- 前端自动采集：`src/services/analytics-instrumentation.ts` 组合路由、DOM 委托与 Pinia 白名单；`src/services/analytics.ts` 负责批量队列、令牌桶限流、重复抑制与 IPC 转发；`src/main.ts` 在业务 store 创建前安装插桩并在路由就绪后启动。详见 [前端 Analytics 插桩架构](../architecture/frontend/analytics.md)。
- 后端适配：`src-tauri/crates/dailypaper-api/src/ga.rs` 校验请求并先获取进程级事件配额，再加载或创建 `client_id`，创建隐藏 `incognito` WebView 访问 `dailypaper-ga` 提供的一次性 `127.0.0.1` 回环页面；零配额直接返回 `rate_limited`，并发上报由异步互斥锁串行化且同一时刻最多一个隐藏 WebView。
- 隔离页加载 `gtag.js` 前通过 `ga-disable-<measurementId>` 阻止自动事件，并预先配置 `client_id`、关闭自动 page view、Google signals 与广告个性化；批次发送时临时启用 `gtag('event', ...)`，回调完成后重新禁用并确认。
- 回环服务、CSP、路由限制、`client_id` 持久化与超时策略见 [后端 GA 架构](../architecture/backend/ga.md)。

## 防循环与不影响使用

- 自动采集只把事件写入内存队列，不修改业务 store、不派发 DOM 事件、不递归调用采集入口；`start()`/`stop()` 幂等，`app_open` 每个非 PDF 窗口只发送一次，`page_view` 按逻辑页面去重。
- 批次同一时刻只允许一个 drain 串行执行，失败静默且不重试同一批次；后端用隐藏页分发后立即清理，回环服务、隐藏 WebView 与事件确认均有超时，主窗口不等待分析网络结果。
- 即使自动采集被异常高频触发，前后端令牌桶、重复抑制、批次间隔、队列上限与单批 25 条/32 KiB 上限仍会限制 IPC、WebView 创建与发往 Google 的事件量，因此不会形成死循环或短时流量风暴，也不会阻塞应用操作。

## 隐私与限制

- 上报内容限于事件名、白名单参数与随机生成的持久化 `client_id`；不读取或上传本地数据库、论文文本、笔记、PDF、搜索词、输入值、按钮文本、外链 href、论文 ID、API Key 或错误详情。
- 自动采集以稳定标记与动作白名单为边界；未标记且不在白名单内的控件不会上报，新增页面或交互按 [前端 Analytics 插桩架构](../architecture/frontend/analytics.md) 的扩展方式登记。
- 事件通过隔离页直接发送至 Google Analytics 域名，不经过 DailyPaper 自建服务器；若网络屏蔽或无法访问 `google-analytics.com`，GA4 实时视图将显示未收到数据。
- 当前没有应用内统计开关或同意弹窗；关闭方式是启动前设置环境变量 `DAILYPAPER_GA_MEASUREMENT_ID=off`。

## 验证点

- `cargo test -p dailypaper-ga --offline`：`gtag.js` bootstrap 内容、debug 配置注入、CSP、回环回调、`client_id` 持久化、传输超时与令牌桶突发/补充。
- `cargo test -p dailypaper-api --lib rate_limit --offline`：后端事件配额截断与零配额拒绝。
- `tests/unit/services/analytics.test.ts`：批量延迟与拆分、串行发送、失败后继续、突发令牌桶与补充、重复事件抑制、批次最小间隔、队列上限、不可序列化事件隔离、`ga_track_events` IPC 转发、空批次跳过与失败隔离。
- `tests/unit/services/analytics-instrumentation.test.ts`：路由 `page_view`、pool/onboarding 上下文、DOM 委托、Pinia 白名单、显式事件校验、禁用模式、`start()` 幂等、重复 DOM 动作抑制与敏感信息不外传。
