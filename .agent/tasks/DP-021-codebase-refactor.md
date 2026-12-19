---
id: DP-021
title: 代码清理与前后端业务抽象重构
status: done
priority: P1
area: backend/frontend/refactor
created: 2026-12-19
dependencies:
  - DP-015
  - DP-020
owner: Claude
branch: task/DP-021-codebase-refactor
claimed_at: 2026-12-19
---

# DP-021 代码清理与前后端业务抽象重构

## 目标

在不改变现有用户可见行为与 API 兼容边界的前提下，移除已废弃的论文归档兼容层、未使用的函数/服务/store 导出与类型、重复实现，并抽取共享的业务规则与分页请求逻辑，使前后端代码更简单、整洁、易维护且更稳健高效。

## 范围

1. **移除废弃归档兼容层**：删除旧 `/api/archive` 路由、`get_archive_page`、`ARCHIVE_SORTS`、`scope`/`showHidden`/`eligibleTotal`/`hiddenScope` 等论文池旧兼容字段与前端对应的 `ArchiveScope`/`ArchivePageResponse`/旧 store 字段；所有测试迁移到 `/api/pool`。论文池文件按业务重命名为 `PaperPoolPage.vue`、`PoolControls.vue`、`stores/pool.ts`、`services/pool.ts`（保留 `#daily-view`、`#archive-pagination`、`#archive-page-size`、`#run-select`、`#journal-select`、`#sort-select` 等现有 DOM ID/路由基线）。
2. **后端业务抽象与清理**：
   - 新增 `paper_pool.py` 统一论文池按天口径与排序规则（含兴趣/发表时间/采集时间/期刊排序、日期分组），供 `page_data.py`、`store.py` 每日推荐候选与状态统一复用。
   - 抽取 collector 原子 JSON 写入工具，消除 `config.py`/`state.py` 重复实现。
   - 移除不再使用的后端函数/导入与重复分支：`store` 所有变更函数改为只返回瘦身结果（删除 `full_state` 参数及完整状态回退分支），CLI 与测试改用瘦身结果或显式 `get_state`；删除 `aiproviders.get_provider`、`collector.http.build_url`、`collector.normalize.first_http_url`、`recommend.create_model`、`store.get_api_key/set_api_key/get_ai_settings_public` 等死代码；清理 `page_data/config/api/onboarding/aiproviders/store` 未使用导入与常量。
3. **前端业务抽象与清理**：
   - 新增 `composables/usePagedRequest.ts` 统一服务端分页请求的竞态保护、页码收敛、翻页/切换每页数量与加载状态，论文池/推荐/收藏 store 复用；保留各 store 业务差异与现有交互不变量。
   - 将 `domain/ranking.ts` 精简重命名为 `domain/fit.ts`（仅保留推荐匹配解释），删除 `domain/signature.ts`、未使用的排序/搜索/格式化函数与 `AVAILABILITY` 常量，删除不再调用的 API service 函数、类型与 store 导出/内部死状态（`loadingPage`、`rankingContext`、`clearPageScores`、`aiSettings`、未返回使用的内部集合、`rebuildOrder`、旧 `scope` 等）。
   - 清理确认无引用的废弃样式（如 `.scope-details`）；保留 `styles.css` 唯一样式来源与既有 UI 基线。
4. **测试与文档**：迁移/更新受影响的测试，移除已废弃兼容测试与无意义断言；补充论文池业务抽象/瘦身返回/分页 store 行为回归（现有测试覆盖）；同步更新 `AGENTS.md`、`README.md`、`docs/` 相关索引与功能/架构/验证文档、任务索引与任务验证记录，并完成桌面 1280px 与 390px 真实浏览器回归。

## 验收标准

- [x] 旧 `/api/archive`、归档兼容字段与废弃后端符号已移除，未使用导入/常量清理完成。
- [x] `paper_pool.py` 统一论文池按天与排序规则，论文池、每日推荐候选与状态口径一致；collector 原子写 JSON 不再重复。
- [x] `store` 变更函数只返回瘦身结果，无 `full_state` 分支；CLI、API、测试全部适配。
- [x] 前端论文池按业务命名，分页 store 共用 `usePagedRequest`；未使用函数/类型/service/store 导出/死状态已移除；现有路由、DOM ID、文案与交互基线保持。
- [x] 后端完整测试、前端 typecheck/build 与桌面/390px 浏览器回归通过，无 Console 错误与横向溢出。
- [x] 文档、文件索引、任务记录与代码在同一 PR 中同步更新。

## 实现与验证记录

### 实现摘要

- **后端**：删除 `/api/archive`、`get_archive_page`、`ARCHIVE_SORTS` 与论文池 `scope`/`showHidden`/`eligibleTotal`/`hiddenScope`/`availability`/`runs`/`journals` 旧兼容字段/过滤；删除 `/api/preferences/export` 与 `/api/feedback/clear` 重复入口。新增 `paper_pool.py` 统一采集日口径、日期分组与全部排序键，供 `page_data.py` 与 `store.py` 每日推荐候选/状态共用；新增 `collector/fileio.py` 共享原子 JSON 写入。删除 `store` 所有变更函数的 `full_state` 分支（统一返回瘦身结果并由 API/CLI/测试适配 `get_state`），删除 `aiproviders.get_provider`、`collector.http.build_url`、`collector.normalize.first_http_url`、`recommend.create_model`、`store.get_api_key/set_api_key/get_ai_settings_public` 等死代码与未使用导入/常量，并将跨模块 session 读取辅助函数公开为 `read_*`。
- **前端**：论文池按业务重命名为 `PaperPoolPage.vue`、`components/pool/PoolControls.vue`、`stores/pool.ts`（`usePoolStore`）、`services/pool.ts`（保留路由别名、旧日期重定向、DOM ID 与 UI 基线）。新增 `composables/usePagedRequest.ts` 统一竞态保护、越界页码收敛、分页状态与每页数量切换，论文池/推荐/收藏 store 复用。`domain/ranking.ts` 精简为 `domain/fit.ts`，删除 `domain/signature.ts` 及未使用排序/格式化/提示词/可用性常量/类型、死 service 函数、store 导出与内部死状态；清理 `styles.css` 中无引用的废弃规则（含 `.scope-details`、`#availability-select`、旧页眉/对话框/提示样式）。
- **文档**：同步更新 `AGENTS.md`、`README.md`、`docs/README.md`、后端/前端架构、论文阅读/推荐/采集功能文档与验证清单。

### 验证记录

- 后端完整测试：`uv run python -m unittest discover -s tests -q` → `Ran 134 tests in 60.811s` / `OK`。
- 前端静态检查与构建：`npx vue-tsc --noEmit --noUnusedLocals --noUnusedParameters`、`npm run typecheck`、`npm run build` 全部通过（91 modules，构建约 716ms）。
- API 快照检查（临时合成数据库）：`/api/pool?pageSize=100` 返回 100 篇且无 `scope`/`eligibleTotal`/`hiddenScope`/`availability`/`runs`/`journals` 字段；`/api/archive`、`/api/preferences/export`、`POST /api/feedback/clear` 均返回 404。
- 真实浏览器（临时后端 8766 + Vite 5174 + Headless Chromium CDP，合成 100 篇数据库）：
  - 1280×900：论文池默认 100 篇/10 页、每页 50 篇 2 页、2026-12-18 日筛选 6 篇、仅含 `poolOnly` 的 2026-12-16 日筛选 13 篇、Nature Methods 筛选 3/6 篇、发表时间新→旧/旧→新首篇正确、搜索无结果与重置筛选、1 档评分后卡片数量与首篇位置不变且提示“已标记不感兴趣”；`/pool/2026-12-18` 别名与 `/2026-12-18/` 重定向正常；推荐页 5 篇与分页/收藏、收藏夹 1 篇及隐藏/显示已隐藏、偏好页、设置页 3 个 AI 开关均正常；无横向溢出。
  - 390×844：论文池（50 篇/页）、推荐页、设置页 `scrollWidth === innerWidth === 390`，无横向溢出。
  - 全程 Console 错误列表为空（`consoleErrors: []`）。
