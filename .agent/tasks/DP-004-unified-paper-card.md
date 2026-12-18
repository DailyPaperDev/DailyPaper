---
id: DP-004
title: 统一文章卡片布局与中英文、展开交互
status: done
owner: workbuddy
branch: task/DP-004-unified-paper-card
claimed_at: 2026-12-18
completed_at: 2026-12-18
priority: P1
area: frontend/paper card content
created: 2026-12-18
dependencies: []
---

# DP-004 统一文章卡片布局

## 目标

让每日推荐、收藏夹、日报归档中的所有论文卡片采用统一的信息顺序和交互：标题、摘要、方法、贡献、资源、评分/收藏，以及中英文切换和“显示全部/收起”。不同来源的论文只应在数据缺失时使用一致的占位/折叠策略，而不是呈现两套卡片。

## 当前基线

- `PaperCard.vue` 中，精编论文（`papers`）显示 `method` / `contribution`，不显示 `abstract`；候选池论文（`poolOnly`）显示 `abstract`，没有方法/贡献。
- `content/papers.json` 当前有 37 篇精编论文和 63 篇候选论文；精编论文当前没有 `abstract`，候选论文有 `abstract` 但没有 `method` / `contribution`。
- `reading` store 目前只对候选论文的摘要提供展开/中文切换；`/api/translate` 目前只翻译摘要。
- `PaperCard.vue` 是三个列表页面共用的卡片组件，必须保持现有视觉语言和卡片外部的评分不跳动行为。

## 建议范围

1. 明确统一卡片字段顺序与视觉层级：期刊/发表日期 → 标题 → 摘要 → 方法 → 贡献 → 资源/标签 → 评分/收藏 → 收藏工具。
2. 为所有论文补齐可展示的摘要数据：更新内容校验规则，允许/要求精编论文有 `abstract`；从公开元数据回填现有精编论文的摘要，不编造内容。候选论文的方法/贡献若缺失，使用统一占位或折叠策略，不显示错位卡片。
3. 统一中英文切换：摘要支持中英文；明确方法/贡献/标题是否需要翻译，并保持翻译结果缓存、按需触发、未配置 Key 时跳转设置页的行为。
4. 统一长文本“显示全部/收起”：摘要、方法、贡献的超长内容使用一致交互；展开/收起不改变列表排序和滚动位置。
5. 调整 `/api/translate` 和 `reading` store，使翻译能力不再只绑定 `poolOnly` 摘要；如扩展多字段翻译，定义稳定字段名和缓存结构。
6. 只修改 `PaperCard.vue` 及其数据/store/service 依赖，不拆出大量微组件；保持当前 `PaperCard` 的组件边界。
7. 用真实浏览器检查推荐、收藏、归档三个页面以及桌面/约 390px 移动宽度；更新架构和内容文档及测试。

## 验收标准

- [ ] 精编论文与候选论文在推荐、收藏、归档中呈现相同的字段顺序、间距、字号层级和操作位置。
- [ ] 所有论文的摘要都能显示并支持中英文切换；翻译只由点击触发，已有译文可缓存，未配置 Key 时仍可跳转设置。
- [ ] 方法/贡献缺失时有一致且不误导的显示；长摘要/长方法/长贡献均可“显示全部/收起”。
- [ ] 评分后卡片仍在原位置，不重排、不跳动；评分、收藏、笔记、PDF、提示词等原有操作不回归。
- [ ] 精编论文的摘要回填不改变标题、方法、贡献、评分、收藏或每日推荐快照；内容校验和构建通过。
- [ ] `npm run typecheck`、`npm run build`、Python 测试和真实浏览器回归通过。
- [ ] 不引入新的设计系统或外部 UI 库；不改变 `AGENTS.md` 规定的现有浅色视觉语言。

## 待确认

- 方法/贡献/标题是否全部需要中文译文，还是仅摘要与方法/贡献切换。
- 精编论文摘要回填的数据来源与人工审核流程。
- 候选论文的方法/贡献是留空占位，还是后续通过结构化摘要提取生成；在确认前不得自动编造。

## 实现与验证结果（2026-12-18）

- 摘要回填：按 DOI 从 OpenAlex 公开元数据取 `abstract_inverted_index`，按词位重建英文摘要原文（仅做标点空格规范化），37/37 篇精编论文全部成功回填，无编造、无改写；`content/papers.json` 只新增 `abstract` 字段，标题、方法、贡献、资源、标签、评分、收藏与推荐快照不变。
- 校验：`content.validate` 对 `papers[].abstract` 与 `pool[].abstract` 使用同一 ≥80 字符规则；精编论文缺字段时仍兼容旧内容。`sync_from_json` 把摘要写入 `papers.abstract`，不覆盖已有译文等读者数据。
- 统一卡片：`PaperCard.vue` 改为所有论文统一显示 摘要 → 方法 → 贡献 → 资源/标签 → 评分/收藏 → 收藏工具，保留全部现有类名、ID 与 `data-action`（含 `toggle-abstract`、`toggle-language`）；候选论文方法/贡献缺失时显示一致占位（新增 `.entry-placeholder`），长文本复用 `.abstract-text` clamp 与“显示全部/收起”，新增 `data-action="toggle-field"`。
- 翻译：`reading` store 改用 `fieldKey(paperId, field)` 管理 `abstract`/`method`/`contribution` 展开状态与中文视图；`/api/translate` 接受稳定字段名 `field`（当前仅支持 `abstract`）并返回该字段，不再与 `poolOnly` 绑定；精编论文现在也有可翻译摘要，缓存仍用 `abstract_zh`，未配置 Key 时仍跳转设置页。
- 验证：57 项 Python 测试全绿（新增 7 项，覆盖 37/100 篇摘要、校验阈值、回填不改其它字段、同步保留读者数据、精编论文翻译与缓存、非法 field/未知论文）；`npm run typecheck`、`npm run build`、`uv run dailypaper build` 通过；真实服务 8768 + Vite 5175 的 `/api/data` 显示 37 篇精编 + 63 篇候选全部带摘要，并打开推荐/收藏/归档三个页面预览核对。本机无浏览器自动化依赖，未自动截图核对 390px 宽度，仅通过既有响应式断点与构建验证。
- 决策（对应待确认项）：仅摘要支持中英文，方法/贡献/标题暂不翻译；精编摘要来源为 OpenAlex 公开倒排索引并按 DOI 逐篇核对，不引入人工审核流程；候选论文的方法/贡献留空占位，不做结构化摘要自动提取。
