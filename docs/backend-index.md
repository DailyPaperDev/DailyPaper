# 后端文件索引（二级索引）

本文件是 [`AGENTS.md`](../AGENTS.md) 指向的后端二级文件索引，只记录后端文档、配置、Rust workspace 与集成测试的位置、简短职责及详情入口，不承载实现细节。阅读顺序、更新矩阵与协作规则见 [`docs/README.md`](README.md)，前端文件见 [`docs/frontend-index.md`](frontend-index.md)。新增、删除或重命名后端文件时只更新本文件，不要修改 `AGENTS.md`。

## 后端文档入口

| 文档 | 范围 |
| --- | --- |
| [architecture/overview.md](architecture/overview.md) | 系统总体架构、边界与数据流 |
| [architecture/backend.md](architecture/backend.md) | Rust workspace 分层、crate 边界与功能实现索引 |
| [architecture/backend/workspace-ipc.md](architecture/backend/workspace-ipc.md) | Workspace 依赖方向、Tauri 壳层、IPC 模块与事件约定 |
| [architecture/backend/runtime-config.md](architecture/backend/runtime-config.md) | 配置中心、运行时/路径、窗口/托盘/引导与系统集成 |
| [architecture/backend/net.md](architecture/backend/net.md) | 动态代理检测与共享 HTTP 客户端 |
| [architecture/backend/storage.md](architecture/backend/storage.md) | 存储模块、读模型、迁移与私有文件职责 |
| [architecture/backend/recommendations.md](architecture/backend/recommendations.md) | 推荐引擎、论文池、偏好与每日推荐读模型 |
| [architecture/backend/collector.md](architecture/backend/collector.md) | 公开来源采集、去重、并发编排、进度与调度 |
| [architecture/backend/browser.md](architecture/backend/browser.md) | Tauri 隐藏 WebView 多出版社采集、发布商策略/默认强制与授权白名单、限速缓存、挑战检测与页面提取 |
| [architecture/backend/ai.md](architecture/backend/ai.md) | AI provider、模型发现、Rig 模型与单轮任务 |
| [architecture/backend/pdf.md](architecture/backend/pdf.md) | PDF 来源发现、下载、元信息/全文与预解析索引 |
| [architecture/backend/agent.md](architecture/backend/agent.md) | 阅读 Agent、分层上下文、JSONL 对话、长期记忆、工具与产物/标注 |
| [architecture/backend/ga.md](architecture/backend/ga.md) | Google Analytics 4 Loopback WebView 隔离传输、`client_id` 持久化与安全约束 |
| [architecture/data.md](architecture/data.md) | 数据架构概览与跨层约束 |
| [architecture/data/sqlite.md](architecture/data/sqlite.md) | SQLite migrations、数据域、Agent 长期记忆与读模型 |
| [architecture/data/directories.md](architecture/data/directories.md) | 数据目录解析、位置指针与运行时布局 |
| [architecture/data/migration.md](architecture/data/migration.md) | 在线数据目录迁移与原子安装 |
| [architecture/data/security.md](architecture/data/security.md) | 私有文件权限/路径校验与隐私边界 |
| [workflows/development.md](workflows/development.md) | 任务认领、分支、Draft PR、同步与合并流程 |
| [workflows/verification.md](workflows/verification.md) | 启动、测试命令、CI/发布与真实桌面验收 |
| [workflows/testing.md](workflows/testing.md) | 测试分层、用例放置、mock 与断言规范 |
| [architecture.md](architecture.md) | 旧架构链接兼容跳转页 |

功能行为与验收点位于 `docs/features/*.md`，完整文档索引见 [`docs/README.md`](README.md)。

## 根配置与仓库文件

| 路径 | 职责 | 详情 |
| --- | --- | --- |
| `config/collector.json` | 公开采集默认配置（七来源、OpenAlex 补充期刊清单、arXiv/bioRxiv 默认分区、Frontiers/MDPI 期刊列表 URL 与翻页上限） | [collector](architecture/backend/collector.md) |
| `.github/workflows/release.yml` | 发布 CI：版本校验、三平台构建、updater 签名与 GitHub Release | [verification](workflows/verification.md) |
| `.editorconfig`, `.gitattributes`, `.gitignore` | 编辑器与 Git 基础配置 | — |
| `runtime/` | 本地默认运行时数据目录（不提交 Git） | [directories](architecture/data/directories.md) |
| `src-tauri/` | Tauri 2 应用壳与 Rust Cargo workspace | [backend](architecture/backend.md) |

## Tauri 壳与 Rust workspace（`src-tauri/`）

| 路径 | 职责 | 详情 |
| --- | --- | --- |
| `Cargo.toml` | workspace 成员与 `[workspace.dependencies]` 集中依赖 | [workspace-ipc](architecture/backend/workspace-ipc.md) |
| `Cargo.lock`, `build.rs`, `tauri.conf.json`, `capabilities/` | 依赖锁定、构建脚本、窗口/权限与 updater 配置 | [workspace-ipc](architecture/backend/workspace-ipc.md) |
| `icons/` | 应用图标集（由 `public/favicon.svg` 生成） | — |
| `src/main.rs`, `src/lib.rs` | 应用入口、插件注册、托盘/窗口生命周期与命令注册 | [workspace-ipc](architecture/backend/workspace-ipc.md)、[runtime-config](architecture/backend/runtime-config.md) |
| `crates/dailypaper-core/` | 共享错误、核心类型与配置中心 | [runtime-config](architecture/backend/runtime-config.md) |
| `crates/dailypaper-agent/` | 本地 PDF 阅读 Agent 与外部文献检索领域服务 | [agent](architecture/backend/agent.md) |
| `crates/dailypaper-net/` | 动态代理检测与共享 HTTP 客户端 | [net](architecture/backend/net.md) |
| `crates/dailypaper-runtime/` | 运行时初始化、目录、日志与外链 | [runtime-config](architecture/backend/runtime-config.md) |
| `crates/dailypaper-paths/` | 数据目录解析与路径覆盖 | [directories](architecture/data/directories.md) |
| `crates/dailypaper-storage/` | SQLx SQLite、读模型、迁移与私有文件 | [storage](architecture/backend/storage.md)、[sqlite](architecture/data/sqlite.md) |
| `crates/dailypaper-storage/migrations/` | SQLite 增量迁移（`0001`–`0016`；`0016_agent_memory.sql` 新增长期记忆/来源/实体表、word FTS5 与会话删除清理触发器） | [sqlite](architecture/data/sqlite.md) |
| `crates/dailypaper-recommend/` | 推荐引擎、论文池与偏好读模型 | [recommendations](architecture/backend/recommendations.md) |
| `crates/dailypaper-collector/` | 公开来源采集、去重、并发编排与调度 | [collector](architecture/backend/collector.md) |
| `crates/dailypaper-browser/` | 多出版社策略、域名限速/退避、缓存、挑战检测、文献检索与页面提取 | [browser](architecture/backend/browser.md) |
| `crates/dailypaper-ai/` | AI provider、模型发现、Rig 模型与单轮任务 | [ai](architecture/backend/ai.md) |
| `crates/dailypaper-pdf/` | PDF 来源发现、下载、解析、元信息与预解析索引 | [pdf](architecture/backend/pdf.md) |
| `crates/dailypaper-ga/` | GA4 回环 WebView 隔离传输、事件速率限制、协议校验与 `client_id` 持久化 | [ga](architecture/backend/ga.md) |
| `crates/dailypaper-api/` | 前端 IPC 薄适配层 | [workspace-ipc](architecture/backend/workspace-ipc.md) |
| `crates/*/tests/` | crate 级集成测试（按模块拆分，共享 `tests/support/mod.rs`） | [testing](workflows/testing.md) |

AI Provider 模型发现源码（`src-tauri/crates/dailypaper-ai/src/`）：

| 路径 | 职责 | 详情 |
| --- | --- | --- |
| `discovery.rs` | 模型列表发现、15 秒超时、去重与最多 500 条截断、结果规范化 | [ai](architecture/backend/ai.md) |

阅读 Agent 上下文、compact、章节读取与 post-turn maintenance 源码（`src-tauri/crates/dailypaper-agent/src/`）：

| 路径 | 职责 | 详情 |
| --- | --- | --- |
| `context/mod.rs` | `ContextManager` 组合预算、usage 校准与投影，输出上下文状态和历史预算 | [agent](architecture/backend/agent.md) |
| `context/budget.rs` | 窗口/输出/历史/工具/记忆预算推导、CJK token 估算与 usage EWMA/overflow pressure | [agent](architecture/backend/agent.md) |
| `context/projection.rs` | 七层上下文投影、cache-stable prefix、pinned state 与 `ContextStatus` | [agent](architecture/backend/agent.md) |
| `context/memory.rs` | 长期记忆召回块的 untrusted reference 格式与预算裁剪 | [agent](architecture/backend/agent.md) |
| `context/overflow.rs` | length overflow 分类、单次恢复状态与输出上限缩放 | [agent](architecture/backend/agent.md) |
| `context/tool_result.rs` | 工具结果内联/spill/prune 策略、路径与内联图片清洗、确定性截断 | [agent](architecture/backend/agent.md) |
| `run_ledger.rs` | 按工具名、canonical 参数与 occurrence 记录/重放工具成功或错误结果 | [agent](architecture/backend/agent.md) |
| `compact.rs` | 动态 token compact、auto/manual/overflow 模式、checkpoint 元数据与租约/上下文事件配对 | [agent](architecture/backend/agent.md) |
| `followups.rs` | post-turn maintenance：延伸问题与记忆候选生成、解析、预算/校验及 metadata 持久化 | [agent](architecture/backend/agent.md) |
| `sections.rs` | 论文章节识别（Abstract/Introduction/Methods/Results/Discussion/References 等）、页码与行范围定位、完整章节文本提取及字符切片 | [agent](architecture/backend/agent.md) |

Agent 长期记忆存储源码（`src-tauri/crates/dailypaper-storage/src/`）：

| 路径 | 职责 | 详情 |
| --- | --- | --- |
| `agent_memory.rs` | 长期记忆 schema/FTS 初始化、归一化与去重/冲突写入、来源与实体索引、检索/召回及会话清理 | [sqlite](architecture/data/sqlite.md) |

采集器分区选择与预印本来源源码（`src-tauri/crates/dailypaper-collector/src/`）：

| 路径 | 职责 | 详情 |
| --- | --- | --- |
| `category_selection.rs` | 通用分区选择模型、保存值清洗与配置/默认值回退 | [collector](architecture/backend/collector.md) |
| `arxiv_categories.rs` | 官方 arXiv 分区目录、分组、默认值与 1–20 个分区校验 | [collector](architecture/backend/collector.md) |
| `arxiv_selection.rs` | arXiv 分区选择 IPC 模型与私有文件持久化 | [collector](architecture/backend/collector.md) |
| `biorxiv_categories.rs` | 官方 bioRxiv 分区目录、分组、默认值与 1–27 个分区校验 | [collector](architecture/backend/collector.md) |
| `biorxiv_selection.rs` | bioRxiv 分区选择 IPC 模型与私有文件持久化 | [collector](architecture/backend/collector.md) |
| `providers/arxiv.rs` | arXiv Atom API 查询、分页、关键词过滤与候选元数据 | [collector](architecture/backend/collector.md) |
| `providers/biorxiv.rs` | bioRxiv API 分区查询、分页、关键词过滤与候选元数据 | [collector](architecture/backend/collector.md) |
| `browser.rs` | `BrowserPageFetcher` trait、请求/结果模型与浏览器翻页上限 | [collector](architecture/backend/collector.md) |
| `providers/browser.rs` | Frontiers/MDPI 浏览器 provider：目标校验、字段映射、过滤与候选采集 | [collector](architecture/backend/collector.md) |
| `providers/openalex.rs` | OpenAlex 补充期刊 ISSN 查询、截断后低产期刊补查、摘要还原、期刊轮询与候选元数据 | [collector](architecture/backend/collector.md) |

## Rust 集成测试（`src-tauri/crates/*/tests/`）

| Crate | 测试文件 |
| --- | --- |
| `dailypaper-agent` | `conversation.rs`, `pdf_context.rs`, `service.rs` |
| `dailypaper-ai` | `client.rs`, `discovery.rs`, `errors.rs`, `provider.rs`, `recommendation.rs`, `tasks.rs` |
| `dailypaper-api` | `agent.rs`, `library.rs`, `pdf_source.rs`, `pdf_window.rs`, `runtime.rs` |
| `dailypaper-browser` | `cache.rs`, `challenge.rs`, `extract.rs`, `publishers.rs`, `rate_limit.rs`, `search.rs` |
| `dailypaper-collector` | `arxiv.rs`, `arxiv_selection.rs`, `biorxiv.rs`, `biorxiv_selection.rs`, `browser_provider.rs`, `config.rs`, `config_store.rs`, `europepmc.rs`, `http.rs`, `journals.rs`, `manager.rs`, `models.rs`, `normalize.rs`, `openalex.rs`, `progress.rs`, `providers.rs`, `pubmed.rs`, `scheduler.rs`, `service.rs`, `state.rs`, `text.rs`, `time.rs` |
| `dailypaper-ga` | `client_id.rs`, `protocol.rs`, `server.rs`, `transport.rs` |
| `dailypaper-net` | `proxy.rs` |
| `dailypaper-paths` | `paths.rs` |
| `dailypaper-pdf` | `download.rs`, `fulltext.rs`, `fulltext_service.rs`, `local.rs`, `lookup.rs`, `metadata.rs`, `paper_metadata.rs`, `pdf_index.rs`, `resolver.rs`, `service.rs`, `url_policy.rs` |
| `dailypaper-recommend` | `daily.rs`, `engine.rs`, `pool_page.rs`, `preferences.rs`, `recommendations.rs` |
| `dailypaper-runtime` | `external.rs`, `runtime.rs` |
| `dailypaper-storage` | `agent.rs`, `agent_memory.rs`, `agent_memory_eval.rs`, `ai_providers.rs`, `ai_records.rs`, `annotations.rs`, `bootstrap.rs`, `collection.rs`, `favorites.rs`, `favorites_page.rs`, `features.rs`, `feedback.rs`, `library.rs`, `migration.rs`, `onboarding.rs`, `paper_sources.rs`, `papers.rs`, `pdf_records.rs`, `private_files.rs`, `recommendation_profile.rs`, `storage_swap.rs` |

`dailypaper-api` 集成测试共享临时 SQLite，必须使用 `--test-threads=1`；各 crate 共享 mock HTTP/临时数据库辅助放在 `tests/support/mod.rs`。
