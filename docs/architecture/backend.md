# 后端架构（Rust workspace）

后端全部为 Rust，位于 `src-tauri/`。所有成员与第三方依赖版本/特性集中声明在 `src-tauri/Cargo.toml` 的 `[workspace.dependencies]`，成员 `Cargo.toml` 只通过 `workspace = true` 引用。直接依赖使用最新稳定版本，不使用 rc/pre-release。Rust 集成测试统一放在各 crate 的 `tests/` 目录，按模块拆分为独立文件，共享支持放在 `tests/support/mod.rs`。

## Crates 与职责

- `dailypaper-core`：共享错误与核心领域类型；`config.rs` 提供应用配置中心 `AppConfig`（general/appearance/collector）、默认值、范围校验与线程安全 `ConfigCenter`。
- `dailypaper-runtime`：`RuntimeService` 初始化 data/log 目录、tracing 与 `RuntimeInfo`；`ExternalUrl::parse` 仅接受无凭据 HTTP(S) URL（拒绝控制字符、超长与凭据）；`open_external_url` 使用 `open` detached 启动系统默认浏览器。
- `dailypaper-paths`：`RuntimePaths` 按资源级优先级解析数据/数据库/PDF/配置路径；`DataDirectoryStore` 在 OS app-data 读写私有 `data-location.json`；`PathConfig`/`PathsDescription` 读写 `paths.json`；显式切换后可刷新当前路径。
- `dailypaper-storage`：全部本地数据管理，使用 SQLx/SQLite：
  - `lib.rs`：`Storage` 共享热切换状态、migrations、完整性检查、健康摘要、轻量 `bootstrap`（元数据、期刊分组、运行摘要、计数、AI 配置/开关与签名）；`open_with_data_dir`/`swap_to`。
  - `sql.rs` / `fs_util.rs`：内部共享辅助——SQLite UTC 时间与论文存在性检查，数据库 sidecar 判断、`VACUUM INTO` 快照与文件辅助，供迁移与各数据模块复用。
  - `papers.rs`：论文读模型（camelCase 序列化、洞察/PDF 缓存字段）、关键词查询与聚合计数。
  - `collection/mod.rs`：`apply_collection_batch` 事务写入 run/期刊/论文/关键词/来源元信息/meta；关键词 NFKC + 空白折叠 + 小写规范化。
  - `daily.rs`：每日推荐快照列表、幂等插入与替换。
  - `favorites.rs` / `favorites_page.rs`：收藏切换、笔记、Markdown 导出与收藏页服务端分页/隐藏过滤/标签；取消收藏或重新收藏时清理收藏 PDF 尝试记录，`is_favorite` 供后台任务确认收藏状态。
  - `0003_favorite_pdf_attempts.sql` + `pdf_records.rs`：持久化收藏 PDF 自动尝试次数、最后错误与时间；`FAVORITE_PDF_MAX_AUTO_ATTEMPTS = 3`，支持仅更新错误不增加自动次数的 `record_favorite_pdf_attempt_failure(paper_id, count_as_auto_attempt, error)`、状态查询/列表与成功清理。
  - `feedback.rs`：评分保存与评分档案归档/恢复（启用前自动归档）/删除。
  - `recommendation_profile.rs`：推荐偏好关键词/描述校验；AI 扩展关键词/摘要/模型/时间/错误读写；旧/损坏 JSON 容错。
  - `ai/providers.rs`, `ai/records.rs`：AI provider CRUD/默认切换/legacy Key 迁移与同步/掩码/脱敏、AI 功能开关部分更新、摘要翻译与解读缓存。
  - `pdf_records.rs`, `annotations.rs`：PDF 自动下载开关、开放获取链接缓存、本地 PDF 记录、收藏 PDF 尝试状态、标注 page-space quads CRUD（兼容旧单页和跨页 version 2）。
  - `library.rs` + `0004_library.sql`/`0005_library_membership.sql`/`0006_paper_aliases.sql`/`0007_library_trash.sql`：Library 成员表、分组/标签/附件 CRUD、标签重命名、回收站软删除/恢复/列表、`upsert_library_paper`（DOI 去重、无 DOI 合成 `local:`、补全作者/关键词来源）、`refresh_library_paper_metadata`、`library_page` 仅查询库成员并支持多字段双向排序/筛选/分页读模型。
  - `onboarding.rs`, `migration.rs`, `private_files.rs`：引导元数据、显式数据目录迁移（`VACUUM INTO` 快照、表计数/PDF SHA-1/配置校验、暂存安装与失败清理）与受控私有文件原子读写（拒绝绝对路径/`..`/反斜杠/符号链接，0600/0700 权限）。
  - `paper_sources/mod.rs`：每篇论文的来源元信息读写与列表查询。
- `dailypaper-recommend`：
  - `profile.rs`：偏好关键词清理与 `IntentProfile::from_storage`（推荐 AI 功能关闭时清除 AI 扩展词，仅保留本地关键词/描述）。
  - `engine/{mod,features,ranking}.rs`：`RecommendationModel` 可解释本地推荐。`features.rs` 负责中英文特征与信号提取（标题/标签/未生成解读的方法与贡献/摘要/期刊），`ranking.rs` 负责评分反馈加权内容与标签、期刊偏好、意图关键词/描述匹配、新鲜度、探索多样性及前 60 候选重排，输出每篇 `score`、`match`、`tone`、`signal`、维度百分比与理由、正/负评分来源、统计与标签偏好。
  - `pool.rs`：`pool_day`/`papers_for_day`/`list_days`/`group_ids_by_day`、查询解析（引号短语）、论文全文匹配与 `published`/`published_asc`/`collected`/`interest`/`curated`/`journal` 排序；兴趣排序档位为 5 > 4 > 未评分(3.5) > 3 > 2 > 1，未评分仅在 `hasSignal` 时按推荐分排序。
  - `pages/{mod,pool,recommendations,preferences,daily}.rs`：`get_pool_page`、`get_recommendations_page`、`get_preferences`、`ensure_daily_recommendation`、`rebuild_daily_recommendation` 读模型与输入校验（日期 `YYYY-MM-DD`、`page >= 1`、`pageSize` 1–100、查询长度上限）；页面响应只带当前页评分/分数/收藏/本地 PDF。
- `dailypaper-net`：共享网络层。`ProxySettings` 按环境变量优先，其次平台系统设置（Windows 注册表 `ProxyEnable`/`ProxyServer`/`ProxyOverride`，macOS `scutil --proxy` 含 `ExceptionsList`，Linux GNOME `gsettings` `manual` 模式）检测 HTTP/HTTPS/ALL 代理与 `NO_PROXY`，自动合并 `localhost,127.0.0.1,::1` 绕过、支持凭据/SOCKS；`SharedClient` 按检测结果缓存 `reqwest::Client`，设置变化时重建；`current_proxy_settings` 带 2 秒 TTL，应用启动时同时运行 2 秒后台 watcher；日志不输出代理 URL 凭据。
- `dailypaper-collector`：配置解析与内嵌 `config/collector.json`、storage 私有文件配置/状态/暂存/期刊选择（启动时确保写入并按 `version` 迁移补齐新默认来源）、模型与规范化/去重、经 `SharedClient` 自动跟随代理的 `reqwest` 重试/限速客户端（限速器在锁内仅预留下一时间槽、锁外等待，避免持锁阻塞并发请求）、Europe PMC/PubMed/bioRxiv provider（共用 16 并发 worker 上限：Europe PMC 分页与长查询分批并发、PubMed esearch/EFetch 分批并发与 `spawn_blocking` XML 解析并允许 DTD、bioRxiv details API 30 条分页并发抓取与本地关键词/版本筛选、固定 `bioRxiv` 预印本期刊与 `extended` 分组，均通过共享 `SourceProgressReporter`/`Arc<CollectionProgress>` 上报页/批级进度）、窗口解析/多线程并发编排（`JoinSet` 为每个启用来源创建独立 HTTP 客户端/限流器并发执行）/dry-run/事务入库、线程安全 `CollectionProgress`/`ProgressListener`/`collector-progress` 事件常量、`CollectorManager` 监听器绑定与调度。Tauri 壳层在初始化时注册 listener，经 `Emitter::emit("collector-progress", snapshot)` 向前端实时推送并在运行结束后发送最终快照。
- `dailypaper-ai`：provider 类型/URL/字段校验、Key 掩码与 Debug 脱敏、安全错误分类、推荐偏好 JSON 解析；基于 `rig` 的翻译、全文解读与推荐偏好扩展。自定义 `DynamicReqwestClient` 每次请求从 `SharedClient` 取当前代理客户端，代理切换后立即生效；OpenAI-compatible 的 `opencode.ai`（含子域）base URL 通过中间件注入 `x-opencode-session: dailypaper` 并走 Responses 端点。
- `dailypaper-pdf`：开放获取 URL 策略、文件命名/路径校验、`%PDF-` 与流式下载（`SharedClient` 动态代理）、OpenAlex/Unpaywall 查找（共享动态代理客户端）、bioRxiv（`.full.pdf`，优先来源 `source_url` 版本路径并保留版本号/最新回退）与 Nature（`10.1038/*` → `nature.com/articles/{suffix}.pdf`）固定来源候选链；`PdfService` 并发锁/幂等下载/兼容旧查找缓存与自动下载、新增 `auto_fetch_favorite_pdf_with_endpoints`（自动最多 3 次、2 秒重试间隔、进度回调、取消与取消收藏检查）、`retry_favorite_pdf_with_endpoints`（强制完整刷新候选并下载，失败保留手动逐次重试状态）、本地 PDF 缓存与字节读取；`FullTextService` 本地/开放获取 PDF 的 `pdf_oxide` 解析与 Europe PMC JATS 回退（动态代理）；`metadata.rs` 用纯 Rust `pdf_oxide` 合并 Info 与 XMP 读取 PDF 文档元信息（标题/作者/主题/关键词/创建与修改时间/页数/文件大小及 `prism:doi`/`pdfx:doi`/`crossmark:DOI`/`dc:identifier`/自定义 `/doi` DOI），`PdfService::pdf_file_metadata` 经 `spawn_blocking` 提供本地 PDF 元信息读取；`paper_metadata.rs` 通过 `SharedClient` 动态代理调用 Crossref（可注入 `CrossrefEndpoints` 测试）提供 DOI/检索词元信息查询、`extract_doi` 文本 DOI 提取与安全错误映射。
- `dailypaper-api`：薄 Tauri commands，按模块拆分为 `runtime.rs`、`storage.rs`、`pages.rs`、`favorite_pdf.rs`、`favorites.rs`、`feedback.rs`、`recommendation.rs`、`pdf.rs`、`pdf_window.rs`、`library.rs`、`collector.rs`、`ai.rs`、`setup.rs`、`paths.rs`，共享 `validation.rs` 做论文/标注 ID 清理；错误统一转为安全的用户可读字符串。`favorite_pdf.rs` 管理 `FavoritePdfJobs`（任务去重、取消 token、自动重试状态机），`set_favorite(true)` 在自动下载开启、无本地 PDF 且未耗尽 3 次时启动后台任务并返回 `pdfAutoStarted`，取消收藏取消任务；任务进度经 `favorite-pdf-progress` Tauri 事件推送；`resume_favorite_pdf_downloads` 在启动后恢复未完成收藏任务；`get_favorites_page` 返回每一页的 `pdfStates`，`find_favorite_pdf` 改为执行完整手动重试。`pdf.rs` 新增 `get_pdf_metadata(paper_id)` 返回文件名称/大小/页数与 PDFium 文档元信息；`pdf_window.rs` 提供 `open_pdf_window`（校验论文 ID/标题，构造携带页面/缩放/备注面板/标注/标题/阅读锚点的 `index.html#/pdf-window?...` 路由，用唯一 `pdf-*` label 与无原生边框 `WebviewWindowBuilder` 创建独立窗口）与 `restore_pdf_window`（校验主窗口存在，通过 `pdf-restore-to-main` 事件传递实时 `PdfWindowViewState`，并还原/聚焦主窗口）；路由与标题纯函数由 `tests/pdf_window.rs` 离线测试覆盖。`src-tauri/capabilities/pdf-window.json` 以 `pdf-*` glob 为独立窗口授予自绘标题栏拖动/最小化/最大化还原/关闭/销毁、全屏与焦点权限；主窗口 `default.json` 增加全屏权限。

## 通用约定

- 网络 I/O 使用 async `reqwest`，所有客户端经 `dailypaper-net::SharedClient` / `ProxySettings::apply` 跟随动态代理（Tauri updater 插件自身也读取系统代理）；CPU 密集任务（如 PDF 解析/并行处理）与异步 I/O 分工明确，不阻塞 UI 主线程；Tauri commands 全部为 async，初始化在 `tauri::async_runtime::spawn` 中完成后再经主线程创建窗口（启动时刷新代理并启动后台 watcher）。
- SQLite 数据以 storage API 为唯一来源；不删除或重建既有数据库，schema 只做增量 migrations；迁移失败保持原库/原目标。
- 私有文件路径由数据目录解析并校验；不写绝对路径到数据库/响应；不向日志、URL 或错误输出 API Key、笔记、全文等私有内容。
- 前端不直接调用 `@tauri-apps/api` 散布到页面/组件；`src/services/desktop.ts` 封装 IPC，页面经 Pinia stores 与 services 交互。
- Tauri 壳层注册 `tauri-plugin-updater` 与 `tauri-plugin-process`，创建主窗口/引导窗口与 `pdf_window.rs` 创建独立 PDF 窗口时统一 `.devtools(cfg!(debug_assertions))`（release 关闭 WebView 检查器）；`src-tauri/tauri.conf.json` 启用 `bundle.createUpdaterArtifacts`、macOS ad-hoc 签名（`bundle.macOS.signingIdentity: "-"`）与 `plugins.updater`（公钥 + GitHub Release `latest.json` 端点），主窗口 `capabilities/default.json` 授予 `updater:default` 与 `process:default`；发布 CI 通过 `TAURI_SIGNING_PRIVATE_KEY` 为 Linux AppImage、Windows NSIS 与 macOS `.app.tar.gz` 生成更新签名及 `latest.json`。
- 添加/修改后端行为时同步更新对应 crate `tests/` 的离线测试（临时数据库、合成论文、mock HTTP）。


## DP-031 后端补充

- `dailypaper-api/src/config.rs`：`load_app_config` 读取私有 `config/app.json`（缺失/损坏回退默认并校验），IPC `get_app_config`/`save_app_config` 使用 `ConfigCenter`，保存前调用 `CollectorManager::apply_preferences` 同步采集并发/单来源篇数/来源开关并持久化 `config/collector.json`。
- `dailypaper-collector`：`CollectorConfig.concurrency` 默认 16（1–32），`providers` 三个来源用配置并发替代固定常量；`config_store::save_collector_preferences_config` 仅更新并发/上限/来源 enabled 并保留其余用户字段。
- Tauri 壳 `src-tauri/src/lib.rs`：注册 `tauri-plugin-dialog` 与 `tauri-plugin-autostart`（LaunchAgent）；启用 `tauri` `tray-icon`/`image-png` 特性并实现 `TrayController`（动态创建/销毁托盘、显示主窗口/退出菜单与左键显示）及 `set_minimize_to_tray` 命令；启动时将配置中心 collector 偏好应用到采集配置。`capabilities/default.json` 增加 `core:window:allow-hide`、`dialog:allow-open`、`autostart:default`；`Cargo.toml` workspace 集中声明 `tauri-plugin-dialog`/`tauri-plugin-autostart` 与 tauri 托盘特性。
- 测试：`dailypaper-core` 单元测试覆盖默认配置、非法值/未知来源清理、失败不覆盖旧快照；采集测试补齐 `concurrency` 字段，全 workspace 测试与 clippy 通过。

## DP-031 追加：独立引导窗口与论文池发表日期过滤

- **论文池日期聚合**：`dailypaper-recommend::pages::pool` 新增 `get_pool_page_with_published(..., published: &str)` 与响应字段 `published`，`clean_optional_str` 校验长度不超过 32 后按 `paper.published.trim() == published` 精确过滤；旧 `get_pool_page` 以空日期调用新函数保持兼容。`dailypaper-api::pages::get_pool_page` 增加可选 `published` 参数并转发；`tests/pool_page.rs` 新增 `filters_by_exact_published_date` 覆盖。
- **独立引导窗口**：`tauri.conf.json` 增加 `label: onboarding` 配置（816×540 固定、居中、无边框、无阴影、不可最大化），主窗口也显式声明 `label: main` 且 `shadow: false`；`pdf_window.rs` 创建 PDF 窗口时 `.shadow(false)`。Tauri 壳启动时 `should_open_onboarding` 根据引导元数据与空库判断创建 `onboarding` 或 `main`；新增 IPC `finish_onboarding_window`（重载并显示主窗口、关闭引导窗口）与 `open_onboarding_window`（设置页重放引导，隐藏主窗口）；`on_window_event` 在引导窗口销毁时恢复主窗口。`capabilities/default.json` 窗口列表加入 `onboarding`。
- **窗口兼容**：`src-tauri/src/main.rs` 在 WSL/WSLg 且未显式设置 `GDK_BACKEND` 时默认使用 `x11` 以便窗口精确居中；`lib.rs::create_window` 在 Linux Wayland 下为无边框 onboarding 窗口补偿 GTK CSD 边距（52px），确保可见内容区仍为配置尺寸。

## DP-033：采集时间范围与已知论文跳过

- `dailypaper-collector::service` 新增 `CollectRange`（`days` 或 `since`/`until`）、`ResolvedCollectRange` 与 `MAX_COLLECT_RANGE_DAYS = 3650`：`days` 表示含 Asia/Shanghai 今日的最近 N 天（`since = today - (days - 1)`），自定义起止日期校验 ISO 日期合法性、先后顺序与最大跨度；混用天数与日期、只填一端、`days = 0` 或超出范围均返回 `CollectError::InvalidRange`。`CollectorManager::trigger_with_range` 在启动任务前同步校验并解析范围，经 `CollectOptions.since/until` 透传至 provider；定时 `tick`/`trigger` 与默认窗口逻辑不变。
- `collect_with_progress` 在启动来源任务前汇总 `collector-state.json`、`seen_keys` 与 `storage.existing_paper_keys()` 的规范化 DOI/标题去重键并传给各 provider；Europe PMC（含分批路径）、PubMed 与 bioRxiv 在候选构建/分页筛选阶段跳过已入库论文，直到凑满 `limit` 个新候选或范围耗尽；PubMed 在首页命中数达到 `limit` 且因已知论文跳过导致候选不足时追加 `retstart` 页（最多 20 页），Europe PMC 最多检索 50 页。`ProviderReport.skipped_known` 计入 `RunReport.deduplicated`，服务层 `deduplicate` 继续处理跨来源/同批重复，存储事务内 `paper_exists` 仍作为最终兜底。
- `dailypaper-api::collector::trigger_collect` 新增可选参数 `range: Option<CollectRange>`，非法范围在启动前返回安全错误并记录到 `TriggerResult`/IPC；`RunReport` 继续记录实际 `since`/`until`，来源报告增加 `skippedKnown`。

## DP-036：Library 存储、Crossref 元信息与附件命令

- **存储层**：`0004_library.sql` 新增 Library 五张表，`0005_library_membership.sql` 新增 `library_papers` 并从文献库导入标记、历史附件/分组/标签关系回填成员；`0006_paper_aliases.sql` 新增 `paper_aliases` 保存旧 DOI/标题别名；`dailypaper-storage/src/library.rs` 实现分组 CRUD/论文分组成员设置、标签大小写不敏感去重/论文标签设置（清理无引用标签）、多 PDF 附件 CRUD（`library_attachments` 与安全 `file_name`）、`normalize_library_doi`、`upsert_library_paper`（确保 run/journal、DOI 去重、local 合成 DOI、作者/关键词来源同步）与 `library_page`（标题/DOI/期刊/摘要/作者/用户标签/关键词搜索，分组/标签过滤，`added/published/title/rating/authors/journal` 及 `_asc`/`_desc` 排序与分页，返回 collections/tags/attachments/userTags/collectionIds/ratings/favorites/volume/issue/pages）。`upsert_source` 将 `volume/issue/pages` 写入 `paper_sources.extra_json`；成员相关新增 `add_library_paper`/`add_library_paper_to_collection`/`library_collection_ids_for_paper`，附件/分组/标签写入自动确保库成员。`collection/mod.rs` 的 `sync_paper_keywords` 提为 `pub(crate)` 供复用。去重能力：`normalize_dedup_doi`/`normalize_title_key`/`is_preprint_identifier`；`upsert_library_paper_with_options` 按 DOI/别名/规范化标题查找已有论文，预印本与期刊版本自动合并时以期刊为准并保留旧别名，`force_new` 拒绝重复 DOI；`update_library_paper_metadata` 替换 PDF 时更新元信息并保留旧别名；`find_library_duplicates` 仅在 `library_papers` 成员中按 DOI/标题/标题相似度（编辑距离 ≥ 0.92）返回带附件/分组的候选与匹配原因。`existing_paper_keys` 标记 `is_preprint`，`existing_alias_keys` 提供别名键。`tests/library.rs` 12 个离线测试覆盖规范化、重复候选、预印本/期刊合并、元信息更新别名、DOI 去重、PDF 合成 DOI、分组、标签、多附件、搜索排序分页与库成员/加入分组/卷期页。
- **Crossref 元信息**：`dailypaper-pdf/src/paper_metadata.rs` 解析 Crossref 响应为 `LibraryPaperMetadata`（标题/作者/期刊/发表日期/卷/期/页码/JATS 清理摘要/URL/主题），404 视为 `found: false`，网络/非 2xx 返回安全错误；`tests/paper_metadata.rs` 使用本地 mock HTTP 覆盖 DOI 解析、未找到、检索词查询与 DOI 提取/错误。
- **IPC 命令**：`dailypaper-api/src/library.rs` 注册 `library_get_page`（附带当前页 `localPdfs`）、分组/标签/论文关系命令、`library_import_pdf`（支持可选 `collectionId`、`decision`、`metadata`/`metadataMatched`；校验 PDF 存在与 `%PDF-` 头；无 `paperId` 时按内嵌元信息/文件名 DOI → Crossref DOI/标题检索，失败回退内嵌元数据；无决策且命中 Library 成员 DOI/标题/相似标题时返回 `needsConfirmation` 与候选；决策 `new`/`addToPaper`/`replaceAttachment` 分别强制新增、追加附件或替换附件并按新元信息更新论文（先落盘新附件、更新元数据、再删除旧附件记录与文件）；复制到 `pdfs/library/<safe_file_name(attachment_id)>` 并登记附件，指定分组时自动归入；核心逻辑位于可测试的 `import_library_pdf_with_service`，`tests/library.rs` 2 个离线集成测试覆盖检测、替换清理/元信息更新/别名、追加附件、强制新增与重复 DOI 拒绝）、`library_add_by_doi`（Crossref 查找、upsert，自动查 OpenAlex/Unpaywall + bioRxiv/Nature 固定候选链下载并登记 `downloaded` 附件；失败保留论文并返回 `downloadError`）、`library_read_attachment`、`library_attachment_metadata`（PDFium 元信息）与 `library_delete_attachment`（删除记录及磁盘文件）、`library_send_paper`（加入库成员或指定分组，若 Library 尚无附件且论文已有本地 PDF 则复制登记为附件并返回 `LibrarySendResponse`）；PDF 导入、DOI 添加与发送到 Library 成功后均经注入式包装自动调用 CrossRef 刷新（`import_library_pdf_with_service_and_lookup`/`library_add_by_doi_with_service_and_lookup`/`library_send_paper_with_service_and_lookup`），用返回元信息完整更新标题/作者/期刊/发表日期/摘要/DOI/链接/关键词/卷期页码，查询失败保留入库数据并继续返回成功；`resolve_pdf_metadata_with_lookup` 优先使用 PDF 提取到的 DOI；`pdf_window.rs` 的 `PdfWindowView` 新增 `attachmentId` 并在路由输出 `pdfAttachment`，`tests/pdf_window.rs` 覆盖附件路由。
- **采集去重升级**：采集服务把仅属于预印本的 DOI/标题键视为可升级键，不阻塞 provider 获取，也不作为最终重复键；期刊版本候选进入写入后，`apply_collection_batch` 通过别名/规范化标题查找已有预印本，更新其标题/期刊/DOI/摘要/标签/链接/来源元数据并记录旧别名；预印本晚到或同版本重复则跳过。`tests/service.rs` 增加预印本被期刊采集升级的离线测试。
- **确认弹窗兼容**：`capabilities/default.json` 保留 `dialog:allow-confirm`/`dialog:allow-message`；`src-tauri/src/lib.rs` 的 `on_window_event` 在主窗口 `CloseRequested` 且托盘启用时 `prevent_close()` 并 `hide()`，配合前端关闭按钮实现关闭时隐藏到托盘（最小化按钮仍最小化到任务栏）。

## DP-037：接口收敛、实现去重与依赖清理

- **无调用接口与死代码**：删除 `dailypaper-api` 中已无前端调用的 legacy 导入/备份模块（`import.rs`、storage `backup.rs`、`legacy_import/`）、`list_local_pdfs` 命令及 `LocalPdfsResponse`、`get_keywords`、`get_recommendation_profile`、`list_favorites`、`list_feedback_archives`、`reset_feedback`、`save_feedback_bulk`、`get_collector_schedule`、`get_collector_history`、`get_ai_settings`、`library_lookup_metadata` 与不再使用的公开类型/函数（`LibraryAttachmentResponse`、`dailypaper_net::refresh_proxy_now`、`dailypaper_ai::empty_output_error`、collector `deduplicate` 包装等）。
- **响应字段收敛**：`SetupStatusResponse` 保留 `ok/first_run/data_dir`；`PathsResponse` 保留 `ok/data_dir`（迁移报告用于内部状态更新）；`PdfMetadataResponse` 删除未消费的 `source_url`/`downloaded_at`；`RecommendationAiStatus` 删除未消费的 `keyword_count`/`summary`；前端 `types/api.ts` 与这些响应保持一致。
- **共享实现**：`dailypaper-storage` 新增 `paper_aliases.rs` 与共享 `PaperLink`（collector `PaperLinkRecord`/`PaperLink` 合并为 storage 类型）；推荐偏好文本规范化统一放在 storage `recommendation_profile.rs` 并由 recommend re-export；文件/目录权限 helper 统一到 `dailypaper-paths`（`set_private_file_permissions`/`set_private_directory_permissions`，PDF crate 新增对 paths 的直接依赖），runtime/storage/API/PDF 删除重复实现；storage 内重复 `paper_exists`/时间 SQL 收敛到 `sql.rs`/`sqlite_utc_now`；PDF `sources.rs` 改用 `dailypaper_storage::normalize_dedup_doi`；API `paths::utc_now` 改用 collector `time::utc_now`。
- **依赖清理**：移除 collector/recommend 未使用的 `unicode-normalization`；recommend 仅测试使用的 `serde_json` 移入 `[dev-dependencies]`；storage 的 `sha2`/`zip` 随备份模块移除，`tempfile` 移入 dev-dependencies；`Cargo.lock` 同步更新。
- **反馈/存档/来源存储**：删除 `set_feedback_many`/`clear_feedback` 与批量/重置辅助、`existing_preprint_paper_keys`、无调用的 `upsert_paper_source`/`find_paper_by_source`/`validate` 与 `write_private_text`；评分档案保留归档/恢复/删除，来源元信息保留实际使用的读写查询。

## DP-038：Library 回收站、标签重命名与 CrossRef 刷新

- **存储层**：新增 `0007_library_trash.sql`（`library_trash` + `deleted_at` 索引）；`delete_library_paper` 校验活跃成员后移入回收站并保留关系/附件文件，`restore_library_paper` 按原 `added_at` 恢复，`purge_library_paper` 校验回收站/非活跃后开启事务删除附件记录、分组/标签关联与无引用标签并返回待删安全文件名（API 层随后删除 PDF 文件），`library_trash` 复用抽取的 Library 关系装配返回 `LibraryTrashItem`（`deletedAt` 排序倒序）；`ensure_library_member` 在论文重新加入时清理回收站；`rename_library_tag` 校验空名/重名/不存在并返回带 `paper_count` 的标签；`library_refresh_target`/`refresh_library_paper_metadata` 仅针对活跃 Library 论文以 `source=crossref` 更新元数据，并修正 `upsert_source` 显式覆盖时清理旧来源 authors/keywords，确保 Crossref 可刷新作者、卷期页码等（空字段保留旧值）。
- **IPC 命令**：`library_delete_paper`、`library_restore_paper`、`library_purge_paper`（可测试 helper `purge_library_paper_with_service`）、`library_get_trash`、`library_rename_tag`、`library_refresh_metadata` 均在 `dailypaper-api/src/library.rs` 定义、`dailypaper-api/src/lib.rs` 导出并在 `src-tauri/src/lib.rs` 注册；`library_refresh_metadata` 通过可注入 `refresh_library_paper_metadata_with_lookup` 实现 DOI 优先、DOI 未找到或缺失时按标题查询 Crossref。
- **测试**：`tests/library.rs` 增加回收站软删除/隐藏/关系保留/排序/恢复原 `added_at`/重读清理/彻底删除关联与孤立标签、标签重命名校验、CrossRef 元数据更新（作者、卷期页码、空字段保留、仅活跃成员）；`dailypaper-api/tests/library.rs` 覆盖 DOI 查询、DOI not found 回退标题、无真实 DOI 仅标题、非活跃/查询失败/未找到错误。

## DP-039：最小化到托盘可靠性与元信息查询回退

- **托盘可用性与失败回滚**：`src-tauri/src/lib.rs` 在 Linux 上先检查会话 DBus（`DBUS_SESSION_BUS_ADDRESS` 或 `$XDG_RUNTIME_DIR/bus`），再通过 DBus `NameHasOwner` 检测 `org.kde.StatusNotifierWatcher`/`org.freedesktop.StatusNotifierWatcher`；无托盘宿主时 `set_minimize_to_tray(true)` 返回错误且不创建托盘。`TrayController::set_enabled` 仅在 `TrayIconBuilder::build` 成功后才将 `enabled` 置真，失败/禁用时回滚为 false，避免 `CloseRequested` 在无托盘时仍拦截关闭并隐藏窗口；`src-tauri/Cargo.toml` 增加 Linux 目标依赖 `dbus`。
- **元信息查询**：`dailypaper-pdf/src/paper_metadata.rs` 参照 Zotero `Crossref REST` 的 Crossref `/works` 查询（DOI 路径与 `query.bibliographic`），默认不发送占位 `mailto`（`research@example.org` 等保留示例邮箱会触发 CrossRef 429）；CrossRef 网络失败/限流/未收录时回退 OpenAlex（DOI 与 `search` 检索，解析作者/期刊/日期/摘要倒排索引/关键词/卷期页码），`MetadataLookup.source` 标注 `Crossref` 或 `OpenAlex`，原安全中文错误提示保持不变。
- **测试**：`tests/paper_metadata.rs` 新增 CrossRef 429/503 回退 OpenAlex DOI/检索、双失败保留主错误与默认端点不携带占位 `mailto` 测试。
