---
id: DP-030
title: 收藏 PDF 自动获取、动态代理检测与 OpenCode AI 连接修复
status: done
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
3. AI 连接修复：AI 请求使用动态代理客户端；对 OpenCode Go（`opencode.ai`）注入 `x-opencode-session: dailypaper` 并兼容其 Responses 端点；完善错误分类与测试。
4. 同步更新文档、任务索引与离线集成测试。

## 验收标准

- [x] 收藏论文后自动尝试获取 PDF，固定来源 URL 优先，自动最多 3 次；失败 3 次后可每次点击重试；取消收藏不再自动下载。
- [x] 代理打开/切换后，采集、PDF 与 AI 网络请求自动使用最新代理恢复连接。
- [x] OpenCode Go 经 Responses 端点可连接，mock 测试验证 `x-opencode-session` 请求头。
- [x] 前端 typecheck/build、Rust fmt/check/clippy/test 与文档同步完成。

## 实现记录

- 共享网络层：新增 `dailypaper-net` crate（workspace 成员）实现 `ProxySettings` 与 `SharedClient`：环境变量优先，平台系统代理覆盖 Windows 注册表（`ProxyEnable`/`ProxyServer`/`ProxyOverride`）、macOS `scutil --proxy`（含 `ExceptionsList`）与 Linux GNOME `gsettings`；自动合并 loopback `NO_PROXY`、支持凭据与 SOCKS；2 秒 TTL + Tauri 启动后台 watcher，在代理变化时重建 `reqwest::Client`；代理 URL 在 Debug/日志中脱敏。采集 `HttpFetcher`、PDF 下载/查找/全文服务、AI 传输均接入动态客户端。
- AI 修复：`dailypaper-ai` 新增动态 `DynamicReqwestClient` 支持 `rig` Responses/Anthropic/Gemini 调用实时获取当前代理客户端；对 `opencode.ai` 域名注入 `OpenCodeSessionHeader` middleware（`x-opencode-session: dailypaper`）；`complete_with_http_client` 提供测试注入点；mock 测试验证 OpenCode 域名请求路径 `/responses` 与请求头。
- 收藏 PDF 自动获取：storage 新增 migration `0003_favorite_pdf_attempts.sql` 与 `FavoritePdfAttemptState`（尝试次数、最后错误/时间、3 次自动耗尽、成功清理、取消/重新收藏重置）；`dailypaper-pdf` 新增 `sources.rs`（bioRxiv `.full.pdf` 带版本/最新 URL 与 `10.64898` 支持、Nature `10.1038/*` 固定 `nature.com/articles/{suffix}.pdf`、缓存 URL 去重）、`PdfService::auto_fetch_favorite_pdf_with_endpoints`（最多 3 次自动尝试、约 2 秒重试间隔、进度回调、取消与取消收藏检查）与 `retry_favorite_pdf_with_endpoints`（强制完整候选链与 OpenAlex/Unpaywall 刷新、失败只更新错误不消耗自动次数、可持续手动重试）。
- Tauri/API：`dailypaper-api` 新增 `favorite_pdf.rs` 管理 `FavoritePdfJobs`（任务去重、取消 token、状态清理）与 `favorite-pdf-progress` 事件；`set_favorite(true)` 触发后台自动获取并返回 `pdfAutoStarted`，取消收藏取消任务；`resume_favorite_pdf_downloads` 恢复未完成收藏任务；`get_favorites_page` 返回 `pdfStates`；`find_favorite_pdf` 切换为完整手动重试；root `lib.rs` 启动代理 watcher 并管理任务状态。
- 标题栏：移除 `DesktopTitleBar.vue` 中的检查更新按钮及相关状态/逻辑；手动检查更新仅保留设置页入口与后台自动检查，侧栏更新提示保持不变。
- 前端：`types/api.ts`、`services/desktop.ts`、`services/favorites.ts` 增加尝试状态/事件载荷/恢复 API；`stores/favorites.ts` 管理 `pdfLoadingIds`、`pdfProgressById`、`pdfStatesById`、事件处理、手动重试、启动恢复；`FavoriteTools.vue` 展示自动获取中进度、3 次失败后的刷新重试按钮与结果 toast；`App.vue` 注册全局事件监听并在就绪/引导结束后恢复任务。
- 文档：同步更新 `README.md`、`AGENTS.md`、`docs/README.md`、`docs/architecture/{overview,backend,frontend,data}.md`、`docs/features/{paper-reading,onboarding-settings,collection}.md`、`docs/workflows/verification.md` 与本任务/任务索引。

## 验证记录

- `cargo fmt --all -- --check` 通过。
- `cargo check --workspace --all-targets` 通过。
- `cargo clippy --workspace --all-targets -- -D warnings` 通过。
- `env -u ALL_PROXY -u HTTP_PROXY -u HTTPS_PROXY -u http_proxy -u https_proxy -u all_proxy cargo test --workspace` 通过（含新增 dailypaper-net 单元/伪代理动态切换测试、OpenCode header mock 测试、收藏 PDF 自动 3 次/手动重试/旧缓存刷新/存储状态测试）。
- `npm run typecheck`、`npm run build` 通过。
- 使用提供的测试 Key 在本地临时程序通过默认代理真实调用 OpenCode Go Responses 端点成功返回内容（未写入仓库、日志或测试数据）。
- `git diff --check` 通过。
