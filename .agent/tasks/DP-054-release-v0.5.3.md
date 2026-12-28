---
id: DP-054
title: 准备并发布 v0.5.3
status: in_progress
priority: P1
area: release
created: 2026-12-28
dependencies:
  - DP-051
  - DP-052
  - DP-053
owner: dwpeng
branch: task/DP-054-release-v0.5.3
claimed_at: 2026-12-28
---

# DP-054 准备并发布 v0.5.3

## 目标

汇总 v0.5.2 之后已合并的 DP-051、DP-052 与 DP-053 用户可见改动，补齐 v0.5.3 中英文更新日志，确认桌面应用与 Rust workspace 版本一致性，并完成发布前验证。合并到 `main` 后推送 `v0.5.3` 标签即可触发 Release 工作流。

## 范围

1. 更新 `changelog.json` 顶部 v0.5.3 条目，覆盖期刊 2026 IF、标题翻译、论文池多关键词、数据目录显示修复，以及 Agent 产物/侧栏/PDF 聚焦高亮修复。
2. 核对 `package.json`、`package-lock.json`、`src-tauri/tauri.conf.json`、workspace 与全部 crate `Cargo.toml`、`src-tauri/Cargo.lock` 及 PDF User-Agent 的版本号均为 `0.5.3`。
3. 更新 `.agent/tasks/README.md` 与 `docs/workflows/verification.md` 的发布准备与验证记录。
4. 完成前端与 Rust 发布前验证，提交并推送发布准备分支；未获明确指令前不推送 `v0.5.3` 标签、不触发 Release 工作流。

## 验收标准

- `changelog.json` 顶部 v0.5.3 条目包含 DP-051、DP-052、DP-053 的中英文用户可见改动。
- 所有应用、workspace 与 PDF User-Agent 版本一致为 `0.5.3`，`latest.json` 端点不变。
- 前端类型检查、构建、测试与 Rust 格式/依赖检查通过，`git diff --check` 通过。
- 发布准备 PR 可合并；合并后推送与 `src-tauri/tauri.conf.json` 一致的 `v0.5.3` 标签启动发布工作流。

## 实现记录

待补充。

## 验证

待补充。
