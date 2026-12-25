---
id: DP-044
title: Library 分组/标签筛选标题与侧栏拖拽折叠
status: in_progress
priority: P1
area: ui
created: 2026-12-25
dependencies:
  - DP-036
  - DP-038
  - DP-041
owner: dwpeng
branch: task/DP-044-library-sidebar-collapse
claimed_at: 2026-12-25
---

# DP-044 Library 分组/标签筛选标题与侧栏拖拽折叠

## 目标

1. 选择分组或标签筛选时不再显示带“清除”的筛选 chip，而是直接在主区域右侧标题显示对应分组或标签名字。
2. Library 左侧分组/标签栏支持类似 PDF 缩略图侧栏的拖拽调整宽度与拖拽折叠：拖窄到阈值以下隐藏，左侧显示拖拽/双击展开把手，宽度持久化。

## 范围

- `pages/LibraryPage.vue`：`activeFilters` 仅保留搜索关键词 chip（带清除）；分组/标签选择仍由主标题展示名称与结果统计；实现侧栏宽度/隐藏状态、布局引用、resizer 与 reveal 把手及拖拽监听。
- `styles/library.css`：布局列宽改用 CSS 变量，新增隐藏态网格、侧栏 resizer、reveal 把手与拖拽全局状态样式。
- i18n 文案、页面/CSS 测试、功能/架构/验证文档与任务记录。

## 验收标准

- 选择分组或标签后不显示清除 chip；右侧主标题显示对应分组名或 `#标签名`，结果统计正确。
- 拖拽侧栏边界可调整宽度（140–360px）并持久化到 `dailypaper.librarySidebarWidth`；拖到阈值以下隐藏侧栏，出现左侧展开把手；向右拖拽或双击把手展开；双击边界重置默认宽度。
- 现有三栏/详情/响应式断点布局保持正常。
- 前端测试、类型检查、构建与文档更新通过。

## 验证

（实现完成后补充）
