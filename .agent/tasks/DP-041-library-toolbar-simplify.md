---
id: DP-041
title: 简化 Library 顶部工具栏并改为表头右键选择列
status: done
priority: P1
area: ui
created: 2026-12-24
dependencies:
  - DP-036
  - DP-038
owner: dwpeng
branch: task/DP-041-library-toolbar-simplify
claimed_at: 2026-12-24
---

# DP-041 简化 Library 顶部工具栏并改为表头右键选择列

## 目标

精简 Library 列表顶部布局：合并添加入口为单个 `+` 图标菜单、移除刷新与列按钮、合并为紧凑单行，并将显示列管理迁移到表格表头右键菜单。

## 范围

- `+` 图标点击展开菜单：添加 PDF / 导入 DOI；选择 DOI 后展开输入浮层，Enter 或提交图标触发并显示 loading 直到完成。
- 移除列表与回收站顶部刷新按钮、`列` 按钮及第二行 `.library-toolbar`，搜索框与标题/统计整合为紧凑单行。
- 表头 `contextmenu` 使用 `ContextMenu` 展示可切换列与“恢复默认”，保留列显隐持久化。
- 更新样式、i18n、页面/组件/CSS/单元测试与功能文档。

## 验收标准

- 顶部仅保留紧凑搜索框与一个 `+` 按钮（回收站视图无操作按钮）。
- `+` 菜单可触发添加 PDF 或展开 DOI 输入浮层；DOI 提交期间显示加载动画并禁用重复提交，完成后关闭并提示结果。
- 表头右键可勾选/取消列与恢复默认列，点击菜单项不会关闭菜单，点击外部/Escape 关闭；不再有顶部列按钮。
- 前端测试、类型检查、构建及文档同步通过。

## 实现

- 顶部合并为单行：标题/统计内联，搜索框 + `+` 图标按钮；移除刷新按钮、列按钮与第二行工具栏。
- `+` 菜单展开“添加 PDF / 导入 DOI”；DOI 模式为输入浮层，Enter/点击 `+` 图标提交，`addingDoi` 期间显示 spinner、状态文案并禁用输入与重复提交，完成后关闭并 toast。
- 表头 `<thead @contextmenu.prevent>` 使用 `ContextMenu` 展示 8 列复选菜单与恢复默认，点击项保持打开，外部点击/Escape 关闭；`useLibraryColumns` 清理旧列菜单状态与监听。
- `domain/icons.ts` 增加 `link` 图标；更新 i18n 文案与清理旧 refresh/columns 文案。
- 追加：Library 表格行使用奇偶交替浅背景（`var(--paper)` / 45% `var(--surface-subtle)` 混合）区分相邻行，hover/选中态覆盖不变。

## 验证

- 前端：`npm run typecheck`、`npx vitest run`（61 文件 / 833 项）、`npm run build`、`git diff --check` 通过。
- 文档：已同步 `AGENTS.md`、`docs/README.md`、`docs/features/library.md`、`docs/architecture/frontend.md`、`docs/workflows/verification.md` 与本任务索引。
