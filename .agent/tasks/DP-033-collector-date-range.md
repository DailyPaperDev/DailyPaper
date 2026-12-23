---
id: DP-033
title: 论文采集器支持时间范围采集与去重
status: in_progress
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

- [ ] 首次引导与设置页可选择最近 N 天（可编辑）或自定义日期范围并触发采集。
- [ ] 后端校验范围合法性并透传到各 provider 的 since/until，定时采集行为不回归。
- [ ] 重叠范围/重复范围/跨来源采集不重复写入；已入库论文被跳过，不会阻塞继续获取后续新论文。
- [ ] 前端中英文、light/dark 与窄窗口布局正常；`npm run typecheck`、`npm run build`、`cargo fmt/clippy/test`、`git diff --check` 通过，文档同步更新。

## 实现记录

（待实现后补充）

## 验证记录

（待实现后补充）
