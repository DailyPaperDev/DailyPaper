---
id: DP-015
title: 页面级 API 数据裁剪与论文列表分页
status: done
priority: P1
area: backend/api/frontend/pagination
created: 2026-12-19
dependencies:
  - DP-014
owner: Claude
branch: task/DP-015-api-page-data-pagination
claimed_at: 2026-12-19
---

# DP-015 页面级 API 数据裁剪与论文列表分页

## 目标

减少前后端交互的数据量：`/api/data` 不再返回全部论文、全部推荐分数与全部档案；前端按当前页面分别请求所需数据（推荐页、日报归档、收藏夹、偏好页、设置/引导），并在论文展示列表提供分页及顶部每页条数选择。

## 范围

1. **轻量 bootstrap**：`GET /api/data` 仅返回元数据、统计摘要、`aiConfigured` 与状态签名；轮询仅请求该轻量接口，变化时刷新当前页面数据。
2. **页面级 API**：
   - 推荐页：分页获取日期列表、每日快照、分组（今日推荐/其他论文）、当前页论文及对应评分/解释、相关评分与收藏/PDF 状态；支持 `page`、`page_size`、`show_hidden`。
   - 日报归档：服务端完成范围/日期/搜索/期刊/可用性筛选与排序，分页返回论文及筛选元数据（runs、期刊选项、统计、runLine）。
   - 收藏夹：分页返回收藏条目与论文；导出在点击时单独获取全集数据。
   - 偏好页：仅返回推荐统计/标签、隐藏数量、自定义偏好、评分档案，不加载论文或全部推荐分数。
3. **变更接口瘦身**：评分、收藏、笔记、PDF 查找/下载、档案、推荐偏好、daily ensure/rebuild 等操作返回受影响的最小数据，不再附带完整应用状态；AI 翻译/解读与设置接口避免内部加载全量状态。
4. **前端分页与每页条数**：推荐页、日报归档页、收藏夹页顶部提供分页条与每页显示条数选择（如 10/20/50，持久化），切换页码/条数/筛选时仅请求当前页；保持评分不重排、展开/翻译/AI 解读、收藏、PDF 查看器、路由与 UI 基线不回归。
5. 同步更新测试、`README.md`、`docs/architecture/*`、`docs/features/*`、`AGENTS.md` 索引（如新增文件）与任务索引；真实浏览器验证桌面与 390px。

## 验收标准

- [x] `/api/data` 响应不再包含 `papers`、全部 `recommendation.scores`、`dailyRecommendations` 全部 poolIds、全部档案评分；仅含轻量 bootstrap 信息。
- [x] 各页面进入时只请求本页所需 API；分页接口只返回当前页论文与当前页所需推荐/评分/收藏/PDF 数据。
- [x] 推荐页、日报归档、收藏夹支持分页与顶部每页条数选择；页码越界/条数非法处理安全；筛选/搜索/排序在服务端生效。
- [x] 评分、归档、恢复、自定义偏好保存/AI 降级、收藏/笔记、PDF 下载/查看等交互不回归；评分当前页卡片不因请求全量状态而重排或跳动。
- [x] 后端完整测试、前端 typecheck/build 与桌面/390px 真实浏览器回归通过。

## 实现与验证记录（2026-12-19）

- 后端新增 `src/dailypaper/page_data.py`：`/api/data` 轻量 bootstrap（约 12 KB，对比原完整状态约 510 KB）、`/api/archive`、`/api/recommendations`、`/api/favorites/page`、`/api/favorites/export`、`/api/preferences`；`/api/health`、`/api/setup/status`、`/api/collection-hints`、`/api/translate` 不再构造完整状态；`store.py` 评分/收藏/笔记/PDF/每日快照/档案/翻译变更支持 `full_state=False` 瘦身响应。
- 前端 `stores/content.ts` 改为页面级缓存；推荐/归档/收藏/偏好 store 使用页面级 API 与服务端分页，推荐页和归档页保持评分原地不重排；`stores/ui.ts` 持久化每页条数 10/20/50，三个论文列表顶部提供分页条与每页选择器；新增 `services/archive.ts`、`services/preferences.ts` 与对应类型。
- 验证：
  - `uv run python -m unittest discover -s tests -v`：115 项通过（新增 `tests/test_page_data.py` 6 项，并更新既有 API 测试适配瘦身响应）。
  - `cd frontend && npm run typecheck && npm run build`：通过。
  - 真实浏览器（Chromium headless/CDP）验证 1280px 与 390px：推荐/归档/收藏/偏好/设置页加载、推荐评分原地更新与完成态分组冻结、每页条数与翻页、归档搜索与分页、收藏/笔记/取消收藏、偏好保存/归档/恢复、旧 `/YYYY-MM-DD/` 重定向，Console 无错误、无横向溢出；交互验证使用临时数据库 `/tmp/dp015-data`，未改动 runtime 私有数据。
