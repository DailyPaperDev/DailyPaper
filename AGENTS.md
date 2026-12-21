# AGENTS.md — 仓库文件索引

本文件只维护仓库文件索引，不承载具体规则。开始开发前请先阅读 [`docs/README.md`](docs/README.md)，按其中的阅读顺序查看流程、架构与对应功能文档。

**每次开发完成后，必须按 [`docs/README.md`](docs/README.md) 的文档更新矩阵同步更新受影响的文档，并与代码一起提交到同一任务分支/PR。**

## 文档索引

| 路径 | 职责 |
| --- | --- |
| `README.md` | 项目介绍、功能概览、快速启动、数据目录/环境变量、CLI 与测试入口 |
| `AGENTS.md` | 本文件：仓库文件索引 |
| `docs/README.md` | 文档分层、阅读顺序、文档索引与每次开发后的必须更新矩阵 |
| `docs/workflows/development.md` | 任务认领、分支、Draft PR、小步提交、同步、防冲突与仅 PR 合并流程 |
| `docs/workflows/verification.md` | 服务启动、测试命令、真实浏览器验证与数据安全 |
| `docs/architecture/overview.md` | 系统总体架构、边界与数据流 |
| `docs/architecture/backend.md` | 后端模块职责、API-only 约束与通用约定 |
| `docs/architecture/frontend.md` | 前端分层、组件/页面/store/service 规则、路由与 UI 基线 |
| `docs/architecture/data.md` | ORM 模型、运行时数据目录、路径解析与私有数据安全 |
| `docs/architecture.md` | 旧架构文档链接的兼容跳转页 |
| `docs/features/recommendations.md` | 推荐算法、每日快照、多维解释、自定义偏好、AI 辅助与评分归档 |
| `docs/features/paper-reading.md` | 统一论文卡片、按需翻译、AI 解读、补充材料、收藏/笔记与 PDF 查看器 |
| `docs/features/collection.md` | 公开来源采集、并发重试、来源隔离、进度与定时调度 |
| `docs/features/onboarding-settings.md` | 首次启动引导、精简设置、AI provider、采集时间编辑与在线数据目录迁移 |
| `docs/features/data-management.md` | 本地备份/恢复、显式迁移与环境变量 |
| `.agent/tasks/README.md` | 任务索引（`DP-001`–`DP-028` 等任务文件记录范围、状态与验证结果） |

## 后端文件索引（`src/dailypaper/`）

| 路径 | 职责 |
| --- | --- |
| `api.py` | FastAPI 路由、输入模型、异常处理、后台任务与采集器生命周期 |
| `annotations.py` | 本地 PDF 标注与备注 CRUD、单页/跨页 page-space quads 版本化存储与校验、颜色/长度/页数上限与论文归属检查（独立 SQLite，不修改原 PDF，兼容旧单页格式） |
| `store.py` | 应用状态、每日推荐、评分归档、推荐偏好、收藏与设置操作（变更函数只返回瘦身结果） |
| `page_data.py` | 轻量 bootstrap、健康摘要与页面级分页数据（论文池/推荐/收藏/偏好/导出） |
| `paper_pool.py` | 论文池按采集日口径、日期分组与排序规则（论文池、每日推荐候选与状态共用） |
| `db.py` | SQLAlchemy ORM 模型、引擎/session、schema 初始化（含 `pdf_annotations` 表）与规范化关键词回填/同步 |
| `recommend.py` | 多信号可解释推荐、多样性重排与采集提示 |
| `onboarding.py` | 首次启动状态、空库数据目录切换与完成标记 |
| `paths.py` | 数据目录/数据库/PDF 路径解析与配置 |
| `migration.py` | 显式数据库/PDF/数据目录迁移、校验、回滚与进度 |
| `backup.py` | 本地 ZIP 备份、校验与恢复 |
| `ai.py` | 摘要翻译、基于论文全文的 AI 方法/贡献解读、AI 推荐偏好分析与安全错误分类 |
| `aiproviders.py` | 本地 AI provider CRUD、默认切换、Key 掩码与迁移 |
| `fulltext.py` | 论文全文获取与解析（guttersnipe Python API、Markdown/图片缓存、开放获取 PDF、Europe PMC JATS XML） |
| `pdf.py`, `pdfstore.py` | 开放获取 PDF 查找、下载校验（无固定大小上限）、本地存储与读取 |
| `config.py` | 默认配置、路径常量与 CORS 配置 |
| `cli.py` | `serve`、`collect`、`migrate`、`backup`、`backup-check`、`restore`、`status`、`hints` 等 CLI 入口 |
| `__init__.py`, `__main__.py` | 包入口与 `python -m dailypaper` 支持 |
| `collector/config.py` | 公开采集默认配置与本地用户配置 |
| `collector/http.py` | 共享 HTTP 客户端、限速、POST 表单与重试 |
| `collector/providers.py` | Europe PMC 与 PubMed 来源适配器 |
| `collector/normalize.py` | DOI/标题/日期归一化与去重键 |
| `collector/models.py` | 采集层数据模型 |
| `collector/progress.py` | 线程安全采集进度快照 |
| `collector/state.py` | 采集运行状态与期刊选择持久化 |
| `collector/fileio.py` | collector 本地 JSON 文件原子写入工具（配置与状态共用） |
| `collector/service.py` | 并行采集编排与事务写入 |
| `collector/scheduler.py` | 多时间点调度器与手动触发锁 |
| `collector/__init__.py` | 采集包入口 |

## 前端文件索引（`frontend/`）

| 路径 | 职责 |
| --- | --- |
| `src-tauri/` | Tauri 2 桌面壳与 Rust workspace；根 `Cargo.toml` 统一在 `[workspace.dependencies]` 声明所有成员/第三方依赖，成员 crate 通过 `workspace = true` 引用；`src/lib.rs` 仅装配应用、在异步后端任务中初始化 runtime/storage/paths/迁移与 `CollectorManager` 状态后延迟创建主窗口、启动调度轮询并注册全部异步 `dailypaper-api` 命令；`tauri.conf.json` 配置无原生边框窗口（`decorations: false`），`capabilities/default.json` 授予最小化/最大化切换/关闭/拖拽窗口权限 |
| `src-tauri/crates/dailypaper-core/` | Rust workspace 共享错误与核心领域类型 |
| `src-tauri/crates/dailypaper-api/` | 前端 IPC 薄适配层：runtime info、bootstrap、关键词聚合、收藏夹 Markdown 导出、旧数据检查与导入（含进度事件），、采集状态/触发/调度读写/期刊选择/历史，以及 AI 功能开关/provider 设置/连接测试/摘要翻译/全文方法贡献解读、推荐偏好读取/保存与 AI 扩展、PDF 设置/下载/收藏夹查找/本地 PDF 字节读取与标注 CRUD、评分保存/批量/重置与档案列表/归档/恢复/删除、收藏切换/笔记保存/收藏列表与收藏页分页读取，外链系统浏览器打开 `open_external_url`、本地 PDF 状态 `list_local_pdfs`，以及首次引导 `setup`（状态/空库切换/完成）与路径查询/在线迁移 `paths`（启动迁移/轮询进度/迁移中阻止采集）等全异步 Tauri commands（不占用 UI 主线程） |
| `src-tauri/crates/dailypaper-runtime/` | 桌面运行时初始化、解析路径/log 目录创建、tracing 与 RuntimeInfo API、`ExternalUrl` 安全校验与 `open_external_url` 系统浏览器启动（`open` crate） |
| `src-tauri/crates/dailypaper-storage/` | 全部本地数据管理：SQLx SQLite 增量 migration、完整性校验、私有文件与 data_dir 权限（`open_with_data_dir`/`swap_to` 共享热切换状态，失败保留原库）、受控相对路径私有 JSON/文本原子读写（路径穿越/绝对路径/符号链接防护）、健康摘要与 bootstrap API、显式旧数据目录导入（数据库快照/PDF/本地配置、暂存校验、失败回滚与源目录保护）、论文来源元信息 `paper_sources` 存取 API，采集批次事务写入（run/期刊/候选论文/关键词关联/来源元信息/meta）与去重键读取，以及 AI provider CRUD/默认切换/legacy Key 同步与掩码、AI 功能开关、摘要译文与解读缓存读写、推荐偏好关键词/描述校验与 AI 扩展/错误字段读写（派生字段保存时清空、旧 JSON 容错）、PDF 自动下载开关/开放获取链接缓存/本地 PDF 元数据，PDF 标注 page-space quads CRUD、旧单页与跨页 version 2 格式编解码兼容和校验；管理 `meta` 引导状态（`onboarding_meta`/`complete_onboarding`/`has_user_data`），显式数据目录迁移 `migrate_data_dir*`（`VACUUM INTO` 快照、表计数校验、PDF SHA-1 校验、配置复制、暂存原子安装与失败清理），评分保存/批量导入/重置归档、评分档案列表/恢复（启用前自动归档）/删除，收藏切换与笔记保存、收藏列表/收藏夹 Markdown 导出、收藏页分页读模型 `favorites_page`（隐藏过滤/分页/评分标签/输入校验），以及论文/洞察字段读取、规范化关键词聚合计数，以及 `create_backup`/`inspect_backup`/`restore_backup` 校验型 ZIP 备份（WAL 一致数据库快照、递归 PDF 文件、manifest 大小/SHA-256 校验、数据库完整性与必需表检查、显式覆盖回滚备份、dry-run 与失败恢复原目标） |
| `src-tauri/crates/dailypaper-paths/` | Rust 本地数据目录解析、app-data 位置指针持久化、`paths.json` 配置读写与 `PathsDescription`、资源级路径优先级 API，以及可按初始输入解析并在显式切换后更新的 `RuntimePaths` |
| `src-tauri/crates/dailypaper-collector/` | 公开来源采集 crate：配置解析与调度时间规范化、基于 storage 私有文件的用户配置/状态/暂存/期刊选择持久化、采集模型与规范化去重、reqwest 重试/限速 HTTP 客户端、Europe PMC/PubMed 异步 provider、来源元信息映射、窗口解析/去重/并发编排/dry-run/批量入库 `service`、线程安全进度快照 `progress`，以及基于 Asia/Shanghai 多时间点的调度计算与 `CollectorManager`（单任务锁、手动/定时触发、状态查询与调度更新）、期刊选择校验/保存与历史摘要 |
| `src-tauri/crates/dailypaper-ai/` | AI 能力 crate：provider 类型/URL/字段校验、Key 掩码、安全错误分类、推荐偏好 JSON 解析，以及基于 `rig` 的 Responses/Anthropic/Gemini 调用与摘要翻译、全文方法/贡献解读、推荐偏好扩展任务 |
| `src-tauri/crates/dailypaper-pdf/` | PDF 能力 crate：开放获取 URL 安全策略、文件命名/路径校验、`%PDF-` 校验、流式 `reqwest` 下载（重定向/类型/超时/原子落盘）、OpenAlex/Unpaywall 开放获取查找（含 404 非 OA 与安全失败）、`PdfService` 每论文异步锁/幂等下载/收藏夹查找缓存与自动下载/已校验本地 PDF 路径与字节读取/`local_pdfs_state` 数据库+文件过滤、`FullTextService` 全文编排（本地/开放获取 PDF 经 `pdf4rag` 解析并校验 `fulltext-cache` Markdown/图片/meta 缓存或回退 Europe PMC JATS XML 正文），以及 `pdf4rag` 单进程全文 Markdown 解析 |
| `src-tauri/icons/` | 桌面应用图标集（PNG/ICO/ICNS 与 Windows Store 标志，由 `frontend/public/favicon.svg` 通过 `npm run tauri -- icon public/favicon.svg` 生成） |
| `src-tauri/crates/*/tests/` | 各 Rust crate 的 crate 级集成测试目录：按模块拆分为独立测试文件（如 `collection.rs`/`service.rs`/`download.rs`），本地 mock HTTP 等共享支持放在 `tests/support/mod.rs`，不在 `src/` 子目录内散放 `tests.rs` |
| `src/App.vue` | 应用初始化、全局主题与 URL 状态同步、订阅 Tauri 外链点击打开系统浏览器、引导门控、页签壳、全局进度、`<router-view>` + `<keep-alive>` 页面缓存视图、PDF 覆盖层与背景滚动锁、回到顶部按钮 |
| `src/pages/OnboardingPage.vue` | 首次启动居中引导页（步骤与采集重放同步 URL） |
| `src/pages/RecommendPage.vue` | 每日推荐页与日期选择/分组（日期/分页同步 URL） |
| `src/pages/FavoritesPage.vue` | 收藏夹页（分页同步 URL） |
| `src/pages/PaperPoolPage.vue` | 论文池页（完整论文、按天/期刊筛选、排序与分页，同步日期与筛选 URL） |
| `src/pages/PreferencesPage.vue` | 偏好、推荐偏好表单与评分档案页 |
| `src/pages/SettingsPage.vue` | 论文采集、AI 翻译与本地数据设置页（展开面板/provider 编辑同步 URL） |
| `src/components/layout/AppTabs.vue`, `DesktopTitleBar.vue`, `ToastHost.vue` | 浏览器顶部页签（含 light/dark 切换）/Tauri 桌面侧栏（导航图标、可折叠为 64px 图标栏并本地持久化、选中项仅高亮文字，切换页面时隐藏 PDF 覆盖层但保留标签）、Tauri 自绘标题栏（仅应用图标、拖动/双击最大化、可收缩的 Chrome 风格 PDF 多标签切换/关闭且仅文字高亮、light/dark 切换、检查更新、采集进度胶囊、最小化/最大化还原/关闭）与 toast |
| `src/components/paper/PaperCard.vue` | 统一论文卡片（推荐解释、多行字段、关键词聚合点击、图标 tooltip/按类型高亮/同类型链接分组面板、评分折叠展开、收藏） |
| `src/components/paper/FavoriteTools.vue` | 收藏夹工具（图标化 PDF 下载/查找、复制提示词与笔记保存） |
| `src/components/paper/PdfViewer.vue` | 本地 PDF 覆盖层查看器（页面切换隐藏时保持挂载与阅读状态、关闭最后一个标签才卸载）：EmbedPDF/PDFium WASM 渲染、文本选区标记（高亮/下划线/删除线）与单色点画笔调色板/选区预览、跨页选区保存/按页绘制/备注徽标、备注侧栏（隐藏原生滚动条、点击定位标记）与自动保存、自定义缩放瓦片与滚动条、锁定 PDF 兼容 iframe 降级、跟随全局 light/dark 主题、页码/缩放/侧栏/标注选中同步与恢复 URL；Tauri 下经 `read_local_pdf` 获取 ArrayBuffer 并生成/回收 Blob URL 供查看器、工具栏与兼容 iframe 使用 |
| `src/components/pool/PoolControls.vue` | 论文池日期/期刊/搜索/排序筛选（写回 store，由页面同步 URL）与关键词聚合条 |
| `src/stores/app.ts` | 应用初始化与定时同步 |
| `src/stores/pool.ts` | 论文池日期/关键词/搜索/期刊/排序与分页状态（复用 `usePagedRequest`，路由同步） |
| `src/stores/collector.ts` | 采集状态、期刊与调度轮询 |
| `src/stores/content.ts` | 页面级缓存与推荐/反馈/档案/收藏/PDF 状态合并（`applyPage` 仅在响应携带 `recommendation` 时更新共享推荐分数） |
| `src/stores/favorites.ts` | 收藏切换操作 |
| `src/stores/onboarding.ts` | 首次引导流程状态、重放与 URL 恢复 |
| `src/stores/pdf.ts` | PDF 查找、下载与查看状态，标注加载/创建/更新/删除与草稿同步 |
| `src/stores/preferences.ts` | 评分、归档、偏好保存与操作 |
| `src/stores/reading.ts` | 展开/收起、翻译与 AI 解读生成状态 |
| `src/stores/recommendation.ts` | 每日推荐快照与完成态顺序冻结 |
| `src/stores/settings.ts` | AI provider 设置与待续操作恢复 |
| `src/stores/theme.ts` | 全局 light/dark 主题偏好（system/light/dark）、系统偏好监听、持久化与 PDF 主题联动 |
| `src/stores/ui.ts` | toast、隐藏显示、当前页、PDF 覆盖可见状态（`pdfViewerVisible` 与活动 `pdfViewerId` 分离，隐藏不卸载查看器）与多标签列表（打开去重/激活/关闭切换相邻标签/隐藏覆盖层保留标签） |
| `src/services/*.ts` | HTTP API 客户端与 Tauri IPC adapter（`content` 按平台取 bootstrap、`desktop` runtime/bootstrap、外链打开、本地 PDF 状态、收藏页分页、旧数据导入、collector 与 AI provider/features/translation typed invoke、`http`、`daily`、`feedback`、`pool`、`recommendation`（偏好保存 Tauri IPC 切换，推荐分页仍 HTTP）、`preferences`、`insights`、`translation`、`aiproviders`、`collector`、`favorites`、`pdf` 含 PDF 设置/下载/收藏夹查找/本地 PDF 字节读取（Tauri raw IPC 返回 `ArrayBuffer`）与标注 CRUD，`favorites.ts` 的收藏页分页 `get_favorites_page`、收藏列表 `list_favorites` 叠加（池/推荐兼容响应）与开放获取 PDF 查找、`insights.ts` 的全文解读在 Tauri 下切换 IPC、`paths`/`setup` 在 Tauri 下切换路径查询/在线迁移与首次引导 IPC、`feedback`/`favorites` 在 Tauri 下切换评分/归档与收藏/笔记/收藏夹导出 IPC；`settings`） |
| `src/domain/urlState.ts` | URL 查询参数纯解析与校验（列表/筛选/分页、卡片展开/译文、PDF 视图、首次引导与设置面板；ID/枚举/长度校验） |
| `src/domain/*.ts` | 纯逻辑与 DOM 辅助（`fit`、`format`、`dom`、`constants`、`prompt`、`providers`、`insights`、`pdfAnnotations`、`icons`、`tooltip`、`index`） |
| `src/types/api.ts` | API 数据模型 TypeScript 类型（含 `PdfAnnotation`/标注请求响应） |
| `src/router/index.ts` | 路由表、旧日期链接重定向；浏览器 web history 与 Tauri hash history |
| `src/composables/useDocumentTitle.ts` | 页面标题同步 |
| `src/composables/usePagedRequest.ts` | 服务端分页状态共享逻辑（竞态保护、页码收敛、翻页与每页数量） |
| `src/composables/useUrlQuery.ts` | 查询参数不可变补丁、当前路由目标构造、串行 `router.replace` 队列与 `useRouteWriter` |
| `src/composables/useUrlStateSync.ts` | 跨页面 URL 状态同步：隐藏论文、卡片展开/中文译文、PDF 打开与视图、首次引导步骤/重放 |
| `src/styles.css` | 唯一样式来源、语义颜色变量与浅/深主题基线 |
| `src/main.ts`, `src/env.d.ts`, `index.html` | 前端入口、Tauri runtime IPC 启动检查、类型声明、初始主题同步脚本与 HTML 壳 |
| `package.json`, `package-lock.json`, `tsconfig.json`, `vite.config.ts` | 前端依赖、Tauri/Vite 开发入口、类型检查与构建配置 |

## 配置、脚本、测试与数据索引

| 路径 | 职责 |
| --- | --- |
| `config/collector.json` | 公开采集默认配置（非论文语料） |
| `pyproject.toml`, `uv.lock`, `.python-version` | Python 项目与依赖锁定 |
| `.editorconfig`, `.gitattributes`, `.gitignore` | 编辑器/Git 基础配置 |
| `start.sh`, `start.cmd`, `scripts/start.ps1`, `scripts/stop.ps1` | 本地服务启动/停止脚本 |
| `tests/factories.py` | 合成论文与临时测试数据库辅助 |
| `tests/test_ai_providers.py` | AI provider 管理与安全 |
| `tests/test_ai_feature_toggles.py` | AI 功能开关持久化、接口门控与推荐回退 |
| `tests/test_backup.py` | 备份/恢复与回滚 |
| `tests/test_bootstrap.py` | 空数据首次启动 |
| `tests/test_collector.py` | 采集源、并发、重试与去重 |
| `tests/test_daily_recommendations.py` | 每日推荐快照与完成态 |
| `tests/test_onboarding_parallel.py` | 首次引导、并行采集与进度 |
| `tests/test_paper_insights.py` | AI 方法/贡献解读与补充材料 |
| `tests/test_page_data.py` | 页面级 API 裁剪、轻量 bootstrap、论文池完整性/分页/筛选/排序与瘦身变更响应 |
| `tests/test_keyword_aggregation.py` | 关键词规范化回填、聚合计数、大小写/NFKC 筛选、组合筛选与幂等性 |
| `tests/test_paths_migration.py` | 路径解析与显式迁移 |
| `tests/test_pdf_download.py` | PDF 查找、下载与安全 |
| `tests/test_pdf_annotations.py` | PDF 标注创建/列表/更新备注/删除、单页旧格式与跨页 `pages` 往返/校验/上限、输入校验、本地 PDF 要求、跨论文隔离与原 PDF 不变 |
| `tests/test_recommendation_v2.py` | 推荐 v2、偏好与评分归档 |
| `tests/test_schedule_and_migration.py` | 调度时间与在线数据目录迁移 |
| `tests/test_unified_paper_card.py` | 统一卡片、DB 初始化与翻译 |
| `runtime/` | 本地私有运行时数据目录（数据库、PDF、配置、日志；不提交 Git） |
