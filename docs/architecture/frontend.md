# 前端架构（桌面端 Vue 3）

前端位于仓库根 `src/`，运行在 Tauri 2 WebView 中，只保留桌面端实现；不存在 HTTP API fallback、Vite API 代理、浏览器 history 或浏览器布局分支。技术栈：Vue 3 + TypeScript + Pinia + Vue Router（hash history）+ Vite；PDF 阅读器使用本地打包的 PDFium WebAssembly（`@embedpdf/engine` + headless `@embedpdf/vue`），无 CDN 或运行时图标包依赖。

## 分层与规则

- **页面** `src/pages/`：推荐、收藏夹、论文池、偏好、设置与首次引导。除引导外均经 `<router-view>` + `<keep-alive>` 缓存；页面 watcher 必须校验 `route.name`，避免缓存页面在后台路由变化时请求或写回 URL。页面负责组装布局与调用 stores，不直接 `invoke`。
- **组件** `src/components/`：`layout/`（`DesktopTitleBar`、`AppTabs`、`ToastHost`）、`paper/`（`PaperCard`、`FavoriteTools`、`PdfViewer`）、`pool/PoolControls`。组件通过 props/stores 交互，不直接调用 Tauri API（`PdfViewer` 通过 `services/pdf` 获取字节）；`PaperCard` 的资源分组浮层与 `PdfViewer` 的颜色/备注/几何逻辑分别委托给 composables 与 `domain/pdfAnnotations`。
- **Stores** `src/stores/`：`content` 统一缓存论文、评分、收藏、本地 PDF、推荐分数与偏好（并记忆独立 PDF 窗口路由携带的论文标题）；`ui` 管理 toast、每页数量、隐藏状态、PDF 覆盖层可见性与多标签（`pdfViewerVisible` 与活动 `pdfViewerId` 分离，隐藏覆盖层保留挂载与标签，关闭最后一个标签才卸载），并暂存 `pendingPdfRestore` 供 `PdfViewer` 接收还原到主窗口的页码/缩放/锚点/备注面板/选中标注；`app.init({ poll: false })` 可供独立 PDF 窗口加载 bootstrap 而不启动定时更新轮询与自动更新检查；`app` 还负责 Tauri updater 检查/后台下载/安装重启与状态（`appUpdateStatus`/`appUpdateVersion`/`appUpdateProgress`/`appUpdateError`/`appUpdateBusy`），启动后延迟约 8 秒自动检查并每 6 小时复查（开发模式不自动检查），标题栏刷新按钮与设置页“检查更新”可手动触发；`recommendation` 对缺失或未评分（未完成）的每日快照调用 `ensure`，采集入库后由后端按最新论文池刷新，完成态快照冻结；`collector` 通过 `collector-progress` 事件实时合并采集进度快照，结束事件去抖刷新最终状态并检查更新，事件监听不可用时才启用状态轮询后备，`trigger` 返回是否成功启动供引导页回滚失败状态；其他功能 store 管理各自加载/分页/表单状态。页面加载经 `usePagedRequest` 防竞态并收敛页码；输入防抖等待期间调用 `cancelPending()` 使在途旧响应失效，避免旧查询结果覆盖新输入。本地持久化统一经 `domain/storage.ts` 捕获异常。
- **Services** `src/services/`：`desktop.ts` 是所有 `@tauri-apps/api` 调用（`invoke`/`listen`）的唯一位置，导出 typed 函数与事件常量（`COLLECTOR_PROGRESS_EVENT`、`LEGACY_IMPORT_PROGRESS_EVENT`）；功能 service 只封装对应 IPC 调用、事件监听与返回类型，不包含 HTTP 或浏览器兼容分支。
- **Domain** `src/domain/`：纯逻辑与 DOM 辅助（格式/`sourceLabel` 来源名、颜色/图标、provider 预设、推荐解释、PDF 选区/标记几何、URL 状态解析/校验、tooltip 等）；`errors.ts` 统一 `errorMessage` 错误文本提取；`storage.ts` 提供安全 `localStorage` 读写；`types/api.ts` 维护 IPC 请求/响应类型。
- **Composables** `src/composables/`：标题、共享分页（含 `cancelPending`）、URL query 补丁/串行写入队列与跨页面 URL 状态同步；`usePdfMarkColor` 管理 PDF 标记颜色与调色板生命周期，`usePdfNotes` 管理备注草稿/防抖保存/失败重试与切换前 flush（`flushAllNotesComplete` 等待在途保存完成供分离/还原/关闭窗口），`useResourceGroupPopover` 管理论文卡片资源链接面板状态与定位。

## 路由与 URL 状态同步

- `src/router/index.ts` 固定 `createWebHashHistory()`；`/` 重定向到推荐页，`/daily/:date?` 为论文池，旧 `/:date(YYYY-MM-DD)` 重定向到论文池日期。
- 页面与操作状态同步到 query/hash：推荐 `date/page/pageSize`，收藏 `page/pageSize`，论文池日期、`q/keyword/journal/sort/page/pageSize`，全局 `hidden=1`、卡片 `open/zh`，PDF `pdf` 及页码/缩放/适合宽度/侧栏/选中标注/分离窗口锚点与标题 `pdfTitle`，设置 `journals/schedule/paths/provider/advanced/tech`，引导 `onboarding/collect`。刷新、深链、前进/后退恢复同一状态；关闭覆盖层/面板清理相关参数并保留底层列表参数；无效/越界/重复/恶意 query 被忽略或规范化（论文池与推荐路径日期须为有效 ISO 日期，否则归一为 `null`）；API Key、路径输入、笔记/偏好草稿不写入 URL。

## 桌面 UI 基线

- **自绘标题栏** `DesktopTitleBar`：无原生边框，仅应用图标（不显示 DailyPaper 文字或当前页面名）；拖动、双击最大化/还原、最小化/最大化还原/关闭；light/dark 切换；检查更新；采集进度胶囊；Chrome 风格 PDF 多标签条随标签数量自动缩短宽度、选中仅文字高亮/无背景色块、悬停背景加深、点击切换/关闭（关闭选中切相邻标签，关闭最后一个隐藏覆盖层）；独立 PDF 窗口（`pdf-window` 属性）复用同一标题栏，标签关闭按钮关闭该独立窗口。
- **可折叠侧栏** `AppTabs`：图标导航、可折叠为 64px 图标栏并本地持久化，选中仅高亮文字（无背景块），折叠时 tooltip/aria-label 完整；切换页面隐藏 PDF 覆盖层但保留标签与阅读器状态；收藏项显示计数。
- **应用更新提示**：侧栏最下方 `AppTabs` 在存在新版本/下载/就绪/错误状态时显示紧凑更新提示。展开态为无边框卡片的版本标题、状态文字、下载细进度条与“重启更新”/“重试”文字操作；64px 折叠态为无边框图标按钮，下载中在图标下方显示细进度条，就绪/失败显示小提示点，tooltip 与 aria-label 包含版本与状态，点击就绪/失败图标执行安装重启或重试。就绪后不阻塞当前操作，用户确认后调用 updater `install()` 并在 macOS/Linux 调用 `relaunch()`（Windows 安装器自动退出并重启）。
- **主题**：全局 light/dark `system/light/dark` 持久化 `dailypaper.theme`（兼容迁移旧 `dailypaper.pdfTheme`），跟随系统 `prefers-color-scheme` 实时变化；全部界面使用 `src/styles.css` 引用的 `src/styles/*.css` 语义颜色 token（按 base/controls/papers/paper-actions/views/titlebar/pages/pdf/onboarding/settings/insights/utilities 分片并保持导入顺序），PDF 纸面保持白底原色。
- **外链**：捕获 HTTP(S) 链接左键/中键点击，阻止 WebView 内导航，经 `open_external_url` IPC 由系统默认浏览器打开；非 HTTP(S) 或带凭据非法链接拒绝并提示。
- **PDF 覆盖层与独立窗口**：隐藏时通过 `z-index/opacity/visibility/pointer-events` 与 `inert` 保持挂载而不遮挡其他页面；背景滚动锁定仅在可见时生效；缩放瓦片、跨页选区预览与标记、备注自动保存（切换 PDF 标签前先 flush 当前防抖草稿，失败/仍 dirty 的备注在下次 flush 重试）、自定义滚动条、iframe 兼容降级、URL 视图恢复。`main.ts` 根据当前窗口标签 `pdf-*`（或 hash 回退）决定挂载 `App.vue` 或 `PdfWindowPage.vue`；独立窗口根页面渲染 `DesktopTitleBar` + 单实例 `PdfViewer standalone` + `ToastHost`，路由 `/pdf-window` 携带 `pdf`/`pdfTitle`/视图参数。`PdfToolbarControls` 复用精简 PDF 控件（翻页/缩放/适应宽度/标注备注/分离还原切换；无全屏、下载、主题或关闭重复按钮，关闭用标题栏按钮，主题用全局标题栏按钮）。`PdfViewer` 支持键盘快捷键（PageUp/←、PageDown/→ 翻页，↑/↓ 平滑滚动，+/- 缩放，0 适应宽度，F11 切换全屏，Escape 退出全屏/主覆盖层返回，输入框聚焦时不拦截）。独立窗口通过 `Teleport defer` 将精简控件放入 `DesktopTitleBar` 的 `#desktop-titlebar-pdf-tools`、页数放入文件名后的 `#desktop-titlebar-pdf-status`，页面本身不渲染工具栏；标题栏极简模式不显示 PDF 标签/检查更新/采集进度，显示省略号截断的 PDF 文件名与页数胶囊及 light/dark、窗口控制。分离/还原会保存并恢复页码、缩放/适合宽度、页面内锚点位置、备注侧栏与选中标注，并在关闭/还原前等待备注完整落库。全屏沉浸通过窗口 fullscreen API（仅 F11 触发）与 `html.pdf-immersive` 样式隐藏标题栏/侧栏、让 PDF 铺满视口；主覆盖层工具栏自动隐藏并在顶部/聚焦时唤起，独立窗口在全屏下自动隐藏自绘标题栏并在顶部/聚焦时以 `pdf-titlebar-visible` 唤起；Escape 优先退出全屏且独立窗口普通模式不使用 Escape 关闭窗口；独立窗口普通模式占用 `pdf-window-mode` 类，覆盖层位于自绘标题栏下方。
- **滚动容器**：`html/body` 禁止滚动，页面内容由 `#app` 作为独立滚动容器（顶部位于自绘标题栏下方），竖向滚动条不进入/包含标题栏；回到顶部、卡片锚点恢复、每日推荐切换日期回顶与 PDF 背景滚动锁定/恢复均经 `appScroller()` 作用于 `#app`，标题栏与侧栏保持固定。
- **响应式**：桌面窗口最小宽度 960px；在常见桌面尺寸下无横向溢出、tooltip 不被指针遮挡/不超出视口、键盘焦点可见；PDF 工具栏与弹层在小窗口下仍可操作。
