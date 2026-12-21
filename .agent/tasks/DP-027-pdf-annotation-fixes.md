---
id: DP-027
title: PDF 标记显示修复、预览与滚动条问题排查与跨页标记
status: done
priority: P1
area: frontend
created: 2026-12-21
dependencies:
  - DP-024
  - DP-026
owner: Claude
branch: task/DP-027-pdf-annotation-fixes
claimed_at: 2026-12-21
---

# DP-027 PDF 标记显示修复、预览与滚动条问题排查与跨页标记

## 目标

修复 PDF 查看器中选中文字后标记颜色不显示等标注问题，修复 PDF viewer 页面竖向滚动条及相关预览/渲染/选区/坐标映射等实现错误，并支持跨页文本标记；保持既有本地 PDF 不被修改、标注独立存储与原有 API 向后兼容。

## 范围

1. **标记显示修复**：定位选中文本后颜色/高亮/下划线/删除线不显示的原因，修复标记层坐标、配色、选中态、备注徽标与缩放/滚动对齐问题。
2. **跨页标记**：允许一次选区跨越多个页面并创建单个标注，按页保存 quad 段；绘制、列表页码/引用、点击定位、备注与删除在跨页场景正确工作；旧单页数据兼容。
3. **PDF 预览与滚动条审计**：检查并修复 PDF viewer 竖向/横向滚动条（显隐、尺寸、拖拽、与 Stage/面板布局冲突、移动端）、渲染层、Stage、选区层/工具条、标注 SVG 层、缩放/翻页/恢复 URL 状态、移动端与降级逻辑中的实现错误。
4. **测试与文档**：补充/更新后端标注与跨页校验测试、前端类型检查/构建，真实浏览器验证标记颜色显示、滚动条、跨页选区、缩放/滚动对齐、刷新恢复与移动端；同步更新架构、功能与任务文档。

## 验收标准

- [x] 选中文字后选区工具条与标记颜色可见，创建的高亮/下划线/删除线按所选颜色正确渲染；颜色切换、选中态、缩放/滚动后位置正确。
- [x] PDF viewer 竖向滚动条正常显示、可拖动并正确反映滚动位置；横向滚动条与页面布局无冲突，移动端/桌面均无溢出。
- [x] 可跨页选择文字并创建单个标注，各页标记均显示、列表与备注可操作；跨页标注在刷新/重开 PDF 后仍完整恢复。
- [x] PDF 预览渲染、翻页、缩放、适应宽度、选区工具条、标注层与降级等实现错误已修复并有验证记录。
- [x] 旧单页标注 API/数据保持兼容，标注校验与安全边界包含跨页限制。
- [x] 后端测试、`npm run typecheck`、`npm run build` 与真实浏览器（1280px/390px、浅/深主题）验证通过；相关文档与任务记录同步；仅通过 PR 合并到 main。

## 实现记录

- 后端（`annotations.py`、`api.py`）：`PdfAnnotation` 表结构不变；单页仍以旧数组写 `quads_json`，跨页以版本化 `{"version":2,"pages":[{"pageIndex":0,"quads":[...]},...]}` 存储，`page_index` 保存首页索引，读取兼容两种格式。API 创建支持 `pages` 或旧 `pageIndex/quads`（同时提供时首页须一致），响应保留 `pageIndex`/`quads` 并新增按页排序的 `pages`。校验：`pages` 非空、≤100 页、页码不重复、每页 quads 非空、总 quads ≤2000、单 quad 8 个有限数字并规范化 4 位小数；`quote` ≤4000。
- 前端标注领域（`pdfAnnotations.ts`、`types/api.ts`）：新增 `annotationPages`、`annotationPageIndexes`、`annotationPageLabel`（单页 `第 N 页`、连续 `第 A–B 页`、不连续 `第 A、B 页`）、`annotationsForPage`（按页取 quads，`showNoteBadge` 仅最后一页）、`withAlpha` 与 `annotationQuoteLabel` 回落，兼容仅有旧字段的数据。
- PDF 查看器（`PdfViewer.vue`、`styles.css`）：选区高亮通过 overlay 内联 `--epdf-text-selection = withAlpha(markColor, 0.32)` 跟随当前标记色；高亮移除 `mix-blend-mode`，改为 `fill-opacity: 0.42` 直接半透明着色；色块按钮 `appearance: none`。跨页选区按页聚合 quads 并以 `pages` 创建单个标注，`creating` 提前置位防重复提交，quote 截断 4000，按页绘制标记，跨页备注徽标仅出现在最后一页且点击聚焦备注，笔记卡片显示页范围。自定义纵向/横向 `Scrollbar` 设 `auto-hide=false`、`min-thumb-size=36`，轨道 14px 与 `z-index: 8`；Stage ≤600px 紧凑断点 padding 改为 `{top:12,right:20,bottom:12,left:12}` 避免滚动条覆盖页面。`#locked` 槽在 `nativeFallback` 时真实渲染 iframe 与重试按钮。
- 背景滚动（`App.vue`）：监听 `ui.pdfViewerId`，打开时记录 `window.scrollY` 并加 `pdf-viewer-open`（`overflow: hidden`），关闭后下一帧恢复滚动位置，修复底层原生竖滚动条及关闭后滚动位置丢失。
- 选区工具条区分画笔与文字操作（`PdfViewer.vue`、`styles.css`）：画笔只显示单个当前色圆点 `#pdf-mark-color-trigger`，不再平铺 4 个色块；鼠标悬停展开、点击/Enter/触屏轻点切换、外部点击/Escape 收起；色板 `#pdf-color-palette` 在工具栏上方弹出（空间不足时向下），选择色块只切换画笔颜色与选区预览、不创建标注；分隔线右侧保留高亮/下划线/删除线/备注文字动作；`onKey` 在色板打开时先收起色板再响应阅读器关闭。
- 滚动条与标记定位（`PdfViewer.vue`、`styles.css`）：`pdf-viewer-open` 隐藏 html/body 原生滚动条，`.pdf-notes-body` 保持可滚动但隐藏原生滚动条，查看器仅保留 PDF 内容区内部自定义滚动条；`focusAnnotation` 计算标注对应页 quads 的 page-space 包围盒并调用 `stage.reveal` 平滑居中定位标记，跨页卡片定位首页。

## 验证记录

- 后端：`uv run python -m unittest discover -s tests -q` → `Ran 144 tests in 80.110s OK`；新增/更新 `tests/test_pdf_annotations.py` 单页旧格式断言、跨页 `pages` 排序/往返/刷新后 PATCH/DELETE、跨页上限与不一致校验。
- 前端：`npm run typecheck` 与 `npm run build` 通过。
- 真实浏览器（Headless Chromium + 临时后端/前端/数据目录，不触碰 `runtime/`）：
  - 单页旧数据标注自动派生 `pages` 并正常显示；高亮/下划线/删除线各颜色计算样式正确，高亮不使用 blend 模式；选区预览随标记色切换（实测 `rgba(255,143,179,0.32)` → 绿色 `rgba(127,214,138,0.32)` → 蓝色 `rgba(113,183,255,0.32)`）。
  - 跨页选区创建单个标注（API 返回两页 `pages`，两个 SVG 分别渲染 6+3 个高亮 polygon），笔记卡显示“第 1–2 页”，URL 带 `pdfAnnotation`，刷新后两页标记与卡片恢复；跨页备注自动 PATCH、徽标仅出现在最后一页、点击聚焦对应 textarea、卡片点击从第 3 页跳回首页。
  - 纵向/横向自定义滚动条可见并成功拖动（y 轴 page1→13/34，x 轴 0→212）；PDF 打开时底层 `html` 不再可滚动、无原生竖滚动条且 overlay 全宽，关闭后页面滚动位置恢复（493 → 0 → 493）。
  - 390px 移动端：overlay 宽度 390、无横向溢出、页面宽 358px、滚动条不覆盖页面、选区菜单位于视口内、四个色块可见且选区/标记蓝色正常、Console 无错误。
  - 画笔调色板回归：选区菜单初始只显示单个当前色圆点（0 个平铺色块），鼠标悬停展开 4 色色板（桌面与 390px 均不超出视口）、移入色板保持展开并显示“画笔颜色：绿”tooltip；选择绿色/蓝色仅更新圆点颜色、选区预览 `rgba(...)` 与持久化，不新增标注（API 数量不变）；随后点击高亮才创建蓝色标注；Escape 先收起色板并聚焦圆点、再按一次关闭阅读器；390px 触屏轻点圆点展开色板后轻点蓝色选中、菜单保持打开；Console 无错误。
  - 滚动条与定位回归：桌面侧栏打开时 `.pdf-notes-body` 仍可滚动（scrollTop 0→300）但 `scrollbarWidth: none`、无原生滚动条 gutter，页面无原生滚动条，仅剩 Stage 内部 1 条自定义纵向滚动条；点击第 2 页标注卡片后平滑滚动使标记中心位于 Stage 视口中心附近（y≈482 / Stage 中心 472.5）、页码 `2 / 34` 与 URL `pdfPage=2`/`pdfAnnotation` 同步并选中卡片；从第 2 页点击第 1 页卡片回到 `1 / 34` 并选中；跨页卡片定位首页；Console 无错误。
  - 文档同步更新：`README.md`、`docs/README.md`、`docs/architecture/backend.md`、`docs/architecture/frontend.md`、`docs/architecture/data.md`、`docs/features/paper-reading.md`、`docs/workflows/verification.md`、`AGENTS.md`、`.agent/tasks/README.md`。
