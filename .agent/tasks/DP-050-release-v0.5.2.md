---
id: DP-050
title: 准备并发布 v0.5.2
status: in_progress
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

（待补充）

## 验证

（待补充）
