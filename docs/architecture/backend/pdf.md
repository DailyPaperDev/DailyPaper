# 后端分层：PDF 获取、解析与预解析索引

`dailypaper-pdf` 负责开放获取 PDF 的候选发现、落地页解析、安全下载、本地 PDF 状态、PDF/元信息/全文解析与逐页预解析索引；数据落盘位置与缓存边界见 [data/directories.md](../data/directories.md) 与 [data/migration.md](../data/migration.md)。

## URL 策略与安全下载

- `url_policy.rs` 仅接受安全的 HTTP(S) 开放获取/出版商链接，拒绝非 HTTP(S)、凭据或危险目标；`download.rs` 校验安全文件名与 `%PDF-` 文件头。
- 下载基于 `dailypaper-net::SharedClient` 异步流式 `reqwest`，处理重定向、Content-Type、超时与原子落盘，不设固定文件大小上限；`download_pdf_with_policy_and_referrer` 支持携带安全 `Referer`。
- 本地 PDF 记录只保存安全文件名与元数据，不保存绝对路径或用户原始文件名；删除记录后由上层清理磁盘文件。
- `local_pdfs_state` 结合数据库记录与文件存在性过滤，避免向 UI 暴露已丢失文件。

## PDF 来源发现、解析与去重

- `sources.rs` 提供 `PdfSourceCandidate`、`collect_pdf_candidates`/`collect_pdf_candidates_raw`、`collect_auto_pdf_candidates`、`sort_pdf_candidates`、`canonical_source_key` 与 `dedupe_pdf_candidates`：
  - 候选覆盖 OpenAlex/Unpaywall 全部位置、出版商/仓库固定规则（Nature/Springer/Wiley/T&F/SAGE/ScienceDirect/IEEE/MDPI/PMC/arXiv/bioRxiv/medRxiv）、正文链接、来源记录、缓存 PDF 与 DOI 落地页。
  - 排序优先：非预印本 → 直接 PDF → 发布版本 → 出版商/OA/缓存/其他 → 预印本 → 落地页。
  - 去重合并协议、`www.`、fragment、尾斜杠、追踪/下载参数差异，以及 bioRxiv/medRxiv/arXiv 版本后缀、相同 PMC ID/PMID、出版商 PDF 与文章页变体；存在非 DOI 落地页时移除冗余 `doi.org`。
  - 详情页 `collect_pdf_candidates` 启用完整去重；自动下载 `collect_auto_pdf_candidates` 对直接候选与可信落地页分别去重后组合，保留直接 PDF 失败后的落地页回退。
- `lookup.rs` 调用 OpenAlex/Unpaywall 并合并结果，合并后排序并执行去重，保证期刊/正式版本优先于预印本；bioRxiv `.full.pdf` 优先使用来源 `source_url` 版本路径并保留版本号/最新回退，Nature `10.1038/*` 映射为 `nature.com/articles/{suffix}.pdf`。
- `resolver.rs` 解析 Zotero 风格落地页：最多 10 次重定向、`Content-Type: application/pdf` 或 `application/octet-stream` 的 `%PDF-` 嗅探、HTML `citation_pdf_url`、延迟 ≤15 秒的 `meta refresh`、Nature 下载锚点、ScienceDirect `/pdfft?download=true`，以及 PMC/arXiv/IEEE/HighWire/MDPI 回退规则。

## `PdfService` 与元信息/全文

- `PdfService` 提供每论文异步锁与幂等下载，避免重复并发抓取；收藏 PDF 自动获取最多 3 次重试、约 2 秒间隔、支持进度回调/取消/取消收藏检查；`retry_favorite_pdf_with_endpoints` 强制刷新候选并完整下载，失败保留手动逐次重试状态。
- `PdfService::new()` 默认开启落地页发现；测试用 `new_with_policy()` 默认关闭页面发现，避免测试触网。
- `metadata.rs` 使用纯 Rust `pdf_oxide` 合并 Info 与 XMP 提取文档元信息：标题/作者/主题/关键词/创建与修改时间/页数/文件大小，以及 `prism:doi`/`pdfx:doi`/`crossmark:DOI`/`dc:identifier`/自定义 `/doi` DOI；`PdfService::pdf_file_metadata` 经 `spawn_blocking` 执行。
- `paper_metadata.rs` 通过共享动态代理查询 Crossref `/works`（DOI 路径与 `query.bibliographic`），默认不发送占位 `mailto`（避免 Crossref 429）；网络/限流/未收录失败时回退 OpenAlex（DOI 与 `search`），`MetadataLookup.source` 标注 `Crossref` 或 `OpenAlex`。解析字段覆盖标题、作者与 ORCID 链接、期刊、ISSN、出版商、文献类型、语言、发表日期与在线/印刷日期、卷/期/页码（回退 article-number）、摘要、URL、关键词与参考文献（含 DOI/链接、期刊与题目；CrossRef 缺 `article-title` 时从 `unstructured` 解析题目）。
- `FullTextService` 解析本地或开放获取 PDF 为 Markdown/图片/meta，写入可重建的 `fulltext-cache/` 并校验缓存；解析失败时回退 Europe PMC JATS XML 正文（动态代理）。

## PDF 字节回环传输

- `dailypaper-api/src/pdf_source.rs` 在应用初始化时绑定 `127.0.0.1:0`，仅提供带随机 256-bit 令牌的 `GET /pdf/<token>`；令牌映射在内存中按 128 项上限 FIFO 淘汰，URL 不携带论文/附件 ID，也不暴露任意路径读取。
- `resolve_pdf_source_url` 先经 `PdfService::verified_local_pdf_path` / `verified_library_attachment_path` 校验记录、安全文件名、文件存在与 `%PDF-` 头，再签发回环 URL；GET 再次解析并校验目标后流式返回文件字节，异步触发 PDF 预解析索引。
- 响应带 `application/pdf`、`Cache-Control: no-store`、`Access-Control-Allow-Origin: *`、`Cross-Origin-Resource-Policy: cross-origin` 与私有网络预检允许头；非 GET/OPTIONS 返回 405。此通道替代阅读器对大数据 Raw Tauri IPC 的依赖，避免 WebKit 回退 `postMessage` 时的二进制递归卡死。

## 逐页预解析索引

- `index.rs` 提供 `PdfIndexStore`/`PdfIndexManifest`/`PdfPageIndex`/`PdfPageDocument`/`PdfSearchHit`/`PdfRegionContext`/`PdfPassageMatch`；索引根目录为 `<dataDir>/pdf-index/<source>/<pdfSha1>/`，schema version 为 1，解析器为 `pdf_oxide`。`find_passage` 优先用完整 quote 规范化后跨多个文字 span 匹配，再回退内部检索命中的 `elementId`；跨 span 的 quote 按几何关系重建，同一行以空格分隔、换行以 `\n` 保留，并输出覆盖所有匹配 span 的 quads，支持多句/多行 Agent 标注。Agent 模型只传 quote，不接触 `elementId` 与几何字段。
- 目录保存 `manifest.json`（解析器/配置哈希、sourceId、pdfSha1、页数、页面尺寸与创建时间）、`pages/page-NNNN.json`（文字 span、bbox、字体/字号/旋转、图片引用、`readingOrder`、`visibleBox`/`mediaBox`/rotation）、`markdown/page-NNNN.md` 与内容哈希去重图片；先写同父级 staging 再原子替换目标缓存。
- 坐标契约为 `page-v1`：原点位于可见页面左上角，x 向右/y 向下，单位 PDF point；后端负责把可见页坐标映射到 PDF user space，并根据 Agent 提交的精确 quote、图号或页面范围自动计算高亮 quads、定位区域与快照裁剪 rect；`bbox`/`rect`/`quads`/`elementId`/`imageId` 不进入模型提示词、工具 schema 或工具输出。
- 导入/下载/读取/打开路径经 `spawn_pdf_index_for_paper`/`spawn_pdf_index_for_attachment` 异步触发；进程内 in-flight 表按 `(indexDir, kind:id)` 去重，已有完整索引时直接复用，PDF 写入与解析在阻塞线程池执行。

## 测试入口

- `dailypaper-pdf/tests/` 覆盖 URL/路径/PDF 头校验、流式下载/重定向/Referer、OA 查找与来源候选排序去重、落地页解析、bioRxiv/Nature 规则、幂等下载/自动重试/手动重试、元信息提取、Crossref→OpenAlex 回退与默认端点、全文缓存/JATS 回退、逐页索引结构/复用/去重/阅读顺序/`page-v1` 几何、跨 span 多行引文匹配与完整 quote 优先于 `elementId`。
