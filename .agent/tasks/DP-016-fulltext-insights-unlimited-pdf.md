---
id: DP-016
title: AI 方法/贡献解读改为全文依据并移除本地 PDF 大小限制
status: in_progress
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

- [ ] 新增全文读取模块：优先读取已下载的本地 PDF 并提取文本；否则尝试可用的开放获取 PDF（已缓存 URL 或 OpenAlex/Unpaywall 查询后下载）及 Europe PMC 全文 XML 作为补充来源。拿到全文后不修改标题/摘要等元数据，只用于本次解读。
- [ ] `POST /api/interpret` 改为先获取全文，再把「标题 + 全文」交给模型；若所有全文来源失败、提取不到文本或 PDF 不可读，返回明确的「无法获取论文全文，暂时无法生成…」错误，不调用 AI、不写入缓存。
- [ ] 方法/贡献提示词明确基于论文全文而非摘要，保留 3–6 / 2–5 个 `- ` 要点、英文专业术语、证据约束和原有输出结构；生成仍按原缓存与并发锁规则执行。
- [ ] 前端移除「无摘要不能生成」的摘要门槛，直接由后端全文结果决定能否生成，并更新「根据标题和摘要生成」的提示文案为全文依据；全文不可得时用现有错误 toast 明确提示。
- [ ] 本地 PDF 下载取消 30MB 固定大小上限：`download_pdf`/`ensure_download`/收藏夹手动下载与自动下载都不再因大小拒绝；保留安全 URL、重定向上限、超时、内容类型/PDF 文件头、临时文件与原子替换等校验。
- [ ] 清理旧摘要版生成缓存（仅带 `methodGeneratedAt` / `contributionGeneratedAt` 的 AI 字段），避免继续把旧摘要结果当成全文解读；不删除人工内容、收藏、笔记、译文或 provider 配置。
- [ ] 补充离线测试（全文获取失败不调用模型、本地/远程全文传给模型的输入、XML/PDF 文本提取；超过原 30MB 的 PDF 可成功下载）、更新 `README.md`、`docs/features/*`、对应 `docs/architecture/*`、`docs/README.md`/`AGENTS.md` 索引（如新增文件）与任务索引；跑 typecheck/build，真实浏览器回归 1280px 与 390px。

## 待确认

- 无。用户已明确要求：方法/贡献从整篇文章总结，文章获取不到就提示生成不了；收藏夹本地 PDF 下载不要限制大小。

## 实现与验证记录

待实现完成后补充。
