---
id: DP-022
title: 论文卡片信息降噪、图标化与评分折叠交互
status: done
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

- [x] 卡片不再显示独立 DOI 文本、PDF 文字入口和无直达链接的补充材料回落入口。
- [x] 资源/操作图标按类型正确区分（GitHub 与 GitLab 等不同），缺失品牌图标/附件使用单字徽标；所有纯图标按钮有 tooltip 与无障碍标签。
- [x] 摘要、方法、贡献保持现有完整多行阅读布局与展开/收起交互。
- [x] 评分未评分显示五档；评分后折叠为选中档；悬停/聚焦动画展开可重选；移动端可展开选择；取消评分恢复五档。
- [x] 收藏工具移除重复 PDF 文本入口并与卡片 PDF 图标状态一致。
- [x] 后端测试、前端 typecheck/build 与 1280/390 真实浏览器验证通过；文档与任务记录同步更新。


## 实现与验证记录

### 实现摘要

- **图标体系**：新增 `frontend/src/domain/icons.ts`，本地内联 Lucide 通用图标（ISC 许可证与许可见文件头注释）和 Simple Icons 品牌图标（CC0，GitHub、GitLab、Gitee、Bitbucket、Hugging Face、Kaggle、Zenodo、Figshare、OSF、Mendeley、ORCID、arXiv、PubMed），无运行时网络/CDN 请求。`resolveResourceIcon` 优先按域名、其次按标签识别资源，Dryad 等无品牌图标来源用 `数`、附件/补充材料用 `附`、无法解析链接用 `链` 单字徽标；未知代码/数据/外链分别回退 `code`/`database`/`external-link`。
- **卡片信息重排**：`PaperCard.vue` 删除独立 DOI 文本、`.entry-foot` 资源文本和补充材料 DOI 回落入口；标题唯一指向 DOI，悬停/聚焦显示轻微外链图标；标签移至顶部元信息行（`role="list"` + 实际分隔符）；摘要、方法要点与贡献要点保持完整多行与展开/收起；展开/翻译/AI 生成改为图标按钮并提供 `title`/`aria-label` 与加载旋转图标。
- **底部工具与收藏**：`.entry-actions` 左侧评分、右侧 `.entry-tools` 图标（PDF 本地/远程状态、资源、直达补充材料、收藏）；`FavoriteTools.vue` 删除重复 PDF 文本入口，仅保留下载本地（远程无本地时）、查找/重新查找 PDF、复制提示词、笔记与保存图标，统一复用主卡片 PDF 图标。
- **评分折叠交互**：未评分显示五档；选中后折叠为当前档位；桌面鼠标悬停或键盘聚焦用 CSS max-width/透明度过渡展开五档重选，移出/失焦收回；点击其他档更新并折叠，点击当前档取消并恢复五档；触屏首次点击折叠档先展开再选择/取消；支持 `aria-pressed`、`aria-expanded`、Escape 收起和 `prefers-reduced-motion`。
- **样式与文档**：更新 `styles.css`（图标按钮/徽标/多行保持/响应式换行），清理旧资源文字与重复 PDF 样式；同步 `AGENTS.md`、`README.md`、`docs/README.md`、`docs/architecture/frontend.md`、`docs/features/paper-reading.md`、`docs/features/recommendations.md`、`docs/workflows/verification.md`。

### 验证记录

- 后端完整测试：`uv run python -m unittest discover -s tests -q` → `Ran 134 tests in 58.987s` / `OK`。
- 前端检查与构建：`npx vue-tsc --noEmit --noUnusedLocals --noUnusedParameters`、`npm run typecheck`、`npm run build` 全部通过（92 modules，构建约 714ms；`PaperCard` chunk 59.27KB / gzip 22.82KB）。
- 真实浏览器（临时后端 8766 + 临时 Vite 5174 + Headless Chromium CDP，合成 100 篇数据库，配置 GitHub/GitLab/Zenodo/Dryad/未知资源链接、直达补充材料、远程/本地 PDF）：
  - 1280×900：无独立 DOI 文本/`.doi-link`/`.entry-foot`；标签在顶部元信息行并可访问（`genomics·topic-0`）；工具图标 title/aria 正确，GitHub 与 GitLab SVG 不同，Dryad `数`、补充材料 `附`，本地 PDF `file-check`、远程 PDF `file-text`；摘要保持 `-webkit-line-clamp: 6` 多行（高约 74.8px）且方法要点正常；未评分五档可见，点击 4 档后仅选中档可见（1 可见/4 隐藏），鼠标 pointerenter 展开五档（宽 68/68/43/56/68），pointerleave 收回，重选 2 档成功，点击当前档取消恢复五档无选中；键盘 Tab 聚焦选中档 `:focus-visible` 展开五档，Escape 收起并保留焦点；触屏点击折叠档先展开、再次点击取消；收藏后 `FavoriteTools` 仅显示下载/复制图标且无重复 PDF 文字，无 PDF 收藏项显示查找/复制图标，保存笔记 toast“笔记已保存”；关闭翻译/总结后对应图标与解读区隐藏；Console 无错误、无横向溢出。
  - 390×844：论文池页面 `scrollWidth === innerWidth === 390`，卡片宽 360、操作区宽 334、工具组宽 238 自动换行，无横向溢出；Console 无错误。
