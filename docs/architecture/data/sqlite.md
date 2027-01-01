# SQLite 数据模型与存储职责

SQLite 数据库是论文与读者状态的唯一运行时来源，由 `src-tauri/crates/dailypaper-storage` 使用 SQLx 管理。前端与业务逻辑不直接访问数据库，统一经 storage API 与 `dailypaper-api` IPC。结构只做增量迁移，不重建或删除用户数据。

## 迁移文件（`src-tauri/crates/dailypaper-storage/migrations/`）

- `0001_init.sql`：`meta`、`journals`、`runs`、`papers`、`keywords`/`paper_keywords`、`feedback`、`rating_archives`、`recommendation_profile`、`daily_recommendations`、`favorites`、`app_settings`、`local_pdfs`、`pdf_annotations`、`ai_providers`、`paper_insights`。
- `0002_paper_sources.sql`：`paper_sources` 保存每篇论文的公开来源元信息（source、source_id、来源 URL、发表日期、期刊、ISSN、作者/关键词/扩展 JSON、抓取时间）。
- `0003_favorite_pdf_attempts.sql`：`favorite_pdf_attempts(paper_id PK, attempts, last_error, last_attempt_at)` 持久化收藏 PDF 自动请求状态。
- `0004_library.sql`：Library 分组、标签、论文关系与 PDF 附件表；`0005_library_membership.sql` 新增 `library_papers(paper_id PK, added_at)` 并回填成员关系。
- `0006_paper_aliases.sql`：`paper_aliases(paper_id, alias_type=doi|title, alias_key, created_at)` 保存旧 DOI/旧标题别名，用于去重与版本合并。
- `0007_library_trash.sql`：`library_trash(paper_id PK, added_at, deleted_at)` 回收站表；软删除保留关系/附件/PDF，彻底删除清理 Library 关联与文件但保留底层论文记录。
- `0008_nested_library_collections.sql` / `0009_revert_nested_library_collections.sql`：历史嵌套分组迁移及撤销；最终 `library_collections` 保持单层（无 `parent_id`），保留 `0008` 仅兼容已应用迁移的本地库。
- `0010_library_collection_icons.sql`：`library_collections.icon`（默认 `folder`，20 种白名单图标 ID）。
- `0011_agent.sql`：`pdf_annotations` 增加 `attachment_id`/`source`/`status`/`conversation_id`/`run_id`/`tool_call_id`，并新增 `agent_conversations`、`agent_message_index`、`agent_message_fts`（FTS5）搜索镜像。
- `0012_ai_provider_models.sql`：AI provider 多模型 `models_json` 等字段。
- `0013_title_translation.sql`：`papers` 增加独立标题翻译缓存 `title_zh`、`title_translated_at`、`title_translation_model`，不改摘要翻译列。
- `0014_ai_provider_completions.sql`：重建 `ai_providers` 以扩展 `provider_type` 的 `CHECK` 约束，支持 `openai-completions`，完整保留既有 provider 行、Key、默认项与 `models_json`。
- `0015_ai_provider_model_specs.sql`：`ai_providers` 增加 `model_specs_json TEXT NOT NULL DEFAULT '[]'`，按模型保存可选 `contextWindow`/`maxOutputTokens`，既有 Provider 默认空数组保持兼容。
- `0016_agent_memory.sql`：新增长期记忆 `agent_memories`、来源 `agent_memory_sources`、实体 `agent_memory_entities` 及 scope/status、lookup、kind/updated、last_recalled、source/entity 索引；创建 `agent_memory_fts_word`（FTS5 `unicode61` external-content 与同步触发器）及 `agent_conversations` 删除清理触发器。`agent_memory_fts_trigram` 不在迁移中硬创建，由存储运行时探测 SQLite tokenizer 支持后再建表/触发器，不支持则移除并降级。

## 数据域与读写职责

- **论文与关键词**：`papers` 保存采集/推荐论文内容、`pool_only`、采集日与 PDF 链接缓存；`paper_insights` 保存全文方法/贡献解读及生成时间/模型、补充材料链接；`keywords` 与 `paper_keywords` 保存规范化关键词聚合。
- **采集**：`runs` 与检查期刊记录保存批次摘要；`apply_collection_batch` 在单事务中写入 run、期刊、候选论文、关键词、`paper_sources` 与 meta，按 DOI/ID 去重。
- **读者状态**：`feedback`（1–5 评分）、`rating_archives`（可恢复评分快照）、`favorites`（收藏/笔记）、`favorite_pdf_attempts`（自动尝试 0–3 次、最后错误与时间）、`local_pdfs`（本地 PDF 元数据，不存绝对路径）、`pdf_annotations`（`page_index`/`kind`/`color`/`quads_json`/`quote`/`prefix`/`suffix`/`note`、跨页 page-space quads、附件 ID、Agent source/status/conversation/run/tool 字段）。
- **阅读 Agent**：`agent_conversations` 记录会话 ID、`paper_id` 历史域、创建来源 `attachment_id`、标题、时间、消息数、compact 时间；`agent_message_index`/`agent_message_fts` 是可从 JSONL 重建的搜索镜像。同一 `paper_id` 下多份 PDF 共用历史域，列表与搜索均按 `paper_id` 过滤。活动 JSONL 与 zstd 分段是对话权威来源，SQLite 不保存 base64 图片。
- **Library**：`library_papers` 只收录库成员；`library_collections` 单层且 `icon` 受 20 种白名单校验；`library_tags` 大小写不敏感唯一；`library_collection_papers`/`library_paper_tags`/`library_attachments` 保存关系与单论文多 PDF 附件。关联表级联删除。无 DOI 的手动论文使用 `local:<paper_id>` 合成 DOI，并保留 `pool_only=1`；论文池/推荐通过 `list_pool_papers()` 排除仅 Library 来源论文。`paper_sources.issn` 与 `paper_sources.extra_json` 保存出版商、文献类型、语言、日期、作者链接与参考文献；预印本/期刊合并或替换元信息后旧 DOI/标题保存在 `paper_aliases`。
- **推荐**：`recommendation_profile` 保存偏好关键词/描述/AI 派生字段与错误；`daily_recommendations` 以 `recommend_date` 为主键保存 `created_at`、`pool_count`、`target_size` 与 `recommended_json`。
- **AI 与配置**：`ai_providers` 保存 Provider 配置、多模型 `models_json` 与逐模型 `model_specs_json`（模型 ID、`contextWindow`、`maxOutputTokens`），模型与规格均不设固定数量上限。写入路径严格校验并拒绝未知模型、空 ID、`0`、超出 `1..=4_294_967_295` 的值、同时填写时最大输出不小于上下文，重复模型 ID 去重；读取路径容错，过滤非法/未知/重复条目，损坏 JSON 回退空数组。更新 Provider 省略 `modelSpecs` 且主模型变化时，存储会将旧主模型规格迁移到新主模型（即使同时提供 `models` 也执行）；旧主模型仍在最终列表时不迁移，新主模型已有规格时保留既有规格不覆盖；之后规格过滤为最终模型集合；`app_settings`（功能开关/legacy Key）、`meta`（引导/同步状态）、`journals`（期刊范围/分组）。应用配置中心写入私有 `config/app.json`，不以 SQLite 为主。
- **期刊指标**：2026 IF（2025 JIF）是前端静态只读数据，不写数据库、不参与推荐；采集配置 `config/collector.json` v4 持有追踪期刊与 ISSN 映射及 arXiv/bioRxiv 来源/默认分区（用户分区选择分别保存在私有 `collector-arxiv-categories.json` 与 `collector-biorxiv-categories.json`）。

## Agent 长期记忆

- 写入与冲突：`agent_memory.rs` 对记忆文本做 NFKC、小写与字母数字归一化，按 `scope + scope_id + kind + normalized_text` 生成 40 位 SHA-1 `fingerprint`；精确重复按 `scope/scope_id/kind/fingerprint` 合并（跳过 superseded），近似重复在同 scope/kind 最近 500 条 active 记录中按 token Jaccard ≥ 0.82 判断。合并保留原记录并取 importance/confidence 最大值、合并 metadata、去重 sources/entities、重算 `source_count`；否定极性变化或显式 `conflicts_with` 命中时标记双方 `conflict=1` 并保留两条记录。
- 来源与 scope：`user` scope 缺省 `scope_id` 归一为 `global`，`paper`/`conversation` 必须有非空 `scope_id`。paper 记忆必须至少含一条可验证论文或附件来源（`paper_page`/`paper_section`/`figure`/`attachment_page`/`annotation`，且 `paper_id` 等于 `scope_id`），拒绝 web-only、message-only 或 compaction-only 作为论文证明；web 来源必须带 `url` 或 `sourceId`，其他来源需 locator、quote、页码等可验证字段。`source_key` 由归一化来源字段哈希并受 `UNIQUE(memory_id, source_key)` 约束；实体来自显式输入、文本内标识、来源论文标题与别名，最多 64 个。
- FTS、检索与清理：`agent_memory_fts_word` 随迁移建立并由触发器同步，`agent_memory_fts_trigram` 在打开库/重建时探测支持后创建，不支持则删除并降级；检索组合 word FTS、CJK trigram、实体索引与 `normalized_text LIKE`，在 FTS 缺失/报错、短词或候选为空时回退 `LIKE`。默认只检索 active，可按 scope/paper/conversation/kind 过滤；评分权重为 lexical 0.45、scope 0.20、recency 0.10（30 天半衰期）、importance 0.10、confidence 0.07、entity 0.08，search 默认 8 条（上限 100）、list 默认 50 条（上限 200）、snippet 截取 300 字符窗口。删除记忆由外键级联清理 sources/entities 并经 FTS 触发器同步，`agent_reset_memories` 可按 scope/scope_id 过滤。删除会话时，触发器 `agent_conversations_memory_cleanup` 与服务层 `agent_cleanup_conversation_memories` 均执行幂等清理：删除 conversation scope 记忆和该会话的全部 memory source（含共享 paper 记忆来源）、重算 `source_count`，并将失去全部来源的 active paper 记忆归档，保留 user scope 与其他来源。
- 离线评测：`tests/agent_memory.rs` 覆盖 schema 初始化与 `0016` 幂等升级、精确/近似去重、冲突保留、中英实体检索、FTS/LIKE 回退与重建、来源隔离、事务回滚、会话删除清理及 list/recall/delete/reset；`tests/agent_memory_eval.rs` 使用中英/混合语料与 paper/user 干扰条目，要求 Recall@5、MRR、nDCG@5 均 ≥ 0.90、不低于 naive lexical baseline 且至少一项严格优于 baseline，并验证 paper/scope 隔离。

