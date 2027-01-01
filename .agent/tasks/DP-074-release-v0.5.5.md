---
id: DP-074
title: 准备并发布 v0.5.5
status: done
priority: P1
area: release
created: 2027-01-01
dependencies:
  - DP-066
  - DP-067
  - DP-068
  - DP-069
  - DP-071
  - DP-072
  - DP-073
owner: dwpeng
branch: task/DP-074-release-v0.5.5
claimed_at: 2027-01-01
---

# DP-074 准备并发布 v0.5.5

## 目标

汇总 v0.5.4 之后已合并的 DP-066 至 DP-073 用户可见改动，补齐 v0.5.5 中英文更新日志，统一桌面应用与 Rust workspace 版本号，并完成发布前验证。合并到 `main` 后推送 `v0.5.5` 标签即可触发 Release 工作流。

## 范围

1. 更新 `changelog.json` 顶部 v0.5.5 条目，覆盖 Agent 多轮缓存与原文读取优化、依赖升级、OpenAlex 补充期刊采集、Frontiers/MDPI WebView 浏览器采集、Agent Provider 模型发现与上下文/压缩/记忆系统重构、延伸问题内联生成，以及 PDF 大文件预览修复。
2. 统一提升版本号至 `0.5.5`：`package.json`、`package-lock.json` 根包、`src-tauri/tauri.conf.json`、workspace 根与全部 13 个 crate `Cargo.toml`、`src-tauri/Cargo.lock` 的 14 个 `dailypaper-*` 包及内置 PDF 解析 User-Agent。
3. 同步 `.github/workflows/release.yml` 标签示例、`.agent/tasks/README.md` 与 `docs/workflows/verification.md` 的发布准备与验证记录。
4. 完成前端与 Rust 发布前验证，提交并推送发布准备分支；未获明确指令前不推送 `v0.5.5` 标签、不触发 Release 工作流或创建 GitHub Release。

## 验收标准

- `changelog.json` 顶部 v0.5.5 条目包含 v0.5.4 之后合并任务的中英文用户可见改动，且旧版本历史保持不变。
- 所有应用、workspace、crate 与 PDF User-Agent 版本一致为 `0.5.5`，`latest.json` 端点不变。
- 前端类型检查、构建、测试与 Rust 格式/依赖/编译/测试检查通过，`git diff --check` 通过。
- 发布准备 PR 可合并；合并后推送与 `src-tauri/tauri.conf.json` 一致的 `v0.5.5` 标签启动发布工作流。

## 实现记录

- 将应用、Rust workspace、全部 13 个 crate、`Cargo.lock` 中 14 个 `dailypaper-*` 包、PDF 解析 User-Agent 及发布工作流示例统一更新为 `0.5.5`。
- 在 `changelog.json` 顶部新增 v0.5.5 中英文条目，共 9 条，覆盖 v0.5.4 之后合并的 Agent 上下文与记忆重构、模型发现、工具增强、浏览器采集、补充期刊、依赖升级和大 PDF 预览修复。
- 更新 `docs/workflows/verification.md` 的发布触发示例与 DP-074 验证记录，并在 `.agent/tasks/README.md` 将 DP-074 标记为 `done`。
- 修复 `dailypaper-browser/src/search.rs` 既有 `clippy::redundant_closure`，确保 workspace `-D warnings` 通过。

## 验证

- Changelog 与版本号：JSON 校验通过，v0.5.5 9 条均含 `zh-CN`/`en-US`；`cargo metadata --offline --no-deps --locked` 确认 14 个 workspace 包均为 `0.5.5`，Updater `latest.json` 端点未变。
- 前端：`npm run typecheck`、`npm run build`、`npm test -- --testTimeout=15000`（88 文件 / 1365 项）与 `npm run test:css -- --testTimeout=15000`（8 文件 / 143 项）通过。
- Rust：`cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check`、`cargo check --workspace --all-targets --offline --locked`、`cargo clippy --workspace --all-targets --offline --locked -- -D warnings` 与 `cargo test --workspace --offline --locked -- --test-threads=1` 全部通过。
- 代码检查：`git diff --check` 通过。
- 发布状态：发布准备分支与 Draft PR #67 已就绪；未推送 `v0.5.5` 标签、未触发 Release 工作流或创建 GitHub Release。
