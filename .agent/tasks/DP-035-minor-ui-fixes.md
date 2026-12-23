---
id: DP-035
title: 小红花图形化论文评分与 UI 细节修复
status: done
priority: P1
area: frontend
created: 2026-12-23
dependencies:
  - DP-031
  - DP-032
owner: dwpeng
branch: task/DP-035-minor-ui-fixes
claimed_at: 2026-12-23
---

# DP-035 小红花图形化论文评分与 UI 细节修复

## 目标

按用户反馈逐项修复界面细节。第一项：把论文卡片评分改为 1–5 朵小红花图形化评分，卡片最左侧默认折叠展示；未评分/未选中花朵仅描边不填充，展开后点击选择 1–5 朵，评分是几就红色填充高亮几朵。

## 范围

1. 论文卡片评分控件：使用红色花朵 SVG（描边无填充默认态、选中态真实红色填充），1–5 分级；默认折叠，点击/聚焦展开选择，选定后按评分数量高亮并折叠；放在卡片最左侧；移除底部文字档位按钮。
2. 保持现有评分提交/取消/隐藏与可访问性行为，中英文文案与 light/dark 主题同步。
3. 设置页 AI provider 更新 API Key 时提供明确“保存 API Key”按钮，失焦不自动提交 Key，其他字段自动保存不携带未提交 Key。
4. 检查更新下载完成后同一按钮变为“重启更新”，点击自动安装并重启。
5. release 模式禁止右键与调试（前端事件拦截 + Tauri release 关闭 devtools），开发模式保留调试。
6. 同步相关文档与任务记录。

## 验收标准

- [x] 卡片最左侧默认折叠显示小红花，未评分仅有红色描边、无填充。
- [x] 点击展开 1–5 朵小红花，选择/悬停可预览高亮数量；选定评分后高亮对应数量花朵。
- [x] 保留再次点击取消评分、1 档隐藏与键盘/读屏可访问性；中英文与 light/dark 正常。
- [x] API Key 更新提供保存按钮；检查更新下载完成后同一按钮变为重启更新；release 模式禁用右键与调试；前端 typecheck/build、Rust cargo check 与 `git diff --check` 通过，文档同步。

## 实现记录

- 新增 `src/components/ui/FlowerIcon.vue`（五瓣小红花 SVG，默认仅红色描边/无填充，`.is-filled` 红色花瓣 + 黄色花蕊）。
- `PaperCard.vue` 评分从底部文字档位迁移到卡片顶部最左侧：折叠态未评分显示单朵描边花、已评分显示对应数量填充花朵；点击展开 5 朵按钮，悬停/聚焦预览数量、点击提交并折叠；支持点击外部/Escape 收起并回焦、当天评分变更同步折叠、`aria-pressed`/tooltip。
- 移除旧 `.rate-btn` 文字选项及响应式样式，新增小红花样式 token（light/dark `--flower-red`/`--flower-red-deep`/`--flower-yellow`）与 `.entry-head-main` 顶部左侧布局；更新中英文 `paperCard.rating*` 文案。
- API Key 显式保存：`SettingsPage.vue` 的 API Key 输入旁新增 `#ai-save-key-btn`“保存 API Key”按钮（仅输入非空 Key 时启用），移除 `@change` 自动提交、保留 Enter 提交；`autoSaveProvider` 仅自动保存已有 provider 非 Key 字段且提交 `apiKey: ""`，`saveProviderKey` 负责创建新 provider 或显式更新 Key，成功后清空输入并提示“API Key 已保存”；补充中英文文案与 `.provider-field`/`.provider-key-field` 样式。
- 更新按钮统一：`SettingsPage.vue` 更新卡片合并为单个 `#refresh-button`，`updateActionLabel`/`updateActionIsPrimary`/`onUpdateAction` 在 `ready` 时变为“重启更新”主按钮并调用 `app.installAppUpdate()`，`error` 时变为“重试”调用 `retryAppUpdate()`，其余状态触发 `checkUpdates`；移除独立安装/重试按钮。
- 发布版保护：`src/main.ts` 新增 `installReleaseGuards()`（仅 `import.meta.env.PROD`）：捕获全局 `contextmenu` 阻止右键，拦截 F12、Ctrl/⌘+Shift+I/J/C、Ctrl/⌘+U、Option+⌘+I/J/C 调试快捷键；`src-tauri/src/lib.rs` 主/引导窗口与 `dailypaper-api/src/pdf_window.rs` PDF 独立窗口构建统一 `.devtools(cfg!(debug_assertions))`，release 关闭检查器、开发模式保留。

## 验证记录

- `npm run typecheck`、`npm run build`、`git diff --check` 通过。
- 开发实例截图中确认卡片最左侧未评分单朵描边花与 5 朵展开/高亮花朵渲染正常。
- API Key 按钮改动后 `npm run typecheck`、`npm run build`、`git diff --check` 通过。
- 更新按钮与发布保护改动后 `npm run typecheck`、`npm run build`、`git diff --check` 通过；`cargo check --workspace --offline` 通过。
- 开发实例设置页截图确认更新卡片保留统一“检查更新”按钮；开发模式下右键与调试仍可用。
