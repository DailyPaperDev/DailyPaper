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

## 数据域与读写职责

- **论文与关键词**：`papers` 保存采集/推荐论文内容、`pool_only`、采集日与 PDF 链接缓存；`paper_insights` 保存全文方法/贡献解读及生成时间/模型、补充材料链接；`keywords` 与 `paper_keywords` 保存规范化关键词聚合。
- **采集**：`runs` 与检查期刊记录保存批次摘要；`apply_collection_batch` 在单事务中写入 run、期刊、候选论文、关键词、`paper_sources` 与 meta，按 DOI/ID 去重。
- **读者状态**：`feedback`（1–5 评分）、`rating_archives`（可恢复评分快照）、`favorites`（收藏/笔记）、`favorite_pdf_attempts`（自动尝试 0–3 次、最后错误与时间）、`local_pdfs`（本地 PDF 元数据，不存绝对路径）、`pdf_annotations`（`page_index`/`kind`/`color`/`quads_json`/`quote`/`prefix`/`suffix`/`note`、跨页 page-space quads、附件 ID、Agent source/status/conversation/run/tool 字段）。
- **阅读 Agent**：`agent_conversations` 记录会话 ID、`paper_id` 历史域、创建来源 `attachment_id`、标题、时间、消息数、compact 时间；`agent_message_index`/`agent_message_fts` 是可从 JSONL 重建的搜索镜像。同一 `paper_id` 下多份 PDF 共用历史域，列表与搜索均按 `paper_id` 过滤。活动 JSONL 与 zstd 分段是对话权威来源，SQLite 不保存 base64 图片。
- **Library**：`library_papers` 只收录库成员；`library_collections` 单层且 `icon` 受 20 种白名单校验；`library_tags` 大小写不敏感唯一；`library_collection_papers`/`library_paper_tags`/`library_attachments` 保存关系与单论文多 PDF 附件。关联表级联删除。无 DOI 的手动论文使用 `local:<paper_id>` 合成 DOI，并保留 `pool_only=1`；论文池/推荐通过 `list_pool_papers()` 排除仅 Library 来源论文。`paper_sources.issn` 与 `paper_sources.extra_json` 保存出版商、文献类型、语言、日期、作者链接与参考文献；预印本/期刊合并或替换元信息后旧 DOI/标题保存在 `paper_aliases`。
- **推荐**：`recommendation_profile` 保存偏好关键词/描述/AI 派生字段与错误；`daily_recommendations` 以 `recommend_date` 为主键保存 `created_at`、`pool_count`、`target_size` 与 `recommended_json`。
- **AI 与配置**：`ai_providers` 保存 Provider 配置、多模型 `models_json` 与逐模型 `model_specs_json`（模型 ID、`contextWindow`、`maxOutputTokens`）。写入路径严格校验并拒绝未知模型、空 ID、`0`、超出 `1..=4_294_967_295` 的值、同时填写时最大输出不小于上下文以及超过 32 条，重复模型 ID 去重；读取路径容错，过滤非法/未知/重复条目，损坏 JSON 回退空数组，超过 32 条截断。更新 Provider 省略 `modelSpecs` 且主模型变化时，存储会将旧主模型规格迁移到新主模型（即使同时提供 `models` 也执行）；旧主模型仍在最终列表时不迁移，新主模型已有规格时保留既有规格不覆盖；之后规格过滤为最终模型集合；`app_settings`（功能开关/legacy Key）、`meta`（引导/同步状态）、`journals`（期刊范围/分组）。应用配置中心写入私有 `config/app.json`，不以 SQLite 为主。
- **期刊指标**：2026 IF（2025 JIF）是前端静态只读数据，不写数据库、不参与推荐；采集配置 `config/collector.json` v4 持有追踪期刊与 ISSN 映射及 arXiv/bioRxiv 来源/默认分区（用户分区选择分别保存在私有 `collector-arxiv-categories.json` 与 `collector-biorxiv-categories.json`）。

