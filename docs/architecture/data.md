# 数据模型、存储与路径

## SQLite 与 ORM

SQLite 数据库是论文与读者状态的唯一运行时来源。当前 Python 后端的数据库读写使用 `db.py` 中的 SQLAlchemy 2 ORM 模型和 session 辅助函数；业务模块使用 ORM 查询/映射实体，禁止拼接 SQL 字符串。Tauri/Rust 迁移中的 `dailypaper-storage` crate 使用 SQLx/SQLite，管理独立版本化的 schema migrations 与稳定存储 API；该 crate 不复用 Python 内部实现。

- SQLite 连接启用外键与 WAL 日志模式。
- `init_db` 在首次启动时创建全部当前 ORM 表并写入安全默认元数据；已有记录保持不变。
- 新增表由 `Base.metadata.create_all` 自动创建；修改既有表结构需考虑已有本地数据的兼容与迁移。
- `init_db` 在建表后调用 `sync_all_paper_keywords`：从全部 `Paper.tags_json` 幂等回填/修复 `Keyword` 与 `PaperKeyword`（去重、更新位置、清理过期关联与无关联关键词），旧数据库首次启用关键词聚合无需手工迁移。采集写入与测试夹具在插入论文后通过 `sync_paper_keywords` 同步同一组表；`Paper.tags_json` 仍是采集层来源字段，关联表为派生索引。
- `PdfAnnotation` 由 `Base.metadata.create_all` 在新旧数据库自动建表，不改既有表结构；表无回填需求。标注只存应用数据库，不改写 `pdfs/` 原文件；删除论文时由 SQLite 外键级联清理标注。数据库备份/恢复与显式迁移会随 SQLite 文件一起带走标注数据；`pdf_annotations` 不保存任何文件路径或 API Key。
- 私有数据库与 PDF 目录属于运行时数据，不作为公开测试夹具或提交进仓库；单元测试使用临时数据库与合成论文。
- Rust `Storage::open` 先对已有 SQLite 文件运行 `PRAGMA integrity_check`，再应用只创建缺失表的增量 migration；不删除/重建表或移动既有数据。Tauri 启动时打开所解析的数据库，首次启动创建默认 schema，已有库只做增量补表。DB 文件 POSIX 权限收紧到 `0600`，Tauri app-data/log 目录权限为 `0700`。`dailypaper-paths` crate 已提供路径解析 API，兼容 `DAILYPAPER_DATA_DIR`、`DAILYPAPER_DB_PATH`、`DAILYPAPER_PDF_DIR`、`DAILYPAPER_PATHS_CONFIG`、旧 `paths.json` 与默认路径优先级，并在 app-data 中原子保存 `data-location.json`。`dailypaper-storage` 同时以 0002 增量 migration 新增 `paper_sources` 表（`CREATE TABLE IF NOT EXISTS`，旧库与既有数据不改动），承接 collector 的每篇论文来源元信息。`dailypaper-storage` 负责旧数据目录的显式导入：`inspect_legacy_data` 只读汇总数据库表计数、PDF 数量/字节与本地配置文件；`import_legacy_data` / `import_legacy_data_with_progress` 先校验源/目标不重叠、目标为空或不存在，在 `<target>.importing` 暂存目录中通过 `VACUUM INTO` 生成 WAL 一致的数据库快照（源目录无旁路副作用）、运行完整性与增量 schema 检查、保留既有表计数并记录新增表，再流式复制并校验 `%PDF-` 文件与 `config/collector.json`、`collector-journals.json`、`collector-state.json`（跳过可重建的 `fulltext-cache/` 与 `logs/`），生成目标 `paths.json` 后原子安装；失败清理暂存并保持目标原状，源目录不改动。 `dailypaper-storage` 还管理私有评分与收藏：`feedback` 评分 1–5 的保存/取消/批量导入（跳过无效或未知论文）；`rating_archives` 评分档案（手动/重置/启用前自动归档，空白折叠 80 字符标签或 `评分档案 YYYY-MM-DD HH:MM` 默认标签、正负向统计、恢复时过滤已删除论文、可删除但保留历史）；`favorites` 收藏切换（默认 `待精读`）与笔记保存（仅已收藏、10000 字符上限、按创建时间倒序列表）；`list_papers` 统一序列化论文与洞察字段（含 `collectedDate` 由 `poolOnly`+`poolAddedAt` 按 Asia/Shanghai 计算、`poolOnly`/可选字段省略与 JSON links/tags 容错解析），`keyword_counts` 聚合 `paper_keywords` 计数，`favorites_markdown` 按收藏顺序生成中文 Markdown（标签/链接/评分/方法/贡献/数据代码/笔记/PDF 链接）。`dailypaper-storage` 还支持校验型本地 ZIP 备份/恢复：`create_backup` 以 `VACUUM INTO` 生成 WAL 一致的数据库快照并递归打包非符号链接 PDF 与 SHA-256 清单（`manifest.json`、Deflated、同目录临时文件 + fsync + 0600 权限、不覆盖已有归档）；`inspect_backup` 校验归档路径/重复名/清单版本与条目大小摘要、SQLite 完整性与必需表；`restore_backup` 默认拒绝覆盖已有数据，显式覆盖前生成 `<db>.rollback.zip`，原子替换数据库（含 `-wal`/`-shm`）与 PDF 目录并在失败时恢复原目标。`dailypaper-storage` 还支持显式数据目录迁移：`migrate_data_dir_with_progress` 校验目标、以只读连接 `VACUUM INTO` 快照数据库并比对关键表计数、逐文件 `%PDF-` 与 SHA-1 校验复制 PDF、复制本地配置与写目标 `paths.json`，在 `<target>.migrating` 暂存后原子安装并更新活动路径配置，失败清理暂存/目标并保留源数据。`dailypaper-storage` 同时管理 AI 配置与缓存数据：`ai_providers` 保存 provider 与 API Key（公开列表仅返回 `apiKeyHint`/`configured`，原始 Key 仅通过私有记录读取且 Debug 脱敏），每次新增/更新/切换/删除默认 provider 都会同步或删除 `app_settings.opencode_go_api_key`；无 provider 时按 legacy Key 幂等创建默认 OpenCode Go provider，删除最后一个 provider 后兼容行为为重建空默认 provider。`app_settings.ai_features` 保存翻译/解读/推荐 AI 开关并通过校验部分更新、损坏 JSON 回落默认全开；`papers.abstract_zh/translated_at/translation_model` 与 `paper_insights` 分别保存摘要译文与方法/贡献解读缓存。`dailypaper-storage` 同时负责解析出的 data_dir 私有文件：`Storage::open` 默认以数据库所在目录为 data_dir，`open_with_data_dir` 允许显式指定，`swap_to` 可原子切换数据库与 data_dir 并在切换后关闭旧连接池（失败保留原状态，所有既有 `Storage` clone 共享新状态）；`read/write_private_json|text` 仅接受 data_dir 下的安全相对路径，拒绝绝对路径/`..`/反斜杠与符号链接读取，采用同目录临时文件 + fsync + 原子替换并收紧为 `0600`（父目录 `0700`）。`dailypaper-storage` 还负责采集批次入库：`apply_collection_batch` 在单事务中创建/复用 run 与期刊、写入带固定 `pool_only`/`unverified` 标记的候选论文、按 NFKC + 空白归一小写规范化关键词并同步 `paper_keywords`、写入 `paper_sources` 与更新 `latestRun`/`lastSyncAt` meta；重复 DOI（大小写不敏感）/ID 被跳过且可在写入前整体校验，`existing_paper_keys`/`meta_value` 提供去重与窗口读取。`dailypaper-storage` 还管理 PDF 数据：`app_settings.pdf_auto_download`、`Paper.pdf_url/oa_url/pdf_checked_at` 开放获取缓存与 `LocalPdf` 本地 PDF 记录（状态/文件名/来源/大小/错误），以及 `pdf_annotations` 的列表/创建/更新/删除；标注仅保存数据库、不写原 PDF，单页旧 quad 数组与跨页 `{"version":2,"pages":[...]}` 双格式兼容读取并过滤非法页。`dailypaper-storage` 还管理 `recommendation_profile` 单行（id `default`）：校验关键词去重/长度/数量与描述长度，保存时清空派生 AI 字段，提供 AI 关键词/摘要/模型/更新时间写入与安全错误回写，并对旧/损坏 JSON 关键词宽容读取。

## ORM 模型

| 模型/表 | 存储内容 |
| --- | --- |
| `Meta` | 站点标题、描述、最新采集日期、同步/引导状态等元数据 |
| `Journal` | 期刊名称、分组与排序 |
| `Run` | 采集日期、来源时间窗、摘要与检查期刊 |
| `Paper` | 采集论文元数据、摘要、标签、可用性、缓存链接与（AI 生成的）方法/贡献字段 |
| `Keyword` | 由 `Paper.tags_json` 派生的规范化关键词字典：`name` 为展示名，`normalized` 唯一（NFKC + 小写 + 空白归一），用于聚合与筛选 |
| `PaperKeyword` | 论文-关键词多对多关联（组合主键 `paper_id` + `keyword_id`，`position` 保留标签顺序，`keyword_id` 索引）；外键级联删除，不重复存储同一论文的同一关键词 |
| `PaperInsight` | 1:1 缓存元数据：AI 生成方法/贡献的时间戳、模型与已核实补充材料 URL；生成正文保存在 `Paper.method` / `Paper.contribution` |
| `Feedback` | 当前活动私有 1–5 档评分 |
| `RatingArchive` | 可恢复的评分档案快照（标签、来源、数量、评分 JSON） |
| `RecommendationProfile` | 用户自定义关键词/描述、AI 推荐开关、AI 扩展关键词/摘要与错误信息 |
| `DailyRecommendation` | 每日冻结的推荐 ID 快照 |
| `Favorite` | 私有收藏、文件夹与笔记 |
| `AiProvider` | 私有 AI provider 配置与 API Key |
| `AppSetting` | 兼容设置、PDF 自动下载与 `ai_features` JSON（AI 功能开关）等选项 |
| `LocalPdf` | 本地 PDF 相对文件名、来源与下载状态 |
| `PdfAnnotation` | PDF 标注与备注（独立于原 PDF）：`paper_id` 外键级联删除、0 基 `page_index`（跨页标注存首页索引）、`kind`（`highlight`/`underline`/`strikeout`）、`#rrggbb` `color`、page-space 选区 `quads_json`（单页旧格式为 quad 数组 `[[...]]`，每个 quad 8 个角点坐标；跨页格式为版本化 JSON `{"version":2,"pages":[{"pageIndex":0,"quads":[[...]]},...]}`，读取时兼容两种格式并过滤非法页）、`quote`、`prefix`/`suffix`、`note` 与创建/更新时间；`paper_id` 索引 |
| `paper_sources`（Rust storage migration 0002） | 每篇论文在各公开来源的来源元信息：组合主键 `(paper_id, source, source_id)`，`paper_id` 外键级联删除，`source_url`、`published`、`journal`、`issn`、`authors_json`、`keywords_json`、`extra_json` 与 `fetched_at`；索引 `(source, source_id)` 用于来源去重/反查；`Storage` 提供 `upsert_paper_source`、`paper_sources` 与 `find_paper_by_source` API，数据仅存 SQLite |

## 运行时数据目录

默认数据目录为项目下 `runtime/`，可用 `DAILYPAPER_DATA_DIR` 指定。目录内容：

Tauri 桌面壳通过 `app_data_dir()`/`app_log_dir()` 获取系统目录，`dailypaper-paths` 再解析当前 data/db/PDF/config 位置；debug 默认路径沿用项目 `runtime/`，release 默认 data/config 目录为 `<app-data>/data`，用户可通过既有环境变量或 `paths.json` 覆盖。runtime info IPC 返回解析结果；Tauri 启动时打开 SQLite、执行 integrity check 和增量 schema migration，并经 bootstrap IPC 读取轻量状态。Rust 已接管首次引导状态/空库数据目录切换、路径查询与在线显式迁移、采集入库/配置状态、AI provider/缓存、推荐偏好、PDF/全文缓存与标注数据；`Storage::swap_to` 与 `PdfService::set_pdf_dir` 支持空库切换/迁移后的热切换，迁移保留源目录作为回滚备份；论文池/推荐/收藏/评分聚合等其余业务读写仍由迁移中的 Python 后端提供。

| 路径 | 用途 |
| --- | --- |
| `radar.db` | SQLite 数据库：论文、评分与档案、推荐偏好、收藏、笔记、译文、AI 元数据、provider 配置、PDF 元数据与 PDF 标注/备注（`pdf_annotations`） |
| `pdfs/` | 下载的开放获取 PDF（也作为 AI 方法/贡献解读的本地全文来源） |
| `fulltext-cache/` | PDF 解析缓存：每篇论文目录（paperId SHA-1 前 24 位）含 `<pdf-stem>.md`、`extracted_assets/*.png` 与 `meta.json`（schema/解析器及版本、PDF 大小与 mtime ns、Markdown 字符数、图片清单；Tauri 使用 `pdf4rag` 元数据并校验后复用，旧 `guttersnipe` 缓存视为失效后重建；可重建，不写入数据库） |
| `config/collector.json` | 首次启动从 `config/collector.json` 复制的本地可编辑采集默认配置 |
| `collector-state.json` | 采集历史与去重状态 |
| `collector-journals.json` | 已选期刊过滤范围 |
| `paths.json` | 首次引导或显式迁移写入的数据目录/数据库/PDF 路径配置 |
| OS app-data 下的 `data-location.json` | Tauri 本地索引：记录实际 data directory，启动时优先恢复；文件权限为 `0600`，父目录为 `0700` |
| `logs/` | 启动脚本日志 |

`config/collector.json` 只提供公开采集默认值；用户配置、采集状态和期刊选择保存在数据目录，不写回仓库。

## 路径解析

- 数据库与 PDF 路径统一由 `src/dailypaper/paths.py` 解析；优先级为：资源级 CLI 参数 > 资源环境变量（`DAILYPAPER_DB_PATH` / `DAILYPAPER_PDF_DIR`）> `<data-dir>/paths.json` > `<data-dir>` 默认值（`radar.db` / `pdfs/`）。
- 数据目录优先级：`--data-dir` 或 `DAILYPAPER_DATA_DIR` > `paths.json` 的 `dataDir` > 默认 `runtime/`。
- 路径配置文件默认在 `<base-data-dir>/paths.json`，可用 `DAILYPAPER_PATHS_CONFIG` 覆盖。启动脚本在未显式设置 `DAILYPAPER_DATA_DIR` 时读取保存的 `dataDir`。
- Rust 启动时使用 OS app-data 中的 `data-location.json` 作为数据目录位置索引。首次运行时会选取 debug `runtime/` 或 release `<app-data>/data`，初始化目录并原子持久化绝对路径；后续运行优先恢复此路径。优先级为显式 `DAILYPAPER_DATA_DIR` > app-data 位置记录 > legacy `paths.json:dataDir` > 默认目录；用户配置错误会显式报错，不静默回退到空库。解析只创建数据目录和位置索引，不复制/迁移数据库或 PDF；`RuntimePaths` 在运行期承接活动路径与 `PathsDescription` 来源。
- 不要在业务模块中另拼默认路径；移动已有数据必须通过显式迁移流程并保留回滚入口，详见 [data-management.md](../features/data-management.md) 和 [onboarding-settings.md](../features/onboarding-settings.md)。

## 私有数据与安全

- `runtime/radar.db` 是本机私有数据库，可能包含评分、收藏、笔记、PDF 标注与备注、译文、AI 生成内容与 API Key；不要作为公开测试夹具或提交进 Git。
- 不提交敏感信息、API Key、读者数据库、下载 PDF、日志、缓存、`.venv/`、`frontend/node_modules/`、`frontend/dist/`、临时数据库或备份。
- 所有仓库文件名和路径必须使用 ASCII；不要引入中文路径。
