---
id: DP-024
title: 高保真 PDF 阅读器、划线与备注
status: in_progress
priority: P1
area: fullstack
created: 2026-12-20
dependencies:
  - DP-003
  - DP-020
  - DP-023
owner: Claude
branch: task/DP-024-pdf-reader-annotations
claimed_at: 2026-12-20
---

# DP-024 高保真 PDF 阅读器、划线与备注

## 目标

用 PDFium WASM（EmbedPDF headless 引擎）替换当前 iframe PDF 预览，实现高精度清晰渲染、文本选区直接划线/高亮、标记内容备注、独立 SQLite 持久化，以及阅读器 light/dark 主题支持。

## 范围

1. **PDFium 渲染内核**：引入 `@embedpdf/engine` + `@embedpdf/vue`（Apache-2.0），PDFium 运行于 Web Worker，自托管 WASM/字体资源，无运行时 CDN；替换 `PdfViewer.vue` 中 iframe 主路径，保留原生 iframe 作为失败降级；支持高分屏、任意缩放清晰重绘、连续滚动、页面导航与文本选区。
2. **标注与备注**：新增 SQLite `pdf_annotations` 模型与 CRUD API；页面坐标系记录选区 quads、文本引用、前缀/后缀和 note；前端在 PDFium 文本选择之上实现高亮、下划线、删除线、颜色与备注气泡/侧栏，点击引用可定位。
3. **Light/dark**：PDF 阅读器外壳、工具栏、浮动条、侧栏和备注使用 CSS 变量与 `[data-theme]`/`prefers-color-scheme`；纸张默认保持白底原色，可选暗色纸面。
4. **验证与文档**：后端测试、类型检查、构建与真实浏览器高倍缩放/标注/备注/主题/移动端验证；同步更新架构、功能、验证与任务文档。

## 验收标准

- [ ] PDF 以 PDFium WASM 清晰渲染，支持高倍缩放重绘、连续滚动与文本选择；失败时安全降级/提示。
- [ ] 可对选中文本直接高亮、下划线/删除线，并为标记添加、编辑、删除备注；刷新后标记和备注仍在。
- [ ] 标注保存在独立 SQLite 表，不修改原 PDF，API 校验输入与论文/本地 PDF 存在。
- [ ] 支持 light/dark 主题切换，纸张原色保真，所有阅读器 UI 在两种主题下可读。
- [ ] 后端测试、前端 typecheck/build、真实浏览器 1280px 与 390px 验证通过，Console 无错误。
- [ ] 文档与任务记录同步。

## 实现与验证记录

（开发完成后补充）
