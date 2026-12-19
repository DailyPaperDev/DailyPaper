---
id: DP-020
title: 日报归档改为论文池
status: in_progress
priority: P1
area: backend/frontend/pool
created: 2026-12-19
dependencies:
  - DP-015
  - DP-019
owner: Claude
branch: task/DP-020-paper-pool
claimed_at: 2026-12-19
---

# DP-020 日报归档改为论文池

## 目标

将“日报归档”改为完整的“论文池”：展示全部采集论文（含 `poolOnly` 与 1 档/不感兴趣论文），支持按天、按期刊筛选展示，支持按发表时间等排序并保留分页；每日推荐只从论文池中的候选论文选择。

## 范围

1. 后端新增论文池接口 `GET /api/pool`（保留 `GET /api/archive` 兼容入口并统一完整池语义）：不排除 `poolOnly`、不隐藏 1 档论文；按采集日期（`collectedDate`，按天）与期刊筛选，支持 `q`、`availability`、`page`/`pageSize`，返回 `dateOptions`、`journalOptions`、完整池统计与当前页数据。
2. 排序支持 `published`（发表时间新→旧，默认）、`published_asc`（发表时间旧→新）、`collected`（采集时间新→旧），并保留 `interest`/`curated`/`journal`；按发表时间排序覆盖全池论文。
3. 推荐候选与论文池共用按天口径：每日推荐快照只从当天池内全部论文（含 `poolOnly` 与已评 1 档）中选取，推荐 ID 始终是论文池子集。
4. 前端页签、页面标题与文案改为“论文池”，保留路由 `/daily/:date?` 与旧 `/YYYY-MM-DD/` 重定向（可兼容 `/pool/:date?`）；日期筛选包含全部日期与全部采集日，期刊筛选显示计数；排序含发表时间新→旧/旧→新；保留顶部每页篇数选择与分页；移除论文池中的 1 档隐藏逻辑与隐藏本地统计，1 档评分后卡片保留在原地。
5. 更新测试（池完整性、poolOnly、1 档、按天/期刊、发表时间排序、分页、推荐候选来自池）、README、docs/architecture（backend/frontend）、docs/features（paper-reading、recommendations）、verification/任务索引与 AGENTS（如适用），并完成桌面与 390px 真实浏览器验证。

## 验收标准

- [ ] 论文池默认展示全部论文（含 `poolOnly` 与 1 档），不再存在“本期没有新增论文/已隐藏”导致的缺口。
- [ ] 支持按采集日期（天）和期刊筛选，选项带数量；空日期、搜索无结果与重置筛选空状态合理。
- [ ] 支持按发表时间（新→旧/旧→新）排序，同时保留其他排序；分页与每页条数选择正常。
- [ ] 1 档“不感兴趣”论文仍在论文池中展示，评分后不消失、不重排；收藏夹/推荐页既有隐藏行为保持不变。
- [ ] 每日推荐候选与论文池按天口径一致，推荐 ID 均为池内论文。
- [ ] 后端完整测试、前端 typecheck/build、桌面 1280px 与 390px 浏览器回归通过且无 Console 错误/横向溢出。

## 实现与验证记录

（开发完成后补充）
