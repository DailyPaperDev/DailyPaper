---
id: DP-021
title: 代码清理与前后端业务抽象重构
status: in_progress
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

- [ ] 旧 `/api/archive`、归档兼容字段与废弃后端符号已移除，未使用导入/常量清理完成。
- [ ] `paper_pool.py` 统一论文池按天与排序规则，论文池、每日推荐候选与状态口径一致；collector 原子写 JSON 不再重复。
- [ ] `store` 变更函数只返回瘦身结果，无 `full_state` 分支；CLI、API、测试全部适配。
- [ ] 前端论文池按业务命名，分页 store 共用 `usePagedRequest`；未使用函数/类型/service/store 导出/死状态已移除；现有路由、DOM ID、文案与交互基线保持。
- [ ] 后端完整测试、前端 typecheck/build 与桌面/390px 浏览器回归通过，无 Console 错误与横向溢出。
- [ ] 文档、文件索引、任务记录与代码在同一 PR 中同步更新。

## 实现与验证记录

（开发完成后补充）
