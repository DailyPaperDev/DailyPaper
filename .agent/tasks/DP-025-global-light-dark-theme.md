---
id: DP-025
title: 全局 light/dark 主题适配
status: in_progress
priority: P1
area: frontend
created: 2026-12-20
dependencies:
  - DP-024
owner: Claude
branch: task/DP-025-global-light-dark-theme
claimed_at: 2026-12-20
---

# DP-025 全局 light/dark 主题适配

## 目标

为 DailyPaper 全部页面、卡片、表单、弹层、提示、引导页与 PDF 阅读器提供统一的 light/dark 主题：跟随系统偏好，可手动切换并持久化；浅色保持现有视觉基线，深色覆盖所有语义颜色、边框、阴影、输入、链接、图标高亮、tooltip、toast 与 PDF 阅读器外壳，同时 PDF 纸面保持原色。

## 范围

1. 全局主题状态与入口：统一主题偏好（system/light/dark 或跟随系统 + 手动切换）、`document.documentElement` 主题标记、持久化与系统主题变化监听；顶部栏图标按钮切换，tooltip/aria-label 提示，不增加冗余说明文字。
2. 样式体系：把 `styles.css` 中的硬编码颜色迁移为语义 CSS 变量，补充深色主题 token；保持浅色像素级基线不变，覆盖所有页面/组件/覆盖层与浏览器的 `color-scheme`。
3. 组件与阅读器：图标高亮色、tooltip、toast、进度条、PDF 阅读器工具栏/侧栏/选区/标注徽标等同步主题；PDF 阅读器移除独立主题状态并跟随全局主题。
4. 验证与文档：后端测试、前端 typecheck/build、真实浏览器 1280px 与 390px 浅/深主题全页面验证（无溢出/Console 错误/关键内容可读），同步任务与分层文档。

## 验收标准

- [ ] 顶部栏可切换浅/深主题，首次无本地偏好时跟随 `prefers-color-scheme`，手动选择后刷新保持。
- [ ] 全部页面与弹层在深色模式下使用深色背景/浅色文字，所有按钮、输入、select、卡片、tooltip、toast、空状态与错误状态可读；浅色视觉保持原基线。
- [ ] PDF 阅读器跟随全局主题，纸面保持白底原色，标注与备注在两种主题下可读。
- [ ] 1280px 与 390px 无横向溢出、无 Console 错误；所有测试与构建通过。
- [ ] 文档与任务记录同步，仅通过 PR 合并到 main。
