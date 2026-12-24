---
id: DP-039
title: 最小化到托盘可靠性修复与 CrossRef 元信息查询回退
status: done
priority: P1
area: desktop
created: 2026-12-24
dependencies:
  - DP-038
owner: dwpeng
branch: task/DP-039-tray-metadata-fixes
claimed_at: 2026-12-24
---

# DP-039 最小化到托盘可靠性修复与 CrossRef 元信息查询回退

## 目标

1. 修复“点击关闭 / 最小化到托盘”在无系统托盘宿主环境（如当前 WSLg）下隐藏窗口后无法恢复的问题：只有托盘创建成功才启用关闭拦截；托盘不可用时设置开关报错并回滚，标题栏降级为普通最小化/关闭。
2. 检查 CrossRef 在当前网络下的可用性，并参照 Zotero 的 CrossRef REST 检索方式补充元信息查询可靠性：CrossRef 限流/不可用或未收录时自动回退 OpenAlex，保证 Library 元信息刷新与导入仍可使用。

## 范围

- `src-tauri/src/lib.rs`：Linux 通过 DBus `StatusNotifierWatcher` 检测托盘宿主；`TrayController` 仅在托盘创建成功后置 `enabled`，失败回滚并返回错误。
- `src/stores/config.ts`、`src/components/layout/DesktopTitleBar.vue`、i18n：`trayAvailable` 状态、开关启用失败不保存并提示、标题栏在托盘不可用时降级普通最小化。
- `src-tauri/crates/dailypaper-pdf/src/paper_metadata.rs`：CrossRef 查询失败/未收录时回退 OpenAlex（DOI 与标题检索），保持原有安全错误信息。
- 测试、文档与任务记录。

## 验收标准

- 托盘宿主存在且创建成功时，启用最小化到托盘后点击关闭/最小化隐藏窗口，托盘可恢复主窗口。
- 托盘宿主不存在或创建失败时，IPC 返回错误且后端不拦截关闭；设置页开关保持关闭并提示失败；标题栏不隐藏窗口。
- CrossRef 返回 429/超时/错误/404 时仍可通过 OpenAlex 获取元信息并标记来源；离线 mock 集成测试覆盖回退路径。
- 前端与 Rust 相关测试、类型检查通过；文档同步更新。

## 实现补充

- **CrossRef 429 根因**：应用原请求附带占位 `mailto=research@example.org`（并在 `User-Agent` 中携带示例邮箱），CrossRef 对保留示例邮箱返回 429；移除占位 mailto 后 DOI 查询与 `query.bibliographic` 检索均恢复 200。参考 Zotero `Crossref REST` 翻译器使用 Crossref `/works`（DOI 与 `query.bibliographic`），默认不发送 `mailto`。
- **OpenAlex 回退**：CrossRef 返回 429/5xx/超时或未收录时自动回退 OpenAlex DOI/搜索接口，解析完整元信息字段，两路都失败保留主查询的安全错误。
- **托盘可靠性**：Linux 通过 D-Bus `NameHasOwner` 检测 StatusNotifierWatcher；`TrayController` 仅在 `TrayIconBuilder::build` 成功后置 enabled，失败回滚并返回错误；前端 `trayAvailable` 不可用时禁用隐藏、初始化规范化失效配置、开关启用失败回滚并提示，标题栏降级普通最小化。

## 验证

- 前端：`npm run typecheck`、`npx vitest run`（61 文件 / 839 项）、`npm run build`、`git diff --check` 通过。
- 后端：清除代理后 `cargo fmt --all -- --check`、`cargo check --offline`、`cargo test --offline -p dailypaper-pdf -p dailypaper-api` 通过（`paper_metadata` 8 项）。
- 网络：实测 CrossRef 在携带占位示例邮箱 mailto 时返回 429，移除后 DOI/检索均返回 200；OpenAlex DOI 与搜索结果可用。当前 WSLg 无 StatusNotifierWatcher，应用启动不再创建不可见托盘；开发应用已重启供人工验证。
- 文档：已同步 `README.md`、`AGENTS.md`、`docs/README.md`、`docs/architecture/{backend,frontend}.md`、`docs/features/{library,onboarding-settings}.md`、`docs/workflows/verification.md` 与本任务索引。
