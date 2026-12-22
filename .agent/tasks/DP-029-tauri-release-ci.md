---
id: DP-029
title: Tauri 发布 CI 与可下载安装包 Release
status: in_progress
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

添加 GitHub Actions 发布 CI：在推送 `v*` 标签（或手动触发）时自动构建 Linux / Windows / macOS 的 Tauri 桌面安装包，并发布到对应的 GitHub Release，用户可直接从 Release 页面下载安装。

## 范围

1. 新增 `.github/workflows/release.yml`，配置 GitHub Release 所需权限与 `v*` 标签 / `workflow_dispatch` 触发。
2. 多平台矩阵构建：Linux（deb + AppImage）、Windows（NSIS 安装包）、macOS（dmg），安装各平台 Tauri 构建依赖并忽略无关路径的文档改动。
3. 使用 Tauri 官方 action 上传安装包到 GitHub Release；可选生成 SHA-256 校验文件；不引入需要额外密钥的代码签名/自动更新配置。
4. 在任务记录与文档中说明发布触发方式、产物位置与本地验证结果；同步更新 `AGENTS.md`、`README.md`、`docs/README.md`（如索引需要）和 `docs/workflows/verification.md`。

## 验收标准

- [ ] 推送 `v*` 标签或手动触发 workflow 时，在 Linux、Windows、macOS 上并行构建 Tauri 安装包。
- [ ] 构建产物上传到同标签的 GitHub Release，Release 为非草稿状态，可直接下载 `.deb`/`.AppImage`、`.exe`、`.dmg`。
- [ ] workflow 仅使用 `GITHUB_TOKEN` 与公开依赖，不需要额外密钥；构建前运行前端/配置校验，失败时不发布残缺 Release。
- [ ] YAML 语法、Tauri 配置与本地前端/构建校验通过，文档与任务记录同步。
