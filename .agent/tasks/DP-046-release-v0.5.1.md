---
id: DP-046
title: 准备并发布 v0.5.1
status: in_progress
priority: P1
area: release
created: 2026-12-25
dependencies:
  - DP-043
  - DP-044
  - DP-045
owner: dwpeng
branch: task/DP-046-release-v0.5.1
claimed_at: 2026-12-25
---

# DP-046 准备并发布 v0.5.1

## 目标

汇总 v0.5.0 之后的用户可见改动，新增 v0.5.1 中英文更新日志，将桌面应用及 workspace 版本号统一提升至 `0.5.1`，通过 PR 合并到 `main`，准备推送 `v0.5.1` 标签触发发布工作流。

## 范围

1. `changelog.json` 新增 v0.5.1 条目（中英文标题与条目），记录 pdf_oxide 解析、Library 自动 CrossRef 刷新与元信息详情、右键菜单/分页/彩色分组图标/侧栏折叠交互与标题栏最小化修复。
2. 版本号统一提升至 `0.5.1`：`package.json`、`package-lock.json` 根包、`src-tauri/tauri.conf.json`、workspace 根与 10 个 crate `Cargo.toml`、`src-tauri/Cargo.lock` 工作区包。
3. 同步发布示例文档（README、verification、release workflow 示例）与任务索引。
4. 完成前端/Rust 验证后合并 PR，准备推送 `v0.5.1` 标签。

## 验收标准

- `changelog.json` 包含 v0.5.1 中英文条目且设置页更新日志可读取。
- 所有版本号一致为 `0.5.1`，`latest.json` 端点不变。
- 前端与 Rust 验证通过；准备就绪后可推送 `v0.5.1` 标签启动发布工作流。

## 实现记录

（待补充）

## 验证

（实现完成后补充）
