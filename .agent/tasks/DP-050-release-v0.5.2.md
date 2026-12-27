---
id: DP-050
title: 准备并发布 v0.5.2
status: done
priority: P1
area: release
created: 2026-12-27
dependencies:
  - DP-047
  - DP-048
  - DP-049
owner: dwpeng
branch: task/DP-050-release-v0.5.2
claimed_at: 2026-12-27
---

# DP-050 准备并发布 v0.5.2

## 目标

汇总 v0.5.1 之后 PDF/Library 修复、PDF 阅读 Agent 与 Agent UI 增强，新增 v0.5.2 中英文更新日志，将桌面应用与 workspace 版本号统一提升至 `0.5.2`，并通过 PR 准备发布标签 `v0.5.2`。

## 范围

1. `changelog.json` 顶部新增 v0.5.2 条目（中英文标题与条目），覆盖 PDF/Library 修复、PDF 阅读 Agent 与 Agent UI 多粒度引用等用户可见改动。
2. 版本号统一提升至 `0.5.2`：`package.json`、`package-lock.json` 根包、`src-tauri/tauri.conf.json`、workspace 根与全部 crate `Cargo.toml`、`src-tauri/Cargo.lock` 工作区包及内置 PDF 解析 User-Agent。
3. 同步发布示例文档（README、verification、release workflow 示例）与任务索引。
4. 完成前端/Rust 验证，提交并推送发布准备分支，创建指向 `main` 的 PR；未获明确指令前不推送 `v0.5.2` 标签、不触发发布工作流。

## 验收标准

- `changelog.json` 包含 v0.5.2 中英文条目且设置页更新日志可读取。
- 所有版本号一致为 `0.5.2`，`latest.json` 端点不变。
- 前端与 Rust 验证通过；发布准备分支就绪后可推送 `v0.5.2` 标签启动发布工作流。

## 实现记录

- `changelog.json` 顶部新增 v0.5.2 中英文条目，汇总 PDF/Library 修复、PDF 阅读 Agent、Agent UI 增强、多粒度引用、AI 多模型配置、性能优化与滚动条/标注修复。
- 统一版本号至 `0.5.2`：`package.json`、`package-lock.json` 根包、`src-tauri/tauri.conf.json`、workspace 根与 11 个 crate `Cargo.toml`、`src-tauri/Cargo.lock` 中 12 个 `dailypaper-*` 工作区包，以及 `dailypaper-pdf` 的 PDF 解析 User-Agent；第三方依赖未改动。
- 发布示例与索引用 `v0.5.2` 更新：`.github/workflows/release.yml`、`docs/workflows/verification.md`、`docs/README.md`、`AGENTS.md`、`.agent/tasks/README.md`；README 无版本示例，无需改动。
- 已创建并准备 PR #45；未推送 `v0.5.2` 标签，未触发 Release 工作流或发布版本。

## 验证

- 版本号核对：`package.json`、`package-lock.json`（仅根包）、`src-tauri/tauri.conf.json`、workspace 与 11 个 crate `Cargo.toml`、`src-tauri/Cargo.lock` 中 12 个 `dailypaper-*` 包及 PDF 解析 User-Agent 均为 `0.5.2`；`cargo metadata --offline --no-deps` 确认工作区依赖版本一致；第三方依赖未改动。
- 前端：`npm run typecheck`、`npm run build`、`npx vitest run --testTimeout=15000`（77 文件 / 1069 项）、`npm run test:css`（8 文件 / 135 项）全部通过；`changelog.json` 经 JSON 解析校验且 v0.5.2 中英文条目位于顶部。
- Rust：清除代理后 `cargo fmt --all -- --check`、`cargo metadata --offline --no-deps`、`cargo check --workspace --all-targets --offline --locked`、`cargo test -p dailypaper-pdf --offline --locked`（69 项）全部通过。
- 代码检查：`git diff --check` 通过。
- 发布：PR #45 待合并；合并到 `main` 后推送 `v0.5.2` 标签即可触发 Release 工作流。
