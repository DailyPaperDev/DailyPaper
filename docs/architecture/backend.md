# 后端架构

当前业务后端位于 `src/dailypaper/`，使用 Python 3.12、FastAPI、SQLAlchemy 2 和 SQLite，仅提供 `/api/*` API。`frontend/src-tauri/` 是 Tauri 2/Rust 桌面后端基础；迁移按功能分批完成前，Python API 仍是未迁移功能的兼容服务，不得提前移除。

Rust 目标栈按 Cargo workspace 的功能 crate 分配：`reqwest` 属于 collector/network，`rig` 属于 AI，`pdf4rag` 属于 PDF/fulltext，`rayon` 属于 CPU 密集型处理，`tracing` 属于 runtime/application。每个 feature crate 先稳定并测试自己的 Rust API，再由 application crate 编排，最后以薄 Tauri command/event 暴露给 Vue。网络 I/O 不放入 Rayon 阻塞线程池；PDF parser 的 worker 数要与 Rayon 并行度协调，避免线程过量。当前 workspace 已落地 `dailypaper-core`、`dailypaper-runtime`、`dailypaper-storage`、`dailypaper-paths`、`dailypaper-api`、`dailypaper-ai`、`dailypaper-pdf` 与 `dailypaper-collector`。全部 Rust 成员与第三方依赖版本/特性集中声明在根 `frontend/src-tauri/Cargo.toml` 的 `[workspace.dependencies]`，各 crate 的 `Cargo.toml` 只通过 `workspace = true` 引用，避免重复版本漂移；直接依赖采用可用的最新稳定版本（不使用 rc/pre-release）。storage `open_with_data_dir`/`swap_to` 通过共享 `Arc<RwLock<StorageState>>` 支持运行期数据库与 data_dir 切换，既有句柄同步观察新状态且新库打开/校验失败时保留旧状态。

- `dailypaper-storage` 负责全部本地数据管理：使用 SQLx/SQLite 校验已有库完整性、保持旧表只增量创建缺失 schema（含 0002 `paper_sources` 每篇论文来源元信息表及 upsert/list/find API），提供健康摘要、轻量 bootstrap API 与显式旧数据目录导入（数据库快照、PDF 与本地配置暂存校验、失败回滚、不覆盖非空目标且不改动源目录）；提供 `open_with_data_dir` 与 data_dir 下受控相对路径的私有 JSON/文本原子读写（拒绝绝对路径、`..`、反斜杠与符号链接读，0600/0700 权限）；提供 AI provider CRUD/默认切换/legacy Key 迁移与同步（公开视图只含掩码提示；`AiProviderSecret` Debug 脱敏）、AI 功能开关部分更新校验、摘要译文与方法/贡献解读缓存读写；提供 `apply_collection_batch` 采集批次事务写入：创建/复用 run 与期刊、写入 `pool_only` 候选论文、NFKC 规范化关键词及 `paper_keywords` 关联、upsert `paper_sources`、更新 `latestRun`/`lastSyncAt`，按 DOI/ID 跳过重复并校验输入；提供 PDF 自动下载开关、开放获取链接/PDF 检查时间缓存与本地 PDF 记录（`LocalPdf`）读写，以及 `pdf_annotations` 标注 CRUD、page-space quads 上行/跨页校验、旧单页数组与跨页 version 2 JSON 兼容编解码和跨论文归属检查；管理 `recommendation_profile` 关键词/描述校验（空白折叠、NFKC 小写去重、40 字符/20 个/1000 字符上限）、派生 AI 关键词/摘要/模型/时间/错误与清空语义，以及旧/损坏 JSON 容错读取。storage 还提供 `favorites_page` 收藏页分页读模型（收藏/评分/论文按收藏时间倒序分页、隐藏过滤与计数、标签映射、输入校验）；还提供首次引导元数据（`onboarding_meta`/`complete_onboarding`/`has_user_data` 检测论文、评分、收藏、运行、推荐、PDF、档案、偏好与已配置 provider/legacy Key），以及显式数据目录迁移 `migrate_data_dir`/`migrate_data_dir_with_progress`：校验绝对目标、非当前目录嵌套/包含、目标为空、无环境变量覆盖，用只读连接与 `VACUUM INTO` 生成 WAL 一致快照并比对关键表计数（或直接拒绝非法源库），逐文件 `%PDF-` 与 SHA-1 校验复制 PDF，复制 `config/collector.json`（缺失回落 bundled）、`collector-journals.json`、`collector-state.json` 并写目标 `paths.json`，在 `<target>.migrating` 暂存后原子安装并更新活动路径配置；失败清理暂存/目标并保留原数据。storage 还提供校验型本地备份：`create_backup` 用只读 `VACUUM INTO` 生成 WAL 一致数据库快照、递归收集非符号链接 PDF，计算每个条目 SHA-256 并写含 `version`/`schemaVersion`/`database`/`pdfCount`/`files` 的清单到临时目录 ZIP（Deflated、同目录暂存、fsync、0600、硬链接不覆盖已有目标）；`inspect_backup` 在临时目录校验 ZIP 路径安全/重复名/清单 1 MiB 上限/版本/条目集合与大小/SHA-256/PDF 数量，再检查 SQLite 完整性与当前必需表；`restore_backup` 支持 dry-run、默认拒绝覆盖、显式覆盖前生成 `<db>.rollback.zip` 并原子切换数据库（含 `-wal`/`-shm`）与 PDF 目录，安装失败恢复原文件/目录并返回安全回滚提示。
- `dailypaper-paths` 在 OS app-data 原子保存私有 `data-location.json`，首次启动记录解析出的默认目录，后续启动优先读取该位置，并允许显式环境变量覆盖；提供 `PathConfig`/`PathsDescription` 与原子 `read_path_config`/`write_path_config`，`RuntimePaths` 从初始输入解析并在显式切换后更新，同时描述数据目录/数据库/PDF 路径来源（环境变量/配置/默认）。
- `dailypaper-api` 是前端 IPC 薄适配层：Tauri 启动时打开解析出的数据库并经 `get_bootstrap` 提供与现有前端一致的数据形状，另有 `get_runtime_info`、`open_external_url`（校验后调用 runtime 的 `ExternalUrl` 打开系统默认浏览器，仅接受无凭据 HTTP(S)）、`inspect_legacy_data`、`import_legacy_data`（进度通过 `legacy-import-progress` 事件发送），以及采集 commands：`get_collector_status`、`get_collector_schedule`、`update_collector_schedule`、`trigger_collect`、`get_collector_journals`、`save_collector_journals`、`get_collector_history`，以及 AI commands：`get_ai_features`、`save_ai_features`、`get_ai_settings`、`save_ai_settings`、`get_ai_providers`、`create_ai_provider`、`update_ai_provider`、`delete_ai_provider`、`set_default_ai_provider`、`test_ai_provider`、`translate_paper`（翻译命令使用按论文/字段的异步锁、功能开关门控与缓存）、`interpret_paper`（全文方法/贡献解读，按论文/字段异步锁、功能门控、缓存读取、FullTextService 全文加载与 rig 生成后写缓存）、`get_recommendation_profile`/`save_recommendation_profile`（读取/保存推荐偏好；启用 AI 时校验功能开关、非空输入与活动 provider，调用推荐偏好 AI 任务并写入派生字段，失败安全回退并记录 `aiError`）；评分与档案 commands：`save_feedback`（`rating: null`/0 取消，校验论文与 1–5）、`save_feedback_bulk`、`reset_feedback`、`list_feedback_archives`、`archive_feedback`（可选 label 空白折叠/80 字符上限、空评分拒绝）、`restore_feedback_archive`（恢复前若当前不同评分非空自动创建 `auto` 归档）、`delete_feedback_archive`；收藏 commands：`set_favorite`（默认文件夹“待精读”）、`save_favorite_note`（仅已收藏、去首尾空白、10000 字符上限）、`list_favorites`（返回 Rust SQLite 全量收藏记录，供桌面端覆盖兼容 HTTP 页面响应中的旧收藏状态）、`get_favorites_page`（`Storage::favorites_page` 分页读模型：按 `created_at DESC, paper_id ASC` 取收藏、校验 page/pageSize 1–100、过滤 1 档隐藏与 `showHidden` 计数/总数、返回当前页 items/ratings/ratingsLabels/favorites 并由 `PdfService::local_pdfs_state` 合并且仅保留当前页存在文件的 `localPdfs`；不返回 recommendation 字段）；存储读取 commands：`get_keywords`（规范化关键词聚合计数按数量/名称排序）与 `export_favorites_markdown`（论文/洞察字段、收藏、评分生成与 Python 一致的中文 Markdown 导出）；以及 PDF commands：`get_pdf_settings`、`save_pdf_settings`、`download_paper_pdf`、`find_favorite_pdf`、`read_local_pdf`（raw `ArrayBuffer` 字节响应）、`list_local_pdfs`（从 `PdfService::local_pdfs_state` 返回 SQLite 中 ready 且文件存在非空的本地 PDF map）、`list_annotations`、`create_annotation`（要求已校验本地 PDF）、`update_annotation`、`delete_annotation`；以及首次引导 commands：`get_setup_status`、`change_setup_data_dir`（仅空库/无用户数据时校验目标、初始化目标库与配置、复制期刊选择、写入目标/活动 `paths.json` 与位置记录、热切换 storage/PDF/运行时路径并重载采集配置，失败在切换前拒绝）、`complete_onboarding`；路径 commands：`get_local_paths`、`migrate_data_dir`（采集运行中/迁移中/校验失败拒绝，后台任务调用 storage 迁移并更新 `DataMigrationState` 进度，成功后热切换 storage、PDF 目录、运行时路径、位置记录并重载采集配置）、`get_path_migration_status`（轮询进度/结果/错误）；采集触发在迁移中返回安全错误。
- `dailypaper-ai` 负责 AI 能力：提供 provider 类型/URL/字段校验、Key 掩码、安全错误分类、推荐偏好 JSON 解析，以及基于 `rig` 的 OpenAI-compatible（Responses API）/Anthropic/Gemini 文本调用（`AiProviderConfig` 的 Debug 与错误均不泄露 API Key）。`translate_abstract`、`generate_insight`（`InsightField::Method`/`Contribution`）与 `analyze_recommendation_profile` 保留现有提示词、温度、输入前置校验与安全错误分类，离线 mock Responses 覆盖成功/401/连接失败；翻译、全文方法/贡献解读与推荐偏好 AI 扩展已通过 `translate_paper`/`interpret_paper`/`save_recommendation_profile` 与 storage 缓存接入 IPC；推荐评分/页面接口仍由 Python 兼容路径提供。
- `dailypaper-runtime` 还提供 `ExternalUrl::parse` 无凭据 HTTP(S) 外链校验与 `open_external_url`（`open` crate detached 启动系统默认浏览器，失败映射安全错误）及离线测试。`dailypaper-pdf` 负责 PDF 能力：提供开放获取 URL 安全策略（http/https、拒绝凭据与本地/私网地址）、稳定文件名/路径校验、`%PDF-` 校验、流式 `reqwest` 下载（12 秒超时、最多 3 次重定向且校验目标、Content-Type 校验、无固定大小上限、同目录临时文件 + fsync + 原子替换、失败不改动已有文件、POSIX `0600`）与 `pdf4rag` 单进程全文 Markdown 解析（`num_workers=1` 避免宿主未接入 `--worker` 时派生子进程，`llm=None`/`image_summary=false` 纯本地；内嵌 PDFium 增加打包体积）。已实现 OpenAlex/Unpaywall 开放获取查找（404 视为非 OA、网络/HTTP 失败映射安全不可用文案）、`PdfService` 每论文异步锁、幂等下载与失败保留已有 PDF、收藏夹查找结果缓存与按自动下载开关尽力下载、URL 覆盖校验，以及已校验本地 PDF 路径与字节读取（`%PDF-` 校验、缺失/损坏安全错误）；Tauri 启动创建并管理 `Arc<PdfService>` 与 `Arc<FullTextService>`，PDF/标注 IPC 已接入前端 Tauri 服务与查看器。`FullTextService` 按本地 PDF → 开放获取 PDF → Europe PMC JATS XML 顺序加载全文（不回落摘要）：本地/开放获取 PDF 以 `pdf4rag` 解析到 `fulltext-cache` 同父目录 staging 后原子发布 `<sha1 前 24 位>/{<pdf-stem>.md,extracted_assets/*,meta.json}`，读取时校验 schema/parser 版本、PDF 大小与 mtime ns、Markdown 文件名/长度、每张图片安全相对路径与实际存在且非空；解析失败/过短不发布缓存，缓存重建按论文串行化。开放获取链接先查 `Paper.pdfUrl/oaUrl/pdfCheckedAt` 缓存，否则经 OpenAlex/Unpaywall 查询并按开关/显式链路下载；Europe PMC 通过 DOI 搜索取安全 `PMC\d+` PMCID 再抓取 `fullTextXML` 并用 `roxmltree` 仅提取 `<body>` 块级文本（忽略 abstract/back）。
- `dailypaper-collector` 负责公开来源采集：配置解析（`CollectorConfig`，含期刊分组/ISSN/标签规则/来源开关与超时重试限速）、采集模型、DOI/标题/日期/摘要/标签规范化去重、`CollectedPaper -> PaperSourceRecord` 映射、基于异步 `reqwest` 的 `HttpFetcher`（限速、408/425/429/5xx 与网络错误重试、POST 表单 GET 回退）以及 `EuropePmcProvider`/`PubMedProvider`（Europe PMC JSON、PubMed ESearch/EFetch XML、`roxmltree` 解析、Europe PMC 长 ISSN 查询分批并发、作者/ISSN/来源 URL/PMID/PMCID 等元信息保留）。`config_store`/`state` 通过 storage 私有文件加载 bundled 默认或用户 `config/collector.json`、保存调度时间并管理 `collector-state.json`、`collector-journals.json` 与 `collector/latest.json` 暂存；`progress` 提供线程安全总体/来源进度快照；`scheduler` 按 Asia/Shanghai 多时间点计算下一运行与到期槽位，`CollectorManager` 提供单任务锁、异步手动/定时触发、状态摘要（含最近报告/错误/进度）与调度更新（`spawn_scheduler` 每 30 秒检查一次），提供 `journals`/`save_journals` 期刊筛选校验与 `history` 运行历史；Tauri 启动时以 storage 创建 `Arc<CollectorManager>` 并启动调度轮询。`service` 提供 `collect`/`collect_with_progress` 编排：解析采集窗口（参数/`latestRun`/北京时间今日与 `windowDays`）、按启用或指定来源并发调用（单来源失败隔离）、合并数据库去重键与已见键做跨来源去重、dry-run 不写库、`apply` 时将批次经 storage 事务写入并返回与 Python 对齐的 `RunReport` 摘要字段；状态/暂存文件、进度快照与手动/定时调度均已接入，采集 IPC 已迁移到 Tauri。

desktop shell 只装配状态并注册 `dailypaper-api` 命令；所有 IPC commands 均为异步函数，运行在 Tauri 异步运行时而非 WebView UI 主线程，CPU/大文件解析（如 `pdf4rag` 全文解析）和后台迁移/采集调度使用 `spawn_blocking` 或独立异步任务，避免阻塞 UI；桌面后端初始化（打开 SQLite、加载配置与状态装配）在 `tauri::async_runtime::spawn` 中完成后通过 `run_on_main_thread` 延迟创建主窗口，主线程不执行 `block_on`/数据库初始化。业务 API 仍按功能迁移，避免把业务库堆在 Tauri shell。

## 共同约束

- **API-only**：`src/dailypaper/api.py` 只提供 `/api/*`；不得托管 HTML、静态资源或生成前端外壳，也不要把前端构建产物塞回后端绕过分离架构。
- **开发代理与 CORS**：前端开发时通过 Vite 代理访问 `/api`；后端为本地 Vite 来源配置 CORS。
- **依赖管理**：Python 依赖使用 `uv`；依赖变更需同步 `pyproject.toml` 与 `uv.lock`，并运行 `uv sync --locked`。
- **数据访问**：所有数据库读写通过 `db.py` 中的 SQLAlchemy 2 ORM 模型和 session 辅助函数；禁止拼接 SQL 字符串。模型与存储细节见 [data.md](data.md)。
- **请求/错误约定**：API 输入由 Pydantic 模型校验；错误返回安全的用户可读信息，不泄露 provider 原始异常、API Key、请求头或带凭据 URL。成功响应通常包含 `ok: true` 及所需状态字段。
- **状态端点与页面级数据**：`GET /api/health` 只做数据库计数摘要；`GET /api/data` 只返回轻量 bootstrap（`meta`、`journals`、`runs`、`summary`、`aiConfigured`、`aiFeatures`、`db`、`signature`），不包含 `papers`、完整 `recommendation.scores`、`dailyRecommendations` 或全部 `favorites`。页面数据由 `page_data.py` 按当前视图提供：`GET /api/pool`（完整论文池：日期/搜索/关键词聚合/期刊/排序/分页；不排除 `poolOnly` 或 1 档论文，默认按发表时间新→旧）、`GET /api/keywords`（规范化关键词聚合计数）、`GET /api/recommendations`（日期列表、快照与分组、当前页）、`GET /api/favorites/page`、`GET /api/preferences`（仅统计/标签/偏好/档案/隐藏数量/`aiConfigured`）。旧 `/api/archive` 兼容路由已移除；论文池按天口径与排序规则由 `paper_pool.py` 统一提供，供 `page_data.py`、`store.py` 每日推荐候选与状态共用。
- **分页与裁剪约定**：页面接口查询参数 `page` 从 1 开始，`pageSize` 为 1–100 的整数；非法值返回 400 安全错误。响应只加载当前页论文及对应当前页的 `ratings`、`recommendation.scores`、`favorites`、`localPdfs`（以及 `ratingsLabels`），推荐页分组内容只在 `sections` 返回一次，不重复返回 `items`。`store.py` 的评分、收藏、笔记、PDF 缓存、摘要翻译、每日推荐 ensure/rebuild、归档/恢复/删除等变更函数只返回瘦身结果（不再提供 `full_state` 完整状态分支），API 与 CLI 按需读取；完整状态仅由内部 `get_state` 供 CLI 状态与测试使用。旧 `/api/preferences/export`、`/api/feedback/clear` 重复/废弃入口已移除，评分重置统一使用 `/api/feedback/reset`。`/api/collection-hints` 只读取论文/评分/偏好计算提示；`/api/translate` 只读取目标论文摘要字段。
- **AI 功能开关**：`AppSetting` 键 `ai_features` 持久化 JSON `{translation, insights, recommendation}`（缺省全为 `true`，非法/损坏值回落默认）。`GET/POST /api/ai/features` 读取与部分更新开关（拒绝未知字段/非布尔值）；开关加入 bootstrap、`/api/preferences` 与状态签名。关闭时 `/api/translate`、`/api/interpret` 与启用 AI 的 `/api/recommendation/profile` 返回安全 400 且不调用模型/全文获取；推荐计算通过 `effective_profile` 忽略 AI 扩展词，保留用户关键词与描述走本地匹配。
- **隐私**：API Key 只保存在本地 SQLite 的 provider/setting 表中；公开响应只返回掩码提示或 `configured` 布尔值。私有数据库、PDF、日志、备份不得作为测试夹具提交。

## 模块职责

| 模块 | 职责 |
| --- | --- |
| `config.py` | 项目路径、默认值、CORS 与应用常量 |
| `paths.py` | 数据目录、数据库/PDF 路径解析和本地路径配置；所有模块共享的唯一路径入口 |
| `db.py` | ORM 模型（含 `PdfAnnotation`）、引擎/session 生命周期、首次启动 schema/默认元数据初始化与规范化关键词回填/同步 |
| `store.py` | 应用状态、每日推荐快照/重建、评分归档、推荐偏好、AI 功能开关、评分、收藏与设置操作；变更函数只返回瘦身结果，读取 session 状态辅助函数供页面数据复用 |
| `annotations.py` | 本地 PDF 标注与备注 CRUD：校验论文存在、本地 PDF 就绪（创建时）、单页/跨页 `pages` 或旧 `pageIndex/quads` 的 quads/页码/颜色/kind/文本长度与总页数/总 quads 上限，兼容旧单页 `quads_json` 并返回 API 标注模型；数据仅存 SQLite，不改写原 PDF |
| `paper_pool.py` | 论文池领域规则：按 `collectedDate`（回落 `runDate`）的统一按天口径、日期列表/分组与全部排序键（发表时间/采集时间/兴趣/收录顺序/期刊） |
| `page_data.py` | 轻量 bootstrap、健康摘要、服务端筛选/关键词聚合/排序/分页的完整论文池、`/api/keywords` 聚合计数与每日推荐/收藏夹数据、紧凑偏好页数据与收藏 Markdown 导出 |
| `onboarding.py` | 首次启动引导状态、空库数据目录切换与完成标记 |
| `recommend.py` | 多信号可解释推荐、探索/多样性重排与采集提示词 |
| `api.py` | FastAPI 路由注册、输入校验、异常处理、后台任务与采集器生命周期 |
| `ai.py` | 按需摘要翻译、基于论文全文的方法/贡献解读、可选 AI 推荐偏好扩展；所有 AI 输出的安全错误分类 |
| `aiproviders.py` | 本地 AI provider CRUD、默认 provider 选择、API Key 掩码与旧配置迁移 |
| `fulltext.py` | 按需获取并提取论文全文：通过 guttersnipe Python API 解析本地/开放获取 PDF 并把 Markdown 与图片缓存到数据目录，辅以 Europe PMC JATS XML；不可得时抛出安全全文错误，不回落摘要 |
| `pdf.py`, `pdfstore.py` | 开放获取 PDF 查找、下载校验（无固定大小上限）、本地文件元数据与受控文件读取 |
| `backup.py` | SQLite 在线快照、PDF 校验归档、备份检查与带回滚的恢复 |
| `migration.py` | 显式数据库/PDF/数据目录迁移、校验、回滚与进度回调 |
| `collector/config.py` | 公开采集默认配置、首次复制到本地数据目录、多时间点调度配置 |
| `collector/normalize.py` | DOI/标题/日期归一化与稳定去重键 |
| `collector/http.py` | 线程安全限速共享 HTTP 客户端、表单 POST 与瞬时错误重试 |
| `collector/providers.py` | Europe PMC（长查询按 ISSN 分批）与 PubMed（POST 表单、GET 回退）适配器 |
| `collector/state.py` | 本地采集运行状态、已选期刊与候选临时报告 |
| `collector/fileio.py` | collector 配置与状态共用的同目录临时文件原子 JSON 写入工具 |
| `collector/service.py` | 并行采集编排、去重与事务写入论文/期刊/运行记录 |
| `collector/progress.py` | 线程安全的整体/来源进度快照 |
| `collector/scheduler.py` | 多时间点定时调度（Asia/Shanghai）、手动触发锁与状态/错误上报 |
| `collector/models.py` | 采集层数据模型 |
| `cli.py` | `serve`、`collect`、`migrate`、`backup`、`backup-check`、`restore`、`status`、`hints` 等命令入口 |

## 功能与接口文档

API 按功能记录在对应功能文档中：

| 功能 | 文档 | 主要路由 |
| --- | --- | --- |
| 状态引导与页面数据 | [frontend.md](frontend.md)、[verification.md](../workflows/verification.md) | `/api/health`、`/api/data`、`/api/pool`（含 `keyword`）、`/api/keywords`、`/api/recommendations`、`/api/preferences` |
| 推荐、评分、归档、自定义偏好 | [recommendations.md](../features/recommendations.md) | `/api/recommendations`、`/api/preferences`、`/api/daily-recommendations/*`、`/api/recommendation/profile`、`/api/feedback/*`、`/api/collection-hints` |
| 论文卡片、论文池、翻译、AI 解读、收藏、PDF 阅读与标注 | [paper-reading.md](../features/paper-reading.md) | `/api/pool`、`/api/keywords`、`/api/translate`、`/api/interpret`、`/api/favorites/*`（含 `/page`、`/export`）、`/api/pdf/settings`、`/api/papers/*/pdf*`、`/api/papers/*/annotations*` |
| 采集、期刊与调度 | [collection.md](../features/collection.md) | `/api/collect/*` |
| 首次引导、设置与在线迁移 | [onboarding-settings.md](../features/onboarding-settings.md) | `/api/setup/*`、`/api/ai/*`（含 `/api/ai/features`）、`/api/paths*` |
| 备份与显式迁移（CLI） | [data-management.md](../features/data-management.md) | CLI |

## 运行与验证

启动、测试和浏览器验证要求见 [verification.md](../workflows/verification.md)。
