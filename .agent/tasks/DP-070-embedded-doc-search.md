---
id: DP-070
title: SQLite FTS5 + sqlite-vec 嵌入式文档检索引擎与 Rig 接入
status: in_progress
priority: P0
area: agent
created: 2026-12-30
owner: dwpeng
branch: task/DP-070-embedded-doc-search
claimed_at: 2026-12-30
---

# DP-070 SQLite FTS5 + sqlite-vec 嵌入式文档检索引擎与 Rig 接入

## 目标

在现有 SQLite/SQLx 基础设施上增加轻量级嵌入式文档检索引擎：使用 FTS5 BM25 全文检索与官方 `sqlite-vec` 向量检索，通过倒数排名融合（RRF）形成混合结果，并提供 Rig `InsertDocuments`/`VectorStoreIndex` 适配层。索引来自 `PdfIndexStore` 的逐页原文，支持增量幂等更新；没有可用 embedding provider 或向量扩展不可用时自动降级为 FTS5，不影响应用启动与阅读流程。

## 当前基线

- `PdfIndexStore` 已提供逐页 Markdown/文字 span 缓存，但 Agent `search_paper` 仍逐页扫描缓存，缺少跨论文全文索引与语义检索。
- `dailypaper-storage` 使用 SQLx SQLite 并已启用 FTS5（`agent_message_fts`），但尚无文档块表、向量表或统一检索服务。
- `dailypaper-ai` 只构建 `Completion` 模型，尚未暴露 Rig embedding model；Rig 依赖已存在，但没有文档索引适配层。
- 仓库未引入额外独立检索服务或向量数据库。

## 范围与验收标准

- 在 `dailypaper-storage` 增加文档索引 schema、文档块表、FTS5 虚表与可选 `vec0` 向量表；迁移对旧数据库兼容，向量扩展不可用时仍可独立使用 FTS5。
- 实现文档块切分、内容哈希去重与按论文/来源/PDF 哈希的幂等增量索引，重复索引不产生重复块。
- 实现按论文、附件、PDF 哈希与页码范围过滤的 FTS5 BM25 检索；有 embedding 时追加向量检索并通过 RRF 融合。
- 在 `dailypaper-ai` 增加基于现有 provider 配置与动态代理的 embedding model 构建，保持 API Key 不泄露。
- 实现 Rig `InsertDocuments` 与 `VectorStoreIndex` 适配（或等价可注入接口），使索引服务可直接接受 Rig 文档与 embedding。
- 将文档检索接入 Agent：保留 `search_paper` 兼容行为，优先使用混合索引，失败时回退现有逐页检索；模型可见输出只包含论文/页码/引文/分数，不暴露坐标或内部 ID。
- 后台索引有界并发，不阻塞 Tauri UI；向量扩展初始化失败时记录可诊断状态并继续运行。
- 单元/集成测试覆盖 FTS5 过滤与排序、增量幂等、分块、RRF、mock embedding、向量不可用降级与 Rig 适配；完成 workspace 检查与相关文档更新。

## 计划修改的共享文件

- `src-tauri/crates/dailypaper-storage/`：迁移、文档索引存储与检索
- `src-tauri/crates/dailypaper-ai/`：embedding model 构建
- `src-tauri/crates/dailypaper-pdf/` 或 `dailypaper-agent/`：索引服务与 Agent 接入
- `src-tauri/Cargo.toml`、`src-tauri/Cargo.lock`
- `docs/features/reading-agent.md`、`docs/architecture/backend/{pdf,ai,agent}.md`、`docs/backend-index.md`
- `.agent/tasks/README.md`、本任务文件

## 待确认项

- 第一版优先复用用户配置的 AI Provider 生成 embedding；后续可评估本地 ONNX embedding 作为离线选项。
