# 前端架构与 UI 基线

前端位于 `frontend/`，使用 Vue 3 + TypeScript + Pinia + Vue Router + Vite；桌面外壳和 Cargo workspace 位于 `frontend/src-tauri/`。Tauri 模式在 WebView 中运行 Vue，服务层是业务调用边界。每个 Rust feature crate 先提供稳定 Rust API，再由 Tauri IPC adapter 调用；IPC command 不直接实现领域逻辑。轻量 bootstrap、首次引导（状态/空库数据目录切换/完成）、路径查询与在线迁移、评分/档案与收藏/笔记变更、采集服务（状态/触发/调度/期刊选择）、AI 设置/provider/翻译/全文解读/推荐偏好保存、PDF 设置/下载/收藏夹查找/本地 PDF 状态与字节/标注服务、以及系统浏览器打开外链在 Tauri 通过 `desktop.ts` IPC 获取、浏览器模式继续使用 `/api/*` 兼容 API；其余尚未移植的业务 services 继续调用现有 `/api` 兼容 API，组件与 store 不直接调用 Tauri command。`PdfViewer.vue` 在 Tauri 下经 `services/pdf.ts` 的 `readLocalPdfBytes` 调用 `read_local_pdf` 取得 `ArrayBuffer`，生成受控 Blob URL 供 EmbedPDF 主路径、工具栏链接与兼容 iframe 使用并在切换/卸载时回收。

## 目录分层

| 目录 | 放什么 |
| --- | --- |
| `src/pages/` | 路由页面：页面级组合、页面专属标题/空状态/统计/表单、路由生命周期；`OnboardingPage.vue` 是应用级引导页 |
| `src/components/` | 可复用且有独立职责的较大 UI 单元 |
| `src/stores/` | Pinia 状态与跨页面业务操作 |
| `src/services/` | `fetch` 与后端 API 操作函数及桌面 IPC adapter（`http.ts` 读取后端 `error` 或 `detail` 安全文案；`desktop.ts` 封装 typed runtime-info/bootstrap/旧数据检查与导入 commands、`open_external_url` 外链打开、`list_local_pdfs` 本地 PDF 状态读取、`get_favorites_page` 收藏页分页读取与 `list_favorites` 收藏列表读取、`legacy-import-progress` 事件、评分/档案与收藏/笔记变更、采集状态/调度/触发/期刊、AI 设置/provider/翻译/全文解读/推荐偏好保存以及 PDF 设置/下载/收藏夹查找/本地 PDF 原始字节/标注 CRUD typed invoke；`feedback.ts`/`favorites.ts`/`collector.ts`/`pdf.ts`/`translation.ts`/`insights.ts`/`recommendation.ts`（仅偏好保存）/`aiproviders.ts`/`settings.ts` 按平台在 Tauri IPC 与 HTTP 间切换（`favorites.ts` 的收藏页分页在 Tauri 下直接走 `get_favorites_page` IPC 且不覆盖共享推荐状态，论文池/推荐页兼容 HTTP 响应由 `hydrateDesktopFavorites` 叠加 `list_favorites` Rust 收藏列表）；`content.ts` 按运行环境选择 Tauri bootstrap 或 HTTP；`setup.ts`/`paths.ts` 在 Tauri 下切换首次引导与路径/迁移 IPC；`pdf.ts` 提供 `readLocalPdfBytes` 与 PDF 标注列表/创建/更新/删除） |
| `src/domain/` | 类型化纯逻辑与 DOM 辅助：URL 状态纯解析/校验（`urlState.ts`：安全 ID/日期/枚举/页码/缩放/长度与 token 上限）、推荐匹配解释（`fit.ts`）、搜索 token 解析与高亮（`format.ts`）、提示词、provider 预设、解读要点解析、锚点工具、PDF 标注领域助手（`pdfAnnotations.ts`：标注配色/类型标签/quote 摘要/quad 数值转换与排序、跨页 `pages` 归一化/页码标签、按页取 quads 与 `withAlpha` 半透明色）、内联图标与资源识别（`icons.ts`：Lucide ISC、Simple Icons CC0、Academicons Zenodo OFL、Font Awesome Kaggle CC BY 4.0、MDI PDF Apache 2.0，无运行时 CDN；缺失品牌/附件使用 `附`/`数`/`链` 单字徽标；`file-pdf` + 每类高亮色；阅读器使用同一套 Lucide 线性图标）、委托式 tooltip 层（`tooltip.ts`：读取 `data-tooltip`，固定定位在目标上方并夹紧视口，不拦截指针；上方空间不足时自动改为目标下方）（列表顺序/筛选由服务端页面接口权威计算） |
| `src/types/` | API 数据模型 TypeScript 类型 |
| `src/router/` | 路由表与导航 |
| `src/composables/` | 可复用组合式函数：文档标题同步、`usePagedRequest` 服务端分页共享逻辑、`useUrlQuery`（查询参数不可变补丁、当前路由目标、串行 `router.replace` 队列与 `useRouteWriter`）与 `useUrlStateSync`（跨页面隐藏/卡片展开与译文/PDF/首次引导 URL 同步） |

当前 `components/` 只保留六个组件，不要扩成大量微组件：

- `layout/AppTabs.vue`
- `layout/ToastHost.vue`
- `paper/PaperCard.vue`
- `paper/FavoriteTools.vue`
- `paper/PdfViewer.vue`
- `pool/PoolControls.vue`

页面专属的标题、空状态、统计块、按钮、设置表单直接写在对应 `pages` 中；只有跨页面复用或自身构成完整 UI 单元时才新增组件。也不要把完整页面做成一个巨大的 `view` 文件。

## Vue/TypeScript 约定

- 使用 `lang="ts"`，不要新增 `.js` 前端源码；每次改动运行 `npm run typecheck` 保证严格类型检查通过。
- Vue 文件只做逻辑组织、模板组合和展示；关键操作放在 Pinia store 或 `services/*.ts`，长逻辑放在 `domain/*.ts` 或独立 TS 文件，不要在一个 `.vue` 中堆出大段实现。
- 新 API 操作先加到 `src/services/`，再在 Pinia store 中调用；组件不直接拼 API URL。
- 页面级生命周期、标题、空状态留在页面；跨页面状态/操作留在 store。
- 现有组件、页面、store、service 或路径调整后，同步更新本文件、对应 `docs/features/*.md`、`README.md` 与 `AGENTS.md` 文件索引。

## 页面级数据与分页

- `stores/content.ts` 的 `applyPage` 仅在响应携带 `recommendation` 时更新共享推荐分数/信号（Rust 收藏页响应省略该字段以保留其他页面的推荐状态），收藏切换成功后已加载的收藏页会在后台重新加载当前页（位于收藏页时等待）；`stores/app.ts` 启动与轮询只请求轻量 bootstrap（`content.applyBootstrap`）：浏览器模式走 `/api/data`，Tauri 模式走 `get_bootstrap` IPC；通过 `summary`/`runs`/`signature` 判断更新；**不要**在页面进入、轮询或变更后重新拉取完整应用状态。
- `stores/content.ts` 是页面级缓存：`applyPage` 合并当前页的 `papers`、`ratings`、`recommendation.scores`、`favorites`、`localPdfs` 与 `ratingsLabels`，并保留 `paperById`、`favoriteRecord`、`localPdf`、`ratingOf` 等按需查询；`applyPreferences` 只更新紧凑的推荐统计/标签/偏好/档案/`aiConfigured`/`aiFeatures`。`aiFeatures` 是由轻量 bootstrap 派生的响应式 AI 功能开关（缺省全开），`setAiFeatures` 在设置保存后立即更新所有已挂载页面。store 只导出页面实际使用的最小接口。
- 回到顶部由 `App.vue` 直接渲染 `.back-to-top`（不新增组件）：仅在页面滚动超过 120px 且距底部 160px 内显示；固定右下角圆形向上箭头，点击平滑回到顶部（`prefers-reduced-motion` 时直接跳转）并隐藏；PDF 覆盖层打开或打印时隐藏，随滚动/尺寸/路由变化通过 `requestAnimationFrame` 节流更新。
- AI 功能开关的前端裁剪只由 `content.aiFeatures` 控制：`PaperCard` 在 `translation` 关闭时隐藏语言切换按钮且不展示缓存译文；`insights` 关闭时不渲染方法/贡献解读区、AI 生成标记与 `FavoriteTools` 的复制提示词按钮；`recommendation` 关闭时偏好页隐藏 AI 开关与 AI 解析结果，保存按本地关键词/描述模式提交。设置页 `stores/settings.ts` 的 `setFeature` 调用 `/api/ai/features`，修改推荐开关时刷新已加载的推荐/归档/收藏/偏好页。
- 每个页面 store 只通过 `services/pool.ts`、`services/recommendation.ts`、`services/favorites.ts`、`services/preferences.ts` 请求本页数据与变更：推荐页 `stores/recommendation.ts`、论文池页 `stores/pool.ts`（页面 `PaperPoolPage.vue`）、收藏页 `stores/favorites.ts`、偏好页 `stores/preferences.ts`。评分/收藏/笔记/归档等变更使用瘦身响应更新缓存，不把返回结果当完整应用状态。
- 服务端分页参数统一为 `page`/`pageSize`（推荐页与收藏页另带 `showHidden`）；`usePagedRequest` 统一维护 `page`/`total`/`totalPages`/`loading`/`loaded`、请求序号竞态保护、越界页码收敛与 `setPage`/`setPageSize`，论文池、推荐与收藏 store 复用。论文池 `GET /api/pool` 的 `date`、`q`、`keyword`、`journal`、`sort` 由服务端执行并以响应回写归一化状态（`keyword` 返回服务端规范展示名），响应包含 `dateOptions`、`journalOptions`、`baseTotal`、`poolTotal`、`runLine` 与总数/总页数；已移除旧 `scope`、`eligibleTotal`、`hiddenScope`、`availability`、`runs`/`journals` 兼容字段。论文池不做 1 档隐藏，不传递 `showHidden`；旧 `/api/archive` 路由已删除。`stores/pool.ts` 持有 `keyword` 状态与 `applyRouteState`/`setKeyword`；`PaperPoolPage.vue` 在挂载与路由变化时解析日期路径与查询参数并调用 `applyRouteState`，`PoolControls.vue` 只更新 store 状态而不直接导航（URL 由页面统一写入 `domain/urlState.ts` 的规范化规则，详见下文 URL 状态同步）。
- `stores/ui.ts` 维护全局 `pageSize`（10/20/50，默认 10，`DEFAULT_PAGE_SIZE`，使用 `localStorage` 持久化并 try/catch 容错）；推荐页、论文池页、收藏页列表顶部提供每页条数选择（`#recommend-page-size`、`#archive-page-size`、`#favorites-page-size`）以及 `.pagination-bar` 的上一页/下一页与页码信息。修改 `pageSize` 或筛选后回到第 1 页；页码越界时由 store 收敛到有效页；非默认 `pageSize` 同时由页面写入 URL（默认 10 不出现在 URL）。
- 分页条直接写在页面模板中，继续遵守 `components/` 只保留六个既有组件的约定；统一样式只在 `frontend/src/styles.css` 的 `.pagination-bar` 等规则中维护。
- `stores/theme.ts` 维护全局主题：`preference`（`system`/`light`/`dark`，存 `localStorage.dailypaper.theme`，旧 `dailypaper.pdfTheme` 自动迁移并移除；无存储时为 `system`）监听 `prefers-color-scheme` 并解析 `resolved`（`light`/`dark`），`watch` 把结果写入 `document.documentElement.dataset.theme` 并更新 `meta[name="theme-color"]`。`App.vue` 启动时初始化（首次引导页同样生效）；`AppTabs.vue` 右侧 `#theme-toggle` 与 `PdfViewer` 的 `#pdf-theme-toggle` 共用 `toggle()`（太阳/月亮图标，只提供 `data-tooltip` 与 `aria-label`）；`index.html` 在挂载前同步应用已存/系统主题避免浅色闪烁，`html` 与 `:root[data-theme="dark"]` 同步 `color-scheme`。

## URL 状态同步

页面与主要操作视图以 URL 为可刷新/可分享的恢复来源；`domain/urlState.ts` 提供纯解析/校验函数，`composables/useUrlQuery.ts` 提供 `applyQueryPatch`、`currentRouteTarget`、串行 `queueRouteReplace` 与 `useRouteWriter`，`composables/useUrlStateSync.ts` 由 `App.vue` 在启动时挂载一次管理跨页面状态。所有路由写入使用 `router.replace` 且保留无关 query/hash；写入队列串行读取最新路由，相同 `fullPath` 跳过，避免页面 watcher 与自身写入互相回退。页面写入前检查当前路由名，避免切页后误导航；解析失败/重复/越界/超长值会被忽略或重写为规范化值。

| 作用域 | URL 参数 | 行为 |
| --- | --- | --- |
| `/recommend` | `date=YYYY-MM-DD`、`page`（>1）、`pageSize`（非默认） | 推荐页日期（只接受合法日历日期，无效回落到当前日期）、页码与每页条数；切换日期回第 1 页并移除 `page`；分页数据由 `/api/recommendations` 加载 |
| `/favorites` | `page`（>1）、`pageSize`（非默认） | 收藏夹分页与每页条数；越界页码收敛后清理 |
| `/daily/:date?` | 路径日期（无日期为全池）；`q`、`keyword`、`journal`（非 `all`）、`sort`（非 `published`）、`page`（>1）、`pageSize`（非默认） | 论文池完备状态：搜索、关键词聚合、期刊、排序与分页；日期切换写路径并保留查询；`keyword` 清除保留日期；无效枚举/页码/条数/空值规范化移除；`q` 搜索防抖仅触发一次请求，不因 URL 写回丢失输入 |
| 全局（推荐/收藏/偏好/卡片） | `hidden=1`；`open=<paperId>.abstract\|method\|contribution,...`；`zh=<paperId>,...` | `hidden=1` 同步 `ui.showHidden` 并跨页保持；`open`/`zh` 仅在卡片路由（`recommend`/`favorites`/`daily`）生效，按排序去重规范序列化，离开卡片路由自动清理；刷新后恢复展开字段与中文译文视图（译文仍需 AI 翻译功能开启且存在 `abstractZh`） |
| 全局 PDF 覆盖层 | `pdf=<paperId>`、`pdfPage`（1 基）、`pdfZoom`（25–800 百分比）、`pdfFit=1`、`pdfNotes=0\|1`、`pdfAnnotation=<id>` | `pdf` 控制查看器打开（不新增路由）；`PdfViewer` 在文档 ready 后一次性恢复页码/适合宽度或缩放/侧栏/选中标注；查看器关闭或 `Escape` 清理全部 `pdf*` 参数但保留底层列表状态（如 `q`）；无效 `pdf` 参数被清理 |
| 首次引导（应用级） | `onboarding=1..4`、`collect=1`（仅步骤 4 且已开始采集） | 刷新恢复步骤与重放/采集态；完成、跳过或返回无 `onboarding` 的历史记录时覆盖层关闭并清理 `onboarding`/`collect`；无效值规范化移除 |
| `/settings` | `journals=1`、`schedule=1`、`paths=1`、`provider=new\|<providerId>`、`advanced=1`、`tech=1` | 刷新恢复展开的期刊选择、时间编辑区、路径迁移编辑器、provider 新建/编辑表单（含高级折叠）与技术信息折叠；提交/取消/关闭后同步清理对应参数；不存在的 provider 会取消编辑并按默认流程处理 |

- 安全与边界：ID 仅接受 `[A-Za-z0-9_-]{1,120}`（`open` paperId 允许 `.` 以便按最后 `.` 分隔字段，但字段必须是 `abstract`/`method`/`contribution`）；`q` 上限 500、`keyword`/`journal` 上限 200、`open`/`zh` 原文上限 8000 且最多 100 项、PDF 页码/缩放/分页均有范围校验；`pdfAnnotation` 不存在时在标注加载后从 URL 清除。
- 不进入 URL 的内容：API Key、备注/笔记草稿、偏好关键词/描述、数据目录输入等敏感或长文本表单草稿；tooltip/资源浮层/删除确认等瞬态状态。主题 `localStorage.dailypaper.theme`、每页条数 `localStorage.dailypaper.pageSize` 与 PDF 标记色 `localStorage.dailypaper.pdfMarkColor` 仍由本地偏好持久化。

## PDF 阅读器

- `PdfViewer.vue` 仍是 `App.vue` 渲染的全屏覆盖层（`ui.pdfViewerId` 控制，不新增路由）；`App.vue` 以 `defineAsyncComponent` + `<Suspense>` 懒加载，把阅读器、引擎与 Worker 排除在首屏主包之外。
- 渲染/选择内核使用 `@embedpdf/engine`（`localEngine()`）与 headless `@embedpdf/vue` 插件：`stagePlugin`（连续滚动、缩放、`zoomAlign: {x:'start', y:'start'}`，≤600px 紧凑断点 `padding: {top:12, right:20, bottom:12, left:12}` 为滚动条留出空间）、`renderPlugin`/`RenderLayer`（高分屏与深缩放瓦片）、`interactionPlugin`、`selectionPlugin`/`SelectionLayer`/`SelectionMenu`/`SelectionHandles`，以及 `Scrollbar`（纵向/横向，`:auto-hide="false"`、`min-thumb-size=36`）。WASM 与字体资源由构建产物本地提供，无外部 CDN；`@embedpdf/engine` 与 `@embedpdf/vue` 版本精确锁定在 `frontend/package.json`。
- `Viewer` 通过 `@ready` 返回 `Kernel`；`PdfViewer` 用 `kernel.tryCapability(StageToken/SelectionToken, docId)` 调用缩放、翻页、选区读取与清理，通过 `v-model:page`/`v-model:zoom` 和 kernel 订阅同步工具栏页码/缩放状态。PDF 以 `/api/papers/{id}/pdf` 字节交给引擎（不写回原文件），加载失败/引擎失败显示安全错误与重试，必要时切回原生 `iframe` 兼容模式；`#locked` 槽在兼容模式下真实渲染 iframe 与重试按钮。
- 标注 UI 以自建 SVG 层绘在 PDF 页面上：`PdfAnnotation` 来自 `stores/pdf.ts` 的 `annotations`；选中文本后浮动工具条以分隔线区分画笔与文字操作：左侧为单个当前色圆点 `#pdf-mark-color-trigger`（鼠标悬停展开、点击/Enter/触屏轻点切换 `#pdf-color-palette`，仅修改画笔颜色与选区预览，不创建标注；选择、点外部或 Escape 收起），右侧为高亮/下划线/删除线/备注图标（`data-mark-action`）。选区高亮通过 overlay 根节点内联 `--epdf-text-selection = withAlpha(markColor, 0.32)` 实时跟随当前画笔色。点击文字动作后调用 `stores/pdf.ts` 的 `createAnnotation` 持久化 `pages`（兼容旧 `pageIndex`/`quads`）、quote、color 与 kind；一次跨页选区按页聚合 quads 保存为单个标注（`creating` 哨兵防重复提交，quote 截断至 4000 字符），页面按 `annotationsForPage` 在各页绘制对应 quads。标记形状 `pointer-events: none`，高亮以 `fill-opacity: 0.42` 直接半透明着色（不使用 `mix-blend-mode`），下划线/删除线为 `<line>`；带备注的跨页标注仅在最后一页显示可点击“注”徽标并聚焦对应备注。
- 背景滚动锁：`App.vue` 监听 `ui.pdfViewerId`，打开时记录 `window.scrollY` 并给 `<html>` 加 `pdf-viewer-open`（`styles.css` 设 `overflow: hidden` 并隐藏原生滚动条），关闭后在下一帧 `window.scrollTo` 恢复原位置；PDF 覆盖层不出现底层页面原生竖滚动条。`.pdf-stage [data-embedpdf-scrollbar]` 在 `styles.css` 统一 14px 轨道宽/高与 `z-index: 8`，桌面与 390px 下不覆盖页面内容；标注侧栏 `.pdf-notes-body` 可滚动但用 `scrollbar-width: none`/`::-webkit-scrollbar { display: none }` 隐藏原生滚动条，整个查看器仅保留 PDF 内容区内部自定义滚动条。
- 右侧 `标注` 面板列出当前 PDF 的标注（页码、类型色点、引用摘要、备注 textarea 与删除图标）：点击卡片按 `annotationRevealRect` 计算对应页 quads 的 page-space 包围盒并调用 `stage.reveal(pageIndex, { rect, align: {x:'center', y:'center'}, zoom:'keep', behavior:'smooth' })` 平滑定位到标记本身（跨页卡片定位首页）；备注输入经 650ms 防抖与失焦保存（`PATCH`），保留用户输入中的尾随空白，保存状态以“保存中…/已保存/保存失败”轻量提示；删除经 `DELETE` 并更新列表。面板在桌面可收起，在窄屏（≤900px）作为右侧抽屉；标注加载/错误有独立状态。
- 主题与偏好：PDF 阅读器跟随全局 `stores/theme.ts`（`#pdf-theme-toggle` 调用全局 `toggle()`，与顶部 `#theme-toggle` 同步，不再维护独立 `data-theme` 或 `dailypaper.pdfTheme`）；`styles.css` 在 `.pdf-overlay` 中提供 `--pdf-*` 与 EmbedPDF 变量，`:root[data-theme="dark"] .pdf-overlay` 覆盖深色值（工具栏、面板、卡片、输入、选区、滚动条、阴影），**PDF 纸面始终保持白底原色**；标记颜色偏好存 `dailypaper.pdfMarkColor`，色块按钮使用 `appearance: none`。阅读器颜色/尺寸全部来自 `styles.css` 的 `.pdf-*` 规则与变量，不引入新样式框架。
- UI 基线补充：PDF 工具栏与选区文字动作只使用图标按钮（`data-tooltip` + `aria-label`），不显示重复的操作文字或大段解释；选区画笔只显示一个当前色圆点，悬停/点击展开色板与文字动作以分隔线区分；空标注状态只显示“暂无标注”，备注占位为“备注…”。关键钩子保留 `#pdf-viewer`、`#pdf-close-btn`、`#pdf-page-status`、`#pdf-prev-page`/`#pdf-next-page`、`#pdf-zoom-in`/`#pdf-zoom-out`/`#pdf-zoom-level`、`#pdf-fit-width`、`#pdf-theme-toggle`、`#pdf-notes-toggle`/`#pdf-notes-panel`/`#pdf-notes-close`、`#pdf-new-window`/`#pdf-download-link`、`#pdf-selection-menu`、`#pdf-mark-color-trigger`/`#pdf-color-palette`、`.pdf-mark*`、`.pdf-note-*` 与 `#pdf-error`/`#pdf-loading`。
- URL 视图同步：打开时 `ui.openPdfViewer(paperId)` 经全局同步写入 `pdf=<paperId>`；`PdfViewer.vue` 监听 `StageToken` 状态（`page`/`zoomLevel`/`zoomMode`/`notesOpen`/`selectedId`）并写入 `pdfPage`（1 基，仅 >1）、`pdfFit=1` 或非 100% 的 `pdfZoom`、`pdfNotes=0/1` 与 `pdfAnnotation`。文档 ready 后由 `applyPendingView()` 按 URL 一次性调用 `stage.fitWidth()`/`stage.zoomTo()`/`stage.goToPage()`；标注加载后恢复选中标注（不存在则移除 `pdfAnnotation`），窄屏未指定 `pdfNotes` 时默认关闭并写入 `pdfNotes=0`。关闭按钮或 `Escape` 清理全部 `pdf*` 参数并保留原列表查询（如 `q`），无效/越界值被忽略或规范化。

## 路由与页签

浏览器模式沿用 web history；Tauri 桌面模式使用 hash history，确保 WebView 静态资源路由刷新可恢复。桌面模式使用无原生边框窗口（`tauri.conf.json` `decorations: false`）与 `DesktopTitleBar.vue` 自绘 40px 标题栏：仅显示应用图标（不显示 DailyPaper 文字、当前页面名称或点击侧栏后的页面标题）、可拖拽区域（`data-tauri-drag-region`，双击最大化/还原）、Chrome 风格 PDF 多标签栏（`ui.pdfTabIds` 维护打开的本地 PDF，点击切换/关闭，复用 `ui.pdfViewerId` 与 URL `pdf` 状态，多标签自动收缩宽度，静态选中仅文字高亮无背景色块/顶部色条，悬停/聚焦显示背景反馈）、light/dark 切换（`#theme-toggle`）、检查更新（`#desktop-check-updates`）、采集运行时的进度胶囊（`#desktop-collector-progress`，点击跳转设置）以及最小化/最大化还原/关闭窗口按钮（`#desktop-window-*`，关闭时采集运行中需确认）；标题栏在引导页、加载与致命错误页及 PDF 覆盖层上方保持可用，PDF 覆盖层从标题栏下方及侧栏右侧开始（桌面保留侧栏可见，切换侧栏页面只隐藏覆盖层并保留已挂载查看器实例与 PDF 标签（opacity/visibility/z-index/指针禁用与 inert，确保渲染层不残留覆盖页面），重新点击标签不重载 PDF、保留页码/缩放/侧栏等状态）。桌面导航在标题栏下方的固定侧边栏显示（带 lucide 图标，可经底部 `#sidebar-collapse-toggle` 折叠为 64px 图标栏并持久化 `dailypaper.desktopSidebarCollapsed`，`html[data-sidebar]` 驱动布局；选中项仅文字加粗着色、无背景，折叠时图标居中并带 tooltip/aria-label）；主题切换按钮在 Tauri 下位于自绘标题栏 `#theme-toggle`，浏览器模式保留在顶部页签；桌面 `App.vue` 捕获外链 `<a>` 点击并调用 `open_external_url` IPC 打开系统默认浏览器（浏览器模式保留默认链接行为）；`ui.pdfViewerVisible` 区分覆盖层显示与活动 PDF（`ui.pdfViewerId`），隐藏时不卸载查看器，PDF URL 参数只在可见时写入；主内容区使用更宽桌面画布；应用图标（PNG/ICO/ICNS 与 Windows Store 标志）由 `frontend/public/favicon.svg` 通过 `npm run tauri -- icon public/favicon.svg` 生成到 `frontend/src-tauri/icons/`。浏览器模式不渲染自绘标题栏，继续使用原顶部页签与 940px 画布。迁移完成前，除 runtime-info/bootstrap 外的筛选/业务请求仍使用当前服务层 HTTP 兼容路径，不能把这些接口误认为已替换为 IPC。

`App.vue` 的 `<router-view>` 使用 `<keep-alive>` 缓存全部页面组件（每日推荐、收藏夹、论文池、偏好、设置），切换左侧页签时不卸载/重建页面 DOM、不丢失页面内状态与已加载列表；各页面的路由 watcher 仅在 `route.name` 与自身匹配时响应，并在写回 URL 时继续校验当前路由，避免缓存页面在后台响应其他页面的路由变化或发起多余请求。

当前页签和路由是 UI 基线的一部分，必须保留：

| 路由 | 页面 | 说明 |
| --- | --- | --- |
| `/recommend` | `RecommendPage.vue` | 每日推荐、分组与评分 |
| `/favorites` | `FavoritesPage.vue` | 收藏夹、笔记、PDF/工具 |
| `/daily/:date?` | `PaperPoolPage.vue` | 论文池（兼容别名 `/pool/:date?`）；无日期为全池，带日期按采集日筛选 |
| `/preferences` | `PreferencesPage.vue` | 评分统计、推荐偏好、评分档案 |
| `/settings` | `SettingsPage.vue` | 论文采集、AI 功能开关与 provider、本地数据设置 |
| `/YYYY-MM-DD/` | 重定向 | 旧链接重定向到 `/daily/YYYY-MM-DD` |
| 应用级 | `OnboardingPage.vue` | 首次引导不新增路由，由 `App.vue` 按状态渲染 |
| 覆盖层 | `PdfViewer.vue` | 本地 PDF 查看器由 `ui.pdfViewerId` 控制，打开的多个 PDF 由桌面标题栏 `ui.pdfTabIds` 标签切换，不新增路由、不改变页签 |

## UI 视觉基线

当前 UI 是已确认的基线，**除非用户明确要求视觉改版，否则不要改变外观**：

- 保持内容优先、单列居中卡片、绿色强调色、sticky 顶部页签的现有视觉语言；浅色为既有视觉基线，深色通过同一套语义颜色变量适配。
- 界面避免冗余文字解释：常见操作使用清晰图标/布局与 `data-tooltip`/`aria-label` 提示，状态文案保持短句，不堆叠说明性段落。
- 不要引入新的设计系统、Tailwind、组件库或全局样式框架。
- `frontend/src/styles.css` 是样式的唯一来源；不要重写字体、间距、边框、圆角、响应式断点或布局结构。
- 颜色只使用 `styles.css` 的语义 CSS 变量：`:root` 定义浅色值（`--bg`/`--paper`/`--ink`/`--body`/`--muted`/`--faint`/`--line*`/`--accent*`/`--blue`/`--red*`/`--amber*`/`--mark`/`--input-*`/`--placeholder`/`--surface-*`/`--text-*`/`--shadow-*` 等），`:root[data-theme="dark"]` 覆盖深色值；`.icon-color-*` 的悬停色在深色下单独覆写；不要在新规则中重新硬编码颜色（PDF 纸面、标注徽标与打印样式除外）。
- 保留现有模板类名、关键 ID、`data-*` 属性和核心文案/提示，例如 `recommend-view`、`recommend-title`、`daily-date-select`、`paper-list`、`paper-entry`、`rate-btn`、`fav-btn`、`toast`、`recommend-empty`、`theme-toggle`；工具型图标按钮使用 `data-tooltip` + `aria-label`（由共享 tooltip 层在图标上方显示完整标题，不依赖原生 `title`），并按类型设置图标本身 hover/focus 高亮色；卡片关键词使用 `.entry-tag-btn` 并携带 `data-keyword`/`data-action="aggregate-keyword"`；同类型重复资源使用 `.resource-group`/`.resource-count-badge`/`.resource-panel`（见 DP-023）。自动化检查和其他页面可能依赖它们。
- 改 UI 相关代码后，必须用真实浏览器核对桌面宽度（约 1280px）与约 390px 移动宽度，确认视觉和交互没有回归；不能只凭 `vite build` 判断 UI 正常。

## 功能行为与不变量

具体交互不变量按功能记录，不在本文件重复：

- 推荐排序冻结、评分不重排、归档、偏好与 AI 推荐：见 [recommendations.md](../features/recommendations.md)。
- 统一论文卡片、翻译、AI 方法与贡献解读、补充材料、收藏/PDF 查看器：见 [paper-reading.md](../features/paper-reading.md)。
- 首次启动引导、精简设置、AI provider 与数据目录迁移界面：见 [onboarding-settings.md](../features/onboarding-settings.md)。
- 采集进度、来源状态与多时间点调度 UI：见 [collection.md](../features/collection.md)。
