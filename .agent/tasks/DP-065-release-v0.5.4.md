---
id: DP-065
title: 准备并发布 v0.5.4
status: done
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

- `changelog.json` 顶部新增 v0.5.4 中英文条目（共 11 条），覆盖 DP-055 动态代理、DP-056 UI 交互、DP-057 设置与论文池输入、DP-058 Agent 对话记录/分页、DP-059/064 GA4 自动埋点与防风暴限流、DP-060/061 arXiv/bioRxiv 分区采集、DP-062 论文文本清洗，以及 DP-063 专业预设、期刊库扩充与设置/引导重构。
- 统一版本号至 `0.5.4`：`package.json`、`package-lock.json`（根包两处）、`src-tauri/tauri.conf.json`、workspace 根与 12 个 crate `Cargo.toml`、`src-tauri/Cargo.lock` 的 13 个 `dailypaper-*` 包，以及 `dailypaper-pdf` 的 PDF 解析 User-Agent；第三方依赖版本未改动，updater `latest.json` 端点保持不变。
- 同步 `.github/workflows/release.yml` 与 `docs/workflows/verification.md` 的标签示例，更新任务索引并记录发布范围与验证结果；提交到 PR #58，未推送 `v0.5.4` 标签、未触发 Release 工作流或创建 GitHub Release。

## 验证

- JSON/版本校验：`changelog.json` 可解析且首条为 v0.5.4、11 条均包含中英文；`package.json`、`package-lock.json` 根包两处、`src-tauri/tauri.conf.json`、13 个 `Cargo.toml`（根 + 12 crate）、`src-tauri/Cargo.lock` 的 13 个 `dailypaper-*` 包与 PDF User-Agent 一致为 `0.5.4`；`cargo metadata --offline --no-deps --locked` 通过。
- 前端：`npm run typecheck`、`npm run build`、`npm run test:css -- --testTimeout=15000`（8 文件 / 140 项）、`npm test -- --testTimeout=15000`（83 文件 / 1199 项）通过；首次 CSS 管线用例 5 秒超时，按仓库既有做法提高超时后通过。
- Rust：`cargo fmt --all -- --check`、清除代理后 `cargo check --workspace --all-targets --offline --locked`、`cargo clippy --workspace --all-targets --offline --locked -- -D warnings`、`cargo test --workspace --offline --locked -- --test-threads=1` 全部通过。
- 代码检查：`git diff --check` 通过。
- 发布：PR #58 待合并；合并到 `main` 后推送与 `src-tauri/tauri.conf.json` 一致的 `v0.5.4` 标签即可触发 Release 工作流。当前未推送标签、未触发发布。
