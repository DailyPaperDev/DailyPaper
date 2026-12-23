---
id: DP-034
title: 准备并发布 v0.4.1
status: done
priority: P1
area: release
created: 2026-12-23
dependencies:
  - DP-029
  - DP-031
  - DP-032
  - DP-033
owner: dwpeng
branch: task/DP-034-release-v0.4.1
claimed_at: 2026-12-23
---

# DP-034 准备并发布 v0.4.1

## 目标

汇总 DP-031/DP-032/DP-033 的更新日志，将桌面应用版本号统一提升至 `0.4.1`，通过 PR 合并到 `main` 后推送 `v0.4.1` 标签触发发布工作流。

## 范围

1. 新增根目录 `changelog.json` 作为更新日志唯一数据源（v0.4.1 中英文条目），`src/domain/changelog.ts` 改为导入 JSON 并按语言取值，移除 i18n 中重复的 changelog 文案；设置页更新日志卡片直接遍历 JSON。
2. 设置页“采集时间”卡片默认折叠展示后端 `schedule` 摘要，并在状态未加载时回退读取 `config/collector.json` 的 `schedule` 默认值（默认每日 06:00）。
3. 同步版本号：`package.json`、`package-lock.json`、`src-tauri/tauri.conf.json`、workspace 与各 crate `Cargo.toml`/`Cargo.lock`，并同步相关示例文档。
4. 运行前端/后端验证后合并 PR，推送 `v0.4.1` 标签并确认发布工作流启动。

## 验收标准

- [x] 更新日志包含 v0.4.1 中英文条目且设置页正常展示。
- [x] 所有版本号一致为 `0.4.1`，`latest.json` 端点不变。
- [ ] PR 合并后推送 `v0.4.1` 标签并确认 Release 工作流成功（发布后补记录）。

## 实现记录

- 新增根目录 `changelog.json`（v0.4.1/0.4.0/0.3.0 中英文条目），`src/domain/changelog.ts` 仅负责 JSON 导入、类型与 locale 文案选择；`src/i18n/modules/domain.ts` 移除旧硬编码 changelog；`SettingsPage.vue` 改为遍历 `APP_CHANGELOG` 并用 `changelogText` 显示。
- `SettingsPage.vue` 采集时间卡片默认折叠显示 `collector.scheduleSummary`；`stores/collector.ts` 在状态未返回 `schedule` 时回退到根 `config/collector.json` 的 `schedule` 默认值（仅具名导入，未打包无关字段）。
- 版本号统一提升至 `0.4.1`（package/lock、Tauri 配置、workspace/10 crate Cargo.toml 与 Cargo.lock 中工作区包）；同步 README、AGENTS、文档索引与功能/验证文档，发布工作流示例更新为 `v0.4.1`。

## 验证记录

- `npm run typecheck`、`npm run build`、`git diff --check` 通过。
- `cargo fmt --all -- --check`、`cargo metadata --offline --no-deps` 通过；无 Rust 逻辑改动。
