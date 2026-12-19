---
id: DP-012
title: AI 生成方法与贡献解读、补充材料链接与 AI 状态同步修复
status: in_progress
owner: lead
branch: task/DP-012-ai-insights-supplement
claimed_at: 2026-12-19
priority: P1
area: backend AI + frontend paper card
created: 2026-12-19
dependencies: [DP-002, DP-004, DP-009]
---

# DP-012 AI 生成方法与贡献解读、补充材料链接与 AI 状态同步修复

## 目标

- 为只含摘要的候选论文提供按需的 AI「方法」和「贡献」解读：方法说明论文使用的算法、模型、数据或实验/分析设计；贡献说明主要结论、发现与意义。结果写入本地数据库并作为缓存复用，不自动批量调用模型。
- 在论文卡片的 DOI 下方显示「补充材料」入口；有可核实的直达地址时使用直达地址，否则回落到出版商 DOI 页面，不拼接或伪造补充材料地址。
- 修复已打开的旧页面无法感知 AI 配置已完成的问题，避免旧标签页仍提示「请先配置 API Key」。

## 当前基线

- 上游 DP-009/DP-010 已重构首次引导、精简设置页、并行采集进度、采集时间和数据目录迁移；本任务基于最新的 `upstream/main`。
- `papers.method` / `papers.contribution` 对候选论文为空；`PaperCard.vue` 对 `poolOnly` 论文还会强制隐藏这两个字段，只显示占位文本。
- 只有 `/api/translate` 会调用 AI（摘要翻译），适配层和 provider 测试可直接复用。
- `contentSignature` 不包含 `aiConfigured`；旧标签页轮询或聚焦时无法把配置变化同步到 `content.data.aiConfigured`。
- `links` 为空，没有补充材料 URL 字段，也没有补充材料解析能力。

## 范围与验收标准

- [ ] 新增 `POST /api/interpret`，接受 `paperId` 和 `field`（`method` | `contribution`）；用当前默认 provider 生成简体中文解读并保存到 `papers.method` / `papers.contribution`；已有内容直接返回缓存，不重复调用模型、不覆盖已有内容；不存在论文、空摘要、未配置 provider 等返回明确错误；调用失败时不写入空内容。
- [ ] 提示词明确要求仅依据论文标题和摘要、不得编造摘要未提供的实验细节；方法和贡献分别使用不同的问题指引。
- [ ] `/api/data` 暴露 `methodGeneratedAt`、`contributionGeneratedAt`、`insightModel` 与 `supplementaryUrl`（如有）；生成或补充材料解析不得改变推荐快照或列表顺序。
- [ ] `PaperCard.vue` 对所有论文显示 `method` / `contribution`；缺失字段提供「AI 生成方法解读」/「AI 生成贡献解读」按钮，显示生成中状态，成功后原地更新，失败用现有 toast 展示安全错误；展示 AI 生成标记。
- [ ] 未配置 AI 时点击生成会跳转设置页并记住待生成字段；保存 provider 后自动返回并继续生成；旧标签页在窗口重新聚焦/轮询后能通过包含 `aiConfigured` 的签名感知配置变化，不再提示未配置。
- [ ] DOI 下方显示「补充材料」链接（新标签页打开）；若论文有 `supplementaryUrl` 用直达链接，否则回落到 `https://doi.org/{doi}`。预置/解析的链接必须来自可核实页面。
- [ ] 更新 `README.md`、`docs/architecture.md`、`AGENTS.md`（交互不变量）与任务索引；补充离线测试。
- [ ] `python -m unittest discover -s tests -v`、`npm run typecheck`、`npm run build` 通过；真实浏览器验证桌面与约 390px 宽度，确认卡片不因生成而移动，补充材料链接与旧标签页配置同步工作。

## 待确认

- 无。用户已明确要求新增方法与贡献解读、补充材料链接，并要求一并修复旧页面 AI 配置状态不同步问题。

## 实现与验证结果

待实现完成后补充。
