# 前端架构（桌面端 Vue 3）

前端位于仓库根 `src/`，运行在 Tauri 2 WebView 中，只保留桌面端实现；不存在 HTTP API fallback、Vite API 代理、浏览器 history 或浏览器布局分支。技术栈为 Vue 3 + TypeScript + Pinia + Vue Router（hash history）+ Vite + `vue-i18n`；PDF 阅读器使用本地打包的 PDFium WebAssembly（`@embedpdf/engine` + headless `@embedpdf/vue`），无 CDN 或运行时图标包依赖。内部 Agent UI 包位于 `packages/`。

## 分层文档

| 文档 | 范围 |
| --- | --- |
| [desktop-shell.md](frontend/desktop-shell.md) | 启动/路由壳层、公共 UI Kit、标题栏、侧栏、更新、主题/国际化、全局滚动条与发布保护 |
| [analytics.md](frontend/analytics.md) | 无侵入 Analytics 插桩：路由 `page_view`、DOM 委托、Pinia 白名单、批量队列、限流去重与隐私边界 |
| [onboarding-settings.md](frontend/onboarding-settings.md) | 首次引导窗口、设置页、配置中心、系统集成与数据目录选择 |
| [collection.md](frontend/collection.md) | 采集范围选择、实时进度、调度状态与设置/引导接入 |
| [recommendations.md](frontend/recommendations.md) | 推荐页、论文池、聚合筛选、评分、偏好与归档 |
| [journal-metrics.md](frontend/journal-metrics.md) | 期刊 2026 JCR 影响因子静态数据与展示 |
| [data-management.md](frontend/data-management.md) | 数据目录只读展示、系统选择器与迁移确认流程 |
| [paper-reading.md](frontend/paper-reading.md) | 论文卡片、收藏、翻译/解读、PDF 查看器/标注/多标签/独立窗口 |
| [library.md](frontend/library.md) | Library 三栏布局、表格/菜单/导入、详情面板、PDF 来源与关系编辑 |
| [reading-agent.md](frontend/reading-agent.md) | Agent UI Kit、会话面板、Markdown/引用、SVG/HTML 产物、PDF 侧栏/快照/聚焦高亮 |

跨页面视觉、组件、交互与可访问性规范见 [UI 设计规范](../ui/design.md)；测试分层与断言要求见 [测试规范](../workflows/testing.md)。行为与验证点见 `docs/features/` 对应功能文档；全局数据层位于 `docs/architecture/data/`，IPC 契约位于 `docs/architecture/backend/`。

## 分层与规则

- **页面** `src/pages/`：推荐（内嵌推荐/论文池视图切换）、收藏夹、Library、设置、独立 PDF 窗口与首次引导。除引导外均经 `<router-view>` + `<keep-alive>` 缓存；页面 watcher 必须校验 `route.name`，避免缓存页面在后台路由变化时请求或写回 URL。页面负责组装布局与调用 stores，不直接 `invoke`。
- **组件** `src/components/`：`layout/`、`paper/`、`pool/`、`library/`、`agent/`、`settings/`、`collector/`、`preferences/`、`ui/`；组件通过 props/stores 交互，不直接调用 Tauri API（`PdfViewer` 也经 `services/pdf` 获取字节）。复杂状态/生命周期委托给 composables 与 domain（如资源分组浮层、PDF 标注几何、列布局、导入流程）。
- **Stores** `src/stores/`：`app`、`config`、`theme`、`ui`、`confirm` 管理应用壳层；`content` 统一缓存论文/评分/收藏/本地 PDF/推荐/偏好并保留 `libraryMember`（`applyPage` 兼容 Library 分页响应，`markLibraryMember` 即时更新），并记忆独立 PDF 窗口路由携带的论文标题；`recommendation`、`pool`、`preferences`、`favorites`、`collector`、`library`、`pdf`、`reading`、`settings`、`onboarding`、`agent` 管理各功能状态。页面分页统一经 `usePagedRequest` 防竞态并收敛页码，输入防抖等待期间调用 `cancelPending()` 使旧响应失效；本地持久化统一经 `domain/storage.ts` 捕获异常。
- **Services** `src/services/`：`desktop.ts` 是所有 Tauri `invoke`/`listen` 调用的唯一位置并导出 typed 函数与事件常量；`analytics.ts` 负责事件批量队列、限流去重与 IPC 转发，`analytics-instrumentation.ts` 负责路由/DOM/Pinia 自动采集（见 [analytics.md](frontend/analytics.md)）；`library.ts`、`agent.ts`、`pdf.ts`、`system.ts` 及各功能 service 封装对应 IPC/事件/系统插件，不包含 HTTP 或浏览器兼容分支。
- **Domain** `src/domain/`：纯逻辑与 DOM 辅助（URL 状态解析/校验、格式化、来源名、颜色/图标、provider 预设、推荐解释、PDF 几何、Library 规范化/去重、collectRange、changelog、tooltip、storage/errors 等）；`src/types/api.ts` 维护 IPC 类型，不存放组件状态。
- **Composables** `src/composables/`：跨页面复用逻辑，包括 `useDocumentTitle`、`usePagedRequest`、`useUrlQuery`/`useUrlStateSync`、`useResourceGroupPopover`、`usePdfMarkColor`/`usePdfNotes`、`useProviderForm`、`useLibraryColumns`/`useLibraryImport`。

## 路由与 URL 状态同步

- `src/router/index.ts` 固定 `createWebHashHistory()`；`/` 重定向到推荐页；`/recommend` 通过 `view=pool` 在推荐与论文池之间切换，`/library` 为 Library；旧 `/daily/:date?`、`/pool/:date?` 与 `/:date(YYYY-MM-DD)` 重定向到 `/recommend?view=pool&poolDate=...`；`/preferences` 重定向到 `/settings?section=recommend`。
- 页面与操作状态同步到 query/hash：推荐 `date/page/pageSize` 与论文池 `view=pool&poolDate/q/keyword/journal/published/sort/page/pageSize`，Library `q/collection/tag/sort/page`，收藏 `page/pageSize`，全局 `hidden=1`、卡片 `open/zh`，PDF `pdf` 及页码/缩放/适合宽度/侧栏/选中标注/附件 `pdfAttachment`/分离窗口锚点与标题 `pdfTitle`，设置 `section` 及兼容 flags，引导 `onboarding/collect`。
- 刷新、深链、前进/后退恢复同一状态；关闭覆盖层/面板清理相关参数并保留底层列表参数；无效、越界、重复或恶意 query 被忽略/规范化（论文池与推荐路径日期须为有效 ISO 日期，否则归一为 `null`）；API Key、路径输入、笔记/偏好草稿不写入 URL。
- URL 变更统一经 `useUrlQuery` 的不可变补丁与串行 `router.replace` 队列，避免并发写入互相覆盖；页面 watcher 仅在对应路由名激活时处理，缓存页面不得响应其他页面的 query 变化。

## 全局 UI 基线

- 前端只保留桌面端桌面窗口布局：HTML/body 禁止滚动，`#app` 是独立滚动容器，标题栏与侧栏固定；桌面窗口最小宽度 960px，常见尺寸无横向溢出，tooltip 不遮挡指针/不超出视口，键盘焦点可见。
- 样式入口为 `src/styles.css`，按固定顺序导入 `src/styles/*.css` 分片；全部界面使用语义颜色 token，PDF 纸面保持白底原色。公共控件、标题栏、侧栏、更新提示、主题/语言与 release 保护规则详见 [desktop-shell.md](frontend/desktop-shell.md)。
- 外链捕获只接受无凭据 HTTP(S)，经 `open_external_url` IPC 由系统浏览器打开；非法链接拒绝并提示。全局交互、图标与弹层统一复用 `components/ui/`（`AppIcon`/`IconButton`/`AppModal`/`AppSelect`/`AppSwitch`/`ToggleRow`/`PagerBar`/`CollectionProgress`/`ContextMenu`/`ConfirmDialog`/`FlowerIcon`）。

## 跨功能约束

- 页面/组件不得直接访问数据库或文件系统；所有后端能力经 service → Tauri IPC → `dailypaper-api`。
- 协议/数据库/文件路径等敏感内容不进入 URL、localStorage 或允许选中复制的界面文本；API Key 只允许在受控输入框内临时编辑。
- 新交互必须同时适配 light/dark、中英文（`vue-i18n`）与 960px 最小桌面宽度；涉及公共控件时优先复用 `components/ui/` 与已有样式 token。
