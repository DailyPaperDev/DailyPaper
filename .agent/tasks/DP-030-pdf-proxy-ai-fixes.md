---
id: DP-030
title: 收藏 PDF 自动获取、动态代理检测与 OpenCode AI 连接修复
status: in_progress
priority: P0
area: pdf-network-ai
created: 2026-12-22
dependencies:
  - DP-028
  - DP-029
owner: dwpeng
branch: task/DP-030-pdf-proxy-ai-fixes
claimed_at: 2026-12-22
---

# DP-030 收藏 PDF 自动获取、动态代理检测与 OpenCode AI 连接修复

## 目标

修复三个影响日常使用的问题：收藏论文后自动获取 PDF（bioRxiv / Nature 固定来源优先、自动尝试 3 次、失败后可持续手动点击重试）；跨平台自动检测并实时跟随系统代理变化，避免打开或切换代理后出现网络错误；修复 OpenCode Go（OpenAI-compatible）连接与代理切换后的 AI 请求失败。

## 范围

1. PDF 自动获取：收藏时启动后台获取；按固定来源模式（bioRxiv、Nature）→ 已有 PDF URL → OpenAlex/Unpaywall 强刷新顺序尝试下载并校验 `%PDF-`；失败自动最多 3 次并持久化尝试状态，3 次失败后允许用户每次点击重试；启动时恢复未完成收藏任务，取消收藏停止推进；收藏工具行显示自动获取/重试状态并同步本地 PDF。
2. 动态代理：新增共享网络 crate，检测环境变量、Windows 注册表、macOS `scutil --proxy`、Linux/GNOME 代理配置；提供 TTL 检测与后台 watcher，按代理变化重建 reqwest 客户端；接入 collector、PDF 查找/下载/全文、AI 客户端；NO_PROXY 保护 loopback。
3. AI 连接修复：AI 请求使用动态代理客户端；对 OpenCode Go（`opencode.ai`）注入 `x-opencode-session: codex-cli` 并兼容其 Responses 端点；完善错误分类与测试。
4. 同步更新文档、任务索引与离线集成测试。

## 验收标准

- [ ] 收藏论文后自动尝试获取 PDF，固定来源 URL 优先，自动最多 3 次；失败 3 次后可每次点击重试；取消收藏不再自动下载。
- [ ] 代理打开/切换后，采集、PDF 与 AI 网络请求自动使用最新代理恢复连接。
- [ ] OpenCode Go 经 Responses 端点可连接，mock 测试验证 `x-opencode-session` 请求头。
- [ ] 前端 typecheck/build、Rust fmt/check/clippy/test 与文档同步完成。

## 实现记录

- 待补充。

## 验证记录

- 待补充。
