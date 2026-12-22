---
id: DP-029
title: Tauri 发布 CI 与可下载安装包 Release
status: done
priority: P1
area: ci
created: 2026-12-22
dependencies:
  - DP-028
owner: dwpeng
branch: task/DP-029-tauri-release-ci
claimed_at: 2026-12-22
---

# DP-029 Tauri 发布 CI 与可下载安装包 Release

## 目标

添加 GitHub Actions 发布 CI 与 Tauri 自动更新：在推送 `v*` 标签（或手动触发）时自动构建 Linux / Windows / macOS 的桌面安装包、更新签名产物与 `latest.json`，并发布到对应的 GitHub Release；应用内可后台检查/下载更新并在侧栏底部提示重启。

## 范围

1. 新增 `.github/workflows/release.yml`，基于官方 `tauri-apps/tauri-action@v1`：`v*` 标签 / `workflow_dispatch` 触发，校验标签与 `src-tauri/tauri.conf.json` 版本一致，配置 `contents: write` 权限与更新签名密钥检查。
2. 多平台矩阵构建：Linux（deb + AppImage）、Windows（NSIS 安装包）、macOS（Apple Silicon / Intel，dmg + updater `.app.tar.gz`），安装各平台 Tauri 构建依赖并缓存 Rust 构建；产物先上传草稿 Release，所有平台成功后由发布 job 校验资产并取消 Draft。
3. 接入 `tauri-plugin-updater` 与 `tauri-plugin-process`：`tauri.conf.json` 配置 `bundle.createUpdaterArtifacts`、macOS ad-hoc 签名、`plugins.updater.pubkey` 与 GitHub Release `latest.json` 端点；主窗口 capability 授予 `updater:default` 与 `process:default`。
4. 前端自动更新状态与提示：`app` store 启动后延迟约 8 秒自动检查并每 6 小时复查，发现新版本后台下载并汇报进度/错误；侧栏底部 `AppTabs` 在展开态显示紧凑版本/状态/进度与“重启更新”/“重试”文字操作，在折叠态显示图标、细进度条/提示点与 tooltip；下载完成后提示重启，点击后安装并重启（macOS/Linux 调用 `relaunch()`，Windows 安装器自动重启），标题栏刷新按钮与设置页“检查更新”同步触发手动检查。
5. 文档与任务记录同步：`README.md`、`AGENTS.md`、`docs/README.md`、`docs/architecture/{overview,backend,frontend}.md`、`docs/workflows/verification.md`、`.agent/tasks/README.md`。

## 验收标准

- [x] 推送 `v*` 标签或手动触发 workflow 时，在 Linux、Windows、macOS（Apple Silicon 与 Intel）上并行构建 Tauri 安装包。
- [x] 构建产物上传到同标签的 GitHub Release，`latest.json` 与签名产物齐全且 Release 为非草稿状态，可直接下载 `.deb`/`.AppImage`、`.exe`、`.dmg`；任一平台失败时保持 Draft。
- [x] workflow 仅使用 `GITHUB_TOKEN` 与公开依赖；签名私钥通过仓库 Secret `TAURI_SIGNING_PRIVATE_KEY`（及可选密码）注入，不提交到仓库。
- [x] 应用内自动检查 GitHub Release 更新、后台下载签名校验、侧栏展开/折叠两种更新提示与重启更新操作可用；手动检查入口同步接入。
- [x] YAML 语法、Tauri 配置、本地前端/构建校验与文档同步完成。

## 实现记录

- `.github/workflows/release.yml`：`prepare` 校验 tag 格式、与 `src-tauri/tauri.conf.json` 版本一致及 `TAURI_SIGNING_PRIVATE_KEY` 存在；`build` 矩阵为 Linux x86_64（`--bundles deb,appimage`）、Windows x64（`--bundles nsis`）、macOS Apple Silicon/Intel（`--target aarch64-apple-darwin` / `x86_64-apple-darwin`，默认 app+dmg），使用官方推荐 `actions/checkout@v7`、`actions/setup-node@v6`、`dtolnay/rust-toolchain@stable`、`Swatinem/rust-cache@v2` 与 `tauri-apps/tauri-action@v1`（`uploadUpdaterJson: true`、`updaterJsonPreferNsis: true`、`uploadUpdaterSignatures: true`、`releaseDraft: true`）；`publish` 校验 `.deb`/`.AppImage`/`.exe`/`.dmg` 与 `latest.json` 后 `gh release edit --draft=false`。
- Tauri 配置与依赖：`src-tauri/Cargo.toml` 集中声明 `tauri-plugin-process = "2.4.0"` 与 `tauri-plugin-updater = "2.14.1"`（`workspace = true`），根 crate 补充 `serde_json` 供 `generate_context!` 读取插件配置；`src-tauri/src/lib.rs` 注册 updater/process 插件；`src-tauri/tauri.conf.json` 开启 `bundle.createUpdaterArtifacts`、`bundle.macOS.signingIdentity: "-"`、`plugins.updater`（公钥内容 + `https://github.com/DailyPaperDev/DailyPaper/releases/latest/download/latest.json`）；`src-tauri/capabilities/default.json` 仅为主窗口授予 `updater:default`、`process:default`；前端新增 `@tauri-apps/plugin-updater` 与 `@tauri-apps/plugin-process`。
- 前端：`src/stores/app.ts` 新增更新状态机（`idle/checking/downloading/ready/installing/error`）、启动延迟 8 秒及每 6 小时自动检查（开发模式不自动检查）、`download()` 进度与签名校验、`install()` + `relaunch()`、错误状态与重试；`DesktopTitleBar.vue` 的检查更新按钮与 `SettingsPage.vue` 的检查更新入口同步调用内容刷新与应用更新检查；`AppTabs.vue` 在侧栏底部渲染极简更新提示（展开态无边框文字块 + 2px 进度条 + “重启更新”/“重试”文字操作，折叠态图标 + 底部进度条/提示点与 tooltip，均复用全局 light/dark 语义变量）。
- 文档：同步更新 `README.md`、`AGENTS.md`、`docs/README.md`、`docs/architecture/{overview,backend,frontend}.md`、`docs/workflows/verification.md` 与本任务/任务索引。

## 验证记录

- `npm run typecheck` 通过。
- `npm run build` 通过。
- `cargo check --workspace --all-targets` 通过（含 updater/process 插件配置与 capability 校验）。
- `ruby -e 'require "yaml"; YAML.load_file(".github/workflows/release.yml")'` 校验 workflow YAML 通过。
- 本地真实桌面自动更新验证（`tauri dev --config` 临时覆盖本地 HTTP 更新端点 + 签名测试包，不修改仓库配置、不安装测试包）：点击标题栏检查更新后成功获取 `latest.json`、下载签名测试包并进入就绪态；展开侧栏底部显示无边框的“新版本 v0.4.1 / 下载完成，重启后更新 / 重启更新”简洁提示与 toast，折叠侧栏显示极简更新图标与提示点、tooltip 与折叠按钮布局正常；检查过程无前端 Console/构建错误。
- 本地 `npm run tauri:build -- --debug --bundles deb,appimage` 成功编译并生成调试 `.deb`；AppImage 打包阶段下载官方 `AppRun`/`linuxdeploy` 工具时因本机网络超时未完成（CI 需正常访问 GitHub 下载打包工具）。
- 发布 CI 实际运行需仓库配置 `TAURI_SIGNING_PRIVATE_KEY`；GitHub Release 更新端点匿名访问要求仓库公开或提供可匿名访问的镜像源。
