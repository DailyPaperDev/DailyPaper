---
id: DP-026
title: 页面与操作 URL 状态同步
status: done
priority: P1
area: frontend
created: 2026-12-20
dependencies:
  - DP-025
owner: Claude
branch: task/DP-026-url-state-sync
claimed_at: 2026-12-20
---

# DP-026 页面与操作 URL 状态同步

## 目标

把前端页面与主要操作状态反映到 URL（路径或查询参数）：刷新页面、复制链接或使用浏览器前进/后退时，能恢复当前页面、筛选、排序、分页、展开/译文、隐藏项、首次引导步骤、设置面板、PDF 打开与阅读位置等状态，不因刷新丢失。

## 范围

1. **统一 URL 查询工具与安全校验**：新增纯解析/序列化 helper（`domain/urlState.ts`）与串行路由写入 helper（`composables/useUrlQuery.ts`）；校验 ID、枚举、分页与长度，忽略/规范化无效参数，保留无关参数，使用 `router.replace` 避免筛选操作污染历史。
2. **推荐/收藏/论文池**：推荐页 `date`、`page`、`pageSize`；收藏夹 `page`、`pageSize`；论文池保留日期路径并同步 `q`、`keyword`、`journal`、`sort`、`page`、`pageSize`；全局 `hidden=1` 同步推荐/收藏/偏好隐藏显示状态；卡片展开 `open` 与中文译文 `zh` 同步，刷新后保持展开/译文视图。
3. **PDF 阅读器**：覆盖层打开状态 `pdf=<paperId>` 与 `pdfPage`（1 基）、`pdfZoom`（百分比）、`pdfFit=1`、`pdfNotes=0/1`、`pdfAnnotation=<id>` 同步；刷新后重新打开同一 PDF 并恢复页码/缩放/适合宽度/标注侧栏/选中标注；关闭时清理全部 PDF 参数；纸面保持原色。
4. **设置与首次引导**：设置页同步 `journals=1`、`schedule=1`、`paths=1`、`provider=new|<id>`、`advanced=1`、`tech=1`，刷新后保持展开的编辑区/当前编辑 provider/高级折叠；首次引导与重放同步 `onboarding=1..4` 与 `collect=1`，刷新后回到同一步骤并从 URL 恢复重放状态。
5. **边界**：API Key、笔记草稿、偏好关键词/描述草稿、数据目录输入等敏感或长文本表单草稿不写入 URL；tooltip/资源浮层/删除二次确认等瞬态状态不写入 URL；主题/每页条数等本地偏好仍由 `localStorage` 持久化，页面列表同时把非默认 `pageSize` 写入 URL。
6. **验证与文档**：后端测试、`npm run typecheck`、`npm run build` 与真实浏览器（1280px/390px）刷新/深链/前进后退/浅深主题验证；同步更新 `README.md`、`AGENTS.md`、`docs/architecture/frontend.md`、功能文档、`docs/workflows/verification.md` 与本任务/任务索引。

## 验收标准

- [x] 推荐页、收藏夹、偏好页筛选/分页/隐藏显示状态变化即时体现在 URL；刷新后状态与数据一致。
- [x] 论文池的日期、搜索、关键词聚合、期刊、排序、分页、每页条数均在 URL 中；刷新、直接打开深链、浏览器前进/后退与关键词跳转行为正确，无重复请求风暴或状态回退。
- [x] 卡片展开的摘要/方法/贡献与中文译文视图可通过 `open`/`zh` 恢复；跨页面导航后不残留无关参数。
- [x] PDF 打开后 URL 含 `pdf`；页码、缩放/适合宽度、侧栏开合、选中标注同步到 URL；刷新能重开并恢复视图，关闭后 PDF 参数完全清理；移动端抽屉开合也可恢复。
- [x] 设置页展开的期刊/采集时间/数据目录编辑区、provider 新建/编辑与高级/技术折叠刷新后保持；首次引导步骤与重放可刷新恢复，完成或跳过后 URL 清理干净。
- [x] 无效/超长/恶意 query 被安全忽略或规范化；敏感表单草稿不进入 URL；无 Console 错误；1280px 与 390px 无横向溢出，浅色/深色界面保持既有基线。
- [x] 测试、构建与浏览器验证通过；文档与任务记录同步；仅通过 PR 合并到 main。

## 实现记录

- 新增 `frontend/src/domain/urlState.ts`：`parsePoolRouteState`/`parseListRouteState`/`parseRecommendRouteState`（真实 ISO 日期校验）、`parseOpenFields`/`parseZhPaperIds`、PDF/首次引导/设置解析与安全 ID、长度/数量/范围限制；无效值忽略或规范化。
- 新增 `frontend/src/composables/useUrlQuery.ts`：`applyQueryPatch`、`currentRouteTarget`、串行 `router.replace` 队列与 `useRouteWriter`（保留无关 query/hash，相同 `fullPath` 跳过，`isWriting()` 保护页面 watcher）。
- 新增 `frontend/src/composables/useUrlStateSync.ts` 并在 `App.vue` 挂载：全局 `hidden`、卡片 `open`/`zh`、PDF `pdf*`、首次引导 `onboarding`/`collect` 同步；离开卡片路由清理 `open`/`zh`，无效 `pdf*` 清理，引导完成/后退清理并支持重放关闭。`stores/reading.ts` 增加 `setExpandedKeys`/`setChineseKeys`，`stores/onboarding.ts` 增加 `collectionStarted`、`open(startStep, started)` 与 `closeReplay`。
- 列表页：`RecommendPage.vue`/`recommendation.ts` 同步 `date`/`page`/`pageSize` 并新增 `applyRouteState`；`FavoritesPage.vue`/`favorites.ts` 同步 `page`/`pageSize`；`PaperPoolPage.vue`/`pool.ts` 同步路径日期与 `q`/`keyword`/`journal`/`sort`/`page`/`pageSize`（`applyRouteState` 取代旧 `setRouteFilters`），`PoolControls.vue` 仅写 store。
- 设置与引导：`SettingsPage.vue` 同步 `journals`/`schedule`/`paths`/`provider`/`advanced`/`tech`，刷新恢复展开/编辑 provider，提交/取消清理；`OnboardingPage.vue` 使用 `onboarding.collectionStarted`，步骤/重放/采集状态同步 URL。
- PDF：`PdfViewer.vue` 打开/关闭同步 `pdf`，监听 Stage 状态写 `pdfPage`/`pdfZoom`/`pdfFit`/`pdfNotes`/`pdfAnnotation`；文档就绪后 `applyPendingView()` 一次性恢复页码/缩放/适合宽度，标注加载后恢复选中（不存在则清理），窄屏默认关闭侧栏并写 `pdfNotes=0`；关闭/`Escape` 保留底层列表参数。
- 浏览器验证期间修复：无效 `pdf` 参数未清理、无效/重复 `open`/`zh` 与无效日期/首次引导参数未规范化（路由变化时主动规范写回，日期解析拒绝非法日历日期）。

## 验证记录

- 后端：`uv run python -m unittest discover -s tests -q` — 142 tests OK。
- 前端：`npm run typecheck`、`npm run build` 通过。
- 真实浏览器（Headless Chromium CDP，1280×900 与 390×844，临时数据目录与临时端口，不触碰 `runtime/`）：
  - 推荐页/收藏夹：日期切换与刷新、`date`/`page`/`pageSize` 深链、越界页码收敛、日期切换重置页码、`hidden=1` 跨页保持与关闭、匹配 0 或非法参数时 URL 规范化。
  - 论文池：日期路径切换/回到全池、`q` 防抖（搜索仅 1 次 `/api/pool` 请求且刷新保留输入）、`keyword`（卡片 tag 跳转、深链、清除保留日期）、`journal`、`sort`、`page`/`pageSize` 刷新、越界页码收敛、组合筛选、浏览器前进/后退恢复。
  - 卡片：`open` 展开摘要刷新恢复、`zh` 中文译文切换/刷新/关闭、深链展开/译文恢复、混乱 token 排序去重、离开卡片路由清理、非卡片路由返回恢复。
  - 设置页：各面板/折叠/新建与编辑 provider 深链与刷新恢复、取消/提交清理、无效 provider 清理、API Key/路径/模型草稿不进入 URL。
  - 首次引导：步骤 1–4 深链/刷新、`collect=1` 采集进度展示、`enterApp`/跳过清理并回到推荐页、无效参数清理、浏览器前进/后退关闭/恢复重放。
  - PDF：打开写 `pdf`、翻页/缩放/适合宽度/侧栏/选中标注同步、刷新重新打开并恢复页码/缩放/适合宽度/侧栏/选中标注、无效标注清理、无效 `pdf` 清理、按钮与 `Escape` 关闭清理且保留 `q`；390px 侧栏默认关闭与打开后刷新恢复。
  - 安全/响应式：恶意/超长/非法 query 规范化、无 Console 错误、1280px 与 390px 无横向溢出、浅/深主题颜色正常；PDF 纸面白底保持。
