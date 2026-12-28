# 数据架构

SQLite 数据库是论文与读者状态的唯一运行时来源，由 `src-tauri/crates/dailypaper-storage` 使用 SQLx 管理。前端与业务逻辑不直接访问数据库，统一经 storage API 与 `dailypaper-api` IPC。数据库结构只做增量迁移，不重建或删除用户数据。

## 数据库模型与存储职责

- **migrations**（`src-tauri/crates/dailypaper-storage/migrations/`）：
  - `0001_init.sql`：`meta`、`journals`、`runs`、`papers`、`keywords`/`paper_keywords`、`feedback`、`rating_archives`、`recommendation_profile`、`daily_recommendations`、`favorites`、`app_settings`、`local_pdfs`、`pdf_annotations`、`ai_providers`、`paper_insights`。
  - `0002_paper_sources.sql`：`paper_sources` 来源元信息；`0003_favorite_pdf_attempts.sql`：`favorite_pdf_attempts(paper_id PK, attempts, last_error, last_attempt_at)` 持久化收藏 PDF 自动请求状态；`0004_library.sql`：Library 分组/成员、标签/论文标签、PDF 附件表；`0005_library_membership.sql`：`library_papers(paper_id PK, added_at)` 库成员表（按文献库导入标记与已有附件/分组/标签关系回填）；`0006_paper_aliases.sql`：`paper_aliases(paper_id, alias_type=doi|title, alias_key, created_at)` 论文旧 DOI/旧标题别名表（用于去重与版本合并）；`0007_library_trash.sql`：`library_trash(paper_id PK, added_at, deleted_at)` 回收站表（软删除保留原添加时间与分组/标签/附件/PDF 文件，按删除时间倒序恢复；彻底删除移除回收站行、附件记录与文件、分组/标签关联及无引用标签，底层 `papers` 记录保留）；`0008_nested_library_collections.sql` / `0009_revert_nested_library_collections.sql`：历史嵌套分组迁移及其撤销，最终 `library_collections` 保持单层（无 `parent_id`）；`0010_library_collection_icons.sql`：`library_collections.icon`（默认 `folder`，20 种白名单图标 ID，前端映射彩色 SVG，含科研图标）；`0011_agent.sql`：`pdf_annotations` 增加 `attachment_id`/`source`/`status`/`conversation_id`/`run_id`/`tool_call_id`，并新增 `agent_conversations`、`agent_message_index` 与 `agent_message_fts`（FTS5）索引表。
  - `0002_paper_sources.sql`：`paper_sources` 保存每篇论文的公开来源元信息（source、source_id、来源 URL、发表日期、期刊、ISSN、作者/关键词/扩展 JSON、抓取时间）。
  - `0013_title_translation.sql`：`papers` 增加独立标题翻译缓存列 `title_zh`、`title_translated_at`、`title_translation_model`（不改原有摘要翻译列）。
- **论文与关键词**：`papers` 保存采集/推荐的论文内容、`pool_only`、采集日与 PDF 链接缓存；全文方法/贡献与解读生成时间、模型、补充材料链接保存在 `paper_insights`；`keywords` 与 `paper_keywords` 保存规范化关键词聚合。
- **采集**：`runs`/checked journals 记录采集批次摘要；`apply_collection_batch` 在单个事务中写入 run、期刊、候选论文、关键词、`paper_sources` 与 meta，按 DOI/ID 去重。
- **读者状态**：`feedback`（1–5 评分）、`rating_archives`（可恢复评分快照）、`favorites`（收藏/笔记）、`favorite_pdf_attempts`（收藏 PDF 自动尝试次数 0–3、最后错误与时间；取消收藏或重新收藏时重置/删除，成功下载后清理）、`local_pdfs`（本地 PDF 元数据，不含绝对路径）、`pdf_annotations`（`page_index`/`kind`/`color`/`quads_json`/`quote`/`prefix`/`suffix`/`note`；跨页标注用 page-space quads 版本化 JSON；`attachment_id` 关联 Library 附件，`source=user|agent`，`status=pending|confirmed|discarded`，并记录 Agent 的 `conversation_id`/`run_id`/`tool_call_id`）。
- **阅读 Agent**：`agent_conversations`（会话 ID、`paper_id` 论文历史域、`attachment_id` 创建来源附件、标题、时间、消息数、compact 时间）与 `agent_message_index`/`agent_message_fts` 是可从 JSONL 重建的 SQLite 搜索镜像；同一 `paper_id` 下的多份 PDF 共用历史域，列表与 FTS/LIKE 搜索均按 `paper_id` 过滤。JSONL 文件 `<dataDir>/agent/conversations/<conversationId>.jsonl` 是对话与 compaction 的权威来源，artifacts 保存在 `<dataDir>/agent/artifacts/<conversationId>/`。SQLite 持久化用于列表/跨对话搜索，不保存 base64 图片。
- **Library**：`library_papers`（库成员，`paper_id` 主键 + `added_at`，Library 查询/计数/重复检测只包含成员，池论文需经导入/添加 PDF/DOI/发送才成为成员）、`library_trash`（回收站：`paper_id` 主键、`added_at`、`deleted_at`；删除记录时从 `library_papers` 移入并保留分组/标签/附件关系与 PDF 文件，恢复时按原 `added_at` 放回成员表并清理回收站，重新添加同一论文也会自动清理回收站；彻底删除时永久清理 Library 关联数据与 PDF 文件但保留论文记录/评分/收藏）、`library_collections`（分组名大小写不敏感唯一，单层分组，不支持嵌套；`icon` 保存彩色图标 ID，默认 `folder`，后端按 20 种白名单校验，非法/旧值回退默认图标）、`library_collection_papers`（分组-论文关联）、`library_tags`（标签名大小写不敏感唯一）、`library_paper_tags`（论文-标签关联）、`library_attachments`（单论文多 PDF：显示名、来源 URL、`kind=uploaded|downloaded`、大小、页数、安全文件名）；关联表随论文/分组/标签删除级联。手动导入的新论文写入 `papers`（无 DOI 时使用 `local:<paper_id>` 合成 DOI，创建/复用 `runs` 与 `journals` 以兼容既有外键；保留 `pool_only=1` 字段但论文池/每日推荐不再选取仅由 Library 入库的论文，原因是 `list_pool_papers()` 仅保留 Collector 来源 `europepmc`/`pubmed`/`biorxiv` 或无 `paper_sources` 的旧数据）。论文读模型附加计算字段 `library_member`（存在 `library_papers` 记录为 true，序列化为 `libraryMember`），不是数据库列。ISSN 存于 `paper_sources.issn`；卷期页码、出版商、文献类型、语言、在线/印刷发表日期、作者链接（`authorLinks`）与参考文献（`references`，每条含 `title` 题目、`journal` 期刊、`doi`/`url` 与原始 `unstructured`）存于 `paper_sources.extra_json`，Library 分页读模型一并返回。预印本与期刊版本合并或替换 PDF 更新元信息后，主 `papers` 字段以期刊/新元信息为准，旧 DOI/标题保存在 `paper_aliases`。
- **推荐**：`recommendation_profile`（关键词/描述/AI 派生字段与错误）、`daily_recommendations`（`recommend_date` 主键、`created_at`、`pool_count`、`target_size`、`recommended_json` 论文 ID 列表）。
- **AI 与配置**：`ai_providers`（provider 类型/base URL/model/API Key/默认标记/时间）、`app_settings`（AI 功能开关、legacy Key 等）、`meta`（引导/同步状态）、`journals`（期刊范围/分组）。
- **期刊 IF 与采集配置**：2026 IF（2025 JIF）是前端静态只读数据（`src/domain/journalImpactFactors.ts`，97 本追踪期刊），不写入数据库、不参与推荐；`config/collector.json` version 3 的迁移会补充 `journals.extended` 与 `journalIssns`，详见 [journal-metrics.md](../features/journal-metrics.md)。
- **移动**：storage 提供 `migrate_data_dir*`（`VACUUM INTO` 数据库快照、表计数校验、递归复制并校验 `pdfs/`（含 `pdfs/library/`）、复制 Agent `agent/`（JSONL 与 artifacts）、私有配置复制、暂存原子安装与失败清理）与受控私有文件原子读写；`pdf-index/`、`agent-citations/` 与 `fulltext-cache/` 是可重建缓存，不随迁移复制。

## 数据目录与路径解析

- debug 构建默认数据目录为仓库 `runtime/`；release 默认 `<OS app-data>/data`。运行时初始化创建数据/日志目录并设置私有权限。
- 当前数据目录位置保存在 `<OS app-data>/data-location.json`，启动时恢复；显式切换/迁移后更新该指针。
- Windows 规范化路径可能带有 `\\?\` 前缀。位置指针、`paths.json` 与运行时路径保留该格式，常规盘符与网络共享路径仅在[界面显示](frontend.md)时简化。
- 路径优先级：资源级 CLI/API 覆盖 > 资源环境变量（`DAILYPAPER_DB_PATH` / `DAILYPAPER_PDF_DIR`）> `paths.json`/`DAILYPAPER_PATHS_CONFIG` > 数据目录默认值（`radar.db` / `pdfs/`）。`DAILYPAPER_DATA_DIR` 指定数据目录；没有显式覆盖时沿用保存的位置指针。
- 迁移/空库切换在存在 `DAILYPAPER_DB_PATH`/`DAILYPAPER_PDF_DIR` 或已解析资源覆盖时拒绝执行，提示先移除环境变量。

## 运行时数据布局

| 路径 | 用途 |
| --- | --- |
| `radar.db`（及临时 SQLite WAL/事务文件） | 全部论文与读者状态、配置、缓存元数据 |
| `pdfs/` | 下载的开放获取 PDF；`pdfs/library/` 保存 Library 上传与自动下载的附件文件 |
| `pdf-index/` | PDF 预解析逐页索引缓存（`<source>/<pdfSha1>/manifest.json`、`pages/`、`markdown/`、`images/`），按 PDF 哈希隔离，可重建 |
| `agent/` | 阅读 Agent 永久对话记录 `conversations/<conversationId>.jsonl` 与内容寻址图片/快照 `artifacts/<conversationId>/` |
| `agent-citations/` | 被引论文按需下载的隔离 PDF 缓存与索引记录（不进入 Library 或论文池），可重建 |
| `fulltext-cache/` | `pdf_oxide` 全文 Markdown、图片与校验 meta |
| `config/collector.json` | 采集配置本地副本（首次启动写入默认配置，含 `concurrency`、来源开关） |
| `config/app.json` | 应用配置中心持久化（general/appearance/collector；启动读取校验，非法值回退默认） |
| `collector-state.json` | 采集运行历史与去重状态 |
| `collector-journals.json` | 期刊选择 |
| `paths.json` | 可选的显式路径配置 |

日志输出到操作系统 app log 目录；应用迁移时保留原数据目录作为回滚保护。

## 私有数据安全

- 不提交 `runtime/`、数据库、PDF、日志、缓存、备份、临时数据库、`node_modules/`、`dist/`、`src-tauri/target/` 或 API Key。
- 配置中心 `config/app.json` 与应用配置通过 storage 私有文件原子读写，不写入 localStorage 作为权威来源；界面主题等展示缓存可保留本地偏好但启动以配置中心为准。
- 私有 JSON/文本文件仅经 storage 校验后的相对路径读写，拒绝绝对路径、`..`、反斜杠与符号链接读取；POSIX 下使用 0600/0700 权限。
- 数据迁移在修改目标前校验，失败保持原目标并清理暂存；迁移前建议退出应用。
- API Key 仅保存在本地数据库，公开 API/日志/Debug 输出只暴露掩码或安全错误分类。
