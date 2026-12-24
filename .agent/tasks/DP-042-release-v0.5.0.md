---
id: DP-042
title: 准备并发布 v0.5.0
status: done
priority: P1
area: release
created: 2026-12-24
dependencies:
  - DP-035
  - DP-036
  - DP-037
  - DP-038
  - DP-039
  - DP-040
  - DP-041
owner: dwpeng
branch: task/DP-042-release-v0.5.0
claimed_at: 2026-12-24
---

# DP-042 准备并发布 v0.5.0

## 目标

汇总 DP-035 至 DP-041 的用户可见改动，新增 v0.5.0 中英文更新日志，将桌面应用及 workspace 版本号统一提升至 `0.5.0`，通过 PR 合并到 `main` 后推送 `v0.5.0` 标签触发发布工作流。

## 范围

1. `changelog.json` 新增 v0.5.0 条目（中英文标题与条目），记录 Library、元信息查询、托盘可靠性、Library 工具栏与 UI 修复。
2. 版本号统一提升至 `0.5.0`：`package.json`、`package-lock.json` 根包、`src-tauri/tauri.conf.json`、workspace 根与 10 个 crate `Cargo.toml`、`src-tauri/Cargo.lock` 工作区包。
3. 同步发布示例文档（README、verification、release workflow 示例）与任务索引。
4. 完成前端/Rust 验证后合并 PR，推送 `v0.5.0` 标签并确认 Release 工作流启动。

## 验收标准

- `changelog.json` 包含 v0.5.0 中英文条目且设置页更新日志可读取。
- 所有版本号一致为 `0.5.0`，`latest.json` 端点不变。
- 前端与 Rust 验证通过；PR 合并后推送 `v0.5.0` 标签并确认发布工作流启动。

## 实现记录

- `changelog.json` 顶部新增 v0.5.0 中英文条目（Library、工具栏/列菜单、元信息回退、托盘可靠性、UI 修复与代码精简）。
- 统一版本号至 `0.5.0`：`package.json`、`package-lock.json` 根包、`src-tauri/tauri.conf.json`、workspace 根与 10 个 crate `Cargo.toml`、`src-tauri/Cargo.lock` 中 11 个 `dailypaper-*` 工作区包；第三方依赖未改动。
- 发布示例更新为 `v0.5.0`：`README.md`、`.github/workflows/release.yml`、`docs/workflows/verification.md`；`docs/README.md` 与任务索引同步。

## 验证

- 版本号核对：package/lock、Tauri 配置、workspace 与 10 个 crate `Cargo.toml` 及 `Cargo.lock` 中 11 个 `dailypaper-*` 包均为 `0.5.0`。
- 前端：`npm run typecheck`、`npx vitest run`（62 文件 / 837 项）、`npm run build`、`git diff --check` 通过。
- Rust：清除代理后 `cargo fmt --all -- --check`、`cargo metadata --offline --no-deps`、`cargo check --offline` 通过。
- 发布：PR 合并后推送 `v0.5.0` 标签并确认 Release 工作流启动（发布后补记录）。
