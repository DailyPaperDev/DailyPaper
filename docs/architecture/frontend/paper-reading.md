# 前端分层：论文卡片、收藏与 PDF 阅读器

覆盖 `components/paper/`、`pages/FavoritesPage.vue`、`components/paper/PdfViewer.vue` 及其子组件、`stores/{content,favorites,reading,pdf,ui}.ts`、`services/pdf.ts`、`domain/pdfAnnotations.ts`、`composables/usePdfMarkColor.ts`/`usePdfNotes.ts` 与 `styles/pdf.css`/`papers.css`/`paper-actions.css`。行为约束见 [paper-reading.md](../../features/paper-reading.md)。

## 论文卡片与收藏

- `PaperCard.vue` 展示唯一 DOI 标题、期刊/发表日期/标签/摘要/方法/贡献/数据代码、推荐维度与理由、资源图标、小红花评分、收藏与发送到 Library 按钮；摘要/方法/贡献多行折叠并由 URL `open`/`zh` 恢复。
- 资源链接按类型显示 inline SVG，多链接合并为单图标 + 数量角标，经 `useResourceGroupPopover` 展示面板；tooltip 不被指针遮挡且不越出视口。
- 关键词/期刊/发表日期聚合入口跳转推荐页论文池视图（`view=pool`）并保留/追加对应筛选；论文池内点击关键词追加而非替换聚合词。
- 发送到 Library 为纯图标按钮：无分组直达、单分组直达、多分组弹菜单；已有本地 PDF 会复制为附件；已加入时显示 check、`aria-disabled="true"` 并禁止重复发送。发送成功后调用 `content.markLibraryMember` 即时更新。
- `FavoriteTools.vue` 仅保留 PDF 工具行：自动获取中旋转/轮次 tooltip，自动 3 次失败后可重复手动重试，本地 PDF 存在时隐藏获取按钮；`stores/favorites.ts` 处理 `favorite-pdf-progress`、`pdfStatesById`、启动恢复与取消清理。
- `FavoritesPage.vue` 使用 `PagerBar` 与 `usePagedRequest` 的 `get_favorites_page` 服务端分页，支持 `showHidden` 与 1 档隐藏；收藏切换后已加载页重新拉取以保持星标一致。

## 翻译与 AI 解读

- `stores/reading.ts` 分离摘要 `chineseFields` 与标题缓存 `chineseTitles`/`translatingTitleIds`/`pendingTitleTranslationPaperId`；`showChineseTitle` 与 `translateTitle` 按需调用 `translate_paper(field=title)`，未配置 provider 时跳转设置并保留待翻译论文。
- `PaperCard` 与 `LibraryDetailsPanel` 标题提供 `data-action="toggle-title-language"` 与复制当前标题；标题 DOI 链 `draggable="false"`。`PaperCard` 标题操作区默认 `opacity: 0` 且不响应指针，在 `.paper-entry:hover` / `:focus-within` 时显示，`@media (hover: none)` 下常显，并保留布局槽位避免标题悬停时抖动。
- 方法与贡献解读通过 `interpret_paper` 使用全文；无全文时显示明确错误，不用摘要静默替代；补充材料只在已验证直达链接存在时显示。

## PDF 阅读器与标注

- `App.vue` 按 `ui.pdfTabIds` 为每个标签常驻挂载独立 `PdfViewer`（`active` 控制可见性，隐藏实例保留 DOM/滚动/缩放/缩略图/标注状态）；`overlayVisible` 隔离快捷键、全屏、URL 同步、全局 class/DOM ID 与标注请求；`stores/pdf.ts` 的 `annotationCache` 按论文隔离。
- `PdfViewer` 经 `services/pdf` 的 `readLocalPdfBytes` 调用 `resolve_pdf_source_url` 获取 `127.0.0.1` 短时令牌回环地址，再由 `fetch` 读取字节并校验 `%PDF-` 后创建 Blob URL；卸载/切换回收 URL。无外部 CDN，资源全部本机，PDF 字节不经过 Tauri 二进制 IPC。
- 渲染支持 PDFium WASM 高清瓦片、连续滚动、自定义横纵滚动条、缩略图侧栏（2 worker 并发生成、宽度 180/96/360 持久化、≤96 隐藏并可拖出、当前页高亮滚动、滚动条默认隐藏 hover/focus 显示）；锁定/失败时显示兼容 iframe 降级。
- 跨页文本选区经 `domain/pdfAnnotations` 生成 page-space quads，调色板/类型/备注工具条阻止 `pointerdown` 冒泡；`usePdfMarkColor` 管理颜色，`usePdfNotes` 管理 650ms 防抖/失焦保存与 `flushAllNotesComplete`，切换标签、分离、关闭前等待落库。
- `PdfToolbarControls` 仅保留标注与备注、分离/还原切换、最右 info；`PdfPageInput` 支持页码输入夹取/非法恢复/Escape 停止冒泡；缩放胶囊 `pdf-zoom-dock` 点击百分比恢复 100%；`PdfMetadataDialog` 按需调用 `get_pdf_metadata` 显示 loading/重试/空态。
- 快捷键：PageUp/←、PageDown/→ 翻页，↑/↓ 平滑滚动，+/- 缩放，0 适应宽度，F11 全屏，Escape 退出全屏/覆盖层；输入框聚焦时不拦截。
- 独立 PDF 窗口 `PdfWindowPage.vue` 复用 `PdfViewer standalone` 与极简 `DesktopTitleBar`；通过 `Teleport` 将页码胶囊与控件放入标题栏，页面无工具栏。分离前 flush 备注并从主窗口标签移除；还原经 `pdf-restore-to-main` 恢复页码、缩放/锚点、备注面板、选中标注与附件 ID。
- URL 状态同步 `pdf` 及页码、缩放、适合宽度、备注侧栏、选中标注、阅读锚点和 `pdfAttachment`；关闭时清理 `pdf*` 参数并保留底层列表状态。
- Library 多附件通过 `ui.pdfAttachmentByPaper` 选择；读取字节统一走 `resolve_pdf_source_url` + 回环 `fetch`，元信息走 `library_attachment_metadata`，无选择时解析本地 PDF 回环地址并通过 `get_pdf_metadata` 获取元信息。

## 测试入口

- `tests/pages/favorites.test.ts`、`pdf-window.test.ts`、`tests/components/{pdf-metadata-dialog,pdf-page-input,pdf-toolbar-controls,favorite-tools,paper-card}.test.ts`、`tests/unit/stores/{favorites,reading}.test.ts`、`tests/unit/domain/pdfAnnotations.test.ts`、`tests/agent/pdf-annotations-{service,store}.test.ts` 与 `tests/css/pdf.test.ts` 覆盖收藏分页、PDF 多标签保活、缩略图/页码/元信息/缩放、标注几何与备注 flush、独立窗口与样式契约。

