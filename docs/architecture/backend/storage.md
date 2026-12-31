# 后端分层：存储与本地数据

`dailypaper-storage` 是全部本地数据的唯一权威入口，使用 SQLx/SQLite 与受控私有文件 API。数据库结构、表清单与数据域职责见 [data/sqlite.md](../data/sqlite.md)，目录布局见 [data/directories.md](../data/directories.md)，迁移流程见 [data/migration.md](../data/migration.md)，安全规则见 [data/security.md](../data/security.md)。

## 模块边界

- `lib.rs`：`Storage` 共享热切换状态（`Arc<RwLock<StorageState>>`）、migrations、完整性检查、健康摘要、轻量 `bootstrap`（元数据、期刊分组、运行摘要、计数、AI 配置/开关与签名）以及 `open_with_data_dir`/`swap_to`。
- `sql.rs` / `fs_util.rs`：SQLite UTC 时间与论文存在性检查、数据库 sidecar 判断、`VACUUM INTO` 快照与文件辅助，供迁移与各数据模块复用。
- `papers.rs`：论文读模型（camelCase 序列化、洞察/PDF 缓存字段、`library_member` 读模型）、关键词查询与聚合计数；`list_papers()` 返回全部论文，`list_pool_papers()` 只保留存在 `europepmc`/`pubmed`/`biorxiv`/`arxiv`/`openalex`/`frontiers`/`mdpi` 来源或无 `paper_sources` 的兼容论文，排除仅由 Library 入库（如 `pdf`/`crossref`）的论文。
- `collection/mod.rs`：`apply_collection_batch` 在单事务写入 run、期刊、论文、关键词、来源元信息与 meta；关键词经 NFKC、空白折叠与小写规范化；`sync_paper_keywords` 供其他模块复用。
- `daily.rs`：每日推荐快照列表、幂等插入与替换。
- `favorites.rs` / `favorites_page.rs`：收藏切换、笔记、Markdown 导出与收藏页服务端分页/隐藏过滤/标签；取消或重新收藏时清理收藏 PDF 尝试记录，`is_favorite` 供后台任务确认状态。
- `pdf_records.rs`：PDF 自动下载开关、开放获取链接缓存、本地 PDF 记录、收藏 PDF 自动尝试状态；`FAVORITE_PDF_MAX_AUTO_ATTEMPTS = 3`，`record_favorite_pdf_attempt_failure(paper_id, count_as_auto_attempt, error)` 支持仅更新错误不增加自动次数。
- `feedback.rs`：评分保存与评分档案归档/恢复（启用前自动归档）/删除。
- `recommendation_profile.rs`：推荐偏好关键词/描述校验、AI 扩展关键词/摘要/模型/时间/错误读写与旧/损坏 JSON 容错。
- `ai/providers.rs`、`ai/records.rs`：AI provider CRUD/默认切换/legacy Key 迁移与同步/掩码/脱敏、AI 功能开关部分更新、摘要/标题翻译与解读缓存；`models_json` 与 `model_specs_json` 均不设固定模型数量上限，默认模型必须包含且不重复；`model_specs_json` 保存逐模型可选 `contextWindow`/`maxOutputTokens`。写入路径严格校验并拒绝未知模型、空 ID、`0`、超出 `1..=4_294_967_295` 的值、同时填写时最大输出不小于上下文，重复模型 ID 去重；读取路径容错，过滤非法/未知/重复条目，损坏 JSON 回退空数组。更新 Provider 省略 `modelSpecs` 且主模型变化时，存储会将旧主模型规格迁移到新主模型（即使同时提供 `models` 也执行）；旧主模型仍在最终列表时不迁移，新主模型已有规格时保留既有规格不覆盖；之后规格过滤为最终模型集合。空 Key 保留原值，`clear_api_key` 显式清除。
- `annotations.rs`：PDF 标注 page-space quads CRUD，兼容旧单页与跨页 version 2；保存 `attachment_id`/`source`/`status`/`conversation_id`/`run_id`/`tool_call_id` 并兼容 legacy `NULL` 附件。
- `agent.rs`：JSONL 会话索引镜像 `agent_conversations`/`agent_message_index`/`agent_message_fts`，按 `paper_id` 过滤的列表/搜索（FTS 与 LIKE 均 join 会话）、索引重建与 pending Agent 标注确认/丢弃。
- `library.rs`：Library 成员表、分组/标签/多 PDF 附件 CRUD、标签重命名、回收站软删除/恢复/彻底删除、DOI/标题规范化与别名、预印本/期刊合并（期刊优先）、重复候选查询、`upsert_library_paper`、`update_library_paper_metadata`、`refresh_library_paper_metadata`/`library_refresh_target` 与仅查询库成员的多字段排序/筛选/分页读模型 `library_page`。
- `paper_sources/mod.rs`：每篇论文的来源元信息读写与列表查询。
- `paper_aliases.rs`：共享论文别名与 `PaperLink` 辅助。
- `onboarding.rs`、`migration.rs`、`private_files.rs`：引导元数据、显式数据目录迁移（`VACUUM INTO` 快照、表计数/PDF SHA-1/配置校验、递归复制 `pdfs/`（含 `pdfs/library/`）与 Agent `agent/`、暂存原子安装与失败清理）与受控私有文件原子读写（拒绝绝对路径/`..`/反斜杠/符号链接，POSIX 0600/0700）。

## 读模型与数据不变量

- 论文池与每日推荐统一读取 `list_pool_papers()`；`PaperRecord.library_member` 由 `EXISTS (SELECT 1 FROM library_papers ...)` 计算并序列化为 `libraryMember`（false 省略）。
- 论文标题翻译缓存与摘要翻译列分离：`papers` 返回 `titleZh`/`titleTranslatedAt`/`titleTranslationModel`，`ai::records` 提供 `get_paper_title_source`/`set_title_translation`；`translate_paper(field=abstract|title)` 分别加锁/缓存，互不覆盖。
- 收藏 PDF 自动任务状态与 `pdf_records` 一致：自动尝试最多 3 次，手动重试不增加自动次数；成功或取消/重新收藏时清理记录。
- Library 成员是唯一库内论文集合；`library_page` 只查询 `library_papers`，支持标题/DOI/期刊/摘要/作者/标签/关键词搜索、分组/标签过滤及 `added/published/title/rating/authors/journal` 双向排序与分页。
- 回收站软删除保留关系与附件文件；彻底删除在事务内清理附件记录、分组/标签关联与无引用标签，并返回安全文件名由 API 层删除磁盘文件；重新加入 Library 时清理回收站记录。
- Agent 会话 JSONL 是对话权威来源，SQLite 只保存可重建索引/搜索镜像，不保存 base64 图片；索引缺失或过期时由 JSONL 重建。

## 迁移、私有文件与共享实现

- SQLite schema 只做向后兼容的增量 migrations，不重建或删除既有用户数据；`0001`–`0015` 的逐版本职责见 [data/sqlite.md](../data/sqlite.md)。
- 迁移入口统一由 `validate_data_dir_migration` 校验源/目标关系与环境变量覆盖；迁移失败保持原库/原目标并清理暂存。
- 私有 JSON/文本仅经 storage 校验后的相对路径原子读写；数据库不保存 PDF 绝对路径或用户原始文件名。敏感内容不进入日志/错误。
- 共享规范化/别名/权限辅助集中在 storage 与 paths，避免各 crate 重复实现去重键、时间或权限逻辑。

## 测试入口

- `src-tauri/crates/dailypaper-storage/tests/` 覆盖 migrations、bootstrap/签名、论文池来源过滤、采集事务与预印本→期刊升级、收藏/分页/PDF 尝试状态、推荐偏好、评分归档、PDF 标注（含待确认与 legacy 附件）、Library 分组/标签/附件/去重/回收站/元信息刷新、Agent 搜索索引与数据目录迁移、AI provider 模型规格写入校验/读取容错/主模型规格迁移（`ai_providers.rs`）。
