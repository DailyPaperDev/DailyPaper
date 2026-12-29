---
id: DP-065
title: 准备并发布 v0.5.4
status: in_progress
priority: P1
area: release
created: 2026-12-29
dependencies:
  - DP-055
  - DP-056
  - DP-057
  - DP-058
  - DP-059
  - DP-060
  - DP-061
  - DP-062
  - DP-063
  - DP-064
owner: dwpeng
branch: task/DP-065-release-v0.5.4
claimed_at: 2026-12-29
---

# DP-065 准备并发布 v0.5.4

## 目标

汇总 v0.5.3 之后已合并的 DP-055 至 DP-064 用户可见改动，补齐 v0.5.4 中英文更新日志，统一桌面应用与 Rust workspace 版本号，并完成发布前验证。合并到 `main` 后推送 `v0.5.4` 标签即可触发 Release 工作流。

## 范围

1. 更新 `changelog.json` 顶部 v0.5.4 条目，覆盖动态代理、UI 交互、Agent 对话增强、GA4 自动埋点与限流保护、arXiv/bioRxiv 分区采集、期刊/分区预设、设置页重构及论文文本清洗。
2. 统一提升版本号至 `0.5.4`：`package.json`、`package-lock.json` 根包、`src-tauri/tauri.conf.json`、workspace 根与全部 12 个 crate `Cargo.toml`、`src-tauri/Cargo.lock` 的 13 个 `dailypaper-*` 包及内置 PDF 解析 User-Agent。
3. 同步 `.github/workflows/release.yml` 标签示例、`.agent/tasks/README.md` 与 `docs/workflows/verification.md` 的发布准备与验证记录。
4. 完成前端与 Rust 发布前验证，提交并推送发布准备分支；未获明确指令前不推送 `v0.5.4` 标签、不触发 Release 工作流或创建 GitHub Release。

## 验收标准

- `changelog.json` 顶部 v0.5.4 条目包含 DP-055 至 DP-064 的中英文用户可见改动且旧版本历史保持不变。
- 所有应用、workspace、crate 与 PDF User-Agent 版本一致为 `0.5.4`，`latest.json` 端点不变。
- 前端类型检查、构建、测试与 Rust 格式/依赖检查通过，`git diff --check` 通过。
- 发布准备 PR 可合并；合并后推送与 `src-tauri/tauri.conf.json` 一致的 `v0.5.4` 标签启动发布工作流。

## 实现记录

待补充。

## 验证

待补充。
