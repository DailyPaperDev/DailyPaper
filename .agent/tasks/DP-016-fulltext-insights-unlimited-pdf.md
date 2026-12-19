---
id: DP-016
title: AI 方法/贡献解读改为全文依据并移除本地 PDF 大小限制
status: done
priority: P1
area: backend/ai/pdf + frontend/reading-tools
created: 2026-12-19
dependencies:
  - DP-012
owner: lead
branch: task/DP-016-fulltext-insights-unlimited-pdf
claimed_at: 2026-12-19
---

# DP-016 AI 方法/贡献解读改为全文依据并移除本地 PDF 大小限制

## 目标

- 「AI 生成方法解读」「AI 生成贡献解读」必须基于论文全文（获取并提取正文文本），不能只依据摘要；全文拿不到时明确提示无法生成，不调用模型、不写入缓存，也不退回摘要。
- 收藏夹里的「下载到本地」（以及共用同一 PDF 下载链路的自动下载）不再限制 PDF 文件大小。

## 当前基线

- `POST /api/interpret` 的 `store.get_insight_source` 只提供标题与摘要；`ai.generate_insight` 的提示词与 prompt 也只包含摘要，前端 `stores/reading.ts` 在无摘要时直接拒绝生成。
- 项目没有全文获取/提取模块；`pdf.py` 仅通过 OpenAlex/Unpaywall 查询开放获取链接，`pdfstore.py` 只下载与校验 PDF。
- `pdfstore.download_pdf` 默认 `max_bytes = MAX_PDF_BYTES = 30 * 1024 * 1024`，超过时抛出「PDF 超过大小限制」；当前收藏夹一篇论文的本地下载失败记录正是该错误。
- runtime 数据库已有 5 篇论文的旧「摘要版」AI 方法/贡献缓存（带 `PaperInsight` 生成时间戳）；它们不是全文解读。

## 范围与验收标准

- [x] 新增全文读取模块：优先读取已下载的本地 PDF，并用 guttersnipe Python API 解析为 Markdown；否则尝试可用的开放获取 PDF（已缓存 URL 或 OpenAlex/Unpaywall 查询后下载）及 Europe PMC 全文 XML 作为补充来源。拿到全文后不修改标题/摘要等元数据，只用于本次解读。
- [x] PDF 解析改用 guttersnipe 的 Python API（替换 pypdf）：强制 `PDF_NO_LLM=1`、`image_summary=False`（仅本地解析，不向视觉 LLM 发送论文），并把解析出的 Markdown 与抽取图片持久化缓存到 `<dataDir>/fulltext-cache/<paperId sha1 前 24 位>/`（`.md`、`extracted_assets/*.png`、记录 PDF 指纹/解析器版本/图片清单的 `meta.json`）；缓存有效直接复用，PDF 或解析器变化、产物缺失时重建；staging + 原子替换，解析失败不发布缓存。
- [x] `POST /api/interpret` 改为先获取全文，再把「标题 + 全文」交给模型；若所有全文来源失败、提取不到文本或 PDF 不可读，返回明确的「无法获取论文全文，暂时无法生成…」错误，不调用 AI、不写入缓存。
- [x] 方法/贡献提示词明确基于论文全文而非摘要，保留 3–6 / 2–5 个 `- ` 要点、英文专业术语、证据约束和原有输出结构；生成仍按原缓存与并发锁规则执行。
- [x] 前端移除「无摘要不能生成」的摘要门槛，直接由后端全文结果决定能否生成，并更新「根据标题和摘要生成」的提示文案为全文依据；全文不可得时用现有错误 toast 明确提示。
- [x] 本地 PDF 下载取消 30MB 固定大小上限：`download_pdf`/`ensure_download`/收藏夹手动下载与自动下载都不再因大小拒绝；保留安全 URL、重定向上限、超时、内容类型/PDF 文件头、临时文件与原子替换等校验。
- [x] 清理旧摘要版生成缓存（仅带 `methodGeneratedAt` / `contributionGeneratedAt` 的 AI 字段），避免继续把旧摘要结果当成全文解读；不删除人工内容、收藏、笔记、译文或 provider 配置。
- [x] 补充离线测试（全文获取失败不调用模型、本地/远程全文传给模型的输入、JATS 文本提取、guttersnipe 缓存/图片/失效重建、超过原 30MB 的 PDF 可成功下载）、更新 `README.md`、`docs/features/*`、对应 `docs/architecture/*`、`docs/README.md`/`AGENTS.md` 索引（如新增文件）与任务索引；跑 typecheck/build，真实浏览器回归 1280px 与 390px。

## 待确认

- 无。用户已明确要求：方法/贡献从整篇文章总结，文章获取不到就提示生成不了；收藏夹本地 PDF 下载不要限制大小。

## 实现与验证记录

- 全文链路：新增 `src/dailypaper/fulltext.py`；`POST /api/interpret` 在论文锁内先校验活动 provider，再 `asyncio.to_thread(fulltext.load_full_text, ...)`，成功后只向 `generate_insight` 传 `{id, title, fullText}`。来源依次为本地 PDF → 已缓存或新查询的开放获取 PDF → Europe PMC JATS `<body>`；全部失败返回 400「无法获取论文全文，暂时无法生成方法与贡献解读。请在收藏夹中下载开放获取 PDF 或稍后重试。」，不调用模型、不写生成字段。
- PDF 解析与缓存：使用 guttersnipe 0.1.2 Python API（`guttersnipe.parse(... plain=False, write_files=True, include_blocks=False, image_summary=False, workers=1)`），进程强制 `PDF_NO_LLM=1`。解析产物缓存在 `<dataDir>/fulltext-cache/<sha1(paperId)[:24]>/`：`<stem>.md`、`extracted_assets/*.png` 与 `meta.json`（schema=1、parserVersion、pdfSize/pdfMtimeNs、markdownChars、images/imageCount）。`load_pdf_markdown` 命中有效缓存直接读 Markdown；PDF 指纹、guttersnipe 版本/schema 变化或图片缺失会重建；staging 后原子替换，`failures>0`/异常/正文过短不发布缓存。`pyproject.toml` / `uv.lock` 用 `guttersnipe>=0.1.2` 替换 pypdf（Windows 自动依赖 pypdfium2）。
- 解读、前端与 PDF 限制：`ai.generate_insight` 的提示词和 prompt 改为依据全文（上下文长度超限单独安全分类）；`store.get_insight_source` 不再返回摘要；`reading.ts` 去掉摘要门槛，成功时可选同步 `localPdf` / `source`，提示文案为「根据论文全文生成，仅供参考」。`pdfstore.py` 移除 `MAX_PDF_BYTES` 与 `max_bytes` 检查，手动/自动下载都不再按大小拒绝，仍保留安全 URL、重定向 3 次、超时、Content-Type、`%PDF-` 校验与临时文件原子替换。
- 运行数据：重启前清空 5 篇论文的旧摘要版方法/贡献生成缓存（8 个字段，清零生成时间戳与 insight 模型，保留补充材料 URL 等其他字段）。重启后收藏论文 `pool-da6e15218c25` 的 PDF 下载成功（31,890,742 bytes / 30.41 MiB，此前因 30MB 限制失败）；真实缓存 `runtime/fulltext-cache/a2c6edf93ae3a9fb4eee78c0/` 共 9 个文件、13,104,915 bytes（102,294 字 Markdown + 7 张 PNG + `meta.json`），首次解析约 0.99s、缓存命中约 0.012s。
- 自动化验证：`uv sync --locked` 通过；`uv run python -m unittest tests.test_paper_insights tests.test_pdf_download` 35 项通过（guttersnipe API 参数、Markdown/图片缓存命中与失效、失败不落缓存、无全文拒绝生成、全文 prompt、>30MB 下载）；`cd frontend && npm run typecheck && npm run build` 通过。完整后端套件在 Windows 上有 7 项既有失败，并在 `main` 基线 `f894725` 同样复现（5 个 `backup.py` 的 `os.fsync` Bad file descriptor、1 个导出 Markdown 的 `%-m` 格式、1 个 `chmod 0600` 模式断言）；另立 DP-017 处理，与本次改动无关。
- 真实浏览器（Chromium/CDP，1280×900 与 390×844）：`/favorites` 显示本地 PDF（打开入口、无下载按钮）；`/recommend` 清缓存后显示 20 个生成按钮且无旧要点；点击无全文论文的「AI 生成方法解读」收到 400 并显示准确错误 toast，按钮恢复；桌面/移动无横向溢出，Console 无错误/异常，非预期 API 错误 0 个。运行验证使用本机 runtime 私有数据，未把 API Key 或论文正文写入仓库。
