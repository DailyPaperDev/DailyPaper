---
id: DP-012
title: AI 生成方法与贡献解读、补充材料链接与 AI 状态同步修复
status: done
owner: lead
branch: task/DP-012-ai-insights-supplement
claimed_at: 2026-12-19
completed_at: 2026-12-19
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

- [x] 新增 `POST /api/interpret`，接受 `paperId` 和 `field`（`method` | `contribution`）；用当前默认 provider 生成简体中文解读并保存到 `papers.method` / `papers.contribution`；已有内容直接返回缓存，不重复调用模型、不覆盖已有内容；不存在论文、空摘要、未配置 provider 等返回明确错误；调用失败时不写入空内容。
- [x] 提示词明确要求仅依据论文标题和摘要、不得编造摘要未提供的实验细节；方法和贡献分别使用不同的问题指引。
- [x] `/api/data` 暴露 `methodGeneratedAt`、`contributionGeneratedAt`、`insightModel` 与 `supplementaryUrl`（如有）；生成或补充材料解析不得改变推荐快照或列表顺序。
- [x] `PaperCard.vue` 对所有论文显示 `method` / `contribution`；缺失字段提供「AI 生成方法解读」/「AI 生成贡献解读」按钮，显示生成中状态，成功后原地更新，失败用现有 toast 展示安全错误；展示 AI 生成标记。
- [x] 未配置 AI 时点击生成会跳转设置页并记住待生成字段；保存 provider 后自动返回并继续生成；旧标签页在窗口重新聚焦/轮询后能通过包含 `aiConfigured` 的签名感知配置变化，不再提示未配置。
- [x] DOI 下方显示「补充材料」链接（新标签页打开）；若论文有 `supplementaryUrl` 用直达链接，否则回落到 `https://doi.org/{doi}`。预置/解析的链接必须来自可核实页面。
- [x] 更新 `README.md`、`docs/architecture.md`、`AGENTS.md`（交互不变量）与任务索引；补充离线测试。
- [x] `python -m unittest discover -s tests -v`、`npm run typecheck`、`npm run build` 通过；真实浏览器验证桌面与约 390px 宽度，确认卡片不因生成而移动，补充材料链接与旧标签页配置同步工作。

## 待确认

- 无。用户已明确要求新增方法与贡献解读、补充材料链接，并要求一并修复旧页面 AI 配置状态不同步问题。

## 实现与验证结果

- 后端：`db.py` 新增 `PaperInsight` 1:1 附属表（由 `init_db` 的 `create_all` 自动创建，不改既有 `papers` 列），`load_papers` 序列化 `methodGeneratedAt`、`contributionGeneratedAt`、`insightModel`、`supplementaryUrl`；`store.py` 新增 `get_insight_source` / `set_generated_insight`。`ai.py` 新增 `generate_insight` 与 `INSIGHT_INSTRUCTIONS`：method 用 3–6 个要点、contribution 用 2–5 个要点，逐行以 `- ` 开头，仅依据标题与摘要，专业术语保留英文原词，并禁止自我纠正/思考过程。`api.py` 新增 `POST /api/interpret`：按 `paperId:field` 加锁、已有正文直接返回缓存、空摘要/未知论文/未配置 provider 与模型错误分别给安全错误码；失败不写入空内容。`recommend.py` 对带生成时间戳的字段跳过文本特征，AI 生成不改变推荐分数、`featureCount`、hints 或快照顺序（测试断言生成前后 recommendation/hints 完全相等）。
- 前端：新增 `frontend/src/services/insights.ts` 与 `domain/insights.ts`（把 `- `、编号列表行转成展示要点）；`stores/reading.ts` 新增 `generatingInsights`、`pendingInsight`、`generateInsight`；`stores/settings.ts` 保存 provider 后恢复待翻译与待生成的 AI 动作；`PaperCard.vue` 对全部论文显示方法与贡献 `<ul class="insight-points">` 要点列表，缺失字段显示「AI 生成方法解读」/「AI 生成贡献解读」按钮、生成中禁用、成功后原地更新并标「AI 生成 · 仅供参考」，保留 6 行折叠与「显示全部/收起」；DOI 下方增加「补充材料 ↗」（`supplementaryUrl` 优先，否则 `https://doi.org/<doi>`，新标签页、noopener）。`contentSignature` 加入 `aiConfigured`，旧标签页可在轮询/聚焦时同步 AI 配置状态。
- 数据：`runtime/radar.db` 已通过 ORM 写入 10 篇当前论文的补充材料直达 URL（来自 Springer Nature 文章页的 `static-content.springer.com/esm/...MOESM...` 链接）；其余 8 篇没有可核实直达地址，卡片显示 DOI 回落链接。重启后 `paper_insights` 由 `init_db` 自动创建，原有 18 篇论文、译文与 provider 配置保留。运行库中原有的 3 个旧段落格式生成字段已用新提示词重生成成要点列表（每个字段 5 条，保留英文术语），没有改动人工内容或其它论文。
- 验证：新增 `tests/test_paper_insights.py` 6 项通过；`npm run typecheck`、`npm run build` 通过；真实 Chrome（桌面 1440px 与 390px）验证 18 张卡片、方法与贡献的 disc 要点列表、AI 标记、生成按钮、10 个直达 + 8 个 DOI 回落补充材料链接全部位于 DOI 下方、390px 无横向溢出、无控制台异常或失败响应。完整 Python 套件 91 项中 85 项通过，6 项为上游既有 Windows 平台失败（备份 `os.fsync` 5 项、`0600` 权限断言 1 项，相关文件未被本任务修改）。
- 已知边界：补充材料直达 URL 是当前运行库的已核实缓存；后续新采集的论文若没有缓存，会自动显示 DOI 回落链接（仍为可点击的「补充材料」入口），不会伪造直达地址。
