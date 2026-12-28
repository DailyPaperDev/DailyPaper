# 前端分层：推荐、论文池与偏好

覆盖 `pages/RecommendPage.vue`、`components/pool/PoolView.vue`、`components/pool/PoolControls.vue`、`components/paper/PaperCard.vue` 的聚合/评分入口、`components/preferences/RecommendationSettings.vue`、`stores/{recommendation,pool,preferences,content}.ts` 与 URL 状态。行为约束见 [recommendations.md](../../features/recommendations.md)。

## 页面与状态

- `RecommendPage.vue` 顶部提供“推荐 / 论文池”分段开关，`view=pool` 挂载 `PoolView.vue`；`date` 与 `poolDate` 隔离，切换视图清除共享 `page` 但保留各自筛选；旧 `/daily/:date?`、`/pool/:date?`、`/:date` 路由重定向到 `/recommend?view=pool&poolDate=...`。
- `stores/recommendation.ts` 管理每日快照、分页、完成态冻结与缺失/未完成快照的 `ensure`；`stores/pool.ts` 管理论文池筛选/排序/分页；`stores/preferences.ts` 管理评分、归档、偏好保存与刷新联动；页面经 `usePagedRequest` 防竞态并收敛页码。
- 评分后当前卡片原地更新，只在完成态变化、取消完成评分或 1 档隐藏时重载；论文池评分不请求，1 档本地隐藏；偏好保存后只刷新未完成快照。
- `RecommendationRecordSummary.visibleCount` 用于日期下拉篇数，与分页 `total` 及 `showHidden` 口径一致；`poolCount` 仅用于“当日收集”meta。

## 论文池与聚合筛选

- `PoolControls.vue` 使用统一 `AppSelect` 提供日期、期刊、排序与每页数量；支持搜索、聚合关键词、期刊与 `published` 精确日期 chip 并各自清除。
- 多关键词为 AND 语义：`stores/pool.ts` 以 `keywords` 数组为源状态，`keyword` 仅兼容首项；`PoolControls` 用默认隐藏的 `+` 打开就地单输入框（hover 或 focus-within 显示），回车提交为 chip、Escape 取消，不保留常驻输入区；支持最多 20 个、每词 200 字符并可单独移除 chips；单关键词写 `keyword`，多关键词写重复 `keywords`；URL 与后端 `get_pool_page` 同步支持。
- `PaperCard.vue` 的关键词/期刊/发表日期聚合入口跳转到推荐页论文池视图；在论文池中点击关键词会追加到现有聚合词，保留其它筛选并清除 `page`。
- 分页统一复用 `PagerBar` 与 `usePagedRequest`（10/20/50，本地持久化）；输入防抖等待期间调用 `cancelPending()` 使旧响应失效。

## 评分、偏好与归档

- 评分控件位于 `PaperCard` 顶部左侧，使用 `FlowerIcon` 1–5 朵小红花；折叠态显示数量，点击展开五朵选择，支持 hover/focus 预览、再次点击取消、外部点击/Escape 收起与 `aria-pressed`。
- `RecommendationSettings.vue` 在设置页推荐分区复用；关键词/描述仅在失焦或 `change` 时提交，连续失焦保存串行排队且保存中不禁用输入，AI 辅助开关立即保存，错误显示在表单内。API Key 未配置时引导回设置页 AI 分区。
- 1 档论文默认隐藏；`ui.showHidden` 跨推荐/收藏/设置页保留，`hidden=1` 与 URL 同步。
- 评分档案列表/恢复/删除由 `stores/preferences.ts` 调用服务层，确认操作统一走 `ConfirmDialog`。

## 测试入口

- `tests/pages/recommend.test.ts`、`tests/components/paper-card.test.ts`、`tests/unit/stores/{pool,preferences,content}.test.ts`、`tests/unit/domain/urlState.test.ts` 与 `tests/components/recommendation-settings.test.ts` 覆盖视图切换、日期/多关键词/分页、评分冻结、隐藏与归档；`tests/css/` 校验推荐/论文池样式。

