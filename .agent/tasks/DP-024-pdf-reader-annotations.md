---
id: DP-024
title: 高保真 PDF 阅读器、划线与备注
status: done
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
3. **Light/dark**：PDF 阅读器外壳、工具栏、浮动条、侧栏和备注使用 CSS 变量与 `[data-theme]`/`prefers-color-scheme`；纸张在两种主题下均保持白底原色。
4. **验证与文档**：后端测试、类型检查、构建与真实浏览器高倍缩放/标注/备注/主题/移动端验证；同步更新架构、功能、验证与任务文档。

## 验收标准

- [x] PDF 以 PDFium WASM 清晰渲染，支持高倍缩放重绘、连续滚动与文本选择；失败时安全降级/提示。
- [x] 可对选中文本直接高亮、下划线/删除线，并为标记添加、编辑、删除备注；刷新后标记和备注仍在。
- [x] 标注保存在独立 SQLite 表，不修改原 PDF，API 校验输入与论文/本地 PDF 存在。
- [x] 支持 light/dark 主题切换，纸张原色保真，所有阅读器 UI 在两种主题下可读。
- [x] 后端测试、前端 typecheck/build、真实浏览器 1280px 与 390px 验证通过，Console 无错误。
- [x] 文档与任务记录同步。

## 实现与验证记录

### 实现摘要

- **依赖与渲染内核**：前端引入并精确锁定 `@embedpdf/engine@3.8.0`、`@embedpdf/vue@3.8.0`（Apache-2.0，底层 PDFium WASM）；`PdfViewer.vue` 使用 `localEngine()` + `stagePlugin`/`renderPlugin`/`interactionPlugin`/`selectionPlugin` headless 插件、`RenderLayer`/`SelectionLayer`/`SelectionMenu`/`SelectionHandles`/`Scrollbar`。`App.vue` 改为 `defineAsyncComponent` + `<Suspense>` 懒加载查看器，PDFium WASM、worker、字体与查看器 chunk 由 Vite 输出到本地构建资源（无外部 CDN）；原始 iframe 仅在引擎/打开失败与兼容模式降级。缩放左上对齐、连续滚动、纵横滚动条，深缩放使用 512 设备像素瓦片。
- **标注与备注（后端）**：`db.py` 新增 `PdfAnnotation`/`pdf_annotations` 表；新增 `annotations.py` 校验与 CRUD；`api.py` 新增 `GET/POST /api/papers/{paper_id}/annotations`、`PATCH/DELETE /api/papers/{paper_id}/annotations/{annotation_id}`；创建要求论文与本地 PDF 存在，支持 page-space quads（每 quad 8 坐标）、kind、颜色、quote/prefix/suffix/note，严格长度/范围/归属校验，原 PDF 不变；新增 `tests/test_pdf_annotations.py`。
- **标注与备注（前端）**：新增 `domain/pdfAnnotations.ts`（配色/类型标签/quad 数值转换与排序）、`services/pdf.ts` 标注 API、`stores/pdf.ts` 标注加载与增删改/草稿状态、`types/api.ts` 类型。`PdfViewer.vue` 在 PDFium 页面层上用 SVG 绘制高亮/下划线/删除线，文本选区工具条提供颜色圆点与高亮/下划线/删除线/备注图标；侧栏 `标注` 卡片展示页码/类型/引用摘要/备注 textarea/删除图标，备注 650ms 防抖与失焦保存（保留尾随空格，支持请求中再次输入排队），点击“注”徽标聚焦备注，点击卡片跳转页码；移动端抽屉、桌面可收起。`tooltip.ts` 在视口顶部空间不足时将 tooltip 翻转到目标下方。
- **主题与精简 UI**：`PdfViewer` 根节点 `data-theme`，`styles.css` 提供 `--pdf-*` 与 EmbedPDF CSS 变量；主题存 `localStorage.dailypaper.pdfTheme`（缺省跟随系统 `prefers-color-scheme`），标记颜色存 `dailypaper.pdfMarkColor`；纸面始终白底原色，暗色只作用于阅读器 UI。工具栏与工具条改为纯图标 + `data-tooltip`/`aria-label`，空状态仅“暂无标注”，备注占位“备注…”，补充阅读器所需 Lucide 图标。
- **文档**：同步更新 `README.md`、`AGENTS.md`、`docs/README.md`、`docs/architecture/overview.md`、`docs/architecture/backend.md`、`docs/architecture/frontend.md`、`docs/architecture/data.md`、`docs/features/paper-reading.md`、`docs/workflows/verification.md` 与本任务/任务索引。

### 验证记录

- 后端测试：`uv run python -m unittest discover -s tests -q` → `Ran 142 tests in 79.364s` / `OK`（含新增 4 个 PDF 标注用例：CRUD 往返/原 PDF 不变、本地 PDF 与论文要求、输入校验与未知字段、跨论文隔离）。
- 前端：`npm run typecheck`、`npm run build` 通过。主入口约 203.69 kB，`PdfViewer` 懒加载 chunk 约 416.58 kB，PDFium worker/wasm 与字体为独立本地资源。
- 真实浏览器（Headless Chromium 151 + CDP，临时复制数据目录/后端 8766/Vite 5174，120 篇临时库与一份 34 页真实本地 PDF；1280×900 与 390×844）：
  - 桌面打开：34 页正常渲染；主路径 `iframe=0`，页面为 `blob:` PDFium 图像（底图 + 513/514px 瓦片）；资源请求均为本机；工具栏 9 个图标按钮均有 `aria-label`/`data-tooltip`，无可见操作文字；空侧栏“暂无标注”；顶部主题图标 tooltip 位于按钮下方（不遮挡指针）。
  - 直接标记：拖选标题文本显示 225×38 图标工具条（4 颜色圆点 + 4 图标动作，`selectionPoly` 正确）；点击高亮写入 API（`kind=highlight, color=#ffd84d, quote=Donor-specific assemblies`，1 个 quad），页面出现对应 `polygon` 与侧栏卡片；再选第二行切换蓝色 `#71b7ff` 点击下划线写入 `kind=underline` 并在正确位置出现蓝色 `line`；选区清除且菜单关闭；高亮/下划线与备注徽标渲染正常。
  - 备注：输入 `第一段 ` 停顿 1000ms（已保存）后继续输入 `继续`，textarea 与 API 均为 `第一段 继续`（尾随空格未丢失）；徽标出现，失焦点击“注”徽标后焦点进入对应 textarea。删除图标经 API 删除并同步侧栏/页面/工具栏计数。
  - 缩放与滚动：适应宽度 110%，连续放大至 150% 时页首 `y=69`、左边 `x=24` 保持，页面宽 1224；4 个 513/514px 瓦片以 1:1 设备像素显示；标记 polygon 与选区同步重算（坐标翻倍）；纵向/横向滚动条均可见，拖动横向滚动条后页面 `x=-303`、`aria-valuenow=327`；适应宽度按钮 active 状态正确。
  - 主题与持久化：切换深色后根 `data-theme=dark`，舞台 `#0f1110`、工具栏/卡片/输入背景与文字符合暗色 token、PDF 纸面仍为 `rgb(255,255,255)`，localStorage 写入 `dark`；切回 light 正常。Escape 关闭后重开（列表不重排）两条标注与备注、徽标仍在。
  - 页面导航与跨页定位：翻到第 2 页（`2 / 34`）后在第 2 页选区并“添加备注”，自动聚焦对应 textarea 并保存 `pageIndex=1`；回到第 1 页点击该卡片跳回第 2 页并选中对应标记（此轮功能在最终 UI 精简前同链路验证，最终结构未改变该逻辑）。
  - 移动端 390×844：overlay 宽度 375、工具栏高 74（两行图标，全部 28px 按钮位于 10..343px，无横向溢出）、空侧栏隐藏且抽屉宽 330 可开合约在 45..375px；触摸模拟长按文本选中单词后工具条在选区下方出现（x=8,y=137）；轻点高亮图标创建第 3 条标注、工具条关闭、抽屉保持关闭、工具栏徽标变为 3；无 Console 错误。
  - 全流程 `Runtime.exceptionThrown`/console error/Log error 均为 0；文档/数据仅写入临时目录，未污染仓库 `runtime/`。
