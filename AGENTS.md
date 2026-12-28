# AGENTS.md — 仓库文件索引

本文件只维护仓库文件索引，不承载具体规则。开始开发前请先阅读 [`docs/README.md`](docs/README.md)，按其中的阅读顺序查看流程、架构与对应功能文档。

**每次开发完成后，必须按 [`docs/README.md`](docs/README.md) 的文档更新矩阵同步更新受影响的文档，并与代码一起提交到同一任务分支/PR。**

## 文档索引

| 路径 | 职责 |
| --- | --- |
| `README.md` | 项目介绍、功能概览、快速启动、数据目录/环境变量与测试入口 |
| `AGENTS.md` | 本文件：仓库文件索引 |
| `docs/README.md` | 文档分层、阅读顺序、文档索引与每次开发后的必须更新矩阵 |
| `docs/workflows/development.md` | 任务认领、分支、Draft PR、小步提交、同步、防冲突与仅 PR 合并流程 |
| `docs/workflows/verification.md` | 桌面启动、测试命令、发布 CI/自动更新验证、真实桌面验证与数据安全 |
| `docs/architecture/overview.md` | 系统总体架构、边界与数据流 |
| `docs/architecture/backend.md` | Rust workspace crates、存储/IPC 边界与通用约定 |
| `docs/architecture/frontend.md` | 前端分层、组件/页面/store/service 规则、路由、主题与桌面 UI 基线 |
| `docs/architecture/data.md` | SQLite 模型、数据目录/路径解析与私有文件安全 |
| `docs/architecture.md` | 旧架构文档链接的兼容跳转页 |
| `docs/features/recommendations.md` | 推荐算法、每日快照、多维解释、自定义偏好、AI 辅助与评分归档 |
| `docs/features/paper-reading.md` | 统一论文卡片、按需翻译、AI 解读、补充材料、收藏/笔记与 PDF 阅读器 |
| `docs/features/journal-metrics.md` | 97 本追踪期刊的 2026 年 JCR 影响因子（2025 JIF）：来源、覆盖、显示、eLife N/A 与配置 v3 迁移 |
| `docs/features/reading-agent.md` | PDF 预解析索引、本地阅读 Agent、前端快照、自动待确认标记、JSONL 对话与 Agent UI Kit |
| `docs/features/library.md` | Zotero 风格 Library：分组/标签、多 PDF 附件、PDF 导入与 Crossref 元信息、DOI 添加自动下载 PDF 与附件阅读器适配 |
| `docs/features/collection.md` | 公开来源采集（Europe PMC/PubMed/bioRxiv）、并发重试、来源隔离、进度与定时调度 |
| `docs/features/onboarding-settings.md` | 首次启动引导、精简设置、AI provider、采集配置与在线数据目录迁移 |
| `docs/features/data-management.md` | 本地数据模型、显式迁移、私有文件与环境变量 |
| `.agent/tasks/README.md` | 任务索引（`DP-001`–`DP-052` 等任务文件记录范围、状态与验证结果） |

## 项目根文件

| 路径 | 职责 |
| --- | --- |
| `changelog.json` | 应用更新日志唯一数据源（发布说明中英文条目，设置页经 `domain/changelog.ts` 读取；发版只需修改此 JSON） |
| `package.json`, `package-lock.json`, `tsconfig.json`, `vite.config.ts`, `vitest.config.ts`, `index.html` | 标准 Tauri/Vue 根配置、依赖脚本（`test`/`test:css`）、类型检查、Vite 构建与 Vitest 测试入口（happy-dom/Vue Test Utils）；`index.html` 内联主题化启动 splash（挂载后由 Vue 替换） |
| `public/favicon.svg` | 应用 favicon（生成 `src-tauri/icons/` 的源图） |
| `config/collector.json` | 公开采集默认配置（Europe PMC/PubMed/bioRxiv 来源，非论文语料），由 collector crate 内嵌并在启动时确保写入/迁移数据目录配置 |
| `.github/workflows/release.yml` | GitHub Actions 发布 CI：标签版本校验、三平台 Tauri 安装包构建、updater 签名与 `latest.json` 上传、全部成功后发布 GitHub Release |
| `.editorconfig`, `.gitattributes`, `.gitignore` | 编辑器/Git 基础配置 |
| `runtime/` | 本地默认运行时数据目录（数据库、PDF、配置、采集状态；不提交 Git） |
| `src/` | 仅桌面端 Vue 3 + TypeScript + Pinia 前端 |
| `src-tauri/` | Tauri 2 应用壳与 Rust Cargo workspace（根目录配置） |
| `packages/` | 仓库内部 npm workspaces 私有前端库（源码 `src/index.ts`）：`@dailypaper/agent-ui-core`（`UIMessage` 类型、消息规范化/存储序列化、chunk reducer 与工具状态，无 Vue/DOM/Tauri 依赖）、`@dailypaper/agent-ui-vue`（`AgentConversation`/`AgentMessage`/`AgentToolPart`/`AgentComposer`/`AgentHistoryPanel`/`AgentSidebar`、`AgentMarkdown`/`AgentMarkdownInline`/`AgentCodeBlock`、labels/custom renderer、`markdown.ts`（append-only 增量解析、稳定 frozen 快照与 `dailypaper-cite:` 多粒度引用解析）、`html.ts`（HTML 代码块识别、完整文档包装、PDF 页面跳转桥接与普通 `#` 锚点隔离）、`svg.ts`（代码块/文件识别、安全 data URL、小写 viewBox 与尺寸归一化、`#id`/base64 图片引用、标题提取）、reasoning 预览；模型菜单内统一模型搜索与思考强度切换；正文引用为基线对齐的柔和下划线超链接（页/段落/图表、自定义结论文本、多目标 `|`/`;` 与编码回退），支持原文 tooltip、多目标去重与单/多目标 focus payload；待确认标记卡片可点击定位 PDF；表格横向滚动、sticky 折叠头、最终正文后自动折叠中间过程、流式 SVG/HTML 占位（不含类型徽标）、图片 lightbox 适配 stage/拖拽平移/25%–400% 缩放与快捷键、SVG `Image`/`Source` 与 HTML `Preview`/`Source` 沙箱/全屏/PDF 链接跳转、SVG/HTML 产物 `<title>` 提取与原生保存下载、HTML 卡片拖拽高度/撑满对话可视区快捷、SVG 全屏缩放；`AgentConversation` 全屏列宽 rAF 合并拖拽与双击重置；长对话消息与 block memo）、`@dailypaper/agent-ui-tools`（12 个工具描述、图标/分类、输入输出摘要与审批元数据）、`@dailypaper/agent-ui-tauri`（Tauri Channel/invoke transport、`AgentRunContext.language`、run/cancel/快照提交、会话列表读取搜索/标注确认，会话列表与搜索按 `paperId` 过滤） |
| `docs/` | 流程、架构与功能文档 |

## Tauri 壳与 Rust workspace（`src-tauri/`）

| 路径 | 职责 |
| --- | --- |
| `Cargo.toml` | workspace 成员与 `[workspace.dependencies]` 集中依赖版本/特性；所有成员通过 `workspace = true` 引用；Linux 目标额外依赖 `dbus` 用于托盘宿主检测 |
| `Cargo.lock`, `build.rs`, `tauri.conf.json`, `capabilities/` | 依赖锁定、Tauri 构建脚本、无原生边框无阴影主窗口（label `main`）与独立首次引导窗口（label `onboarding`，816×540 固定居中无边框/无阴影）、`bundle.createUpdaterArtifacts`、macOS ad-hoc 签名、GitHub Release updater 公钥/端点与最小权限能力（`capabilities/default.json` 覆盖 `main`/`onboarding`，含 `updater:default`/`process:default`、`dialog:allow-open`/`allow-confirm`/`allow-message`/`allow-save`；`capabilities/pdf-window.json` 覆盖 `pdf-*`，含 `dialog:allow-save`） |
| `icons/` | 由 `public/favicon.svg` 生成的应用图标集（PNG/ICO/ICNS 与 Windows Store 标志） |
| `src/main.rs`, `src/lib.rs` | 应用入口（WSLg 默认 `GDK_BACKEND=x11`）：注册 `tauri-plugin-updater`/`tauri-plugin-process`/`tauri-plugin-dialog`/`tauri-plugin-autostart`，启用托盘特性并实现 `TrayController` 与 `set_minimize_to_tray`（Linux DBus 检测 `StatusNotifierWatcher` 托盘宿主，仅托盘创建成功后启用、失败回滚并返回错误；窗口创建/独立 PDF 窗口在 release 构建 `.devtools(false)`，开发构建保留检查器）；在异步后台任务中初始化 runtime/storage/paths/配置中心/迁移、动态代理检测与后台 watcher、`CollectorManager`、`PdfService`、`FavoritePdfJobs`、`FullTextService`、`AgentService` 与调度轮询后，按 `should_open_onboarding` 创建 `onboarding` 或 `main` 窗口（`open_onboarding_window`/`finish_onboarding_window` 与销毁事件恢复主窗口、Wayland CSD 边距补偿），并注册全部异步 `dailypaper-api` 命令（含 `start_agent_run`、`cancel_agent_run`、`submit_agent_snapshot`、`list_agent_conversations`、`get_agent_conversation`、`rename_agent_conversation`、`delete_agent_conversation`、`search_agent_conversations`、`resolve_agent_annotations` 9 个 Agent 会话/运行命令与 `save_agent_artifact` 产物保存命令）；`on_window_event` 在主窗口 `CloseRequested` 且托盘启用时阻止关闭并隐藏窗口 |
| `crates/dailypaper-core/` | workspace 共享错误、核心领域类型与配置中心（`config.rs`：`AppConfig` general/appearance/collector、默认值、校验与线程安全 `ConfigCenter`） |
| `crates/dailypaper-agent/` | 本地 PDF 阅读 Agent（`conversation`/`artifacts`/`pdf_context`/`prompt`/`tools`/`runner`/`service`/`protocol`）：复用 `dailypaper-ai::completion_model` 直接驱动 Rig 多轮流式工具循环与 `AgentStreamChunk` 事件，预处理索引工具、前端快照请求、按 `paperId` 划分的 JSONL 对话与 compact（同论文多 PDF 可续问、跨论文拒绝）、artifacts 内容寻址、被引论文隔离缓存、pending 标注、12 个工具、`AgentRunContext.language` 响应语言、HTML/SVG 产物提示规则与 `dailypaper-cite:` 多目标引用提示 |
| `crates/dailypaper-net/` | 共享网络层：环境变量/Windows 注册表/macOS `scutil`/Linux `gsettings` 代理自动检测、2 秒后台刷新与 TTL、`SharedClient` 代理变化重建、loopback `NO_PROXY`、SOCKS 支持；单元测试与伪代理动态切换集成测试 |
| `crates/dailypaper-runtime/` | 桌面运行时初始化、数据/日志目录解析与创建、tracing、`RuntimeInfo` API；`ExternalUrl` 安全校验与 `open_external_url` 系统浏览器启动 |
| `crates/dailypaper-paths/` | 本地数据目录解析（环境变量 > `paths.json` > app-data `data-location.json` > 默认值）、`PathsDescription`、资源级路径覆盖与可热更新的 `RuntimePaths` |
| `crates/dailypaper-storage/` | 全部本地数据管理：SQLx SQLite 增量 migrations、完整性检查、`open_with_data_dir`/`swap_to` 热切换、健康/bootstrap、共享 SQLite 时间/论文存在检查与文件快照（`sql.rs`/`fs_util.rs`）、私有 JSON/文本原子读写（路径穿越/绝对路径/符号链接与权限防护）、论文/关键词/来源元信息（`list_pool_papers` 仅 Collector 来源与 `library_member` 读模型）、采集批次事务写入、评分保存与评分档案恢复删除、收藏/笔记/收藏页分页/Markdown 导出、收藏 PDF 尝试次数/错误状态持久化与重新收藏重置、推荐偏好与 AI 派生字段、AI provider CRUD/默认切换/legacy Key 迁移/掩码/多模型 `models_json`（最多 32 个、默认模型必须包含且不重复、空 Key 保留原值、`clear_api_key` 显式清除）、AI 功能开关/译文/解读缓存、每日推荐快照 CRUD、PDF 自动下载/开放获取缓存/本地 PDF 记录、标注 page-space quads CRUD（兼容旧单页与跨页 v2）、Library 成员表/分组/标签/多 PDF 附件 CRUD、论文 DOI/标题规范化与别名表、预印本/期刊自动合并（期刊优先）、Library 内重复候选查询（DOI/标题/相似标题）、`update_library_paper_metadata`、`refresh_library_paper_metadata`/`library_refresh_target`、`upsert_library_paper`/多字段双向排序 `library_page` 读模型（仅库成员）、回收站 `delete_library_paper`/`restore_library_paper`/`purge_library_paper`/`library_trash`、标签重命名 `rename_library_tag`、卷期页码与来源元信息 `paper_sources.issn`/`paper_sources.extra_json`（出版商/文献类型/语言/在线与印刷发表日期/作者链接/参考文献）（`0004_library.sql`、`0005_library_membership.sql`、`0006_paper_aliases.sql`、`0007_library_trash.sql`、`0008_nested_library_collections.sql`/`0009_revert_nested_library_collections.sql`/`0010_library_collection_icons.sql`/`0012_ai_provider_models.sql`+`library.rs`）、共享论文别名辅助（`paper_aliases.rs`）、引导元数据与显式数据目录迁移 |
| `crates/dailypaper-recommend/` | 推荐领域：`profile.rs` 偏好关键词规范化与 AI 功能门控；`engine/{mod,features,ranking}.rs` 多信号可解释推荐（TF-IDF/中英文特征、标签/期刊/意图/新鲜度/探索与多样性重排、维度与理由）；`pool.rs` 论文池采集日分组、查询解析/文本匹配与全部排序；`pages/{mod,pool,recommendations,preferences,daily}.rs` 论文池/每日推荐/偏好分页读模型（统一读取 `list_pool_papers`、`get_pool_page_with_published` 精确发表日期过滤与响应 `published` 字段）、每日推荐 ensure/rebuild 快照与输入校验 |
| `crates/dailypaper-collector/` | 公开来源采集：配置解析/内嵌默认配置与 version 迁移、私有配置/状态/暂存/期刊选择持久化、模型与文本规范化/去重、动态代理 `reqwest` 重试/限速 HTTP 客户端（锁内预留时间槽、锁外等待）、Europe PMC/PubMed/bioRxiv 异步 provider（16 并发 worker 上限：分页/长查询分批/多批 EFetch 并发/XML 阻塞线程池 DTD 解析/POST 表单与 GET 回退；bioRxiv details API 分页并发、本地关键词过滤与版本去重）、窗口解析/手动时间范围 `CollectRange`（最近 N 天含今天 1–3650 或有效起止日期，跨度过长/顺序/缺失/混用校验）与 `CollectorManager::trigger_with_range`、各 provider 按规范化 DOI/标题跳过已知去重键并在范围内继续分页/筛选（Europe PMC 最多 50 页、PubMed 追加 `retstart` 页最多 20 页、bioRxiv 截断前跳过）、`ProviderReport.skipped_known` 计入 `RunReport.deduplicated`、多线程并发编排（每来源独立客户端与 `JoinSet`）/dry-run/事务入库、线程安全进度快照/共享 `SourceProgressReporter` 与 `ProgressListener`/`collector-progress` 事件、Asia/Shanghai 多时间点调度与 `CollectorManager`（单任务锁、监听器转发、手动/定时触发、状态查询）、期刊选择校验 |
| `crates/dailypaper-ai/` | AI provider 层：provider 类型/URL/字段校验、Key 掩码、Debug 脱敏、安全错误分类与 `AiErrorCategory::as_str`、推荐偏好 JSON 解析、基于 `rig` 的共享 `completion_model`/`map_provider_error`（动态代理传输，OpenCode Go 自动注入 `x-opencode-session` 请求头）及摘要翻译、全文方法/贡献解读、推荐偏好扩展任务；不承载 Agent 工具循环或事件协议 |
| `crates/dailypaper-pdf/` | PDF 能力：开放获取 URL 安全策略、文件命名/路径校验、`%PDF-` 校验、流式 `reqwest` 下载（动态代理/重定向/类型/超时/原子落盘、无固定大小上限、可选安全 `Referer`）、PDF 来源发现与去重（`sources.rs`：`PdfSourceCandidate`、`collect_pdf_candidates`/`collect_auto_pdf_candidates`、`sort_pdf_candidates`、`canonical_source_key`/`dedupe_pdf_candidates`，覆盖 OpenAlex/Unpaywall 全部位置、出版商/仓库固定规则、bioRxiv/medRxiv/arXiv/PMC/Europe PMC/PubMed 与落地页，期刊优先且合并等价 URL/版本/ID/出版商 PDF 与文章页）、Zotero 风格落地页解析（`resolver.rs`：重定向/`citation_pdf_url`/`meta refresh`/`octet-stream` 嗅探/出版商回退）、OpenAlex/Unpaywall 开放获取查找与合并去重、`PdfService` 每论文异步锁/幂等下载/收藏自动获取（自动 3 次重试+持久化尝试状态+手动逐次重试+强刷新缓存）/本地 PDF 路径与字节读取/元信息读取（`pdf_oxide` 合并 Info/XMP 提取文档标题/作者/主题/关键词/创建与修改时间/页数/文件大小及 `prism:doi`/自定义 `/doi` DOI）、`local_pdfs_state` 数据库+文件过滤、`FullTextService` 本地/开放获取 PDF 经 `pdf_oxide` 解析与 `fulltext-cache` Markdown/图片/meta 校验缓存或回退 Europe PMC JATS XML 正文、Crossref DOI/检索词元信息查询（`paper_metadata.rs`，`extract_doi`/`lookup_metadata_by_doi*`/`lookup_metadata_by_query*`，默认不发送占位 `mailto`，CrossRef 失败/未收录时回退 OpenAlex，共享动态代理，`tests/paper_metadata.rs`） |
| `crates/dailypaper-api/` | 前端 IPC 薄适配层（含 `validation.rs` 共享 ID 校验）：runtime info/bootstrap/配置中心（`config.rs` `get_app_config`/`save_app_config`，持久化 `config/app.json` 并同步采集偏好）/Agent 产物原生保存（`runtime.rs` `save_agent_artifact` 校验绝对路径、父目录、目标非目录、NUL 与 2MB 上限后写入）/页面分页（论文池支持 `published` 精确日期过滤、每日推荐、偏好、每日 ensure/rebuild）/收藏页/评分与档案/收藏与笔记/收藏 PDF 后台自动任务与 `favorite-pdf-progress` 事件/启动恢复/PDF 设置/下载/重试/本地 PDF 字节/后端元信息 `get_pdf_metadata`/标注 CRUD（含 `create_annotation_with_service` 与 Library 附件可用性校验）/独立 PDF 窗口创建与还原事件（视图携带 `attachmentId`/`pdfAttachment`）/外链/首次引导与路径迁移/采集状态、调度、触发（`trigger_collect` 支持可选 `range` 时间范围）、期刊/AI 功能开关、provider 设置与连接测试、摘要翻译、全文方法与贡献解读、推荐偏好保存、Library（`library.rs`：页面/分组/标签/论文关系/导入 PDF 可归入分组并在无决策时返回重复候选（决策 `new`/`addToPaper`/`replaceAttachment`，替换删除旧附件并更新元信息）/发送论文到 Library 并复制已有本地 PDF/DOI 自动添加与开放获取下载（最多 3 轮重试，直接候选失败后解析落地页并携带 `Referer`）/发送论文无附件时自动下载/`library_pdf_sources` 返回去重排序的 PDF 来源列表（期刊优先，供详情页选择）/无附件库成员经行右键手动尝试下载（`library_download_pdf`，支持可选 `source_url` 追加为新增附件，复用候选链与 3 轮重试，已有附件拒绝）/所有入库路径成功后自动 CrossRef 刷新全部元信息字段（标题/作者/ORCID 链接/期刊/ISSN/出版商/文献类型/语言/发表日期与在线/印刷日期/摘要/DOI/链接/关键词/卷期页码/参考文献）并回写数据库（失败不阻断入库）/附件字节与元信息（`pdf_oxide`）/删除附件/标签重命名/删除记录与回收站读取恢复/彻底删除/更新元信息） |
| `crates/*/tests/` | 各 crate 的 crate 级集成测试：按模块拆分文件，共享 mock HTTP/临时数据库辅助放在 `tests/support/mod.rs`，不在 `src/` 中另放 `tests.rs` |

## 前端源码（`src/`）

| 路径 | 职责 |
| --- | --- |
| `App.vue` | 应用初始化（全局挂载 `ToastHost` 与 `ConfirmDialog`）、全局主题与 URL 状态同步、HTTP(S) 外链捕获并调用 `open_external_url` IPC、主窗口/独立 `onboarding` 窗口（label 判断）渲染、页签壳、全局进度、`<router-view>` + `<keep-alive>` 页面缓存、按 `ui.pdfTabIds` 为每个 PDF 标签常驻挂载独立 `PdfViewer` 实例（`active` 控制可见性，切换不卸载/不重载）、PDF 覆盖层与背景滚动锁、收藏 PDF 进度事件监听与启动恢复、回到顶部按钮 |
| `src/i18n/` | `vue-i18n` 初始化、`zh-CN`/`en-US` 基础消息与按功能拆分模块（paper/pdf/settings/onboarding/stores/domain/poolPages/collector/library/agent），`setAppLocale` 同步 `documentElement.lang`/`data-language`；全站 UI 文案、状态、错误与 aria/tooltip 中英文切换 |
| `main.ts`, `env.d.ts` | Vue/Pinia/router 启动、splash 后并行预加载 runtime/配置/bootstrap/引导状态与初始路由 chunk、Tauri runtime 检查、release 模式全局右键/调试快捷键拦截、类型声明 |
| `router/index.ts` | 桌面 hash history 路由表、旧日期链接重定向、当前页签同步 |
| `pages/OnboardingPage.vue` | 独立引导窗口 Apple 风格扁平单层引导页（816×540 居中无边框/阴影，无卡片背景直接置于窗口，整页非交互区拖动、禁选中/右键，主题/语言切换与关闭，只读数据目录+文件夹选择器、期刊复选框、AI provider `AppSelect`、来源复选框 + `CollectRangePicker` 时间范围（默认最近 30 天，可快捷/自定义）手动开始采集/跳过，URL 步骤同步） |
| `pages/RecommendPage.vue` | 推荐页（顶部“推荐 / 论文池”分段开关、每日推荐日期选择/分组卡片/分页/采集空态，论文池视图内嵌 `components/pool/PoolView.vue`；`view=pool` 与推荐参数 URL 同步） |
| `pages/FavoritesPage.vue` | 收藏夹页（分页、笔记/PDF/导出工具与 URL 同步） |
| `pages/LibraryPage.vue` | Library 页面（Zotero 风格三栏：左侧分组/标签移除悬停三点按钮，改为右键 `ContextMenu`（分组/标签均重命名/删除，分组保持单层，不支持嵌套或拖拽分组；分组项左侧显示彩色图标（右键“更换图标”打开 `CollectionIconPicker` 选择 20 种含科研主题图标并保存）；分组标题行 `+` 仅悬停整个分组区块时显示并与数字右对齐；回收站入口上方无横线）与底部回收站入口、分组/标签栏右边缘拖拽连续调宽（可见约 33–360px，持久化 `dailypaper.librarySidebarWidth`、仅 ≤32px 折叠，折叠后在应用侧栏右边界显示重叠细线并悬停高亮，向右拖拽随指针连续展开、双击边界恢复默认宽度）；中间顶部标题（按选择显示全部文献/分组名并在同时选择标签时追加蓝色 `#标签名` 并与分组名保留间距，不显示篇数统计行，仅搜索词显示可清除 chip；侧栏顶部 `Library` 不显示数字）、紧凑搜索框与 `+` 菜单（添加 PDF/通过 DOI 添加，DOI 输入浮层提交时显示加载动画）、可排序/拖拽列宽/双击自动适配并持久化宽度且支持表头右键菜单选择显示列的表格、固定每页 50 篇且仅总数超过 50 时显示简洁分页（无每页选择器）、右键 `ContextMenu`（有附件时打开 PDF/无附件时下载 PDF（防重入）/分组/标签/添加标签（展示未分配的已有标签建议并可点击直接添加）/添加 PDF/更新元信息/删除记录），仅左键单击行打开 `LibraryDetailsPanel`、点击空白自动收起详情、右键不打开详情、双击行打开首个 PDF、详情面板左边界拖拽调宽（260–640px，持久化 `dailypaper.libraryDetailsWidth`，双击恢复响应式默认宽度）、选中论文时加载并传递 PDF 来源列表（支持下载所选来源与强制刷新）；回收站视图显示删除记录并支持快速恢复与彻底删除；Tauri `onDragDropEvent` 拖拽 PDF 批量导入并显示覆盖层/进度，顶部/拖拽导入自动检测重复并经 `LibraryDuplicateDialog` 决策（替换/追加/新增/跳转详情）、自动归入当前分组；URL `q/collection/tag/sort/page` 同步；确认统一用 `ConfirmDialog`） |
| `pages/SettingsPage.vue` | 两栏设置页（左侧目录/右侧分区：应用、外观、论文采集、AI、数据、推荐；`section` 与旧 flags URL 同步；输入即自动保存、无通用保存按钮；更新按钮在下载完成后变为“重启更新”、失败变为重试/自启/托盘/GitHub/更新日志、主题/语言/默认侧栏折叠、采集并发/来源/采集范围/时间（默认折叠展示当前定时，回退 `config/collector.json` 默认值）/期刊（期刊默认展开）、AI 配置自动保存（`AppSelect`，API Key 使用保存按钮显式提交）、只读数据目录+文件夹选择器+二次确认迁移（无技术信息块）、推荐设置自动保存；旧 `/preferences` 重定向到 `settings?section=recommend`） |
| `pages/PdfWindowPage.vue` | 独立 PDF 窗口根页面（自绘标题栏 + 单实例 `PdfViewer` + Toast；按路由 `pdf`/`pdfTitle`/`pdfAttachment` 初始化阅读器与 Library 附件选择，非轮询轻量 bootstrap） |
| `components/layout/DesktopTitleBar.vue` | 无原生边框自绘标题栏：应用图标、拖动/双击最大化、可收缩的 Chrome 风格 PDF 多标签（悬停反馈、仅文字高亮选中）、light/dark（回写配置中心）、采集进度胶囊、最小化（始终普通任务栏最小化）/最大化还原/关闭（开启“关闭时最小化到托盘”且托盘可用时 `hide()`；托盘不可用时关闭降级最小化并提示，否则正常关闭）（不提供检查更新按钮，更新检查保留在设置页与后台自动检查）；`pdf-window` 模式下不显示 PDF 标签/采集进度，左侧显示省略号截断的 PDF 文件名与页码输入胶囊，右侧集成 `PdfToolbarControls` 控件集群、light/dark 与窗口控制（极简独立窗口标题栏） |
| `components/layout/AppTabs.vue` | 桌面侧栏导航：展开 200px/折叠 52px 图标栏并本地持久化（无显式记录时采用配置中心 `sidebarCollapsedByDefault`）、移除内层 `page-width` 使导航/设置/收起项背景占满侧栏宽度（两侧 10px padding）、折叠态 40px 居中图标且选中/悬停仅高亮图标不显示圆形背景、展开选中仅文字高亮、收藏计数、导航含推荐/收藏/Library、设置位于底部收起按钮下方、隐藏 PDF 覆盖层但保留标签；最下方展示应用更新提示（展开态版本/状态/下载细进度/“重启更新”或“重试”文字操作，折叠态图标 + 细进度条/提示点与 tooltip） |
| `components/layout/ToastHost.vue` | 全局 toast 提示 |
| `components/collector/CollectRangePicker.vue` | 采集时间范围选择器（最近 7/30/90/180 天快捷 chip、可编辑最近天数 1–3650、自定义起止日期、实时范围预览与校验、中英文与 light/dark/引导窗口主题），供设置页与首次引导复用 |
| `components/paper/PaperCard.vue` | 统一论文卡片（底部纯图标“发送到 Library”按钮，保留 aria-label/tooltip，无/单分组直接发送、多分组弹出选择菜单，已有本地 PDF 一并发送；已加入 Library 后显示 check 图标、`aria-disabled="true"` 并禁止重复发送，hover 提示已添加）（推荐维度/理由、多行字段、关键词/期刊/发表日期点击聚合到论文池筛选、英文标签 `Abs.`/`Meth.`/`Contrib.` 简写并在 hover 时以 tooltip 显示完整英文、图标 tooltip/按类型高亮/同类型链接分组面板经 `useResourceGroupPopover`、顶部最左侧 1–5 朵小红花折叠/展开图形化评分、收藏、中文翻译与 AI 解读；空字段显示 `—`） |
| `components/paper/FavoriteTools.vue` | 收藏夹工具（仅保留 PDF 自动获取中进度提示、自动 3 次失败后的逐次重试按钮、直接下载/查找兼容；已移除复制提示词与笔记保存，收藏页卡片与推荐页一致） |
| `components/preferences/RecommendationSettings.vue` | 推荐设置组件（评分偏好统计、推荐偏好关键词/描述与 AI 辅助自动保存、评分档案；设置页推荐分区复用） |
| `components/paper/PdfToolbarControls.vue` | 精简 PDF 控件集群（标注与备注、分离/还原切换、最右 info 元信息查看按钮、`agentEnabled` 时显示 `#pdf-agent-toggle` Agent 开关；已移除上一页/下一页、缩放组与适应宽度按钮），供主覆盖层工具栏与独立窗口自绘标题栏复用；无全屏/下载/主题重复按钮 |
| `components/paper/PdfPageInput.vue` | PDF 页码输入胶囊（输入数字 + `/ 总页数`，Enter/失焦夹取跳转、非法恢复、Escape 恢复且不冒泡），主覆盖层与独立窗口共用 |
| `components/paper/PdfMetadataDialog.vue` | PDF 元信息弹窗（按需渲染 loading/error+重试/空态/字段列表，`pdf-metadata-panel`/`pdf-metadata-close` id，供 `PdfViewer` 复用） |
| `components/settings/ProviderForm.vue` | 首次引导用 AI provider 表单（variant 控制布局，API Key 显式保存与校验；设置页使用下述拆分组件） |
| `components/settings/AiProvidersSection.vue` | 设置页 AI provider 卡片列表（名称/类型/默认/凭据状态徽标、编辑/测试/设为默认/删除操作、内联编辑 slot 与添加按钮） |
| `components/settings/AiProviderEditor.vue` | 设置页 AI provider 内联编辑器（名称/类型/API Key/多模型列表、折叠的高级设置 Base URL 与默认开关、统一保存/取消与即时校验） |
| `components/settings/ApiKeyField.vue` | AI provider API Key 字段（已配置时掩码展示、替换/清除暂存与取消清除，输入时密码/明文显隐切换，失焦不提交） |
| `components/settings/ProviderModelList.vue` | AI provider 多模型编辑器（默认模型行 + 额外模型行、设为默认、删除、上限 32 与空值/重复/超限校验） |
| `components/settings/JournalPicker.vue` | 期刊选择器（设置页与首次引导共用，复用 `CollectRangePicker` 风格控件） |
| `components/settings/sources.ts` | 公开采集来源选项常量 `COLLECT_SOURCE_OPTIONS` |
| `components/paper/PdfViewer.vue` | 本地 PDF 覆盖层/独立窗口查看器（支持 `paperId`/`active` 多实例常驻，隐藏实例保留 DOM/滚动/缩放状态且隔离快捷键、全屏、URL 与 DOM ID）：EmbedPDF/PDFium WASM 渲染、左侧页面缩略图侧栏（`RenderCapability.renderThumbnail` 2 worker 并发生成/URL revoke、按自然比例无黑边显示、点击跳页、仅框选预览图、当前页高亮、右边缘拖拽调宽 96–360px、低于阈值自动隐藏、最左细条拖出、宽度持久化、滚动条默认隐藏且 hover/focus 显示 6px 半透明）、`PdfPageInput` 扁平页码输入跳转、左下角半透明缩放胶囊（hover/focus 不透明、点击百分比恢复 100%）、最右 info 元信息弹窗（按需经 `get_pdf_metadata` 后端提取并展示 loading/失败重试/空态/字段列表）、跨页文本选区标记与四色调色板/选区预览（选区工具条阻止 `pointerdown` 冒泡）、标记点击定位备注卡片、无备注仅显示引文+右下角铅笔按需编辑、备注自动保存与切换/分离/还原/关闭前完整 flush（经 `usePdfMarkColor`/`usePdfNotes` 与 `domain/pdfAnnotations` 几何函数）、缩放瓦片/自定义滚动条（EmbedPDF 横纵轴分开定位）与 Library 附件标注、锁定 PDF iframe 降级、light/dark、URL 视图恢复；分离/还原复用同一按钮并携带页码/缩放/阅读锚点/备注面板/选中标注；独立窗口经 `Teleport` 将页码输入放入标题栏文件名后、将精简控件集群放入标题栏（页面本身无工具栏）；快捷键 PageUp/← 上一页、PageDown/→ 下一页、↑/↓ 平滑滚动、+/- 缩放、0 适应宽度、F11 全屏、Escape 退出全屏/返回；全屏沉浸隐藏标题栏/侧栏，独立/主窗口工具栏自动隐藏并可在顶部唤起；桌面下经 `read_local_pdf` 或 `library_read_attachment`（按 `ui.pdfAttachmentByPaper` 选择附件）获取字节并生成/回收 Blob URL；元信息弹窗按是否有附件调用 `get_pdf_metadata`/`library_attachment_metadata`；分离/还原视图携带 `attachmentId`；右侧 `.pdf-agent-panel` 可调宽 Agent 侧栏（`#pdf-agent-toggle`、`dailypaper.pdfAgentWidth` 默认 380px、最小 300px、最大为 `.pdf-reader-shell` 宽度的 70%，拖拽 `.pdf-agent-resizer`（pointermove 写 CSS 变量并 rAF 合并、拖拽期间冻结 `.pdf-reader-stage` 且面板绝对定位 `.is-resizing`，释放后提交宽度）、双击重置、≤900px 覆盖式、`.is-fullscreen` 全屏覆盖阅读区并隐藏拖拽条；`agentFullscreen` 同步 `html.pdf-agent-fullscreen` 隐藏主窗口 PDF 覆盖层工具栏与独立窗口标题栏 PDF 工具/页码，退出/关闭/卸载时清理），向 `AgentPanel` 传递当前页/尺寸/rotation/viewport/选区/焦点与 `fullscreen`（Escape 优先退出全屏并屏蔽 PDF 快捷键），经 EmbedPDF `renderPage`/`renderThumbnail` 采集整页/裁剪 PNG 快照（失败不提交），响应 `focus-pdf`（单/多目标 `targets` 去重、多目标同时高亮与 `.pdf-agent-focus-nav` 当前/总数 + Next 循环、单目标 2.2 秒自动清除；高亮为无渐变纯边框，文字段落叠加随边框同步淡出的半透明绿色背景）与 `annotations-changed`，并以当前论文 `agentPaperId` 作为 `AgentPanel` key（同一论文切换 PDF 不卸载） |
| `components/library/LibraryDuplicateDialog.vue` | 上传 PDF 重复确认弹窗（重复候选与 DOI/标题/相似匹配原因、已有附件列表、打开详情跳转、替换目标选择/作为新附件/仍然新增、Tab 焦点循环与 Escape/遮罩关闭） |
| `components/library/CollectionIconPicker.vue` | 分组彩色图标选择弹窗（`AppModal` + 无说明文字的 5 列紧凑 `listbox` 图标网格（38px 按钮/16px 图标），含原子/DNA/望远镜/试管等 20 种图标与选中对勾，点击立即提交图标并通过 `busy` 防重复） |
| `components/library/LibraryDetailsPanel.vue` | Library 详情面板（标题/作者/摘要/链接 5 行折叠与 icon 展开/折叠、有个人主页/ORCID 链接的作者渲染为可点击外链、摘要后彩色翻译 icon、PaperCard 风格彩色资源链接图标（hover 显示对应资源色背景）与分组浮层、元信息默认简洁显示 + 右上角详细信息开关展开卷/期/页码/ISSN/出版商/文献类型/语言/在线与印刷发表日期/关键词/添加日期、参考文献无需详细信息默认显示前三篇并可展开全部（从 1 开始编号，仅显示题目与期刊，题目本身带链接时点击跳转，旧记录缺题目时从引文解析）、附件列表与添加、PDF 来源单选列表（默认随详细信息开关隐藏，点击右上角详细信息后才显示；经 `dedupeLibraryPdfSources` 防御性去重、默认选中期刊优先项、类型 badge/来源站点/每条候选复制 URL 按钮/刷新/下载为新增附件，含加载/空/错误/下载中状态）、分组/标签 chips 后置 `+` 按钮，点击后仅在对应区域就地展开输入框与未分配已有项下拉（无候选项时省略下拉），支持新建分组、一次输入多个标签与选择已有项后自动收起） |
| `components/ui/ContextMenu.vue` | 可复用右键菜单（Teleport 到 body、fixed 定位、视口夹取/ResizeObserver 重定位、外部点击/Escape/滚动/resize 关闭，slot 自定义菜单项） |
| `components/agent/AgentPanel.vue` | PDF 阅读 Agent 侧栏面板：新对话、只显示当前论文的历史对话/跨对话搜索与消息定位、续问（同论文多 PDF 可继续、跨论文只读并显示提示/禁用 composer）、模型选择菜单（根菜单 -> 可搜索模型列表/思考强度列表，触发器显示当前模型与强度）、当前页/选区上下文 chip、运行上下文回复语言（当前应用 locale 映射 `zh-CN`/`en-US`）、流式 Markdown/SVG/HTML/reasoning/工具卡片（32ms 合并连续 delta，非 delta/停止/收尾前强制 flush；消息列表使用 `shallowRef` 交由 `AgentMessageFeed` 渲染，流式增量不重渲染面板壳层）、页面快照采集与错误、pending 标注保留/丢弃与点击定位、`focus-pdf`（归一化并转发单/多目标 `targets`）与 `annotations-changed` 事件、SVG/HTML 产物原生保存对话框与成功/失败 toast、全屏切换与全屏对话列宽独立持久化（`dailypaper.agentFullscreenColumnWidth`，不修改 `dailypaper.pdfAgentWidth`）；组合 `@dailypaper/agent-ui-vue` 组件 |
| `components/agent/AgentMessageFeed.vue` | `AgentPanel` 与 `AgentConversation` 之间的轻量消息渲染边界：接收稳定 `getMessages` getter，单独订阅消息 `shallowRef` 并转发审批/高亮/来源跳转/列宽/产物保存事件与 composer 插槽，隔离高频流式增量与面板壳层 |
| `components/ui/ConfirmDialog.vue` | 全局二次确认弹窗（Teleport、danger 样式、Escape/遮罩取消、Tab 焦点循环，配合 `stores/confirm.ts`） |
| `components/ui/AppSelect.vue` | 统一自定义下拉组件（Teleport 到 body 的 fixed 菜单、视口/翻转定位、light/dark 选项与蓝色选中对勾、点击外部/Escape/方向键/Home/End/Enter 键盘操作与 ARIA，替换全站原生 `<select>`） |
| `components/ui/FlowerIcon.vue` | 小红花五瓣 SVG 图标（描边无填充默认态、`.is-filled` 红色花瓣与黄色花蕊填充态），供论文卡片评分使用 |
| `components/ui/AppIcon.vue` | 统一 SVG 图标渲染（`iconSvg` 经 `v-html` 输出，支持 `decorative`/`label`、`spinning`/`expanded` 状态），替代各组件直接内联图标 SVG |
| `components/ui/IconButton.vue` | 统一图标按钮（`icon`/`label`/`tooltip`/`active`/`disabled`，rootAttrs 与 class 透传、默认 `icon-btn` 样式） |
| `components/ui/AppModal.vue` | 通用弹窗（Teleport 到 body、Escape/遮罩关闭、busy 保护、Tab 焦点循环、初始焦点 `data-autofocus`，title/header-actions/default/footer 插槽与 `role`/width/dialogClass 等 props） |
| `components/ui/AppSwitch.vue` | 统一开关控件（受控 `checked`/`modelValue`、`change` 布尔事件、disabled/aria-label、light/dark 样式） |
| `components/ui/ToggleRow.vue` | 设置页开关行（label + `AppSwitch`，点击标签切换，`change` 布尔事件） |
| `components/ui/PagerBar.vue` | 统一分页栏（上一页/下一页、页码、每页数量 `AppSelect`，供推荐/收藏/论文池/Library 复用；Library 固定 50 篇并隐藏每页选择器）；`pager.ts` 提供 `usePageSizeOptions` |
| `components/ui/CollectionProgress.vue` | 共享采集进度显示（状态、百分比、当前来源/错误），供标题栏与推荐页复用 |
| `components/pool/PoolControls.vue` | 论文池日期/期刊/搜索/排序筛选（自定义 `AppSelect`）、关键词/期刊/发表日期聚合 chip 与单独清除 |
| `components/pool/PoolView.vue` | 论文池视图（原论文池页逻辑迁移，供推荐页 `view=pool` 内嵌；`poolDate`/筛选/分页/空态与 URL 同步） |
| `stores/confirm.ts` | 全局二次确认弹窗队列，`ask(options) => Promise<boolean>` |
| `stores/app.ts` | 应用初始化、内容定时同步与 GitHub Release 自动更新（启动延迟/每 6 小时检查、后台下载进度、就绪/错误状态、安装重启与重试） |
| `stores/pool.ts` | 论文池筛选/排序/分页状态（`usePagedRequest` + 路由同步） |
| `stores/recommendation.ts` | 每日推荐快照、分页、完成态冻结与 ensure 状态 |
| `stores/preferences.ts` | 评分、归档、偏好保存与刷新联动 |
| `stores/content.ts` | 页面级缓存、论文/收藏/本地 PDF/评分/推荐/偏好合并（`applyPage` 兼容 Library 分页响应；合并时保留 `libraryMember`，`markLibraryMember` 在发送到 Library 成功后即时更新）；记忆独立 PDF 窗口路由携带的论文标题 |
| `stores/library.ts` | Library 筛选/分页状态（`usePagedRequest` + 防抖 + URL 状态应用）、collections/tags/allCount、导入中/DOI 添加中状态、导入重复决策/元信息参数透传、`locatePaper` 定位详情与分组/标签/论文关系/附件修改后的重载、回收站加载/删除/恢复/彻底删除、分组图标更新、标签重命名、CrossRef 元信息刷新与无附件 PDF 手动下载防重入/重载、按论文缓存的 PDF 来源列表/加载/错误/已加载状态（`loadPdfSources`/`invalidatePdfSources`）与 `downloadPdf(paperId, sourceUrl?)` 来源透传 |
| `stores/favorites.ts` | 收藏切换、笔记、收藏 PDF 自动获取进度/尝试状态/事件处理/手动重试/启动恢复、导出与收藏页分页 |
| `stores/collector.ts` | 采集状态/实时进度事件监听（失败回退轮询）/期刊/调度与触发（`trigger(apply, range?)` 透传时间范围） |
| `stores/onboarding.ts` | 首次引导状态、重放与 URL 恢复 |
| `stores/pdf.ts` | PDF 设置、下载、按论文隔离的标注缓存（`annotationCache`/`annotationsFor` 等）与查看状态 |
| `stores/reading.ts` | 卡片展开/收起、摘要/标题翻译与 AI 解读生成 |
| `stores/config.ts` | 配置中心前端状态：加载/保存 `AppConfig`、应用主题/语言/字体/字号、开机自启（插件切换并回滚）、最小化到托盘同步与 `trayAvailable` 可用状态（启用失败回滚并记录错误）、标题栏主题回写 |
| `stores/settings.ts` | AI provider 设置、待续操作恢复与功能开关联动 |
| `stores/theme.ts` | 全局 light/dark（system/light/dark）主题偏好、系统监听与持久化 |
| `stores/ui.ts` | toast、页面大小、隐藏/显示、当前页、PDF 覆盖层可见性与多标签状态、每论文当前 Library 附件 `pdfAttachmentByPaper`（`setPdfAttachment`/`pdfAttachmentFor`）；暂存待还原的 PDF 阅读视图（页码/缩放/锚点/备注面板/选中标注/附件） |
| `stores/agent.ts` | 阅读 Agent 按当前论文缓存的会话列表（`conversationsPaperId`、切论文清空与过期响应保护）/加载/跨对话搜索/pending 标注确认 API 状态与错误处理 |
| `services/desktop.ts` | 统一 Tauri IPC invoke/listen 封装（含 `library_set_collection_icon`，runtime、bootstrap、Library 页面/元信息/分组标签/标签重命名/回收站删除恢复彻底删除与读取/CrossRef 更新元信息/导入（可选分组、重复决策、已解析元信息）/发送论文到 Library/DOI/附件读取元信息删除/PDF 来源列表 `library_pdf_sources` 与支持可选 `sourceUrl` 的下载、配置中心 `get_app_config`/`save_app_config`/`set_minimize_to_tray`、页面读模型、收藏、收藏 PDF 恢复与 `favorite-pdf-progress` 事件常量、反馈、PDF/`get_pdf_metadata`、独立 PDF 窗口/还原与 `pdf-restore-to-main` 事件、标注、采集状态/触发与 `collector-progress` 事件、AI、paths、setup、首次引导窗口 `open_onboarding_window`/`finish_onboarding_window` 与每日推荐变更） |
| `services/system.ts` | 系统集成封装：`@tauri-apps/plugin-dialog` 文件夹选择（`pickDirectory`）与 PDF 文件选择（`pickPdfFile`）、`@tauri-apps/plugin-autostart` 查询/开关 |
| `services/agent.ts` | 阅读 Agent 9 个 typed 会话/运行 IPC（流式 run Channel、取消、快照提交、会话列表/读取/重命名/删除/搜索、标注保留/丢弃；列表与搜索支持按 `paperId` 过滤）与 `save_agent_artifact` 产物保存 IPC；`saveAgentArtifactWithDialog` 先经 `@tauri-apps/plugin-dialog` `save()` 确认路径，取消不写入，缺少扩展名自动补全 |
| `services/*.ts` | 按功能划分的薄 IPC 服务封装：`content`, `pool`, `library`, `recommendation`, `daily`, `preferences`, `favorites`, `feedback`, `pdf`（支持可选 `attachmentId` 读取/元信息）, `insights`, `translation`, `aiproviders`, `settings`, `collector`（`triggerCollectApi` 支持可选范围）, `paths`, `setup` |
| `composables/useDocumentTitle.ts` | 页面标题同步 |
| `composables/usePagedRequest.ts` | 服务端分页状态共享逻辑（竞态保护、`cancelPending` 取消在途响应、页码收敛、翻页、每页数量与可选固定 `pageSize`） |
| `composables/usePdfMarkColor.ts` | PDF 标记颜色/调色板状态、持久化与 document pointerdown 生命周期 |
| `composables/usePdfNotes.ts` | PDF 标注备注草稿、650ms 防抖/失焦保存、失败重试与切换前 `flushAllNotes`；`flushAllNotesComplete` 等待在途保存完成供分离/还原/关闭窗口使用 |
| `composables/useResourceGroupPopover.ts` | 论文卡片资源链接分组面板、位置计算与 hover/focus/click/Escape/滚动/resize 生命周期 |
| `composables/useProviderForm.ts` | AI provider 表单共享状态/多模型校验（默认模型必须非空且包含在模型中、不重复、最多 32 个）/buildInput（含 `clearApiKey` 互斥规则，设置页与引导页复用） |
| `composables/useLibraryColumns.ts` | Library 列定义/可见列/宽度持久化/相邻列补偿拖拽/双击自动适配与还原/排序与视口观察 |
| `composables/useLibraryImport.ts` | Library PDF 导入、重复决策弹窗、拖拽批量导入、进度 toast 与定位选中 |
| `composables/useUrlQuery.ts` | 查询参数不可变补丁、当前路由目标构造、串行 `router.replace` 队列与 `useRouteWriter` |
| `composables/useUrlStateSync.ts` | 跨页面 URL 状态同步：隐藏论文、卡片展开/中文译文（含 Library 卡片路由）、PDF 打开与视图/`pdfAttachment`、首次引导步骤/重放 |
| `domain/urlState.ts` | URL 查询参数纯解析与校验（列表/筛选/分页、ISO 日期有效性、推荐 `view`/论文池 `poolDate`、Library `q/collection/tag/sort`、卡片展开/译文、PDF 视图/阅读锚点/附件 `pdfAttachment`、引导与设置面板） |
| `domain/journalImpactFactors.ts` | 97 本追踪期刊的 2026 年 JCR 影响因子（2025 JIF）静态数据、来源元数据与规范化查询/格式化函数 |
| `domain/*.ts` | 纯逻辑与 DOM 辅助：`libraryIcons`（20 种彩色分组图标调色板与默认回退）、`library`（作者/期刊/DOI/日期规范化、`libraryAvailableTags` 已有标签建议去重与 `libraryPdfSourceKey`/`dedupeLibraryPdfSources` PDF 来源防御性去重）、`fit`、`format`（含 `formatBytes`）、`dom`（主滚动容器、论文锚点与 `copyTextToClipboard` 剪贴板写入/execCommand 兜底）、`constants`、`errors`（统一 `errorMessage`）、`storage`（安全 localStorage 读写）、`prompt`、`providers`、`insights`、`pdfAnnotations`（含选区/标记几何函数，坐标非有限值归零并夹取到 0）、`collectRange`（最近天数/自定义日期范围校验、预览与请求构造）、`changelog`（读取根目录 `changelog.json`）、`icons`（含 Library `folder`/`tag`/`paperclip`/`upload`/`link`）、`tooltip`（全局 data-tooltip 浮层，hover 1000ms 延迟，键盘 focus 即时）、`index` |
| `types/api.ts` | IPC 数据模型 TypeScript 类型 |
| `styles.css` | 按顺序 `@import` 各样式分片；样式源码集中在 `src/styles/*.css`（base/controls/papers/paper-actions/views/titlebar/pages/pdf/onboarding/settings/collect-range/insights/utilities/library/ui-kit），`base.css` 定义全站统一窄/半透明滚动条变量与 WebKit/Firefox 样式，`ui-kit.css` 最后导入维护统一扁平控件、暖纸张浅色/冷调中性深色主色板、侧栏/PDF 细节与自定义下拉；`pdf.css` 提供缩略图隐藏/悬停滚动条、EmbedPDF 分轴滚动条、Agent 右侧侧栏/resizer/拖拽 `.is-resizing` 绝对定位/窄屏覆盖式、`html.pdf-agent-fullscreen` 隐藏 PDF 工具栏与 pending 标注（琥珀色虚线/`!` 徽标）样式；`library.css` 提供推荐/论文池视图开关、Library 变量化网格布局/隐藏态/侧栏 resizer 与 reveal 把手/卡片/侧栏/附件/标签建议与详情页关系编辑器/窄屏响应式；桌面窗口/侧栏/标题栏/PDF 基线 |

## 文档与测试索引

| 路径 | 职责 |
| --- | --- |
| `docs/README.md` | 文档分层、索引、更新矩阵与维护规则 |
| `docs/workflows/*.md` | 开发协作、分支/PR 与运行/验证流程 |
| `docs/architecture/*.md` | 总览、Rust 后端、桌面前端与数据架构 |
| `docs/features/*.md` | 推荐、论文阅读、采集、引导设置与数据管理功能说明 |
| `.agent/tasks/README.md`, `.agent/tasks/DP-*.md` | 任务索引与任务记录（含 `DP-028-tauri-rust-migration.md`） |
| `src-tauri/crates/*/tests/` | Rust crate 集成测试（离线、合成数据）；新增/修改行为同步添加对应测试 |
| `tests/**` | 前端 Vitest 测试（`vitest.config.ts` + `tests/setup.ts`）：`css/`（PostCSS + Vite CSS 管线、specificity 级联与全站样式布局契约）、`components/`（Vue Test Utils UI/功能组件）、`pages/`（App 壳层与各页面集成，mock IPC）、`unit/`（domain/composables/stores）、`agent-ui/`（Agent UI Kit 四包 reducer/组件/工具/transport、HTML 沙箱与锚点隔离/复制与原生保存、SVG 尺寸归一化与标题提取/全屏缩放、HTML 卡片撑满与拖拽、图片缩放快捷键与事件阻断、sticky 契约）、`agent/`（AgentPanel、响应语言上下文、全屏列宽持久化与工具栏隐藏、原生保存对话框、Agent IPC/service/store、PDF 工具栏/侧栏 70% 上限/快照/pending 标注与纯边框聚焦高亮 CSS 契约） |
