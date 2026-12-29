# 前端分层：无侵入 Analytics 插桩

覆盖 `src/services/analytics.ts`、`src/services/analytics-instrumentation.ts` 与 `src/main.ts` 的接入顺序；用户可见行为与隐私边界见 [功能文档](../../features/analytics.md)，后端隔离传输见 [后端 GA 架构](../backend/ga.md)。

## 职责与边界

- `analytics.ts`：事件批量队列与 IPC 传输。`createAnalyticsBatcher` 默认在 600ms 窗口合并事件、每批最多 25 条、待发送队列上限 100 条（队列溢出丢弃最旧事件），并以令牌桶限制突发 20 条、每 1000ms 补充 1 条；`eventFingerprint` 对事件名与参数（顶层参数键排序后）生成指纹，1000ms 内的完全相同事件只入队一次；相邻批次启动至少间隔 1000ms。`recentEvents` 在入队时清理过期指纹，序列化失败时退化为不去重，入队操作不向页面抛错。同一时刻只允许一个 drain，批次串行发送，单批 IPC/网络失败静默吞掉且不重试；`trackAnalyticsEvents` 经 `desktop.ts::trackDesktopAnalytics` 调用 `ga_track_events`，空批次跳过。
- `analytics-instrumentation.ts`：自动采集器，组合路由 `afterEach`、全局 DOM 事件委托与 Pinia `$onAction` 白名单。业务页面、组件与 store 不写任何上报调用，所有事件统一补齐匿名页上下文。
- `main.ts`：在创建业务 store 前安装 Pinia 插件并创建 instrumentation，等待启动初始化与 `router.isReady()` 后调用 `start()`，挂载后仅发送一次 `app_open`；独立 PDF 窗口传入 `enabled: false` 得到 no-op 实现。

## 启动接入顺序

1. 创建 Pinia 并 `app.use(pinia)`。
2. 创建 `createAnalyticsInstrumentation({ pinia, router, windowLabel: onboarding ? "onboarding" : "main", enabled: !pdfWindow })`；此时注册 Pinia 插件，确保后续首次创建的 store 都会挂上 `$onAction` 监听。
3. 创建 `appStore`、`configStore`、`onboardingStore` 并并行执行启动初始化。
4. `app.use(router)`，等待启动初始化与路由 ready。
5. `analytics.start()` 注册路由/全局监听并发送初始 `page_view`，然后挂载应用并发送 `app_open`。

`start()` 与 `stop()` 均为幂等操作；`stop()` 移除路由钩子、DOM 监听、Pinia 订阅与 onboarding watcher，并销毁队列。`flush()` 供测试或显式收尾等待队列排空。页面隐藏（`visibilitychange`）与 `pagehide` 会触发 flush。

## 限流与防重入

- `enqueue()` 只执行去重、令牌桶扣减、队列写入与单次定时器调度，不读写 Pinia、不派发 DOM 事件、不调用业务代码，因此不会形成“上报再触发上报”的递归链。
- 每个 batcher 最多存在一个 flush timer、一个串行 drain 和一个 pacing timer；drain 在队列为空或 `dispose()` 后终止，失败批次直接丢弃而不重试。`dispose()` 清理两个定时器、待发送队列与去重 Map。
- 令牌桶按 `Date.now()` 补齐；突发用尽后每 1000ms 才补充 1 条，超额事件在入队阶段静默丢弃；仍进入队列的事件受 100 条上限和批次间隔约束，慢响应或快速失败都不会造成连续多批突发。
- `createAnalyticsInstrumentation` 将限流选项透传给 batcher；`start()`/`stop()` 通过 `started`/`stopped` 标志保持幂等，重复调用不会重复注册路由钩子、DOM 监听或 Pinia 订阅。

## 自动采集层

### 路由级 `page_view`

- `router.afterEach` 在成功导航后调用 `syncPageView`，无需修改页面组件。
- 逻辑页面映射：`recommend`、`pool`（`recommend` 路由且 `view=pool`）、`favorites`、`library`、`settings`、`onboarding`；未知路由不产生页面事件。
- 独立 `onboarding` 窗口始终映射为 `onboarding`；主窗口监听 `onboarding` store 的 `active`，引导覆盖层打开或关闭时自动切换上下文并发送对应 `page_view`。`lastPage` 去重同一逻辑页面，query 变化不重复上报。
- 只发送固定白名单页面地址 `https://dailypaper.app/<page>` 与固定英文标题，不拼接真实 query、日期、论文 ID 或本地路径。

### 全局 DOM 事件委托

- 在捕获阶段监听 `document` 的 `click`、`change`、`submit`，不依赖页面组件或业务 click handler。
- `click` 必须为左键；落在 `input`、`textarea`、`select` 或 `contenteditable` 内的点击忽略。支持的稳定标记按优先级为 `data-analytics-action`、`data-action`、`data-tab`（归一为 `tab_<value>`）、`data-settings-section`（`settings_section_<value>`）、`data-view`（`switch_view_<value>`）；值统一转小写 snake_case 并限制长度与字符集。
- `AppSelect` 打开后的选项通过菜单 ID `#<id>-menu` 映射；点击控件、输入 change、表单 submit、外链与 PDF/窗口控制按钮通过各自稳定 ID 白名单映射。只接受 `http(s)` 外链并记录 `open_external_link`，不读取或上传 href。
- 所有委托事件统一为 `ui_action`，参数仅含 `action`、`page`、`target`、`window` 与页上下文；不读取元素文本、输入值、表单值、href、data 属性中的业务内容或用户输入。
- 未标记且不在 ID 白名单内的控件不自动上报，避免把页面结构变化变成不可控数据采集。

### Pinia 白名单动作

- 通过 `pinia.use` 在 store 创建时注册 `$onAction`；仅 `BUSINESS_ACTIONS` 中列出的 `store.action` 会产生事件，其他动作（初始化、轮询、刷新、搜索等）静默忽略。
- 白名单覆盖收藏、翻译/AI 解读、采集、Library（导入/DOI/PDF/分组/标签/回收站）、PDF 下载与标注、AI provider 设置、评分档案与引导完成等业务结果。
- `after` 记录 `outcome: "success"`，`onError` 记录 `outcome: "failed"`；事件只包含 `module`、`outcome`、`window`、可选 `page`、页上下文与动作自身固定的非敏感参数（例如翻译字段），绝不发送调用参数、返回值、论文 ID、标题、文本或错误详情。
- 动作内部自行捕获异常并返回 `false` 时按 Promise 正常完成记录成功；目前只在抛出异常时标记失败，这是无侵入监听不读取业务返回值的边界。

## 页上下文与隐私不变量

- `withPageContext` 复制事件参数并补齐 `page_location`、`page_title`，已知页面时补齐 `page`；`page_location` 与 `page_title` 始终来自固定页面映射，不来自浏览器地址。
- 显式 `track` 事件名校验为 `^[A-Za-z][A-Za-z0-9_]{0,39}$`，非法名称丢弃；最终批次仍由 Rust 端再次校验名称、参数、大小与保留字段。
- 任何事件都不包含：真实路由 query、论文 ID/标题/作者、笔记、PDF 内容、搜索词、输入值、按钮文本、外链 href、API Key、异常消息或本地路径。
- 独立 PDF 窗口整体禁用采集；PDF 查看器在主窗口内的交互仍按 `ui_action`/PDF 白名单业务动作采集，但不携带论文内容。

## 扩展方式

- 新页面需要进入统计时，在 `PAGE_PATHS`/`PAGE_TITLES` 中添加逻辑页面映射，并在 `routePage` 中解析稳定路由名。
- 新交互只需在控件上使用现有 `data-*` 标记，或在 `CLICK_ID_ACTIONS`/`CHANGE_ID_ACTIONS`/`FORM_ID_ACTIONS`/`SELECT_MENU_ACTIONS` 中登记稳定 ID；不要在组件内调用上报函数。
- 新业务结果在 `BUSINESS_ACTIONS` 中添加 `store.action -> event` 映射，继续避免传递原始参数。

## 测试入口

- `tests/unit/services/analytics.test.ts`：批处理延迟、25 条拆分、串行发送、失败后继续、突发令牌桶与补充、重复事件抑制、批次最小间隔、队列上限、不可序列化事件隔离、IPC 转发与失败隔离。
- `tests/unit/services/analytics-instrumentation.test.ts`：路由 `page_view` 与 pool/onboarding 上下文、DOM 委托、Pinia 白名单、显式事件校验、禁用模式、`start()` 幂等、重复 DOM 动作抑制与敏感数据不外传。
