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
- 批量：事件先进入内存队列，600ms 后合并发送，每批最多 25 条，队列上限 100 条（超限丢弃最旧事件）；批次串行发送，失败不阻塞后续批次。

## 实现边界

- 前端自动采集：`src/services/analytics-instrumentation.ts` 组合路由、DOM 委托与 Pinia 白名单；`src/services/analytics.ts` 负责批量队列与 IPC 转发；`src/main.ts` 在业务 store 创建前安装插桩并在路由就绪后启动。详见 [前端 Analytics 插桩架构](../architecture/frontend/analytics.md)。
- 后端适配：`src-tauri/crates/dailypaper-api/src/ga.rs` 校验请求、加载或创建 `client_id`，创建隐藏 `incognito` WebView 访问 `dailypaper-ga` 提供的一次性 `127.0.0.1` 回环页面；并发上报由异步互斥锁串行化。
- 隔离页加载 `gtag.js` 前通过 `ga-disable-<measurementId>` 阻止自动事件，并预先配置 `client_id`、关闭自动 page view、Google signals 与广告个性化；批次发送时临时启用 `gtag('event', ...)`，回调完成后重新禁用并确认。
- 回环服务、CSP、路由限制、`client_id` 持久化与超时策略见 [后端 GA 架构](../architecture/backend/ga.md)。

## 隐私与限制

- 上报内容限于事件名、白名单参数与随机生成的持久化 `client_id`；不读取或上传本地数据库、论文文本、笔记、PDF、搜索词、输入值、按钮文本、外链 href、论文 ID、API Key 或错误详情。
- 自动采集以稳定标记与动作白名单为边界；未标记且不在白名单内的控件不会上报，新增页面或交互按 [前端 Analytics 插桩架构](../architecture/frontend/analytics.md) 的扩展方式登记。
- 事件通过隔离页直接发送至 Google Analytics 域名，不经过 DailyPaper 自建服务器；若网络屏蔽或无法访问 `google-analytics.com`，GA4 实时视图将显示未收到数据。
- 当前没有应用内统计开关或同意弹窗；关闭方式是启动前设置环境变量 `DAILYPAPER_GA_MEASUREMENT_ID=off`。

## 验证点

- `cargo test -p dailypaper-ga --offline`：`gtag.js` bootstrap 内容、debug 配置注入、CSP、回环回调、`client_id` 持久化与传输超时。
- `tests/unit/services/analytics.test.ts`：批量延迟与拆分、串行发送、失败后继续、`ga_track_events` IPC 转发、空批次跳过与失败隔离。
- `tests/unit/services/analytics-instrumentation.test.ts`：路由 `page_view`、pool/onboarding 上下文、DOM 委托、Pinia 白名单、显式事件校验、禁用模式与敏感信息不外传。
