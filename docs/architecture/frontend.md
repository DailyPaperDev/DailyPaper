# 前端架构（桌面端 Vue 3）

前端位于仓库根 `src/`，运行在 Tauri 2 WebView 中，只保留桌面端实现；不存在 HTTP API fallback、Vite API 代理、浏览器 history 或浏览器布局分支。技术栈：Vue 3 + TypeScript + Pinia + Vue Router（hash history）+ Vite + `vue-i18n`；PDF 阅读器使用本地打包的 PDFium WebAssembly（`@embedpdf/engine` + headless `@embedpdf/vue`），无 CDN 或运行时图标包依赖。

## 分层与规则

- **页面** `src/pages/`：推荐（内嵌推荐/论文池视图切换）、收藏夹、Library、设置、独立 PDF 窗口与首次引导。除引导外均经 `<router-view>` + `<keep-alive>` 缓存；页面 watcher 必须校验 `route.name`，避免缓存页面在后台路由变化时请求或写回 URL。页面负责组装布局与调用 stores，不直接 `invoke`。
- **组件** `src/components/`：`layout/`（`DesktopTitleBar`、`AppTabs`、`ToastHost`）、`paper/`（`PaperCard`、`FavoriteTools`、`PdfViewer`、`PdfMetadataDialog`、`PdfPageInput`、`PdfToolbarControls`）、`pool/`（`PoolControls`、`PoolView`）、`library/`（`LibraryDetailsPanel`、`LibraryDuplicateDialog`）、`agent/`（`AgentPanel`）、`settings/`（`ProviderForm`、`JournalPicker`、`sources.ts`）、`collector/CollectRangePicker`、`preferences/RecommendationSettings`、`ui/`（`AppIcon`、`IconButton`、`AppModal`、`AppSwitch`、`ToggleRow`、`AppSelect`、`FlowerIcon`、`ContextMenu`、`ConfirmDialog`、`PagerBar`、`CollectionProgress`、`pager.ts`）。`FavoriteTools` 仅保留 PDF 工具行：自动获取中显示旋转图标与当前轮次 tooltip，自动 3 次失败后显示刷新图标重试按钮（每点击一次重新执行完整获取链），本地 PDF 已存在时隐藏获取按钮；收藏页卡片已移除笔记输入、保存笔记与复制 AI 解读提示词，与推荐页卡片一致。组件通过 props/stores 交互，不直接调用 Tauri API（`PdfViewer` 通过 `services/pdf` 获取字节）；`PaperCard` 的资源分组浮层与 `PdfViewer` 的颜色/备注/几何逻辑分别委托给 composables 与 `domain/pdfAnnotations`；`PaperCard` 底部提供纯图标“发送到 Library”按钮（保留 aria-label/tooltip，无分组/单分组直达、多分组弹出分组菜单，已有本地 PDF 会一并复制为附件；已加入 Library 时显示 check、`aria-disabled="true"` 且 hover 提示已添加，不触发重复发送）；Library 行右键与详情面板经 `libraryAvailableTags` 展示可添加的已有标签建议；`PdfViewer` 缩略图滚动条默认隐藏并在 hover/focus-within 显示 6px 半透明 thumb，选区工具条阻止 `pointerdown` 冒泡；`ContextMenu`/`ConfirmDialog` 经 `Teleport` 挂载到 `body` 并支持视口夹取、外部点击/Escape 与焦点管理。
- **Stores** `src/stores/`：`content` 统一缓存论文、评分、收藏、本地 PDF、推荐分数与偏好（并记忆独立 PDF 窗口路由携带的论文标题），合并论文时保留已有 `libraryMember`，并提供 `markLibraryMember` 在发送成功后即时更新；`favorites` 管理收藏 PDF 的自动获取加载态 `pdfLoadingIds`、进度文案 `pdfProgressById`、尝试状态 `pdfStatesById`（从收藏页 `pdfStates` 合并并随事件/手动重试更新）、`set_favorite` 返回的 `pdfAutoStarted` 状态、`favorite-pdf-progress` 事件处理（started/attempting/retrying/ready/failed/cancelled）与启动恢复；`ui` 管理 toast、每页数量、隐藏状态、PDF 覆盖层可见性与多标签（`pdfViewerVisible` 与活动 `pdfViewerId` 分离，隐藏覆盖层保留挂载与标签，关闭最后一个标签才卸载）、每篇论文当前选择的 Library 附件 `pdfAttachmentByPaper`，并暂存 `pendingPdfRestore` 供 `PdfViewer` 接收还原到主窗口的页码/缩放/锚点/备注面板/选中标注及附件 ID；`library` 管理 Library 搜索/分组/标签/排序/分页筛选、集合与标签列表、回收站列表（`loadTrash`/`deletePaper`/`restorePaper`/`purgePaper`）、标签重命名（`renameTag`）、CrossRef 元信息刷新（`refreshMetadata`）、导入中/DOI 添加中状态及变更后的分页重载；`agent` 管理阅读 Agent 会话列表/加载/跨对话搜索与 pending 标注确认 API 状态，并按当前 `paperId` 缓存历史（`conversationsPaperId` 在切换论文时清空旧列表、重置加载态并忽略过期响应）；`app.init({ poll: false })` 可供独立 PDF 窗口加载 bootstrap 而不启动定时更新轮询与自动更新检查；`confirm` 提供全局二次确认弹窗队列（`ask(options) => Promise<boolean>`）；`app` 还负责 Tauri updater 检查/后台下载/安装重启与状态（`appUpdateStatus`/`appUpdateVersion`/`appUpdateProgress`/`appUpdateError`/`appUpdateBusy`），启动后延迟约 8 秒自动检查并每 6 小时复查（开发模式不自动检查），设置页更新按钮在 idle/checking/downloading 触发手动检查、下载完成后同一按钮变为“重启更新”调用 `installAppUpdate`（失败变为“重试”调用 `retryAppUpdate`），标题栏不再提供检查更新按钮；`recommendation` 对缺失或未评分（未完成）的每日快照调用 `ensure`，采集入库后由后端按最新论文池刷新，完成态快照冻结；`collector` 通过 `collector-progress` 事件实时合并采集进度快照，结束事件去抖刷新最终状态并检查更新，事件监听不可用时才启用状态轮询后备，`trigger` 返回是否成功启动供引导页回滚失败状态；其他功能 store 管理各自加载/分页/表单状态。页面加载经 `usePagedRequest` 防竞态并收敛页码；输入防抖等待期间调用 `cancelPending()` 使在途旧响应失效，避免旧查询结果覆盖新输入。本地持久化统一经 `domain/storage.ts` 捕获异常。
- **Services** `src/services/`：`desktop.ts` 是所有 `@tauri-apps/api` 调用（`invoke`/`listen`）的唯一位置，导出 typed 函数与事件常量（`COLLECTOR_PROGRESS_EVENT`、`FAVORITE_PDF_PROGRESS_EVENT`）；`library.ts` 封装 Library 页面/集合/标签/导入/DOI/附件 IPC；`agent.ts` 封装阅读 Agent 9 个 typed IPC（流式 run Channel、取消、快照提交、会话列表/读取/重命名/删除/搜索、标注保留/丢弃），会话列表与搜索按当前 `paperId` 透传过滤参数；`system.ts` 提供目录选择器 `pickDirectory` 与 PDF 文件选择器 `pickPdfFile`；功能 service 只封装对应 IPC 调用、事件监听与返回类型，不包含 HTTP 或浏览器兼容分支。
- **Domain** `src/domain/`：纯逻辑与 DOM 辅助（格式/`sourceLabel` 来源名、颜色/图标、provider 预设、推荐解释、PDF 选区/标记几何、URL 状态解析/校验、tooltip 等）；`errors.ts` 统一 `errorMessage` 错误文本提取；`storage.ts` 提供安全 `localStorage` 读写；`types/api.ts` 维护 IPC 请求/响应类型。
- **Composables** `src/composables/`：标题、共享分页（含 `cancelPending`）、URL query 补丁/串行写入队列与跨页面 URL 状态同步；`usePdfMarkColor` 管理 PDF 标记颜色与调色板生命周期，`usePdfNotes` 管理备注草稿/防抖保存/失败重试与切换前 flush（`flushAllNotesComplete` 等待在途保存完成供分离/还原/关闭窗口），`useResourceGroupPopover` 管理论文卡片资源链接面板状态与定位；`useProviderForm` 统一设置页与引导页 AI provider 表单/校验/提交，`useLibraryColumns` 管理 Library 列定义、可见列、宽度持久化、拖拽调宽/自动适配与排序，`useLibraryImport` 管理 PDF 导入、重复决策弹窗、拖拽批量导入与进度提示。

## 路由与 URL 状态同步

- `src/router/index.ts` 固定 `createWebHashHistory()`；`/` 重定向到推荐页；`/recommend` 通过 `view=pool` 在推荐与论文池之间切换，`/library` 为 Library；旧 `/daily/:date?`、`/pool/:date?` 与 `/:date(YYYY-MM-DD)` 重定向到 `/recommend?view=pool&poolDate=...`。
- 路由：/preferences 重定向到 /settings?section=recommend，左侧导航已移除“偏好”标签页。
- 页面与操作状态同步到 query/hash：推荐 `date/page/pageSize` 与 `view=pool` 论文池 `poolDate/q/keyword/journal/published/sort/page/pageSize`，Library `q/collection/tag/sort/page`，收藏 `page/pageSize`，全局 `hidden=1`、卡片 `open/zh`，PDF `pdf` 及页码/缩放/适合宽度/侧栏/选中标注/附件 `pdfAttachment`/分离窗口锚点与标题 `pdfTitle`，设置 `section/journals/schedule/paths/provider/advanced/tech`，引导 `onboarding/collect`。刷新、深链、前进/后退恢复同一状态；关闭覆盖层/面板清理相关参数并保留底层列表参数；无效/越界/重复/恶意 query 被忽略或规范化（论文池与推荐路径日期须为有效 ISO 日期，否则归一为 `null`）；API Key、路径输入、笔记/偏好草稿不写入 URL。

## 桌面 UI 基线

- **自绘标题栏** `DesktopTitleBar`：无原生边框，仅应用图标（不显示 DailyPaper 文字或当前页面名）；拖动、双击最大化/还原、最小化/最大化还原/关闭；light/dark 切换；采集进度胶囊（不提供检查更新按钮）；Chrome 风格 PDF 多标签条随标签数量自动缩短宽度、选中仅文字高亮/无背景色块、悬停背景加深、点击切换/关闭（关闭选中切相邻标签，关闭最后一个隐藏覆盖层）；独立 PDF 窗口（`pdf-window` 属性）复用同一标题栏，标签关闭按钮关闭该独立窗口。
- **可折叠侧栏** `AppTabs`：图标导航、可折叠为 52px 图标栏并本地持久化，展开选中仅高亮文字（无背景块），折叠态选中与悬停仅高亮图标、不显示圆形背景（侧栏折叠按钮透明背景），折叠时 tooltip/aria-label 完整；切换页面隐藏 PDF 覆盖层但保留标签与阅读器状态；收藏项显示计数。
- **应用更新提示**：侧栏最下方 `AppTabs` 在存在新版本/下载/就绪/错误状态时显示紧凑更新提示。展开态为无边框卡片的版本标题、状态文字、下载细进度条与“重启更新”/“重试”文字操作；64px 折叠态为无边框图标按钮，下载中在图标下方显示细进度条，就绪/失败显示小提示点，tooltip 与 aria-label 包含版本与状态，点击就绪/失败图标执行安装重启或重试。就绪后不阻塞当前操作，用户确认后调用 updater `install()` 并在 macOS/Linux 调用 `relaunch()`（Windows 安装器自动退出并重启）。设置页更新卡片同样只保留一个动作按钮，下载完成后“检查更新”原地变为“重启更新”。
- **发布版交互保护**：`main.ts::installReleaseGuards` 仅在 `import.meta.env.PROD` 生效，全局捕获 `contextmenu` 阻止右键并拦截 F12、Ctrl/⌘+Shift+I/J/C、Ctrl/⌘+U、Option+⌘+I/J/C 等 WebView 调试快捷键；所有 Tauri 窗口通过 `.devtools(cfg!(debug_assertions))` 在 release 构建关闭检查器，`tauri dev` 仍保留右键与调试工具。
- **主题与语言**：全局 light/dark `system/light/dark` 持久化 `dailypaper.theme`（兼容迁移旧 `dailypaper.pdfTheme`），跟随系统 `prefers-color-scheme` 实时变化；全部界面使用 `src/styles.css` 引用的 `src/styles/*.css` 语义颜色 token（按 base/controls/papers/paper-actions/views/titlebar/pages/pdf/onboarding/settings/insights/utilities 分片并保持导入顺序），PDF 纸面保持白底原色。
- **外链**：捕获 HTTP(S) 链接左键/中键点击，阻止 WebView 内导航，经 `open_external_url` IPC 由系统默认浏览器打开；非 HTTP(S) 或带凭据非法链接拒绝并提示。
- **PDF 覆盖层与独立窗口**：隐藏时通过 `z-index/opacity/visibility/pointer-events` 与 `inert` 保持挂载而不遮挡其他页面；背景滚动锁定仅在可见时生效；缩放瓦片、跨页选区预览与标记、备注自动保存（切换 PDF 标签前先 flush 当前防抖草稿，失败/仍 dirty 的备注在下次 flush 重试）、自定义滚动条、iframe 兼容降级、URL 视图恢复。`main.ts` 根据当前窗口标签 `pdf-*`（或 hash 回退）决定挂载 `App.vue` 或 `PdfWindowPage.vue`；独立窗口根页面渲染 `DesktopTitleBar` + 单实例 `PdfViewer standalone` + `ToastHost`，路由 `/pdf-window` 携带 `pdf`/`pdfTitle`/视图参数。`PdfToolbarControls` 复用精简 PDF 控件（标注备注/分离还原切换/最右 info 元信息按钮；无翻页、缩放、适应宽度、全屏、下载、主题或关闭重复按钮，缩放改用页面左下角 `pdf-zoom-dock` 胶囊，关闭用标题栏按钮，主题用全局标题栏按钮）。`PdfViewer` 支持键盘快捷键（PageUp/←、PageDown/→ 翻页，↑/↓ 平滑滚动，+/- 缩放，0 适应宽度，F11 切换全屏，Escape 退出全屏/主覆盖层返回，输入框聚焦时不拦截）。独立窗口通过 `Teleport defer` 将精简控件放入 `DesktopTitleBar` 的 `#desktop-titlebar-pdf-tools`、页数放入文件名后的 `#desktop-titlebar-pdf-status`，页面本身不渲染工具栏；标题栏极简模式不显示 PDF 标签/采集进度，显示省略号截断的 PDF 文件名与页数胶囊及 light/dark、窗口控制。分离/还原会保存并恢复页码、缩放/适合宽度、页面内锚点位置、备注侧栏与选中标注，并在关闭/还原前等待备注完整落库。全屏沉浸通过窗口 fullscreen API（仅 F11 触发）与 `html.pdf-immersive` 样式隐藏标题栏/侧栏、让 PDF 铺满视口；主覆盖层工具栏自动隐藏并在顶部/聚焦时唤起，独立窗口在全屏下自动隐藏自绘标题栏并在顶部/聚焦时以 `pdf-titlebar-visible` 唤起；Escape 优先退出全屏且独立窗口普通模式不使用 Escape 关闭窗口；独立窗口普通模式占用 `pdf-window-mode` 类，覆盖层位于自绘标题栏下方。
- **滚动容器**：`html/body` 禁止滚动，页面内容由 `#app` 作为独立滚动容器（顶部位于自绘标题栏下方），竖向滚动条不进入/包含标题栏；回到顶部、卡片锚点恢复、每日推荐切换日期回顶与 PDF 背景滚动锁定/恢复均经 `appScroller()` 作用于 `#app`，标题栏与侧栏保持固定。
- **响应式**：桌面窗口最小宽度 960px；在常见桌面尺寸下无横向溢出、tooltip 不被指针遮挡/不超出视口、键盘焦点可见；PDF 工具栏与弹层在小窗口下仍可操作。


## DP-031：配置中心、设置页重构与 PDF 交互

- **Stores**：新增 `stores/config.ts`（`useConfigStore`）管理配置中心 `AppConfig`：启动加载校验、主题/字体/字号/语言同步、`update` 保存与失败回滚、`setLaunchAtStartup`（调用 `@tauri-apps/plugin-autostart` 并在配置保存失败时回滚 OS 设置）、`setMinimizeToTray`（保存并通过 `set_minimize_to_tray` 同步托盘状态）、`syncThemeFromStore` 供标题栏主题切换回写。`main.ts` 在挂载前初始化配置中心（独立 PDF 窗口同样生效）。`AppTabs` 初始折叠状态在无显式 `localStorage` 记录时使用 `appearance.sidebarCollapsedByDefault`；`DesktopTitleBar` 最小化始终调用 `window.minimize()` 最小化到任务栏；右上角关闭在采集进行中先经 `ConfirmDialog` 确认，启用 `minimizeToTray` 且托盘可用、非 PDF 独立窗口时改为隐藏到托盘而不退出（后端同时拦截主窗口 `CloseRequested` 兜底）。
- **Services / Domain**：新增 `services/system.ts` 封装 `@tauri-apps/plugin-dialog` 文件夹选择（`pickDirectory`）与 `@tauri-apps/plugin-autostart`（查询/开关）；`services/desktop.ts` 新增 `getDesktopAppConfig`/`saveDesktopAppConfig`/`setDesktopMinimizeToTray`；`domain/changelog.ts` 读取根目录 `changelog.json` 并按当前语言选取更新日志文案；`types/api.ts` 新增 `AppConfig` 系列类型；`domain/urlState.ts` 设置状态新增 `section` 分区并兼容旧参数。
- **设置页** `pages/SettingsPage.vue`：宽度沿用 `.page-width`，`.settings-layout` 两栏（左侧 `settings-nav` 目录、右侧 `settings-content` 分区卡片）；六个分区“应用/外观/论文采集/AI/数据/推荐”，包含更新与托盘/自启/GitHub/更新日志、主题/语言/字体/字号/默认侧栏折叠、采集并发/来源/时间/期刊、AI 配置、系统文件夹选择器数据迁移、复用 `RecommendationSettings.vue` 推荐设置；URL `section` 与旧 flags 同步；旧 `.settings-stack`/面板单列布局仅保留样式兜底。
- **引导/翻译跳转**：`OnboardingPage` 数据目录步骤不显示输入框，仅提供文件夹选择按钮并以只读文本展示已选路径；`stores/reading.ts` 未配置 AI 时跳转 `settings?section=ai`。
- **PDF**：`PdfToolbarControls.vue` 删除适应宽度按钮/事件/`zoomMode`；新增 `PdfPageInput.vue` 支持页码输入跳转（Enter/失焦夹取、非法恢复、Escape 恢复不冒泡）；`PdfViewer.vue` 新增 `shellRef`、缩略图 `RenderCapability` 并发生成（2 worker、URL revoke、失败占位）、`#pdf-thumbnails-panel`/`#pdf-thumbnails-resizer`/`#pdf-thumbnails-reveal` 拖拽调宽（180 默认/96 最小/360 最大/低于 96 自动隐藏并可从左侧拖出）、宽度 `dailypaper.pdfThumbnailWidth` 持久化、当前页高亮自动滚动；主覆盖层与独立窗口共用 `PdfPageInput` 和缩略图布局。`styles/pdf.css` 新增相应 light/dark 与独立窗口样式；`styles/settings.css` 新增设置双栏与卡片/开关/分段/字体控件样式；`styles/base.css` 字体使用 `--app-font-family`/`--app-font-size`。


## DP-031 追加：移除偏好标签、设置全自动保存与宽度约束

- `AppTabs.vue` 移除“偏好”标签；`router/index.ts` 将旧 `/preferences` 重定向到 `/settings?section=recommend`，`PreferencesPage.vue` 已删除；推荐偏好/评分档案统一在设置页推荐分区维护。
- 设置页各分区以输入即更新为主、无通用保存按钮（API Key 显式保存按钮例外）：外观/主题/语言/字体/字号/默认侧栏折叠、AI 功能开关（乐观更新，失败回滚；复选框 hover 不再继承输入框块级宽度规则）、PDF 自动下载、采集并发/单来源篇数/来源开关（输入防抖 + change 提交）、采集时间与启用开关（增删/修改自动保存）、期刊范围勾选/全选/仅核心自动保存、AI provider 表单非 Key 字段输入/选择自动保存（新 provider 需点击保存 API Key 才创建）；API Key 不随失焦自动保存，仅点击“保存 API Key”按钮或回车显式提交更新；推荐偏好关键词/描述/AI 辅助自动保存（防抖，且保存中再次变更会排队重试）。`stores/config.ts` 的保存改为串行队列（合并最新待保存配置，失败回滚到最近成功配置），避免快速修改竞态；`stores/collector.ts` `saveSchedule` 与 `stores/preferences.ts` `saveProfile` 支持静默自动保存。
- 数据目录迁移按钮执行前要求连续两次确认（展示目标路径与迁移风险）后才调用 `migrate_data_dir`。
- `styles/settings.css` 增加 min-width:0 / max-width:100% / overflow-wrap:anywhere / 长路径 code 换行、provider/表单/期刊列表/开关说明换行与窄屏单列等约束，避免任何设置组件超出容器宽度。


## DP-031 追加：引导原生窗口与设置页精简

- **引导窗口**：`App.vue` 在首次运行引导激活时隐藏自绘标题栏，通过 Tauri window API 切换原生装饰并调整窗口为 780×580（最小 640×500）、居中、标题 `DailyPaper 设置`；结束引导后恢复无边框与 1024×680 最小尺寸及原窗口大小/位置（居中）。`OnboardingPage.vue` 采用 Apple 风格扁平界面（文字/按钮/控件直接置于窗口背景上、无卡片或内部分层、无阴影、系统字体、胶囊按钮），并支持在非交互区域按住拖动窗口。
- **设置页精简**：去掉静态重复解释文字与卡片描述；左侧 `settings-nav` 无背景无边框，选中项仅高亮文字颜色/字重；外观分区移除字体族与字体大小控件，仅保留主题、语言（中文 / English 两个分段按钮）和默认侧栏折叠。推荐设置同样去掉说明性提示，仅保留标签、状态与操作。


## DP-031 追加：独立引导窗口、统一 UI kit、侧栏与自定义下拉

- **独立引导窗口**：首次运行（未完成引导且无论文）时 Tauri 壳直接创建独立 `onboarding` 窗口（固定 816×540、居中、无原生边框/阴影、不可最大化，权限加入 `capabilities/default.json`），不再切换主窗口装饰；设置页“重新运行首次引导”经 `open_onboarding_window` 打开该窗口并隐藏主窗口，完成/跳过经 `finish_onboarding_window` 重载并显示主窗口、关闭引导窗口；关闭引导窗口事件恢复主窗口。WSLg 默认改用 XWayland（`GDK_BACKEND=x11`）以精确居中，Wayland 下为 onboarding 无边框窗口补偿 GTK CSD 边距。
- **统一 UI kit**：新增 `src/styles/ui-kit.css` 作为 `styles.css` 最后导入的分片，统一扁平、去装饰阴影的控件/页面样式；`src/styles/base.css` 浅色改为暖纸张色板（暖米底、纸面、暖墨、保留彩色资源/评分/链接强调），深色改为冷调中性深色主色板（`#151517` 背景、`#1c1d1f` 纸面、`#2c2c2e` hover、`#8ab4f8` 蓝），引导页与 PDF 深色同步；非论文内容的界面文字统一禁止选中，输入框/论文正文仍可选择。
- **自定义下拉 `AppSelect.vue`**：新增 `src/components/ui/AppSelect.vue` 并用其替换全站原生 `<select>`（论文池日期/期刊/排序/每页数量，推荐日期/每页数量，收藏每页数量，设置与引导 provider 类型）；Teleport 到 body 的 fixed 菜单按触发器矩形与最长选项估算宽度、自动上下翻转/横向夹取、滚动或 resize 重新定位，支持点击外部/Escape/Arrow/Home/End/Enter/Space 键盘操作与 `aria-*`；light/dark 选中项、hover/active、蓝色对勾，引导页专用 46px 透明圆角样式（不再叠加旧 `.provider-select` 边框）。
- **侧栏 `AppTabs.vue`**：展开宽 200px、折叠宽 52px 图标栏；移除内层 `.page-width` 约束，侧栏内容占满 200px 宽并在两侧各留 10px padding，所有导航项、底部设置与收起侧栏项 hover/active 背景铺满剩余宽度；展开时“设置”位于底部收起按钮下方；折叠态 40px 居中圆形按钮、图标 18px 居中；展开/折叠下设置与收起项均可操作，更新提示逻辑保持。
- **设置与引导细节**：采集设置“期刊范围”默认展开，`journals` 参数仅在采集分区展开时写入；数据分区移除“技术信息”折叠块，只保留数据目录及迁移操作；列表/设置复选框选中对号采用绝对居中背景图标（light/dark 对比色），`details` summary 文字与右侧箭头垂直居中；引导页 AI 步骤使用统一 `AppSelect`。
- **论文聚合筛选**：`PaperCard` 期刊名与发表日期改为可点击聚合入口，分别跳转 `/daily?journal=<期刊>` 与 `/daily?published=<YYYY-MM-DD>`；`PaperPoolPage`/`PoolControls`/`pool` store/URL 状态新增 `published` 精确发表日期筛选，聚合筛选条展示关键词、期刊、日期 chip 并可单独清除；空字段显示 `—`，移除“在线发表”和“AI 生成 · 仅供参考”冗余文案。


## DP-032：中英文、启动过渡与 PDF 阅读器细化

- **国际化**：新增 `src/i18n/` 与 `vue-i18n`（Composition API、默认 `zh-CN`，消息合并基础与 `paper/pdf/settings/onboarding/stores/domain/poolPages` 模块）；`stores/config.ts` 应用配置时调用 `setAppLocale` 同步 i18n locale、`documentElement.lang` 与 `data-language`，所有页面、组件、弹层、tooltip、placeholder、aria 与动态 store 文案即时切换并随设置持久化。`html[data-language="en-US"]` 作为英文专用布局样式钩子。
- **启动过渡**：`index.html` 在 `#app` 中内联主题化 splash（随配置前主题脚本即时着色），`main.ts` 在挂载 Vue 前并行加载初始路由/应用 chunk、runtime info、配置中心、bootstrap 与引导状态，再替换 splash 并挂载应用，避免白屏与首屏空态闪烁。
- **PDF 多标签保活**：`App.vue` 按 `ui.pdfTabIds` 为每个标签常驻渲染独立 `<PdfViewer :paper-id="tabId" :active="...">`，非活动实例通过 `.pdf-overlay.is-hidden` 保留 DOM/Stage/滚动/缩放/缩略图状态；`PdfViewer` 以 `overlayVisible` 隔离快捷键、全屏、URL 同步、全局 class/DOM ID（`domId`）与标注请求；`stores/pdf.ts` 改为按论文隔离的 `annotationCache`，避免多标签标注串台。
- **全局 tooltip 延迟**：`domain/tooltip.ts` 的 hover 触发增加 1000ms 延迟（用户按手动体验确认）（移出/按下/滚动/视口变化/Escape 会取消待显示定时器），键盘 `:focus-visible` 仍即时显示完整说明。
- **小红花评分**：`PaperCard.vue` 顶部最左侧以 `FlowerIcon.vue`（五瓣椭圆 + 花蕊，描边/填充由 `.flower-petal`/`.flower-center` 与 `.is-filled` 控制）展示 1–5 朵小红花；折叠态未评分单朵描边、已评分显示对应数量填充花朵；点击展开五朵按钮、悬停/聚焦预览数量、点击后提交评分并折叠，支持外部点击/Escape 收起回焦与 `aria-pressed`/tooltip。
- **论文卡片英文标签**：`PaperCard.vue` 英文模式使用 `Abs.` / `Meth.` / `Contrib.`（`paperCard.*Short`）节省第一列宽度，`html[data-language="en-US"] .entry-line` 列宽收窄为 `4.4em`；label 提供 `data-tooltip` 在 hover 1 秒后显示完整词 `Abstract` / `Method` / `Contribution`，中文仍使用两字标签。
- **PDF 元信息与缩放胶囊**：工具栏最右 info 按钮打开居中 `pdf-metadata-backdrop` 弹窗，经 `get_pdf_metadata` IPC 由后端 `pdf_oxide` 提取元信息（不在前端解析 PDF），支持 loading/失败重试/空文档提示与 Escape/点击背景/关闭按钮关闭；缩放组从工具栏移到页面左下角 `pdf-zoom-dock`，默认 `opacity: .45`、hover/focus-within 恢复 1，点击中间百分比按钮调用 `stage.zoomTo(1)` 恢复 100% 并同步 URL/视图状态。

## DP-033：采集时间范围选择与前后端联动

- 新增 `domain/collectRange.ts`：`CollectRangeValue`（`days` / `custom` 模式、最近天数、起止日期）、快捷预设 `7/30/90/180`、最大 `3650` 天、`collectRangeError`（非法天数/日期/顺序/超长）、`collectRangePreview`（基于 Asia/Shanghai 今日计算最近 N 天并给出起止与总天数）与 `collectRangeRequest`（构造 `{ days }` 或 `{ since, until }` IPC 请求）。
- 新增 `components/collector/CollectRangePicker.vue` 与 `styles/collect-range.css`：模式切换（“最近天数 / 指定日期”）、快捷天数 chip、可编辑天数输入、自定义起止日期输入、实时范围摘要与去重提示；支持 disabled、`aria-pressed`/`aria-live`、中英文文案及设置页 light/dark 与引导窗口 `--ob-*` 主题。
- `SettingsPage.vue` 论文采集分区新增“采集范围”卡片，`collectNow()` 校验范围后通过 `collector.trigger(true, range)` 触发；`OnboardingPage.vue` 第 4 步在来源区块下方复用同一选择器（默认最近 30 天），开始采集前校验并透传范围。`types/api.ts` 增加 `CollectRangeRequest`，`services/desktop.ts`/`services/collector.ts` 透传 `range`，`stores/collector.ts` 的 `trigger(apply, range?)` 调用 `trigger_collect`。
- 新增 `i18n/modules/collector.ts` 的 `collectRange` 中英文消息并合并到 `src/i18n/index.ts`；`domain/tooltip.ts` hover 延迟按用户手动调整保持 1000ms。

## DP-036：Library 与推荐/论文池合并

- **推荐页合并**：`RecommendPage.vue` 顶部“推荐 / 论文池”分段开关，`view=pool` 时挂载 `components/pool/PoolView.vue`（原论文池逻辑，保留 `PoolControls`/分页/空态与 URL 同步）；`poolDate` 与推荐 `date` 隔离，切换视图清除共享 `page`；`PaperCard` 关键词/期刊/发表日期聚合跳转到 `{ name: "recommend", query: { view: "pool", ... } }`；`AppTabs` 移除独立论文池页签并新增 `Library` 页签；`router.afterEach` 在论文池视图设置 `ui.currentPage = "pool"` 以保留评分提示的论文池语义；`useDocumentTitle` 按视图切换标题。
- **Library 页面**：`pages/LibraryPage.vue` 重构为 Zotero 风格三栏布局：左侧分组/标签侧栏（右键分组/标签弹出 `ContextMenu` 而非悬停三点按钮；分组保持单层，不支持嵌套或拖拽分组；分组项左侧显示彩色 SVG 图标（`domain/libraryIcons.ts` 20 种图标含科研图标，行右键“更换图标”打开 `CollectionIconPicker` 弹窗点击保存，行菜单/详情分组添加列表复用同一图标）；分组标题行 `+` 仅悬停整个分组区块或键盘聚焦时显示并与分组数字右对齐；分组重命名/删除、标签重命名/删除与底部回收站入口；右边缘拖拽连续调宽（可见约 33–360px）并持久化 `dailypaper.librarySidebarWidth`，仅拖到 ≤32px 才完全折叠，折叠后只在应用侧栏右边界显示重叠细线并在悬停时高亮，向右拖拽随指针连续展开，双击边界恢复响应式默认宽度）、中间表格列表（表头右键 `ContextMenu` 切换显示列/恢复默认、列头排序、拖拽列宽并持久化、双击列边界自动适配/再次双击还原、相邻列宽补偿、选中列按比例撑满宽度、横向滚动条，固定每页 50 篇且仅在列表总数超过 50 时显示无每页选择器的分页栏，单击行打开右侧 `LibraryDetailsPanel`，双击行直接打开首个 PDF 附件，右键使用可复用 `ContextMenu` 提供打开 PDF/添加分组/添加标签/添加 PDF）、右侧详情面板（标题/作者/摘要/链接 5 行折叠、作者有 ORCID/主页链接时渲染为可点击外链、摘要后翻译图标、资源链接图标分组浮层、详细信息开关展示卷/期/页码/ISSN/出版商/文献类型/语言/在线与印刷发表日期/关键词/添加日期、参考文献无需详细信息默认显示前三篇且每条仅展示可点击题目与期刊并可展开全部、附件与分组/多标签编辑；左侧边界支持拖拽调宽 260–640px 并持久化 `dailypaper.libraryDetailsWidth`，双击恢复响应式默认宽度）；通过 `@tauri-apps/api/webviewWindow` 的 `getCurrentWebviewWindow().onDragDropEvent` 监听原生拖放并展示覆盖层/进度/结果摘要，拖入与顶部添加 PDF 自动归入当前分组；删除分组/标签/附件及设置页危险操作统一改用 `useConfirmStore` + `ConfirmDialog`，不再使用原生 `window.confirm`；`styles/library.css`、`ui-kit.css`、`paper-actions.css` 定义三栏布局、表格/浮层/确认框与浅/深主题样式；Library 主标题按选择显示全部文献/分组名并追加 `#标签名`、侧栏顶部 `Library` 不显示总数，仅搜索关键词保留可清除 chip；侧栏网格由 `--library-sidebar-width`/`--library-details-width` 变量驱动并包含隐藏态列与 resizer/reveal 样式。
- **PDF 附件适配**：`services/pdf.ts` 的 `readLocalPdfBytes`/`getPdfMetadataApi` 接受可选 `attachmentId`，有附件时调用 Library 附件读取/元信息 IPC；`PdfViewer` 以论文+附件作为加载源并写入 `documentId`/元信息请求校验，`currentWindowViewState` 携带 `attachmentId`，分离/还原事件与 `PdfWindowPage`（解析 `pdfAttachment`）恢复选择的附件；`useUrlStateSync` 同步 `pdfAttachment` query 并在主窗口按 URL 恢复附件选择。`i18n/modules/library.ts` 与 `poolPages.ts` 补充中英文文案（含重复 PDF 弹窗、替换/新增结果 toast 与拖拽跳过统计）；`domain/icons.ts` 增加 `folder/tag/paperclip/upload/columns/chevron-up/more-horizontal/send` 图标。`LibraryDetailsPanel` 复用 `reading`/`content` store 完成摘要翻译与资源分组浮层；`PaperCard` 发送按钮经 `library.ensureCollections`/`library.sendPaper` 调用 `library_send_paper`。`LibraryDuplicateDialog` 展示 PDF 重复候选与匹配原因、已有 PDF 列表、替换目标选择、作为新附件/新论文选项与“打开详情”跳转；`LibraryPage` 的顶部添加与拖拽导入统一走 `runPdfImport`，检测到重复时暂停流程等待用户决策，确认后携带 `decision` 与已解析 `metadata` 再次调用导入，跳转时用 `library.locatePaper` 按标题定位并打开详情，随后继续/结束拖拽队列。

## DP-037：UI 组件库化与死代码清理

- **公共 UI 组件**：`components/ui/` 抽出 `AppIcon`（统一 `iconSvg` 渲染、旋转/展开状态与装饰性 aria）、`IconButton`（图标按钮、active/disabled/tooltip/label 透传）、`AppModal`（Teleport、Escape/遮罩关闭、Tab 焦点循环、busy 保护与 header/footer 插槽）、`AppSwitch`（统一开关控件，支持受控 `checked` 与 `change` 布尔事件）、`ToggleRow`（基于 `AppSwitch` 的设置行）、`PagerBar`（统一分页栏与 `usePageSizeOptions`）与 `CollectionProgress`（标题栏/推荐页共享采集进度）。（按 import 顺序）`ConfirmDialog`、`LibraryDuplicateDialog` 复用 `AppModal`，`PdfMetadataDialog` 保留独立定位以适配多实例 PDF 查看器；`IconGlyph` 已被 `AppIcon` 取代并删除。
- **设置/引导/采集复用**：`components/settings/ProviderForm.vue` 与 `composables/useProviderForm.ts` 统一设置页与首次引导的 provider 编辑/校验/提交；`JournalPicker.vue` 复用期刊选择；`components/settings/sources.ts` 集中来源选项；`ToggleRow` 统一设置项开关。删除已无路由/引用的 `pages/PreferencesPage.vue`。
- **Library / Paper / PDF 拆分**：`useLibraryColumns`、`useLibraryImport`、`components/ui/PagerBar.vue` 与 `domain/library.ts` 分别承载列布局/拖拽/排序、导入与重复确认流程、分页以及作者/期刊/DOI/日期规范化；`PdfMetadataDialog.vue` 从 `PdfViewer.vue` 抽出 PDF 元信息弹窗；推荐页/收藏夹/Library/论文池分页统一使用 `PagerBar`，`CollectionProgress` 由 `App.vue` 与 `RecommendPage.vue` 复用。
- **样式与依赖**：`src/styles/*.css` 清理重构后失效的旧选择器与重复开关/视图规则（`settings.css`、`ui-kit.css`、`library.css`、`pdf.css`、`onboarding.css` 等），`styles.css` 保持分片导入顺序；修复误删的折叠侧栏 52px 变量与更新胶囊定位、引导窗口 `html.onboarding-window-mode` 根尺寸/`body` 重置、偏好输入宽度与错误/危险态、Library 详情操作与附件删除按钮、PDF 错误提示与删除按钮等规则。新增 `vitest.config.ts`、`tests/setup.ts` 与完整 Vitest suite：`tests/css/**`（PostCSS/Vite CSS 管线、specificity 级联、布局/主题/组件/页面样式契约）、`tests/components/**`（Vue Test Utils 组件交互与结构）、`tests/pages/**`（真实 router/Pinia/i18n + mock IPC 页面集成）、`tests/unit/**`（domain/composables/stores）、`tests/agent-ui/**`（四包 reducer/组件/工具/transport 契约）与 `tests/agent/**`（AgentPanel、IPC 服务/store、PDF 工具栏/侧栏与 pending 标注）；`npm test` 运行全部测试，`npm run test:css` 单独运行 CSS suite。
- **逻辑层清理**：`services/desktop.ts`、`services/*`、`types/api.ts` 与 i18n 删除已无调用的 IPC 封装/类型/文案键；`domain` 与 stores 删除无用状态与导出。

## DP-038：UI 交互修复与 Library 回收站

- **侧栏与设置**：`AppTabs` 侧栏折叠按钮重置原生按钮背景为透明；折叠侧栏导航/收起/更新图标选中与悬停仅高亮图标（`color: var(--ink)` / active tab icon ink），不再显示圆形背景；设置页 AI 功能开关在 `stores/settings.ts` 乐观更新并于失败回滚，避免保存期间 checkbox 回跳；`ui-kit.css` 移除 `.settings-panel input:hover` 的 `display:block; width:100%` 误规则，修复 AI 复选框 hover 白条。
- **论文卡片与收藏页**：`PaperCard` 发送到 Library 改为 28×28 纯图标按钮（保留现有菜单/tooltip）；小红花评分保持原方案（折叠态 N 朵填充花、展开 5 朵选择按钮）；`FavoriteTools` 移除复制提示词与笔记保存，收藏页卡片仅保留 PDF 工具。
- **Library 交互**：行仅左键打开详情、空白点击自动收起、右键不打开详情；标签侧栏改为与分组一致的悬停三点菜单（内联重命名/删除）；详情资源链接静止态彩色、hover/focus 资源色背景；行右键新增 CrossRef 更新元信息与删除记录（移入回收站）；侧栏回收站视图显示删除记录并支持快速恢复与确认后的彻底删除（清理附件/分组/标签并移除记录）。
- **前端服务与类型**：`types/api.ts` 新增 `LibraryTrashItem`/`LibraryTrashResponse`/`LibraryTagResponse`/`LibraryRefreshMetadataResponse`；`services/desktop.ts`/`services/library.ts` 新增删除/恢复/彻底删除/回收站/标签重命名/刷新元信息封装；i18n 补充中英文回收站、标签菜单与 CrossRef 更新文案。

## DP-039：托盘不可用降级与配置状态

- `stores/config.ts` 新增 `trayAvailable`：初始化/保存同步后端托盘状态；`set_minimize_to_tray` 失败时标记不可用，初始化加载到失效的 `minimizeToTray: true` 时在内存中规范化为关闭（不写盘），`setMinimizeToTray(true)` 先校验后端创建成功，失败则回滚乐观状态、记录 `lastError` 且不保存配置。
- `DesktopTitleBar.vue` 仅在 `minimizeToTray && trayAvailable` 且非独立 PDF 窗口时 `hide()`；托盘不可用时最小化/关闭降级为 `minimize()`，关闭通过 `titlebar.trayUnavailable` toast 提示；设置页开关启用失败沿用 `trayFailed` 提示并保持关闭。

## DP-040：Library 详情展开/折叠状态

- `components/library/LibraryDetailsPanel.vue` 的 `expandable()` 在展开态跳过溢出重测，避免展开后 `scrollHeight` 与 `clientHeight` 相等把 `overflow` 置 false 并卸载 `v-if="*Overflow"` 折叠按钮；折叠后再重新测量并在内容不再溢出时隐藏按钮。
- 链接区域折叠类改为 `:class="{ 'is-collapsed': !linksExpanded }"`，确保未展开时始终以 140px 限高参与首次/尺寸变化测量，展开与折叠切换对称。

## DP-041：Library 顶部工具栏与列菜单交互

- `pages/LibraryPage.vue` 头部改为标题/统计内联 + 紧凑搜索框 + `+` 图标菜单：菜单可展开“添加 PDF”或“通过 DOI 添加”；DOI 模式绝对定位输入浮层，Enter/提交图标触发并展示旋转 loading 与状态文案，完成关闭；点击外部/Escape 关闭（加载中不关闭），移除旧 DOI 常驻输入、刷新与列选择按钮。
- 列显隐入口迁移到 `thead` 右键 `ContextMenu`：列项为 `menuitemcheckbox`（选中显示 check），支持多列连续切换与“恢复默认”；`useLibraryColumns` 移除旧列菜单 refs/监听与 `toggleColumnsMenu`，列宽拖拽/排序/持久化不变。
- 表格行增加奇偶交替的浅色背景差以便区分相邻行，hover/选中态仍由更高或更晚规则覆盖。

## DP-043：最小化与关闭到托盘拆分

- `DesktopTitleBar.vue` 的 `minimize()` 不再检查 `minimizeToTray`，始终调用 `currentWindow.minimize()` 进入任务栏。
- `closeToTray` 为 `!pdfWindow && minimizeToTray && trayAvailable`；仅关闭按钮隐藏到托盘，否则托盘不可用时降级 `minimize()` 并 toast，未开启时 `close()` 正常退出；后端 `CloseRequested` 拦截保持不变。
- 设置页与提示文案改为“关闭时最小化到托盘”，中英文测试与文档同步。

## DP-044：Library 分组/标签标题与侧栏拖拽折叠

- 分组图标：`domain/libraryIcons.ts` 定义 20 项彩色图标调色板（含原子/DNA/望远镜/试管科研图标）；`components/library/CollectionIconPicker.vue` 使用 `AppModal` 展示无说明文字的 5 列紧凑图标网格与选中对勾，点击图标调用 `library.updateCollectionIcon`（`library_set_collection_icon`）并刷新/提示；`LibraryPage.vue` 侧栏分组项与行右键分组列表按 `identity(collection.icon)` 显示彩色图标，分组右键菜单新增“更换图标”。
- `LibraryPage.vue` 的 `activeFilters` 只返回搜索词 chip；选择分组/标签不再显示清除控件，主标题 `heading` 按当前选择显示（默认“全部文献”，选择分组显示分组名，同时选择标签则追加蓝色 `#标签名` 并与分组名保留间距，如 `Group Name #Tag`）；侧栏顶部仅保留 `Library` 标题，不显示总数；右侧标题区不再显示篇数统计行或筛选结果计数。
- 侧栏拖拽状态（`sidebarWidth`/`sidebarHidden`/`layoutStyle`/`layoutRef`）通过布局右边缘 resizer 与隐藏态 `#library-sidebar-reveal` 驱动，`onSidebarResizeMove` 在宽度 >32px 时随时更新 `--library-sidebar-width`、仅 ≤32px 才进入折叠态，折叠前记录起始宽度以便重新展开；window `pointermove/up/cancel` 监听并在组件卸载时清理；宽度持久化 `dailypaper.librarySidebarWidth`，双击 resizer 移除存储并回退 CSS 响应式默认宽度。
- `styles/library.css` 将三栏 `grid-template-columns` 改为 CSS 变量，新增 `.is-sidebar-hidden` 宽度为 0 的网格规则、侧栏/主列/详情列的显式 `grid-column`/`grid-row`、`.library-sidebar-resizer`、固定对齐应用侧栏右边框的 `.library-sidebar-reveal`（透明细线 `::after`，hover/focus 高亮）与 `html.library-sidebar-resizing`；1180/1024 断点只更新宽度变量。
- `i18n/modules/library.ts` 新增 `sidebarResizeAria`/`sidebarRevealAria`/`sidebarRevealTooltip` 中英文文案。

## DP-045：Library 详情元信息、参考文献与面板宽度

- `LibraryPage.vue` 新增详情面板宽度状态 `detailsWidth`（`localStorage` 键 `dailypaper.libraryDetailsWidth`，范围 260–640px）、`startDetailsResize`/`onDetailsResizeMove`/`stopDetailsResize`/`resetDetailsWidth` 与 `layoutStyle` 独立合并 `--library-sidebar-width`/`--library-details-width`；详情打开时渲染 `.library-details-resizer`（`role="separator"`），点击边界不会关闭详情，拖拽时添加 `html.library-details-resizing`，双击清除自定义宽度恢复 CSS 响应式默认；`stopDetailsResize` 在组件卸载时清理监听。
- `styles/library.css` 新增 `.library-details-resizer`（右侧对齐 `--library-details-width`、居中 1px 把手 hover 高亮）与 `html.library-details-resizing` 全局拖拽光标/禁选；删除 `referenceLink`/`openReference` 旧文案，`i18n/modules/library.ts` 新增 `detailsResizeAria`。
- `LibraryDetailsPanel.vue` 的参考文献区域不再依赖 `showDetailedInfo`，始终按 `references` 渲染，默认前三条、可展开/收起；每条前显示从 `1.` 开始的顺序编号和两列网格布局（编号 + 题目/期刊），正文仅显示题目与期刊，题目优先 `reference.title`，旧记录缺 `title` 时前后端一致地从 `unstructured` 解析题目并过滤无法得到题目的裸链接引用；有 URL 时题目本身渲染为可点击外链（tooltip 显示链接，不额外渲染 DOI 文本）；详细字段开关仅控制卷期/ISSN/出版商/类型/语言/日期/关键词等扩展元信息。
- `LibraryPage.vue` 侧栏分组/标签改为右键 `ContextMenu`（`.context-menu` 复用组件）驱动重命名/删除；移除 `.library-sidebar-more-btn` 与内联 `.library-collection-menu`；分组保持单层列表（不支持嵌套或拖拽分组）。
- `LibraryPage.vue` 与 `stores/library.ts` 将 Library 页大小固定为 `LIBRARY_PAGE_SIZE = 50`（`usePagedRequest` 支持可选固定 `pageSize`），PagerBar 仅在 `library.total > 50` 时渲染并移除每页数量选择器；Library URL 同步不再写入/应用 `pageSize`，旧链接中的 `pageSize` 被忽略并清理；侧栏、主列与详情列显式指定 `grid-column`/`grid-row`，折叠侧栏（`is-sidebar-hidden` 首列宽 0 且侧栏移除）时主列仍固定在第 2 列，避免宽度归零导致内容消失或文字竖排。

## DP-047：全局滚动条、PaperCard Library 状态与标签建议

- `styles/base.css` 定义 `--scrollbar-size: 8px`、浅/深主题半透明 `--scrollbar-thumb`/`--scrollbar-thumb-hover`，统一 `scrollbar-width: thin` 与 WebKit 滚动条；`onboarding.css`/`ui-kit.css` 移除局部覆盖；`styles/pdf.css` 缩略图列表默认透明并在 hover/focus-within 显示 6px 半透明 thumb，EmbedPDF 自定义滚动条按 `data-axis="y"` 的 `left/right` 与 `data-axis="x"` 的 `top/bottom` 分别定位。
- `PaperCard.vue` 用 `sentToLibrary`、`paper.libraryMember` 与 `content.paperById(...).libraryMember` 计算已加入状态：显示 `check` 图标、`aria-disabled="true"`、禁用点击但仍保留 tooltip；原生 `disabled` 仅用于发送中；发送成功调用 `content.markLibraryMember` 并关闭菜单。
- `domain/library.ts` 新增 `libraryAvailableTags(tags, assignedTags)`，大小写不敏感排除当前已分配标签并去重；`LibraryPage.vue` 行右键标签表单展示未分配已有标签建议并可点击添加；`LibraryDetailsPanel.vue` 的分组与标签区默认只展示已有 chips 与 `+` 按钮，不渲染常驻下拉或空态文案，点击 `+` 后在 chip 列表内就地展开 `.library-relation-editor`（`.library-relation-input` 与存在未分配候选时的 `.library-relation-select`），通过输入创建或选择已有项后自动收起，再次点击 `+`、Escape 或切换论文时清空草稿并关闭，相关样式位于 `styles/library.css`。
- `LibraryPage.vue` 行右键菜单在 `attachments` 为空时显示“下载 PDF”（有附件时保持“打开 PDF”），触发时先提示下载中并调用 `library.downloadPdf`，请求期间菜单项禁用/旋转加载，成功后重载页面并提示；`stores/library.ts` 新增 `pdfDownloadingIds` 防重入集合与 `downloadPdf`，`services/desktop.ts`/`services/library.ts` 暴露 `library_download_pdf` 封装。
- `PdfViewer.vue` 选区菜单使用 `@pointerdown.stop` 防止动作点击清空选区；`domain/pdfAnnotations.ts` 的 `quadNumbers` 将非有限值归零并把负坐标夹取到 0。
- 测试覆盖：PaperCard 已加入/多分组/无分组、content store 保留与标记 `libraryMember`、Library 已有标签建议 domain/页面与详情按需关系编辑组件/CSS、Library 无附件右键下载/有附件隐藏/store 防重入、滚动条 CSS 与 EmbedPDF 轴定位、PDF 标记几何与 Library 附件标注。

## DP-047 补充：详情页 PDF 来源选择与前端去重

- **前端去重键**：`domain/library.ts` 新增 `libraryPdfSourceKey` 与 `dedupeLibraryPdfSources`，与后端 `canonical_source_key` 保持同一规则：忽略协议、`www.`、fragment、尾斜杠、追踪/下载参数与 bioRxiv/medRxiv/arXiv 版本后缀；PMC/PubMed 按 ID 合并；Nature/Springer/Wiley/T&F/SAGE/ScienceDirect/IEEE/MDPI 的 PDF 与文章页归一；同站点/标签的落地页在有直接 PDF 时隐藏，存在非 DOI 落地页时移除 `doi.org`，并保留期刊与预印本两个不同来源。
- **详情面板来源选择**：`LibraryDetailsPanel.vue` 新增 props `pdfSources`/`pdfSourcesLoading`/`pdfSourcesError`/`downloadingPdf` 与事件 `download-pdf-source`/`refresh-pdf-sources`；通过 `uniquePdfSources = computed(() => dedupeLibraryPdfSources(props.pdfSources))` 做防御性去重，`selectedPdfSource` 始终基于去重列表并默认选中首个（期刊优先），支持 radio 切换、类型 badge、来源站点、默认优先标记、刷新与追加下载；整个 `.library-pdf-sources` 区域受既有 `showDetailedInfo` 状态控制（`v-if`），默认隐藏，点击右上角“详细信息”按钮后才显示、再次点击收起；每条候选右侧提供复制 URL 图标按钮（`aria-label`/`data-tooltip` 为“复制 PDF 链接”），点击不会改变当前选中的 radio，并通过 toast 提示复制成功或失败；模板中所有空态/加载/错误/列表渲染均使用 `uniquePdfSources`。
- **剪贴板辅助**：`domain/dom.ts` 新增 `copyTextToClipboard`，优先使用 `navigator.clipboard.writeText`，不可用或被拒绝时回退到隐藏 `textarea` + `document.execCommand("copy")` 并清理临时节点；`LibraryDetailsPanel.vue` 的候选链接复制与 `stores/favorites.ts` 的 AI 提示词复制共用该辅助。
- **页面与状态**：`LibraryPage.vue` 在 `selectedPaperId` 变化时调用 `library.loadPdfSources(paperId)`，向详情面板传递 `pdfSourcesByPaper[paperId]`/`pdfSourcesLoadingIds`/`pdfSourcesErrors`/`pdfDownloadingIds`，并实现 `downloadSelectedPdf`（透传 `source.url` 给 `library.downloadPdf`）与 `refreshSelectedPdfSources`（强制刷新）；`stores/library.ts` 维护 `pdfSourcesByPaper`/`pdfSourcesErrors`/`pdfSourcesLoadingIds`/`pdfSourcesLoadedIds`、`loadPdfSources(paperId, force)` 与 `invalidatePdfSources(paperId?)`（删除/彻底删除/元信息刷新后清理缓存），`downloadPdf(paperId, sourceUrl?)` 透传来源 URL。
- **服务与类型**：`types/api.ts` 新增 `LibraryPdfSource` 与 `LibraryPdfSourcesResponse`；`services/desktop.ts` 新增 `getDesktopLibraryPdfSources(paperId)` 并为 `downloadDesktopLibraryPdf` 增加可选 `sourceUrl`；`services/library.ts` 导出 `getLibraryPdfSourcesApi`；`i18n/modules/library.ts` 与 `styles/library.css` 提供来源选择区中英文文案与样式。
- **测试**：`tests/unit/domain/library.test.ts` 覆盖 URL 变体、版本/PMC/PMID、出版商 PDF/文章页、DOI 落地页去重；`tests/components/library-details-panel.test.ts` 覆盖来源区默认隐藏、仅点击“详细信息”后显示与再次收起、等价来源折叠后仅渲染一个条目、默认选中、下载事件与候选 URL 复制（不改变选中项并显示 toast）；`tests/unit/domain/misc-domain.test.ts` 覆盖 Clipboard API、`execCommand` 兜底与失败返回；`tests/unit/stores/library.test.ts`、`tests/pages/library.test.ts` 与 `tests/css/library.test.ts` 覆盖来源缓存、页面加载/刷新/下载与复制按钮样式契约。

## DP-047 补充：详情页分组/标签按需就地编辑

- `LibraryDetailsPanel.vue` 移除分组区常驻 `AppSelect` 与新建分组开关、标签区常驻输入框与建议列表；已有分组/标签 chips 后紧跟 `.library-chip-add` `+` 按钮，点击后在对应 chip 列表内就地展开 `.library-relation-editor`，包含 `.library-relation-input` 与仅当存在未分配已有项时才渲染的 `.library-relation-select` `AppSelect`。
- 分组输入回车创建新分组，选择已有分组立即 emit `add-collection` 并关闭；标签输入支持逗号/分号/顿号/换行批量添加，选择已有标签立即 emit `add-tags` 并关闭；`+` 展开后切换为 `x` 并带 `is-active`，再次点击、输入框 Escape 或切换论文时关闭并清空草稿；无未分配候选时不渲染下拉，无已有项且未展开时不显示旧空态文案。
- `styles/library.css` 删除 `.library-details-add-collection`、`.library-tag-input`、`.library-tag-suggestions` 与 `.library-collection-select`，新增 `.library-chip-add`、`.library-relation-editor`、`.library-relation-input` 与 `.library-relation-select` 样式；`i18n/modules/library.ts` 补充中英文 `addCollection`/`selectCollection`/`newCollectionPlaceholder`/`addTag`/`selectTag` 文案。
- 测试：`tests/components/library-details-panel.test.ts` 覆盖分组/标签 `+` 展开与收起、选择已有项、输入创建、无候选时不渲染下拉与旧空态隐藏；CSS 契约测试同步更新新样式并移除旧选择器断言。

## DP-048：PDF 阅读 Agent 与 Agent UI Kit

- **Agent UI Kit 四个 package**：根项目启用 npm workspaces（`packages/*`），均为私有 ES module 包并从 `src/index.ts` 导出。`@dailypaper/agent-ui-core` 提供 `UIMessage` 类型、消息创建/规范化/存储序列化、chunk reducer 与工具状态更新，不依赖 Vue/DOM/Tauri；`@dailypaper/agent-ui-vue` 提供不依赖 Tauri/i18n 的 `AgentConversation`、`AgentMessage`、`AgentToolPart`、`AgentComposer`、`AgentHistoryPanel`、`AgentSidebar`、`AgentMarkdown`/`AgentMarkdownInline`/`AgentCodeBlock` 组件、labels 与 custom renderer；`@dailypaper/agent-ui-tools` 提供 12 个工具描述、分类/图标/标签键、输入输出摘要与审批元数据；`@dailypaper/agent-ui-tauri` 基于 `@tauri-apps/api` 提供 `createTauriAgentTransport`、`createAgentChannel`、run/cancel/快照提交、会话列表/读取/搜索/标注确认与命令名配置。
- **AgentPanel**：`src/components/agent/AgentPanel.vue` 组合 UI Kit 组件，接收 `paperId`/`attachmentId`/`pageIndex`/`pageSize`/`rotation`/`viewport`/`selection`/`focus`/`fullscreen`/`captureSnapshot`，发出 `close`/`toggle-fullscreen`/`focus-pdf`/`annotations-changed`；支持新对话、续问、只显示当前论文的历史抽屉、220ms 防抖跨对话搜索（limit 30，传当前 `paperId`）与命中消息定位高亮、思考强度（默认 `medium`）、可移除当前页/选区上下文 chip、流式文本/reasoning/工具卡片、页面快照采集与错误提示、pending 标注逐条/会话保留或丢弃。历史会话按 `paperId` 划分：同一论文下的多份 PDF 共用历史并可从当前 PDF 继续提问（运行请求携带当前 `attachmentId` 作为索引与工具上下文），跨论文会话只读并显示提示、禁用 composer 与发送（后端 `AgentService::run` 同样拒绝跨论文续问）。流式更新按 32ms 合并连续 `text-delta`/`reasoning-delta`/`tool-input-delta`，非 delta 事件与停止/收尾前强制 flush，避免每个 token 触发整页更新。
- **PdfViewer 侧栏与上下文**：`PdfToolbarControls.vue` 在 `agentEnabled` 时显示 `#pdf-agent-toggle`；`PdfViewer.vue` 右侧渲染 `.pdf-agent-panel`（`AgentPanel` 仅以当前论文 `agentPaperId` 为 key，同一论文切换 PDF 不卸载/不丢失当前对话），宽度持久化 `dailypaper.pdfAgentWidth`（默认 380px，300–640px，拖拽 `.pdf-agent-resizer` 调整、双击恢复默认；≤900px 覆盖式）。`AgentPanel` 头部可切换全屏（`toggle-fullscreen`）：`PdfViewer` 的 `agentFullscreen` 使 `.pdf-agent-panel.is-fullscreen` 覆盖阅读区、隐藏 `.pdf-agent-resizer`，Escape 优先退出全屏并屏蔽 PDF 快捷键，关闭侧栏时重置全屏。向 Agent 传递 0-based 当前页/页面尺寸/页面与视图 rotation/可见 viewport、选区引文与 `page-v1` rect、选中标注 focus；`captureSnapshot` 经 EmbedPDF `renderPage`/`renderThumbnail` 按请求渲染整页（scale 1.5）或 `page-v1` 裁剪区域（scale 2，最长边上限 2048）PNG，切换/关闭时 abort，失败不提交部分数据；`focus-pdf` 调用 stage `reveal`/`goToPage`，`annotations-changed` 重载标注。主窗口与独立 PDF 窗口均保持一致。
- **引用展示**：`AgentMarkdownInline.vue` 将正文引用渲染为垂直居中的圆圈 `c`（`inline-grid` + `place-items: center`），hover 通过 `citationTooltip` 优先展示匹配 source 的原文摘录与跳转说明，点击发出 `focus-citation`，由 `AgentMessage.vue` 解析为页/选区/图片的精确 source 并跳转高亮；`AgentMarkdown.vue` 递归透传 `citationLabel`/`citationTooltip`，来源卡片与正文引用分离，保持 dark/light 主题一致。
- **图片、SVG 与长对话渲染**：Markdown 行内图片、SVG 代码块与 file 图片预览统一通过 `AgentMessage.vue` 的 lightbox 点击放大（关闭按钮/Escape/遮罩关闭并恢复焦点）；SVG 代码块工具栏右上角切换 `Image`/`Source`（默认安全 data URL 图片，源码视图复用 `AgentCodeBlock`），图片模式可点击放大；`AgentMessage` 缓存 file SVG 预览。性能上 `IncrementalAgentMarkdownParser` 对 append-only 流只规范化新增片段并缓存稳定 frozen 快照，`AgentMarkdown` 对每个 block 用 `v-memo`（含本地 `svgModes` 依赖）跳过未变 frozen block 更新，`AgentConversation` 对 `AgentMessage` 使用 `v-memo`、长距离自动滚动降级为 `auto`，`AgentMessage` 缓存 source 索引/引用匹配/引文规范化并对消息启用 `content-visibility: auto` 与 `contain-intrinsic-size: auto 120px`。
- **待确认标注**：`PdfViewer.vue`/`pdf.css` 对 `source=agent`、`status=pending` 的标注使用琥珀色虚线与 `!` 徽标/备注卡片 pending 状态，与用户标注区分；保留后转为 `confirmed`，丢弃后变为 `discarded` 并从阅读器隐藏，用户原有标注仍默认 `user/confirmed`；后端同时将保留/丢弃状态回写 JSONL 会话中的 `highlight_passage` 工具输出并同步搜索索引。
- **待确认标记点击定位**：`AgentToolPart.vue` 对 pending `highlight_passage` 的工具输出解析 `pageIndex/pageNumber` 与 `bbox/quads`（输出缺失时回退 annotation 字段与引文），将待确认提示渲染为可点击按钮并发出 `focus-source`；`AgentMessage.vue`/`AgentConversation.vue` 转发事件（含自定义 tool renderer 的 `focusSource` handler），`AgentPanel.vue` 复用 `onFocusSource` 校验当前来源后发出 `focus-pdf`，由 `PdfViewer.vue` 已完成 `stage.reveal` 与临时高亮/框选；无定位数据时按钮禁用，点击不触发保留/丢弃。
- **测试入口**：`tests/agent-ui/{core,vue,tools,tauri,markdown}.test.ts` 覆盖四包 reducer/组件/工具摘要/transport、Markdown 解析/稳定 frozen 快照/流式 block 更新、图片放大与 SVG 图片/源码切换、引用 tooltip/跳转；`tests/agent/agent-panel.test.ts`、`agent-service.test.ts`、`agent-store.test.ts`、`pdf-agent-css.test.ts`、`pdf-toolbar-agent.test.ts`、`pdf-annotations-service.test.ts`、`pdf-annotations-store.test.ts` 覆盖当前论文历史过滤、同论文多 PDF 续问、跨论文只读、全屏切换、流式 delta 合并、typed IPC、store、侧栏/工具栏与 pending 标注；`npm test` 运行全量 Vitest，`npm run test:css` 校验 `pdf.css` 契约。

## DP-049：Agent 长内容交互、HTML 沙箱与全屏布局

- **Markdown 与产物渲染**：`packages/agent-ui-vue/src/html.ts` 提供 `isHtmlLanguage`/`isHtmlCodeBlock`/`buildHtmlDocument`（支持 `html`/`htm`/`xhtml`/`text/html` 与 XML/无语言 HTML 根识别，最大 1MB、拒绝 NUL，自动包装片段为完整文档）。`AgentMarkdown.vue` 的表格容器 `overflow-x: auto`、表格 `width: max-content; min-width: 100%`、单元格最小/最大宽度与换行规则避免窄侧栏挤压；SVG/HTML block 支持独立折叠、sticky 工具栏、`Preview`/`Source` 切换、HTML sandbox iframe（`allow-scripts allow-forms allow-modals`，无 `allow-same-origin`）与全屏 Teleport 对话框；SVG/HTML 复制与下载按钮、每 block 复制反馈、HTML 全屏顶栏操作与 labels 透传；`v-memo` 纳入 SVG/HTML 模式、折叠和复制状态依赖。
- **AgentMessage 与 AgentToolPart**：图片 lightbox 支持 25%–400% 缩放按钮、`+`/`=`/`-`/`_`/`0`/Escape 快捷键、Ctrl/⌘+滚轮与可滚动 stage，在 capture 阶段阻断 PDF 快捷键，滚轮停止冒泡防止 PDF 缩放；reasoning `summary` 与工具卡片 header 使用 sticky 顶栏和主题背景，工具容器保持 `overflow: visible`；正文与 reasoning 均透传 HTML/折叠/复制/下载/图片 labels。
- **AgentConversation 与全屏列宽**：`AgentConversation.vue` 新增 `columnWidth`/`resizable`、`column-width-change`/`column-width-reset` 与 `.agent-conversation__column-resizer`，拖拽夹取 320–1200px 和滚动容器可用宽度、双击恢复默认，拖动期间添加 `html.agent-column-resizing`；`AgentPanel.vue` 仅在 `fullscreen` 时启用并持久化 `dailypaper.agentFullscreenColumnWidth`（默认 748px），不改写侧栏 `dailypaper.pdfAgentWidth`，退出全屏回到侧栏宽度规则。`AgentPanel` 每次运行把当前设置语言（`zh-CN`/`en-US`）放入 `AgentTauriRunContext.language`。
- **PDF 全屏工具栏隐藏**：`PdfViewer.vue` 将 `agentFullscreen` 同步为 `html.pdf-agent-fullscreen` 并在关闭阅读器、关闭侧栏、隐藏与卸载时清理；`styles/pdf.css` 在该根类下隐藏主窗口 `.pdf-overlay-bar` 与独立窗口 `#desktop-titlebar-pdf-tools`/`#desktop-titlebar-pdf-status`，保留应用 titlebar 与 Agent header。
- **测试入口**：新增 `tests/agent-ui/artifacts.test.ts`（HTML 沙箱/Preview-Source/全屏/折叠/复制失败与恢复/下载/表格结构）、`tests/agent-ui/message-interactions.test.ts`（图片缩放快捷键/事件阻断/labels 透传/sticky 契约）与 `tests/agent/fullscreen-layout.test.ts`（列宽拖拽夹取/持久化隔离/工具栏隐藏 CSS 契约）；`tests/agent/agent-panel.test.ts` 补充中英文响应语言上下文断言。
