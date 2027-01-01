# 前端文件索引（二级索引）

本文件是 [`AGENTS.md`](../AGENTS.md) 指向的前端二级文件索引，只记录前端文档、配置、源码、内部包与测试的位置、简短职责及详情入口，不承载实现细节。阅读顺序、更新矩阵与协作规则见 [`docs/README.md`](README.md)，后端文件见 [`docs/backend-index.md`](backend-index.md)。新增、删除或重命名前端文件时只更新本文件，不要修改 `AGENTS.md`。

## 前端文档入口

| 文档 | 范围 |
| --- | --- |
| [architecture/frontend.md](architecture/frontend.md) | 前端架构总览、跨功能分层规则与 URL 状态约定 |
| [architecture/frontend/desktop-shell.md](architecture/frontend/desktop-shell.md) | 桌面壳层、公共 UI Kit、标题栏/侧栏、更新、主题与发布保护 |
| [architecture/frontend/analytics.md](architecture/frontend/analytics.md) | 无侵入 Analytics 插桩、批量队列、事件白名单与隐私边界 |
| [architecture/frontend/onboarding-settings.md](architecture/frontend/onboarding-settings.md) | 首次引导窗口、设置页、配置中心与系统集成 |
| [architecture/frontend/collection.md](architecture/frontend/collection.md) | 采集范围选择、实时进度与调度前端接入 |
| [architecture/frontend/recommendations.md](architecture/frontend/recommendations.md) | 推荐页、论文池、评分、偏好与归档 |
| [architecture/frontend/journal-metrics.md](architecture/frontend/journal-metrics.md) | 期刊影响因子静态数据与展示 |
| [architecture/frontend/data-management.md](architecture/frontend/data-management.md) | 数据目录只读展示、系统选择器与迁移界面 |
| [architecture/frontend/paper-reading.md](architecture/frontend/paper-reading.md) | 论文卡片、收藏、翻译/解读与 PDF 阅读器 |
| [architecture/frontend/library.md](architecture/frontend/library.md) | Library 三栏布局、表格/导入与详情面板 |
| [architecture/frontend/reading-agent.md](architecture/frontend/reading-agent.md) | Agent UI Kit、会话面板、Markdown/SVG/HTML 与 PDF 侧栏 |
| [ui/design.md](ui/design.md) | 跨页面 UI 设计、组件、交互与可访问性规范 |
| [workflows/testing.md](workflows/testing.md) | 测试分层、用例放置、mock 与断言规范 |

功能行为与验收点位于 `docs/features/*.md`，完整文档索引见 [`docs/README.md`](README.md)。

## 根配置与入口

| 路径 | 职责 | 详情 |
| --- | --- | --- |
| `package.json`, `package-lock.json`, `tsconfig.json`, `vite.config.ts`, `vitest.config.ts`, `index.html` | Tauri/Vue 根配置、依赖脚本、类型检查、Vite 构建与 Vitest 入口；`index.html` 内联启动 splash | [desktop-shell](architecture/frontend/desktop-shell.md) |
| `changelog.json` | 应用更新日志唯一数据源 | [onboarding-settings](architecture/frontend/onboarding-settings.md) |
| `public/favicon.svg` | 应用 favicon 源图（生成 `src-tauri/icons/`） | [backend-index](backend-index.md) |
| `src/` | 桌面端 Vue 3 + TypeScript + Pinia 前端 | [frontend](architecture/frontend.md) |
| `packages/` | 内部 npm workspaces 私有 Agent UI 包 | [reading-agent](architecture/frontend/reading-agent.md) |

## 内部前端包（`packages/`）

| 路径 | 职责 | 详情 |
| --- | --- | --- |
| `packages/agent-ui-core/` | 无 Vue/DOM/Tauri 依赖的 `UIMessage`、消息规范化/序列化、chunk reducer 与工具状态 | [reading-agent](architecture/frontend/reading-agent.md) |
| `packages/agent-ui-vue/` | Agent 会话/消息/用量面板/Markdown/代码块组件、labels、`markdown.ts`/`html.ts`/`svg.ts`/`clipboard.ts` 与 reasoning 预览 | [reading-agent](architecture/frontend/reading-agent.md) |
| `packages/agent-ui-tools/` | 19 个 Agent 工具描述、图标/分类、输入输出摘要与审批元数据 | [reading-agent](architecture/frontend/reading-agent.md) |
| `packages/agent-ui-tauri/` | Tauri Channel/invoke transport、语言上下文与 Agent 命令封装 | [reading-agent](architecture/frontend/reading-agent.md) |

## 前端源码（`src/`）

| 路径 | 职责 | 详情 |
| --- | --- | --- |
| `App.vue` | 应用壳：全局弹层、主题/URL 同步、外链、窗口/页签、页面缓存与常驻 PDF 实例 | [desktop-shell](architecture/frontend/desktop-shell.md)、[paper-reading](architecture/frontend/paper-reading.md) |
| `i18n/` | `vue-i18n` 初始化与按功能拆分的中英文文案；`setAppLocale` 同步语言属性 | [desktop-shell](architecture/frontend/desktop-shell.md) |
| `main.ts`, `env.d.ts` | Vue/Pinia/router 启动、预加载、Tauri runtime 检查、release 保护、Analytics 插桩接入与 `app_open` 上报 | [desktop-shell](architecture/frontend/desktop-shell.md)、[analytics](architecture/frontend/analytics.md) |
| `router/index.ts` | hash 路由表、旧日期链接重定向与当前页签同步 | [frontend](architecture/frontend.md) |
| `pages/OnboardingPage.vue` | 独立首次引导窗口页面 | [onboarding-settings](architecture/frontend/onboarding-settings.md) |
| `pages/RecommendPage.vue` | 推荐页与论文池视图切换 | [recommendations](architecture/frontend/recommendations.md) |
| `pages/FavoritesPage.vue` | 收藏夹页 | [paper-reading](architecture/frontend/paper-reading.md) |
| `pages/LibraryPage.vue` | Library 三栏主页面 | [library](architecture/frontend/library.md) |
| `pages/SettingsPage.vue` | 分组导航两栏设置页 | [onboarding-settings](architecture/frontend/onboarding-settings.md) |
| `pages/PdfWindowPage.vue` | 独立 PDF 窗口根页面 | [paper-reading](architecture/frontend/paper-reading.md) |
| `components/layout/DesktopTitleBar.vue` | 自绘标题栏、PDF 多标签与窗口控制 | [desktop-shell](architecture/frontend/desktop-shell.md)、[paper-reading](architecture/frontend/paper-reading.md) |
| `components/layout/AppTabs.vue` | 可折叠侧栏导航与更新提示 | [desktop-shell](architecture/frontend/desktop-shell.md) |
| `components/layout/ToastHost.vue` | 全局 toast 宿主 | [desktop-shell](architecture/frontend/desktop-shell.md) |
| `components/collector/CollectRangePicker.vue` | 采集时间范围选择器 | [collection](architecture/frontend/collection.md) |
| `components/paper/PaperCard.vue` | 统一论文卡片 | [paper-reading](architecture/frontend/paper-reading.md)、[recommendations](architecture/frontend/recommendations.md) |
| `components/paper/FavoriteTools.vue` | 收藏页 PDF 获取/重试工具 | [paper-reading](architecture/frontend/paper-reading.md) |
| `components/preferences/RecommendationSettings.vue` | 推荐偏好与评分档案设置 | [recommendations](architecture/frontend/recommendations.md) |
| `components/paper/PdfToolbarControls.vue` | PDF 精简工具栏控件（含 Agent 开关） | [paper-reading](architecture/frontend/paper-reading.md)、[reading-agent](architecture/frontend/reading-agent.md) |
| `components/paper/PdfPageInput.vue` | PDF 页码输入胶囊 | [paper-reading](architecture/frontend/paper-reading.md) |
| `components/paper/PdfMetadataDialog.vue` | PDF 元信息弹窗 | [paper-reading](architecture/frontend/paper-reading.md) |
| `components/paper/PdfViewer.vue` | PDF 覆盖层/独立窗口查看器与 Agent 侧栏宿主 | [paper-reading](architecture/frontend/paper-reading.md)、[reading-agent](architecture/frontend/reading-agent.md) |
| `components/settings/ProviderForm.vue` | 首次引导用 AI provider 表单（预设、协议、折叠模型列表与模型发现弹窗） | [onboarding-settings](architecture/frontend/onboarding-settings.md) |
| `components/settings/AiProvidersSection.vue` | 设置页 AI provider 卡片列表（单卡展开、行操作与主题令牌状态） | [onboarding-settings](architecture/frontend/onboarding-settings.md) |
| `components/settings/AiProviderEditor.vue` | 设置页 AI provider 内联编辑器（吸底统一保存、折叠模型列表与高级设置） | [onboarding-settings](architecture/frontend/onboarding-settings.md) |
| `components/settings/ProviderModelDiscovery.vue` | AI provider 模型发现 `AppModal` 选择器（搜索、全选/全不选、空选择与长度字段合并） | [onboarding-settings](architecture/frontend/onboarding-settings.md) |
| `components/settings/ApiKeyField.vue` | API Key 掩码/替换/清除字段 | [onboarding-settings](architecture/frontend/onboarding-settings.md) |
| `components/settings/ProviderModelList.vue` | AI provider 折叠模型摘要与编辑列表（实际数量、长度规格、默认/删除、拖拽与键盘排序） | [onboarding-settings](architecture/frontend/onboarding-settings.md) |
| `components/settings/SettingsFoldSection.vue` | 共享可折叠设置区（标题、动作/状态插槽、aria 与 reduced-motion） | [onboarding-settings](architecture/frontend/onboarding-settings.md) |
| `components/settings/CollectorPresetPicker.vue` | 按专业方向组织的期刊与分区预设选择器（设置页/引导页复用） | [collection](architecture/frontend/collection.md)、[onboarding-settings](architecture/frontend/onboarding-settings.md) |
| `components/settings/CollectorSettingsPanel.vue` | 设置页采集配置面板（采集范围/采集执行分组） | [collection](architecture/frontend/collection.md)、[onboarding-settings](architecture/frontend/onboarding-settings.md) |
| `components/settings/JournalPicker.vue` | 期刊搜索/分组多选器（含 IF 徽标） | [collection](architecture/frontend/collection.md)、[journal-metrics](architecture/frontend/journal-metrics.md) |
| `components/settings/CollectorCategoryPicker.vue` | arXiv/bioRxiv 可读名称分区搜索与分组多选器（设置页/引导页复用） | [collection](architecture/frontend/collection.md) |
| `components/settings/sources.ts` | 公开采集来源选项常量 | [onboarding-settings](architecture/frontend/onboarding-settings.md) |
| `components/library/LibraryDuplicateDialog.vue` | 导入重复确认弹窗 | [library](architecture/frontend/library.md) |
| `components/library/CollectionIconPicker.vue` | 分组图标选择弹窗 | [library](architecture/frontend/library.md) |
| `components/library/LibraryDetailsPanel.vue` | Library 详情面板 | [library](architecture/frontend/library.md) |
| `components/agent/AgentPanel.vue` | PDF 阅读 Agent 侧栏面板 | [reading-agent](architecture/frontend/reading-agent.md) |
| `components/agent/AgentMessageFeed.vue` | Agent 高频消息渲染边界 | [reading-agent](architecture/frontend/reading-agent.md) |
| `components/agent/AgentContextMeter.vue` | Agent 头部上下文占用器 | [reading-agent](architecture/frontend/reading-agent.md) |
| `components/agent/AgentContextPanel.vue` | 上下文预算、压缩与记忆管理面板 | [reading-agent](architecture/frontend/reading-agent.md) |
| `components/agent/AgentCompactionCard.vue` | 可折叠 compaction checkpoint 卡片 | [reading-agent](architecture/frontend/reading-agent.md) |
| `components/agent/AgentMemoryPanel.vue` | 长期记忆搜索、范围筛选与删除面板 | [reading-agent](architecture/frontend/reading-agent.md) |
| `components/ui/ContextMenu.vue` | 可复用右键菜单 | [desktop-shell](architecture/frontend/desktop-shell.md) |
| `components/ui/ConfirmDialog.vue` | 全局二次确认弹窗 | [desktop-shell](architecture/frontend/desktop-shell.md) |
| `components/ui/AppSelect.vue` | 统一自定义下拉组件 | [desktop-shell](architecture/frontend/desktop-shell.md) |
| `components/ui/FlowerIcon.vue` | 评分小红花图标 | [desktop-shell](architecture/frontend/desktop-shell.md) |
| `components/ui/AppIcon.vue` | 统一 SVG 图标渲染 | [desktop-shell](architecture/frontend/desktop-shell.md) |
| `components/ui/IconButton.vue` | 统一图标按钮 | [desktop-shell](architecture/frontend/desktop-shell.md) |
| `components/ui/AppModal.vue` | 通用弹窗 | [desktop-shell](architecture/frontend/desktop-shell.md) |
| `components/ui/AppSwitch.vue` | 统一开关控件 | [desktop-shell](architecture/frontend/desktop-shell.md) |
| `components/ui/ToggleRow.vue` | 设置页开关行 | [desktop-shell](architecture/frontend/desktop-shell.md) |
| `components/ui/PagerBar.vue`, `components/ui/pager.ts` | 统一分页栏与分页辅助 | [desktop-shell](architecture/frontend/desktop-shell.md) |
| `components/ui/CollectionProgress.vue` | 共享采集进度显示 | [collection](architecture/frontend/collection.md) |
| `components/pool/PoolControls.vue` | 论文池筛选控件 | [recommendations](architecture/frontend/recommendations.md) |
| `components/pool/PoolView.vue` | 论文池视图 | [recommendations](architecture/frontend/recommendations.md) |
| `stores/confirm.ts` | 全局二次确认弹窗队列 | [desktop-shell](architecture/frontend/desktop-shell.md) |
| `stores/app.ts` | 应用初始化、内容定时同步与自动更新 | [desktop-shell](architecture/frontend/desktop-shell.md) |
| `stores/pool.ts` | 论文池筛选/排序/分页状态 | [recommendations](architecture/frontend/recommendations.md) |
| `stores/recommendation.ts` | 每日推荐快照与分页状态 | [recommendations](architecture/frontend/recommendations.md) |
| `stores/preferences.ts` | 评分、归档与偏好保存状态 | [recommendations](architecture/frontend/recommendations.md) |
| `stores/content.ts` | 页面级缓存与论文/收藏/评分/推荐合并 | [frontend](architecture/frontend.md) |
| `stores/library.ts` | Library 筛选/分页/导入/附件/回收站状态 | [library](architecture/frontend/library.md) |
| `stores/favorites.ts` | 收藏与收藏 PDF 自动获取状态 | [paper-reading](architecture/frontend/paper-reading.md) |
| `stores/collector.ts` | 采集状态、进度事件、期刊与 arXiv/bioRxiv 分区选择、调度状态 | [collection](architecture/frontend/collection.md) |
| `stores/onboarding.ts` | 首次引导状态与 URL 恢复 | [onboarding-settings](architecture/frontend/onboarding-settings.md) |
| `stores/pdf.ts` | PDF 设置、下载、标注缓存与查看状态 | [paper-reading](architecture/frontend/paper-reading.md) |
| `stores/reading.ts` | 卡片展开、摘要/标题翻译与 AI 解读 | [paper-reading](architecture/frontend/paper-reading.md) |
| `stores/config.ts` | 配置中心前端状态与系统集成 | [onboarding-settings](architecture/frontend/onboarding-settings.md) |
| `stores/settings.ts` | AI provider 设置与功能开关 | [onboarding-settings](architecture/frontend/onboarding-settings.md) |
| `stores/theme.ts` | 全局 light/dark 主题偏好与系统监听 | [desktop-shell](architecture/frontend/desktop-shell.md) |
| `stores/ui.ts` | toast、页面大小、隐藏、PDF 标签/附件与阅读视图暂存 | [frontend](architecture/frontend.md)、[paper-reading](architecture/frontend/paper-reading.md) |
| `stores/agent.ts` | Agent 会话、搜索、上下文/压缩与记忆状态 | [reading-agent](architecture/frontend/reading-agent.md) |
| `services/desktop.ts` | Tauri IPC invoke/listen 唯一封装 | [frontend](architecture/frontend.md) |
| `services/analytics.ts` | GA4 事件批量队列（600ms/25 条）、限流去重、IPC 转发与失败隔离 | [analytics](features/analytics.md)、[frontend analytics](architecture/frontend/analytics.md) |
| `services/analytics-instrumentation.ts` | 无侵入路由/DOM/Pinia 白名单插桩与匿名页上下文 | [frontend analytics](architecture/frontend/analytics.md) |
| `services/system.ts` | 系统对话框与开机自启封装 | [onboarding-settings](architecture/frontend/onboarding-settings.md) |
| `services/agent.ts` | Agent IPC（含上下文/压缩/记忆）与产物保存对话框 | [reading-agent](architecture/frontend/reading-agent.md) |
| `services/*.ts` | 其余按功能划分的薄 IPC 服务（`aiproviders`/`collector`/`content`/`daily`/`favorites`/`feedback`/`insights`/`library`/`paths`/`pdf`/`pool`/`preferences`/`recommendation`/`settings`/`setup`/`translation`） | [frontend](architecture/frontend.md) |
| `composables/useDocumentTitle.ts` | 页面标题同步 | [frontend](architecture/frontend.md) |
| `composables/usePagedRequest.ts` | 服务端分页、竞态保护与页码收敛 | [frontend](architecture/frontend.md) |
| `composables/usePdfMarkColor.ts` | PDF 标记颜色状态与生命周期 | [paper-reading](architecture/frontend/paper-reading.md) |
| `composables/usePdfNotes.ts` | PDF 备注防抖保存与 flush | [paper-reading](architecture/frontend/paper-reading.md) |
| `composables/useResourceGroupPopover.ts` | 资源链接分组浮层 | [paper-reading](architecture/frontend/paper-reading.md) |
| `composables/useProviderForm.ts` | AI provider 表单共享逻辑 | [onboarding-settings](architecture/frontend/onboarding-settings.md) |
| `composables/useLibraryColumns.ts` | Library 列布局/排序/视口观察 | [library](architecture/frontend/library.md) |
| `composables/useLibraryImport.ts` | Library 导入与重复决策流程 | [library](architecture/frontend/library.md) |
| `composables/useUrlQuery.ts` | URL 查询补丁与串行路由写入 | [frontend](architecture/frontend.md) |
| `composables/useUrlStateSync.ts` | 跨页面 URL 状态同步 | [frontend](architecture/frontend.md) |
| `domain/urlState.ts` | URL 查询参数解析与校验 | [frontend](architecture/frontend.md) |
| `domain/collectorCategories.ts` | arXiv/bioRxiv 分区与分组的中英文可读名称、搜索文本 | [collection](architecture/frontend/collection.md) |
| `domain/collectorPresets.ts` | 7 个专业方向、31 组期刊/分区预设与匹配逻辑 | [collection](architecture/frontend/collection.md) |
| `domain/aiProviderPresets.ts` | 19 个 AI provider 预设（名称、协议、Base URL）与查找 | [onboarding-settings](architecture/frontend/onboarding-settings.md) |
| `domain/journalImpactFactors.ts` | 193 本期刊影响因子静态数据 | [journal-metrics](architecture/frontend/journal-metrics.md) |
| `domain/*.ts` | 其余纯逻辑与 DOM 辅助（`changelog`/`collectRange`/`constants`/`dom`/`errors`/`fit`/`format`/`icons`/`index`/`insights`/`library`/`libraryIcons`/`pdfAnnotations`/`prompt`/`providers`/`storage`/`tooltip`） | [frontend](architecture/frontend.md) |
| `types/api.ts` | IPC 数据模型 TypeScript 类型 | [frontend](architecture/frontend.md) |
| `types/agentContext.ts` | Agent 上下文、压缩与长期记忆前端类型及兼容归一化辅助 | [reading-agent](architecture/frontend/reading-agent.md) |
| `styles.css`, `styles/*.css` | 全局样式入口与分片（`base`/`controls`/`papers`/`paper-actions`/`views`/`titlebar`/`pages`/`pdf`/`onboarding`/`settings`/`collect-range`/`insights`/`utilities`/`library`/`ui-kit`/`agent-context`） | [design](ui/design.md)、[desktop-shell](architecture/frontend/desktop-shell.md) |

## 前端测试（`tests/`）

| 路径 | 职责 | 详情 |
| --- | --- | --- |
| `tests/setup.ts` | Vitest happy-dom 与全局测试设置 | [testing](workflows/testing.md) |
| `tests/css/` | 样式管线、主题、级联与布局/样式契约 | [testing](workflows/testing.md) |
| `tests/components/` | Vue Test Utils 组件交互与结构契约 | [testing](workflows/testing.md) |
| `tests/components/collector-category-picker.test.ts` | arXiv/bioRxiv 分区选择器可读名称、搜索、计数、上下限与恢复默认契约 | [collection](architecture/frontend/collection.md)、[testing](workflows/testing.md) |
| `tests/components/provider-model-discovery.test.ts` | AI provider 模型发现 `AppModal` 弹窗、取消、搜索、全选/全不选、空选择、保留/应用与模型长度合并契约 | [onboarding-settings](architecture/frontend/onboarding-settings.md)、[testing](workflows/testing.md) |
| `tests/components/provider-model-list.test.ts` | AI provider 折叠摘要、展开编辑、拖拽/键盘排序、重命名临时冲突保护与删除规格清理契约 | [onboarding-settings](architecture/frontend/onboarding-settings.md)、[testing](workflows/testing.md) |
| `tests/unit/domain/aiProviderPresets.test.ts` | 19 个 AI provider 预设、协议与查找契约 | [onboarding-settings](architecture/frontend/onboarding-settings.md)、[testing](workflows/testing.md) |
| `tests/unit/domain/collectorPresets.test.ts` | 7 方向 31 预设、可用项过滤、当前预设识别与本地化契约 | [collection](architecture/frontend/collection.md)、[testing](workflows/testing.md) |
| `tests/pages/` | App 壳层与各页面集成（mock IPC） | [testing](workflows/testing.md) |
| `tests/unit/` | domain、composables、services 与 Pinia stores 单元测试 | [testing](workflows/testing.md) |
| `tests/agent-ui/` | Agent UI 四包 reducer/组件/工具/transport 与产物契约 | [testing](workflows/testing.md)、[reading-agent](architecture/frontend/reading-agent.md) |
| `tests/agent/` | AgentPanel、Agent IPC/service/store 与 PDF 侧栏/高亮契约 | [testing](workflows/testing.md)、[reading-agent](architecture/frontend/reading-agent.md) |
| `tests/agent/agent-context-components.test.ts` | 上下文 meter/panel、压缩卡片、记忆面板与样式契约 | [testing](workflows/testing.md)、[reading-agent](architecture/frontend/reading-agent.md) |
