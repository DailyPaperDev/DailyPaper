# 前端架构（桌面端 Vue 3）

前端位于仓库根 `src/`，运行在 Tauri 2 WebView 中，只保留桌面端实现；不存在 HTTP API fallback、Vite API 代理、浏览器 history 或浏览器布局分支。技术栈：Vue 3 + TypeScript + Pinia + Vue Router（hash history）+ Vite；PDF 阅读器使用本地打包的 PDFium WebAssembly（`@embedpdf/engine` + headless `@embedpdf/vue`），无 CDN 或运行时图标包依赖。

## 分层与规则

- **页面** `src/pages/`：推荐、收藏夹、论文池、偏好、设置与首次引导。除引导外均经 `<router-view>` + `<keep-alive>` 缓存；页面 watcher 必须校验 `route.name`，避免缓存页面在后台路由变化时请求或写回 URL。页面负责组装布局与调用 stores，不直接 `invoke`。
- **组件** `src/components/`：`layout/`（`DesktopTitleBar`、`AppTabs`、`ToastHost`）、`paper/`（`PaperCard`、`FavoriteTools`、`PdfViewer`）、`pool/PoolControls`。组件通过 props/stores 交互，不直接调用 Tauri API（`PdfViewer` 通过 `services/pdf` 获取字节）。
- **Stores** `src/stores/`：`content` 统一缓存论文、评分、收藏、本地 PDF、推荐分数与偏好；`ui` 管理 toast、每页数量、隐藏状态、PDF 覆盖层可见性与多标签（`pdfViewerVisible` 与活动 `pdfViewerId` 分离，隐藏覆盖层保留挂载与标签，关闭最后一个标签才卸载）；`collector` 通过 `collector-progress` 事件实时合并采集进度快照，结束事件去抖刷新最终状态并检查更新，事件监听不可用时才启用状态轮询后备；其他功能 store 管理各自加载/分页/表单状态。页面加载经 `usePagedRequest` 防竞态并收敛页码。
- **Services** `src/services/`：`desktop.ts` 是所有 `@tauri-apps/api` 调用（`invoke`/`listen`）的唯一位置，导出 typed 函数与事件常量（`COLLECTOR_PROGRESS_EVENT`、`LEGACY_IMPORT_PROGRESS_EVENT`）；功能 service 只封装对应 IPC 调用、事件监听与返回类型，不包含 HTTP 或浏览器兼容分支。
- **Domain** `src/domain/`：纯逻辑与 DOM 辅助（格式、颜色/图标、provider 预设、推荐解释、PDF 标注几何、URL 状态解析/校验、tooltip 等）；`types/api.ts` 维护 IPC 请求/响应类型。
- **Composables** `src/composables/`：标题、共享分页、URL query 补丁/串行写入队列与跨页面 URL 状态同步。

## 路由与 URL 状态同步

- `src/router/index.ts` 固定 `createWebHashHistory()`；`/` 重定向到推荐页，`/daily/:date?` 为论文池，旧 `/:date(YYYY-MM-DD)` 重定向到论文池日期。
- 页面与操作状态同步到 query/hash：推荐 `date/page/pageSize`，收藏 `page/pageSize`，论文池日期、`q/keyword/journal/sort/page/pageSize`，全局 `hidden=1`、卡片 `open/zh`，PDF `pdf` 及页码/缩放/适合宽度/侧栏/选中标注，设置 `journals/schedule/paths/provider/advanced/tech`，引导 `onboarding/collect`。刷新、深链、前进/后退恢复同一状态；关闭覆盖层/面板清理相关参数并保留底层列表参数；无效/越界/重复/恶意 query 被忽略或规范化；API Key、路径输入、笔记/偏好草稿不写入 URL。

## 桌面 UI 基线

- **自绘标题栏** `DesktopTitleBar`：无原生边框，仅应用图标（不显示 DailyPaper 文字或当前页面名）；拖动、双击最大化/还原、最小化/最大化还原/关闭；light/dark 切换；检查更新；采集进度胶囊；Chrome 风格 PDF 多标签条随标签数量自动缩短宽度、选中仅文字高亮/无背景色块、悬停背景加深、点击切换/关闭（关闭选中切相邻标签，关闭最后一个隐藏覆盖层）。
- **可折叠侧栏** `AppTabs`：图标导航、可折叠为 64px 图标栏并本地持久化，选中仅高亮文字（无背景块），折叠时 tooltip/aria-label 完整；切换页面隐藏 PDF 覆盖层但保留标签与阅读器状态；收藏项显示计数。
- **主题**：全局 light/dark `system/light/dark` 持久化 `dailypaper.theme`（兼容迁移旧 `dailypaper.pdfTheme`），跟随系统 `prefers-color-scheme` 实时变化；全部界面使用 `src/styles.css` 语义颜色 token，PDF 纸面保持白底原色。
- **外链**：捕获 HTTP(S) 链接左键/中键点击，阻止 WebView 内导航，经 `open_external_url` IPC 由系统默认浏览器打开；非 HTTP(S) 或带凭据非法链接拒绝并提示。
- **PDF 覆盖层**：隐藏时通过 `z-index/opacity/visibility/pointer-events` 与 `inert` 保持挂载而不遮挡其他页面；背景滚动锁定仅在可见时生效；缩放瓦片、跨页选区预览与标记、备注自动保存、自定义滚动条、iframe 兼容降级、URL 视图恢复。
- **响应式**：桌面窗口最小宽度 960px；在常见桌面尺寸下无横向溢出、tooltip 不被指针遮挡/不超出视口、键盘焦点可见；PDF 工具栏与弹层在小窗口下仍可操作。
