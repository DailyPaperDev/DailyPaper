---
id: DP-040
title: 修复 Library 详情面板展开后无法折叠
status: done
priority: P1
area: ui
created: 2026-12-24
dependencies:
  - DP-038
owner: dwpeng
branch: task/DP-040-library-details-collapse
claimed_at: 2026-12-24
---

# DP-040 修复 Library 详情面板展开后无法折叠

## 目标

修复 Library 右侧详情面板标题、作者、摘要、链接等可折叠区域在点击展开后折叠按钮消失、无法再次收起的问题。

## 现状与范围

- `src/components/library/LibraryDetailsPanel.vue` 的 `expandable()` 中 `measure()` 在展开状态下也会重新计算 `scrollHeight > clientHeight`，展开后内容不再截断导致 `overflow` 变为 `false`，`v-if="*Overflow"` 的折叠按钮随之卸载。
- 修改测量逻辑：展开时保留已测得的溢出状态与折叠按钮，仅折叠后重新测量是否仍溢出。
- 为标题/作者/摘要/链接的展开→折叠闭环补充测试；同步功能文档与任务记录。

## 验收标准

- 长标题、长作者、长摘要与多行链接点击展开后按钮保持可见且箭头旋转，再次点击可折叠回 5 行/限制高度并恢复按钮状态。
- 窗口尺寸变化或内容变化后溢出测量仍正确，短内容不显示展开按钮。
- 前端测试、类型检查与文档更新通过。

## 实现

- `LibraryDetailsPanel.vue` `expandable().measure()` 在 `expanded` 为真时直接返回，保留折叠按钮并维持展开态箭头；折叠后重新按 `scrollHeight > clientHeight + 1` 测量并在不再溢出时隐藏按钮。
- 链接容器 `library-details-links` 改为未展开即 `is-collapsed`，保证首次测量与窗口 resize 可正确判断 140px 限高溢出。
- 新增 `tests/components/library-details-panel.test.ts`，通过模拟展开/折叠时元素高度验证四个区域的按钮保留、`aria-expanded`/文案切换、类名恢复与短内容隐藏按钮。

## 验证

- 前端：`npm run typecheck`、`npx vitest run`（62 文件 / 839 项）、`npm run build`、`git diff --check` 通过。
- 文档：已同步 `docs/features/library.md`、`docs/architecture/frontend.md`、`docs/workflows/verification.md`、`docs/README.md` 与本任务索引。
