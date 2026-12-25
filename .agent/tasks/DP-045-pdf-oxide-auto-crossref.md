---
id: DP-045
title: PDF 解析切换 pdf_oxide 与 Library 入库自动 CrossRef 刷新
status: done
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

## 实现

- **PDF 解析后端**：`src-tauri/Cargo.toml`/`dailypaper-pdf/Cargo.toml` 移除 `pdf4rag`、`pdfium-render`，新增 `pdf_oxide 0.3.80`（`default-features = false`，开启 `legacy-crypto`）；`metadata.rs` 使用 `PdfDocument::open`/`effective_metadata()` 读取合并后的 Info/XMP 元信息并新增 `doi` 字段（扫描 Info 自定义项、`prism:doi`/`pdfx:doi`/`crossmark:DOI`/`dc:identifier` 等 XMP 属性及自定义属性）；`fulltext.rs` 使用 `to_markdown_all` 输出 Markdown 并将图片写入 `extracted_assets/`；移除进程级 PDFIUM 锁；`fulltext_service.rs` 解析器标识更新为 `pdf_oxide`/`0.3.80`。
- **入库自动 CrossRef**：`library.rs` 新增 `import_library_pdf_with_service_and_lookup`、`library_add_by_doi_with_service_and_lookup`、`library_send_paper_with_service_and_lookup` 与 `resolve_pdf_metadata_with_lookup`；PDF 导入（新增/追加/替换/直接挂附件）、DOI 添加（对已有非 Library 采集论文强制刷新全部字段）、发送到 Library 成功后自动按 DOI/标题查 CrossRef 并用 `refresh_library_paper_metadata` 更新论文与来源字段；查询失败忽略刷新不阻断入库；`resolve_pdf_metadata` 优先采用 PDF 提取的 DOI。
- **测试**：`dailypaper-pdf` 更新全文缓存解析器断言，新增 XMP 标题/作者/主题/`prism:doi` 与 Info `/doi` 元信息解析测试；`dailypaper-api/tests/library.rs` 新增 PDF 提取 DOI 优先查询、PDF 导入/DOI 添加/发送到 Library 自动刷新全部字段（标题/作者/期刊/发表日期/摘要/DOI/链接/关键词/卷期页码）以及查询失败不阻断发送的离线测试。

## 验证

- 后端：`cargo fmt --all -- --check`、清除代理后的 `cargo clippy --workspace --all-targets --offline -- -D warnings`、`cargo test --workspace --offline` 通过；`git diff --check` 通过。
- 目标 PDF 实测：`pdf_oxide` 解析 `runtime/pdfs/s41586-026-11434-2.pdf` 得到标题、15 位作者、`doi=10.1038/s41586-026-11434-2`、43 页与 206,057 字符 Markdown。
- 文档：已同步 `README.md`、`AGENTS.md`、`docs/README.md`、`docs/features/{library,paper-reading}.md`、`docs/architecture/{backend,data,frontend,overview}.md`、`docs/workflows/verification.md` 与本任务索引。
