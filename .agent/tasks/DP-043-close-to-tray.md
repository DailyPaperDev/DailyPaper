---
id: DP-043
title: 标题栏最小化到任务栏、关闭才隐藏到托盘
status: done
priority: P1
area: ui
created: 2026-12-25
dependencies:
  - DP-039
owner: dwpeng
branch: task/DP-043-close-to-tray
claimed_at: 2026-12-25
---

# DP-043 标题栏最小化到任务栏、关闭才隐藏到托盘

## 目标

调整标题栏最小化与关闭行为：点击最小化按钮始终最小化到任务栏（不隐藏到托盘）；开启“关闭时最小化到托盘”且系统托盘可用时，点击关闭才隐藏到托盘。

## 范围

- `components/layout/DesktopTitleBar.vue`：最小化按钮直接调用 `currentWindow.minimize()`；关闭按钮在开启且托盘可用时 `hide()`，托盘不可用降级最小化并提示，否则正常关闭。
- 设置页文案调整为“关闭时最小化到托盘”，弹开关提示明确“关闭窗口时隐藏到系统托盘”。
- 更新标题栏测试、功能与架构文档及任务记录。

## 验收标准

- 无论是否开启托盘设置，点击最小化都只调用 `window.minimize()`，窗口进入任务栏，不调用 `hide()`。
- 开启后点击关闭（主窗口、非独立 PDF 窗口）调用 `hide()` 隐藏到托盘；后端 `CloseRequested` 仍拦截并隐藏。
- 托盘不可用时关闭降级为任务栏最小化并提示托盘不可用；关闭托盘设置后关闭为正常退出。
- 前端测试、类型检查、构建与文档更新通过。

## 实现

- `DesktopTitleBar.vue`：`minimize()` 始终调用 `window.minimize()`；计算属性改为 `closeToTray = !pdfWindow && minimizeToTray && trayAvailable`，仅 `close()` 在可用时 `hide()`，托盘不可用时关闭降级最小化并提示，未开启时正常 `close()`；后端 `CloseRequested` 拦截不变。
- 设置页 i18n 文案改为“关闭时最小化到托盘”，开关提示更新为“关闭窗口时将隐藏到系统托盘”。
- 更新标题栏测试：开启托盘时最小化仍调用 `minimize()`、关闭调用 `hide()`；关闭设置后关闭调用 `close()`；托盘不可用关闭降级；PDF 独立窗口不隐藏。

## 验证

- 前端：`npm run typecheck`、`npx vitest run`（62 文件 / 837 项）、`npm run build`、`git diff --check` 通过。
- 文档：已同步 `README.md`、`AGENTS.md`、`docs/README.md`、`docs/features/{library,onboarding-settings}.md`、`docs/architecture/{frontend,backend}.md`、`docs/workflows/verification.md` 与本任务索引。
