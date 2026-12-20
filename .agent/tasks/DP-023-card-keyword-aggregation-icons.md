---
id: DP-023
title: 卡片关键词聚合与资源图标精细交互
status: done
priority: P1
area: fullstack
created: 2026-12-20
dependencies:
  - DP-020
  - DP-022
owner: Claude
branch: task/DP-023-card-keyword-aggregation-icons
claimed_at: 2026-12-20
---

# DP-023 卡片关键词聚合与资源图标精细交互

## 目标

在 DP-022 的统一论文卡片基础上增加关键词点击聚合能力：规范化存储论文主题词并支持按关键词聚合论文，卡片右上角关键词可点击并跳转到论文池的聚合结果；同时精细打磨卡片右下角资源图标：完整标题 tooltip 显示在图标上方且不被指针遮挡、按图标类型高亮图标本身颜色、PDF 使用明确的 PDF 图标并红色高亮、修复 Zenodo 等渲染异常的图标、同类型多链接合并为一个图标并带数量角标与可点击链接面板。

## 范围

1. **数据库与后端**：新增规范化的关键词/论文关联表（`keywords`、`paper_keywords`）及幂等回填；论文标签写入时同步关联；`/api/pool` 支持 `keyword` 聚合筛选并返回规范化关键词；新增 `/api/keywords` 聚合计数接口；覆盖迁移回填、筛选、分页与异常关键词测试。
2. **前端关键词聚合**：卡片顶部关键词改为可点击按钮；点击后跳转论文池并按关键词聚合展示全部相关论文；论文池保存 `keyword` 筛选、路由同步、显示当前关键词聚合条与清除操作；服务端分页与日期/期刊/搜索/排序兼容。
3. **图标交互**：移除原生 `title` 图标名提示，改用图标上方自定义 tooltip 显示完整可读标题；tooltip 不被鼠标遮挡、不拦截交互；为每类资源/操作配置图标本身 hover/focus 高亮色；PDF 使用明确的 PDF 图标并在 hover 时红色高亮；审计并修复所有图标（尤其 Zenodo）渲染问题。
4. **重复图标聚合**：同类型多个资源链接合并为单个图标并在右上角显示数量角标；点击或鼠标悬停/键盘聚焦在图标上方展示链接面板，列出每个链接并可点击打开。
5. **回到顶部**：追加全局右下角圆形向上箭头按钮，仅在滚动到页面底部附近时显示，点击平滑回到顶部并隐藏（不新增组件、不改变路由/页签，桌面与移动端不溢出，打印与 PDF 覆盖层下隐藏）。
6. **样式与文档**：保持现有浅色视觉基线、六组件约束与关键 DOM 钩子，适配 1280px 与 390px；同步更新 `AGENTS.md`、`README.md`、`docs/README.md`、架构/功能/验证文档与任务索引。
7. **验证**：后端完整测试、前端 typecheck/build、真实浏览器 1280px 与 390px 验证（关键词点击聚合与清除、tooltip 位置与完整标题、图标渲染与高亮颜色、分组图标数量与链接面板、回到顶部按钮、无 Console 错误与横向溢出）。

## 验收标准

- [x] 规范化关键词表与关联表可幂等回填既有论文标签，采集新论文时同步写入；`/api/pool?keyword=` 仅返回包含该关键词的论文并保持分页与排序正确；`/api/keywords` 返回聚合计数。
- [x] 卡片关键词为可点击控件，点击后进入论文池关键词聚合视图，可清除并与其他筛选/分页/路由协同。
- [x] 所有图标 hover/focus 显示完整标题且提示位于图标上方、不被指针遮挡；图标本身按类型高亮，PDF 使用明确的 PDF 图标并红色高亮；Zenodo 与全部图标在 16px 下渲染正常。
- [x] 同类型多链接仅显示一个图标 + 数量角标，悬停/点击/聚焦展示包含全部可点击链接的面板。
- [x] 滚动到页面底部附近时右下角显示圆形向上箭头按钮，点击平滑回到顶部并隐藏；桌面与移动端无溢出。
- [x] 后端测试、前端检查与 1280/390 真实浏览器验证通过，文档与任务记录同步。


## 实现与验证记录

### 实现摘要

- **数据库与后端**：`db.py` 新增 `Keyword`（唯一 `normalized`，展示名 `name`）与 `PaperKeyword`（组合主键、`position`、`keyword_id` 索引、级联删除）；`normalize_keyword` 使用 NFKC + 小写 + 空白合并，`keyword_pairs` 保序去重；`sync_paper_keywords` 镜像标签并清理过期关联，`sync_all_paper_keywords` 在 `init_db` 建表后幂等回填/修复旧库；采集写入在事务内同步关键词，测试夹具同步生成。`/api/pool` 新增 `keyword` 参数（服务端规范化匹配、与日期/期刊/搜索/排序/分页组合，响应回传规范展示名）；新增 `GET /api/keywords` 返回按论文数降序的聚合计数；新增 `tests/test_keyword_aggregation.py` 并扩展采集测试断言。
- **前端关键词聚合**：`PaperCard.vue` 顶部关键词改为 `.entry-tag-btn` 可点击按钮（`data-action="aggregate-keyword"`/`data-keyword`，点击 `router.push({ name: "daily", query: { keyword } })`）；`services/pool.ts` 传递 `keyword`，`types/api.ts` 增加 `PoolPageResponse.keyword` 与关键词类型；`stores/pool.ts` 增加 `keyword`、`setRouteFilters`、`setKeyword`，筛选参数随分页请求提交；`PaperPoolPage.vue` 将 `route.query.keyword` 与日期参数同步，重置筛选同时清关键词；`PoolControls.vue` 显示 `#keyword-filter`（#词、共 N 篇、清除）并在日期切换时保留关键词查询，清除时保留日期。
- **图标与 tooltip**：`icons.ts` 新增 `file-pdf`（MDI PDF 标记）、以 Academicons 方形 `ze` 替换微小 Zenodo 字标、以 Font Awesome `k` 替换微小 Kaggle 字标，并按各自 viewBox 适配；资源识别补充 DOI 前缀（Zenodo/Figshare/OSF/Dryad）、NCBI 路径规则、软件包/数据/文档规则与完整 tooltip 构造（类型 + 完整标签或紧凑 URL，去重，不显示裸图标名）。新增 `domain/tooltip.ts` 委托层（`data-tooltip`，固定定位在目标上方、视口夹紧、`pointer-events:none`，不拦截指针）；所有图标按钮改用 `data-tooltip` + `aria-label`（不再用原生 `title`），并按类型设置图标自身 hover/focus 高亮色（PDF 红色、GitHub 深色、GitLab 橙红、Zenodo/Kaggle 蓝、Hugging Face 琥珀等）；FavoriteTools 同步颜色与 tooltip。
- **同类型链接分组**：`PaperCard.vue` 按图标/徽标键聚合资源链接；同类型多链接只渲染一个 `.resource-group-btn` 图标并在右上角显示 `.resource-count-badge` 数量；悬停/聚焦/点击在上方显示固定定位 `.resource-panel`（标题 + 每条链接名称/紧凑 URL，均可点击打开），支持移入面板保持、移出延迟关闭、点击固定/收起、外部点击/滚动/缩放/Escape 关闭、键盘 Tab 进入链接与 Escape 恢复焦点，面板与 tooltip 均按视口夹紧。
- **回到顶部**：`App.vue` 渲染 `.back-to-top` 圆形按钮（Lucide `arrow-up`），在 `scrollTop > 120` 且距底 ≤160px 时显示（`requestAnimationFrame` 节流，路由/尺寸变化同步），固定右下角（桌面 24px / 移动 16px，40px/38px 圆形），点击平滑回顶（`prefers-reduced-motion` 直接跳转）并隐藏；PDF 覆盖层打开与打印时隐藏。
- **文档**：同步更新 `AGENTS.md`、`README.md`、`docs/README.md`、`docs/architecture/backend.md`、`docs/architecture/data.md`、`docs/architecture/frontend.md`、`docs/features/collection.md`、`docs/features/paper-reading.md`、`docs/workflows/verification.md` 与任务索引。

### 验证记录

- 后端完整测试：`uv run python -m unittest discover -s tests -q` → `Ran 138 tests in 70.359s` / `OK`（含新增关键词回填/幂等/NFKC/聚合计数/组合筛选与采集写入同步测试）。
- 前端检查与构建：`npx vue-tsc --noEmit --noUnusedLocals --noUnusedParameters`、`npm run typecheck`、`npm run build` 全部通过（93 modules，构建约 786ms）。
- 真实浏览器（临时后端 8766 + 临时 Vite 5174 + Headless Chromium CDP，合成 100 篇数据库并含多 GitHub/Zenodo、PDF、补充材料与收藏场景；1280×900 与 390×844）：
  - 图标：`iconSvg` 全部 27 个图标在 44px 与 16px 下渲染审计通过；Zenodo 显示方形 `ze`、Kaggle 显示 `k`、PDF 显示清晰 `PDF` 标记；资源识别覆盖 GitHub/GitLab/Zenodo/Figshare/OSF/Dryad/GEO/Kaggle/补充材料/未知链接，tooltip 均为完整标题且无重复类型前缀。
  - 图标 hover 与 tooltip：真实鼠标移动验证 PDF 高亮 `rgb(217,45,32)`、GitHub `rgb(24,23,23)`、Zenodo `rgb(22,130,212)`、GitLab `rgb(226,67,41)`、Kaggle `rgb(11,154,214)`、Dryad/数据绿、补充材料紫、收藏琥珀、翻译青、AI 生成紫、复制/保存绿；tooltip 均位于图标上方且不被指针覆盖（如 PDF tooltip 底 592.8 < 图标顶 599.5），390px 左右两端 tooltip 夹紧在视口内（8–175 / 317–379）。
  - 分组链接：GitHub 3 条、Zenodo 2 条分别合并为单图标 + 数量角标，悬停面板显示 3/2 条可点击链接与紧凑 URL，面板位于图标上方并夹紧视口（390px x=10–193）；移入面板保持打开、移出关闭、点击固定、外部点击关闭；键盘 Tab 聚焦分组按钮展开面板、Tab 进入首条链接（名称+URL）、Escape 关闭并把焦点归还按钮。
  - 关键词聚合：点击“长读长”跳转 `/daily?keyword=长读长`，显示 `#keyword-filter`（共 7 篇）与结果行；带日期 `2026-12-18` 时路由为 `/daily/2026-12-18?keyword=长读长` 且仅 1 篇；清除关键词保留日期 `/daily/2026-12-18`（6 篇），回到全部日期清除后 `/daily`（121 篇/10 卡片）；`/api/keywords` 计数与 `/api/pool?keyword=` 一致，无 Console 错误。
  - 回到顶部：页面中部不显示；滚到底部显示圆形按钮（桌面 40px、右下 24px/右侧夹紧含滚动条；390px 38px、右 16/下 18），含向上箭头与“回到顶部”tooltip；点击后 `scrollY` 平滑回到 0 并隐藏；390px 无横向溢出。
  - 收藏夹 `FavoriteTools` 图标 tooltip/高亮正常，推荐页/偏好页切换无 Console 错误与横向溢出；`/daily` 与 390px 下无横向溢出。
