---
id: DP-033
title: 论文采集器支持时间范围采集与去重
status: done
priority: P1
area: collector
created: 2026-12-23
dependencies:
  - DP-031
  - DP-032
owner: dwpeng
branch: task/DP-033-collector-date-range
claimed_at: 2026-12-23
---

# DP-033 论文采集器支持时间范围采集与去重

## 目标

支持按指定时间段采集论文，提供最近 N 天（可自定义天数）快速选择与自定义起止日期；首次安装引导与设置页均可选择采集范围。范围采集与日常采集、跨来源结果、历史已入库论文之间必须正确去重，不重复写入，并尽量跳过已入库论文继续向后获取新论文。

## 范围

1. 后端采集服务新增时间范围输入与校验（最近天数或明确起止日期，限制合法日期、顺序与最大跨度），`CollectorManager` 手动触发支持范围并透传至 providers；定时调度保持原有默认行为。
2. 各来源 provider 在分页/筛选阶段跳过已入库/已见去重键（规范化 DOI 与标题），跨来源与存储层继续兜底去重；采集报告保留去重统计。
3. Tauri IPC `trigger_collect` 接受可选范围参数并返回安全错误；更新 TypeScript 类型、service、collector store。
4. 前端新增复用的时间范围选择组件（最近 7/30/90 天快捷项、自定义天数输入、自定义起止日期与范围预览），接入首次引导采集步骤与设置页论文采集分区；中英文文案与 light/dark 样式同步。
5. 补充 Rust 单元/集成测试与必要文档（README/AGENTS/architecture/features/verification/任务记录）。

## 验收标准

- [x] 首次引导与设置页可选择最近 N 天（可编辑）或自定义日期范围并触发采集。
- [x] 后端校验范围合法性并透传到各 provider 的 since/until，定时采集行为不回归。
- [x] 重叠范围/重复范围/跨来源采集不重复写入；已入库论文被跳过，不会阻塞继续获取后续新论文。
- [x] 前端中英文、light/dark 与窄窗口布局正常；`npm run typecheck`、`npm run build`、`cargo fmt/clippy/test`、`git diff --check` 通过，文档同步更新。

## 实现记录

- **后端**：`CollectRange`（最近天数含 Asia/Shanghai 今日，1–3650；自定义有效 `since`/`until`、顺序与最大 3650 天校验）、`CollectorManager::trigger_with_range`、`trigger_collect` 可选 `range` 参数；采集前汇总数据库/状态/`seen_keys` 去重键并传给三来源 provider，Europe PMC 分页（最多 50 页）与分批、PubMed 追加 `retstart` 页（最多 20 页）、bioRxiv 截断前跳过已知论文；`ProviderReport.skipped_known` 计入 `RunReport.deduplicated`，服务层与存储事务继续兜底去重。
- **测试**：新增 `time::days_between`、范围解析/非法输入、重叠范围跳过已知且不重复入库、`trigger_with_range` 透传窗口、Europe PMC/PubMed/bioRxiv 跳过已知论文测试。
- **前端**：新增 `domain/collectRange.ts`、`components/collector/CollectRangePicker.vue`、`styles/collect-range.css`、`i18n/modules/collector.ts`；`SettingsPage.vue` 论文采集分区新增采集范围卡片与立即采集按钮，`OnboardingPage.vue` 第 4 步复用范围选择器（默认最近 30 天）；`types/api.ts`/`services`/`stores/collector.ts` 透传 `range`；设置页与引导页支持中英文、light/dark 与引导窗口主题。
- **附带**：按用户手动修改保留 `domain/tooltip.ts` hover 延迟为 1000ms，并同步当前文档描述。
- **文档**：同步更新 `README.md`、`AGENTS.md`、`docs/architecture/{backend,frontend}.md`、`docs/features/{collection,onboarding-settings,paper-reading}.md`、`docs/workflows/verification.md`、本任务记录与任务索引。

## 验证记录

- `npm run typecheck`、`npm run build`、`git diff --check` 通过。
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings` 通过；清除 `ALL_PROXY` 后 `cargo test --workspace --offline` 全部通过（含新增采集范围/去重/跳过已知测试）。
- 用户在临时数据目录开发实例中人工检查设置页与首次引导的时间范围选择器，确认 UI 效果可以；`domain/tooltip.ts` 1000ms 修改由用户手动确认保留。
