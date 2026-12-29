---
id: DP-067
title: 升级前后端依赖到最新正式版
status: in_progress
priority: P1
area: dependency
created: 2026-12-29
owner: dwpeng
branch: task/DP-067-dependency-upgrade
claimed_at: 2026-12-29
---

# DP-067 升级前后端依赖到最新正式版

## 目标

将前端 npm 依赖与 Rust workspace 依赖更新到当前最新正式版（排除 alpha/beta/rc/dev 等预发布版本），刷新 lockfile，处理升级带来的兼容性问题，保持现有应用行为、版本号与发布配置不变。

## 当前基线

- 前端 `package.json` / `package-lock.json` 中 `@embedpdf/engine`、`@embedpdf/vue`、`typescript`、`vite`、`vue`、`vue-i18n`、`vue-router`、`vue-tsc` 存在稳定版更新；`packages/agent-ui-vue` 的 `vue` 声明同步滞后。
- 后端 `src-tauri/Cargo.toml` / `Cargo.lock` 中直接依赖 `base64`、`rand`、`pdf_oxide`、`thiserror`、`tokio`、`futures`、`zstd` 存在稳定版更新，lockfile 中另有可更新的传递依赖。
- 仓库已固定 Rust `1.95` MSRV，Cargo 解析需保持与该 MSRV 兼容；不得引入 rc 等预发布版本。

## 范围与验收标准

- 将前端直接依赖升级到 npm `latest` 稳定版并更新 `package.json`、`package-lock.json` 与 `packages/agent-ui-vue/package.json`；不使用 `next`/`beta`/`rc` 标签。
- 将 Rust 直接依赖与 lockfile 传递依赖升级到 crates.io 最新稳定版并更新 `src-tauri/Cargo.toml`、`src-tauri/Cargo.lock`；`rig` 保持最新正式版 `0.47.2`，不升级到 `0.48.0-rc.*`；Tauri 2.x 插件保持稳定版，不升级到 3.x alpha。
- 修复依赖升级造成的编译、类型或行为兼容问题，不改变任务范围外的功能、GA、版本号或发布配置。
- 同步受影响的文档与任务记录；代码与文档在同一个任务分支提交。
- 验证通过：`npm install`、`npm run typecheck`、`npm run build`、`npm run test:css -- --testTimeout=15000`、`npm test -- --testTimeout=15000`、`cargo fmt --all -- --check`、`cargo metadata --offline --no-deps --locked`、`cargo check --workspace --all-targets --offline --locked`、`cargo clippy --workspace --all-targets --offline --locked -- -D warnings`、`cargo test --workspace --offline --locked -- --test-threads=1` 与 `git diff --check`。

## 计划修改的共享文件

- `package.json`、`package-lock.json`、`packages/agent-ui-vue/package.json`
- `src-tauri/Cargo.toml`、`src-tauri/Cargo.lock`
- 受依赖 API 变化影响的源码与测试
- 相关文档与 `.agent/tasks/README.md`

## 实现记录

待实现。

## 验证结果

待验证。

## 待确认项

无。
