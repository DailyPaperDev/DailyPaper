---
id: DP-022
title: 论文卡片信息降噪、图标化与评分折叠交互
status: in_progress
priority: P1
area: frontend/ui
created: 2026-12-20
dependencies:
  - DP-004
  - DP-020
  - DP-021
owner: Claude
branch: task/DP-022-card-ui-icons-rating
claimed_at: 2026-12-20
---

# DP-022 论文卡片信息降噪、图标化与评分折叠交互

## 目标

减少论文卡片中的重复与低价值文字信息，保留摘要、方法、贡献的完整多行阅读体验；将工具型入口统一为柔和图标（资料来源采用适合的通用/品牌图标，缺失图标时使用单字徽标）；评分在未评分时展示完整五档，评分后折叠为当前选择并在悬停/聚焦时动画展开重选。

## 范围

1. **卡片信息重排**：移除独立 DOI 文本行（标题保留 DOI 跳转，悬停/聚焦显示轻微外链提示）；主题标签移至顶部元信息行；补充材料仅在存在直达 `supplementaryUrl` 时显示附件入口；摘要、方法、贡献保持现有完整多行、行数限制、展开/收起与要点列表，不改为单行。
2. **图标体系**：新增静态图标映射（通用图标采用 Lucide 风格线性图标，品牌来源采用 Simple Icons，缺失品牌图标或附件使用单字徽标如 `附`、`数`、`链`），按 URL 域名/标签识别 GitHub、GitLab、Gitee、Hugging Face、Kaggle、Zenodo、Figshare、OSF、Mendeley、ORCID、arXiv、PubMed 等；PDF 仅显示状态图标，收藏工具复用状态并去除重复 PDF 文本入口；展开、翻译、AI 生成、复制提示词、保存笔记、收藏等改为图标按钮并提供 tooltip/`aria-label`。
3. **评分交互**：未评分显示五档；评分后折叠为当前档位；桌面悬停/键盘聚焦动画展开五档可重选，移出/失焦收回；点击其他档位更新并折叠，点击当前档取消评分回到未评分完整五档；移动端首次点击折叠档先展开再选择；支持键盘、`aria-pressed`、`aria-expanded`、`prefers-reduced-motion`。
4. **样式与文档**：更新 `styles.css` 保持现有浅色视觉基线与响应式无溢出；保留关键 DOM 钩子；同步更新 `AGENTS.md`、`docs/architecture/frontend.md`、`docs/features/paper-reading.md`、`docs/features/recommendations.md`、`docs/workflows/verification.md` 与任务索引。
5. **验证**：后端完整测试、前端 typecheck/build、真实浏览器 1280px 与 390px 回归（图标识别/tooltip、评分折叠与悬停展开、移动端、Console 无错误、无横向溢出）。

## 验收标准

- [ ] 卡片不再显示独立 DOI 文本、PDF 文字入口和无直达链接的补充材料回落入口。
- [ ] 资源/操作图标按类型正确区分（GitHub 与 GitLab 等不同），缺失品牌图标/附件使用单字徽标；所有纯图标按钮有 tooltip 与无障碍标签。
- [ ] 摘要、方法、贡献保持现有完整多行阅读布局与展开/收起交互。
- [ ] 评分未评分显示五档；评分后折叠为选中档；悬停/聚焦动画展开可重选；移动端可展开选择；取消评分恢复五档。
- [ ] 收藏工具移除重复 PDF 文本入口并与卡片 PDF 图标状态一致。
- [ ] 后端测试、前端 typecheck/build 与 1280/390 真实浏览器验证通过；文档与任务记录同步更新。
