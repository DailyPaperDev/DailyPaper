---
id: DP-045
title: PDF 解析切换 pdf_oxide 与 Library 入库自动 CrossRef 刷新
status: in_progress
priority: P1
area: backend
created: 2026-12-25
dependencies:
  - DP-036
  - DP-039
  - DP-044
owner: dwpeng
branch: task/DP-045-pdf-oxide-auto-crossref
claimed_at: 2026-12-25
---

# DP-045 PDF 解析切换 pdf_oxide 与 Library 入库自动 CrossRef 刷新

## 目标

1. 使用 `pdf_oxide` 作为后端 PDF 解析引擎，替换 `pdf4rag`/`pdfium-render`，修复 `runtime/pdfs/s41586-026-11434-2.pdf` 等 PDF 的元信息解析与全文解析。
2. 所有进入 Library 的论文（PDF 导入、DOI 添加、从推荐/收藏发送到 Library 等）在入库后自动通过 CrossRef 查询并用返回元信息更新对应数据库字段（标题、作者、期刊、发表日期、摘要、DOI、链接、关键词、卷期页码等）；查询失败时保留已导入信息且不阻断入库。

## 范围

- `src-tauri/Cargo.toml`、`src-tauri/Cargo.lock`、`crates/dailypaper-pdf/Cargo.toml`：引入 `pdf_oxide`，移除 `pdf4rag`/`pdfium-render`。
- `crates/dailypaper-pdf/src/{metadata,fulltext,fulltext_service,lib}.rs`：使用 `pdf_oxide` 提取文档元信息（含 XMP/Info 自定义 DOI）与 Markdown 全文，更新全文缓存解析器标识。
- `crates/dailypaper-api/src/library.rs`：PDF 导入、DOI 添加、发送论文到 Library 后自动 CrossRef 刷新并更新数据库字段。
- 后端测试、文档与任务记录。

## 验收标准

- `extract_pdf_metadata` 可解析目标 Nature PDF 的标题、作者、DOI、日期、页数等元信息；`parse_pdf_to_markdown` 可提取完整正文 Markdown。
- 所有 Library 入库路径成功后自动执行 CrossRef 刷新并用返回元信息更新数据库；查询失败不影响入库。
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings`、`cargo test --workspace --offline`（清代理）与 `git diff --check` 通过；文档已同步。

## 验证

（实现完成后补充）
