---
id: DP-067
title: 升级前后端依赖到最新正式版
status: done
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

- 前端：升级 `@embedpdf/engine`/`@embedpdf/vue` 至 `3.10.0`，`vue` 至 `3.5.48`（根与 `packages/agent-ui-vue` 同步），`vue-i18n` 至 `11.7.2`，`vue-router` 至 `5.7.7`，`vite` 至 `8.4.6`，`vue-tsc` 至 `3.4.5`，并刷新 `package-lock.json`。`typescript` 保持最新兼容正式版 `6.0.3`，因为 `vue-tsc 3.4.5` 与 TypeScript `7.1.2` 不兼容（`ERR_PACKAGE_PATH_NOT_EXPORTED`）；直接依赖未使用预发布标签。`vue-tsc@3.4.5` 上游自身将 `@volar/*` 精确声明为 `2.5.0-alpha.3`，属于其正式版包的传递依赖。
- 后端：升级 `base64` 至 `0.23.1`、`rand` 至 `0.10.5`、`pdf_oxide` 至 `0.3.82`、`thiserror` 至 `2.0.27`、`tokio` 至 `1.55.1`、`futures` 至 `0.3.34`、`zstd` 至 `0.14.6`，并通过 `cargo update` 刷新稳定版传递依赖。`rig`/`rig-reqwest` 保持最新正式版 `0.47.2`（跳过 `0.48.0-rc.3`），Tauri 2.x 插件保持最新 2.x 正式版（不升级到 3.x alpha）。
- 兼容修复：适配 `rand 0.10` trait 变化（`client_id.rs` 使用 `RngExt`，`util.rs` 使用 `Rng`）；同步 `fulltext-cache` 与 `pdf-index` 的 `pdf_oxide` 解析器版本为 `0.3.82`，使依赖升级后的旧缓存自动重建，并更新对应测试与 `docs/features/library.md`。
- 未修改 GA、应用版本号、发布配置或任务范围外功能。

## 验证结果

- 前端：`npm install`、`npm run typecheck`、`npm run build` 通过；`npm run test:css -- --testTimeout=15000` 通过（8 文件 / 140 项）；`npm test -- --testTimeout=15000` 通过（83 文件 / 1201 项）。
- Rust 静态检查：`cargo fmt --all -- --check`、清除代理后 `cargo metadata --offline --no-deps --locked`、`cargo check --workspace --all-targets --offline --locked`、`cargo clippy --workspace --all-targets --offline --locked -- -D warnings` 全部通过。
- Rust 测试：清除代理后 `cargo test --workspace --offline --locked -- --test-threads=1` 通过；同步解析器缓存版本后复跑 `cargo test -p dailypaper-pdf -p dailypaper-agent --offline --locked -- --test-threads=1` 与全 workspace clippy 通过。
- 代码检查：`git diff --check` 通过。

## 待确认项

无。
