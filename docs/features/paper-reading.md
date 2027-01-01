# 论文阅读、收藏与 PDF

## 统一论文卡片

`src/components/paper/PaperCard.vue` 展示论文标题（唯一 DOI 链接）、期刊/发表日期/标签/摘要/方法/贡献/数据代码、推荐维度与理由、资源图标、评分与收藏；缺失字段显示 `—`。摘要/方法/贡献保持多行，超长可展开/收起并由 URL `open`/`zh` 恢复；卡片中文译文按钮仅在对应翻译存在/AI 翻译可用时显示。英文模式下标签使用 `Abs.` / `Meth.` / `Contrib.` 简写并在 hover 1 秒后通过 tooltip 显示完整英文 `Abstract` / `Method` / `Contribution`，中文保持两字标签。

- 论文卡片标题的复制与中译切换按钮默认隐藏，仅在卡片 hover 或键盘 focus-within 时显示；无 hover 设备保持可见，隐藏时保留布局槽位避免标题抖动。

- 关键词可点击跳转论文池 `?keyword=<词>`；已在论文池时点击卡片标签会追加到现有聚合关键词，保留其它筛选并清除 page。关键词筛选支持多个（AND，同时满足），可直接输入自定义词；聚合关键词按规范化关键词表匹配，自定义词回退规范化论文文本匹配。每个 chip 可单独移除；筛选行 `+` 默认隐藏，鼠标悬停或键盘聚焦时显示，点击后就地变为单个输入框，回车加入并收起为 chip（Escape 取消），不保留常驻输入区；最多 20 个、每词 200 字符。单关键词 URL 仍写 `keyword`，多关键词写重复 `keywords`。
- 资源/操作按类型显示 inline SVG 图标（GitHub/GitLab/Gitee/Hugging Face/Kaggle/Zenodo/Figshare/OSF/Mendeley/ORCID/arXiv/PubMed/PDF 等；缺少品牌图标使用 `附`/`数`/`链` 单字徽标）；PDF 使用专用图标并红色高亮。多链接合并为单图标 + 数量角标，hover/focus/点击/键盘打开上方链接面板，移出/外部点击/Escape 关闭；tooltip 在图标上方且不被指针遮挡，不超出视口。
- 卡片顶部最左侧为 1–5 朵小红花图形化评分（`components/ui/FlowerIcon.vue`；默认折叠、未选仅红色描边、选中红色填充高亮对应数量，点击展开/外部点击或 Escape 收起）；与论文池/每日推荐/收藏夹的评分行为见 [recommendations.md](recommendations.md)；收藏星标即时更新收藏计数与数据源。
- 补充材料仅在存在已验证直达链接时显示 `附` 图标，不显示重复回落入口。
- 卡片底部左侧提供纯图标“发送到 Library”按钮（保留 aria-label 与 tooltip，不显示文字）：无分组时直接加入 Library，仅有一个分组时直接发送到该分组，多个分组时弹出分组选择菜单；发送时若论文已有本地 PDF 且 Library 尚无附件会一并复制为附件，结果通过 toast 提示。论文已在 Library 时按钮显示 check 图标、`aria-disabled="true"` 且不可重复点击，hover/aria-label 提示“已添加到 Library”；发送成功后立即更新 content store 的 `libraryMember` 状态。

## 论文池与分页

- `PaperPoolPage` 展示完整论文池（含 `poolOnly` 与 1 档），但只包含 Collector 来源（Europe PMC/PubMed/bioRxiv/arXiv/OpenAlex/Frontiers/MDPI）及无 `paper_sources` 的兼容旧论文；手动通过 PDF 或 DOI 加入 Library 的论文不会进入论文池。`PoolControls` 提供日期（全部日期或按采集日）、期刊、搜索、关键词聚合与排序（发表时间新→旧/旧→新、收集时间、兴趣程度、精选、期刊）。
- 查询解析支持双引号/中文引号短语与普通词，`get_pool_page` 在服务端完成日期/期刊/关键词/搜索过滤与排序分页；页面返回 `baseTotal`、`poolTotal`、`dateOptions`、`journalOptions` 与运行摘要行。未知期刊自动回退 `all`；未知关键词保留规范化查询并返回空结果。
- 推荐、论文池与收藏夹顶部均使用 `usePagedRequest` 的服务端分页与每页数量（10/20/50，本地持久化）。搜索输入约 180ms 防抖；查询变化时立即调用 `cancelPending()` 使旧查询的在途响应失效，防抖期间旧结果不会覆盖新输入。论文池路径/URL 中无效日期归一为“全部日期”，不向服务端发送非法日期。所有列表页路由经 `<keep-alive>` 缓存，切换页面保留输入、筛选、分页与滚动状态；日期/筛选/分页写回 URL 并可在刷新/深链/前进后退恢复。

## 收藏夹与笔记

- 收藏切换经 `set_favorite` 写入 SQLite，返回更新后的收藏记录与 `pdfAutoStarted`；收藏夹页使用 `get_favorites_page` 服务端分页（按收藏创建时间倒序、1 档隐藏过滤与 `showHidden`、评分/标签/本地 PDF 合并与 `pdfStates` 尝试状态），并同步收藏总数；收藏夹卡片与推荐页卡片保持一致，`FavoriteTools` 仅保留 PDF 获取/重试/下载/查找图标，不再渲染笔记输入框、保存笔记按钮与复制 AI 解读提示词按钮；已有笔记字段仍经 `save_favorite_note` 持久化并随 `export_favorites_markdown` 导出。
- 收藏切换后若收藏页已加载则重新拉取当前页，修复旧缓存导致的星标不同步；本地 PDF 状态以 storage 记录 + 文件存在校验为准，页面记录随读模型/启动接口返回并合并。
- **收藏 PDF 自动获取**：收藏论文且自动下载开启时，后端立即启动后台任务（`FavoritePdfJobs` 去重/可取消），在自动下载关闭、已有本地 PDF 或自动尝试已耗尽时不启动；应用启动/完成引导后调用 `resume_favorite_pdf_downloads` 恢复未完成收藏任务（完成态页面事件全局监听，无需停留在收藏页）。获取链按顺序尝试：bioRxiv `.full.pdf` 固定 URL（优先 `paper_sources.source_url` 带版本路径，补充版本号与最新版本回退，支持 `10.1101`/`10.64898`）→ Nature `10.1038/*` 的 `https://www.nature.com/articles/{suffix}.pdf` → 已有缓存的 `pdf_url` → OpenAlex/Unpaywall 强制刷新并合并去重全部位置的查找结果（期刊/正式版本优先于预印本）；每个候选下载均校验响应类型与 `%PDF-` 头并原子落盘，成功后缓存 `pdf_url` 并清理尝试状态，取消收藏停止后续尝试。
- 自动最多尝试 3 次（间隔约 2 秒），每次失败写入 `favorite_pdf_attempts`；进度通过 `favorite-pdf-progress` 事件推送 `started/attempting/retrying/ready/failed/cancelled`、轮次、消息、响应与状态。3 次失败后 `autoExhausted=true`，收藏工具行显示可反复点击的刷新重试按钮，每次点击调用 `find_favorite_pdf` 执行完整手动重试（强制刷新旧缓存、失败只更新最后错误而不消耗/绕过自动次数，可无限次重试直到成功）；成功事件与手动重试都会更新论文 PDF 链接与本地 PDF 状态。
- 自动获取中收藏工具行显示旋转态与进度 tooltip（如“正在自动获取 PDF（第 1/3 次）”），成功/最终失败分别 toast 提示；取消收藏立即取消后台任务并清理前端加载/尝试状态。

## 按需翻译与 AI 解读

- 摘要翻译（`translate_paper`）仅在 AI 翻译功能开启、存在有效 provider/API Key 时调用；已有 `abstract_zh` 直接返回缓存；翻译结果写回论文并返回模型/是否缓存。
- 标题翻译（`translate_paper(field="title")`）与摘要翻译独立：`title_zh` / `title_translated_at` / `title_translation_model` 为独立缓存，空标题/未配置 provider 会安全提示或跳设置；`stores/reading.ts` 的 `chineseTitles` / `translatingTitleIds` / `pendingTitleTranslationPaperId` 与摘要状态分离，`SettingsPage` 保存 provider 后恢复待翻译标题。`PaperCard` 标题行与 `LibraryDetailsPanel` 标题提供 `data-action="toggle-title-language"` 按钮，英文/中文标题切换互不覆盖摘要，缓存命中不调用模型。
- 标题复制与外部翻译：`PaperCard` 标题行提供 `data-action="copy-title"`（复制当前显示的标题），标题 DOI 链设置 `draggable="false"`；`.tab-view` 内文本可选中。release guard 不再拦截 `Ctrl+Shift+C`，输入控件/可编辑元素内不拦截快捷键，保留 F12、Ctrl/⌘+Shift+I/J、Ctrl/⌘+U、Option+⌘+I/J 的调试键保护，外部翻译软件可正常取得选区/热键。
- 2026 影响因子显示：`PaperCard` 期刊名后的 `.entry-impact-factor` 与 `JournalPicker` 的 `.collector-journal-if` 使用 `domain/journalImpactFactors.ts`；tooltip 标注 2026 年影响因子/2025 JIF/JCR 2026 发布，eLife 与 96 本待核验新增期刊显示 `IF N/A`，bioRxiv/未知刊不显示；完整来源与配置迁移见 [journal-metrics.md](journal-metrics.md)。
- 方法与贡献解读（`interpret_paper`）从全文获取（本地 PDF、开放获取 PDF 或 Europe PMC JATS XML）并调用 AI，要求有可获取全文，不静默用摘要代替；结果保存到论文方法/贡献字段与 `paper_insights` 生成时间/模型，补充材料链接单独保存。无全文时返回明确错误。
- 未配置 AI 时页面引导跳转设置并聚焦 API Key 输入；provider 测试/错误使用安全分类，不泄露 Key。

## PDF 阅读器与标注

`src/components/paper/PdfViewer.vue` 为覆盖在页面上的懒加载阅读器，保持多标签挂载状态：

- 打开本地 PDF 先经 `resolve_pdf_source_url` 解析带随机令牌的 `127.0.0.1` 回环 URL，再由前端 `fetch` 读取字节（不经 Tauri 大体积 Raw IPC），校验 `%PDF-` 头部后创建 Blob URL 供 EmbedPDF/PDFium WASM 渲染；关闭/切换时回收 URL；禁止外部 CDN，PDF 资源全部来自本机。
- 渲染支持高分屏缩放瓦片（约 512px 深度缩放）、连续滚动、自定义纵向/横向滚动条与拖动；EmbedPDF 滚动条纵向 `left/right`、横向 `top/bottom` 分开定位，宽度复用全局 `--scrollbar-size` 与半透明 thumb；PDF 缩略图侧栏滚动条默认隐藏，hover/focus-within 时显示 6px 半透明滚动条。PDF 保持白底原色，界面工具栏随全局 light/dark 主题。
- 文本选择显示图标式浮动工具条：当前色画笔圆点（hover/点击/触屏展开四色调色板，选区仅预览颜色不创建标注）、高亮/下划线/删除线/备注动作图标；工具条阻止 `pointerdown` 冒泡，避免选区在点击标记动作前被清空。跨页选区以单个标注保存 `pages`（各页 `quads`）；标注 CRUD 经 `list_annotations`/`create_annotation`/`update_annotation`/`delete_annotation`，独立存于 `pdf_annotations` 表，不修改原 PDF。Library 附件打开 PDF 后同样可创建标注，后端会先校验任一附件的安全文件名、文件存在与 `%PDF-` 头。
- 备注输入自动保存（约 650ms 防抖或失焦），保留尾随空格输入；切换 PDF 标签/论文前先 `flushAllNotes()` 保存当前防抖草稿，避免切换时丢失未落库备注，仍 dirty 或保存失败的备注会在后续 flush 重试。侧栏卡片点击平滑滚动到对应页并选中标记，跨页标注定位首页；“注”徽标只在最后一页显示并可聚焦备注。
- 锁定/读取失败时显示兼容模式 iframe 降级；背景页面在 PDF 打开时锁定滚动并在关闭后恢复原位置；隐藏覆盖层保留页码/缩放/选中标注状态，不遮挡其他页面。
- URL 视图同步：`pdf` 论文 ID、页码、缩放百分比、适合宽度、备注侧栏、选中标注 ID 与分离窗口初始阅读锚点分数 `pdfAnchorX`/`pdfAnchorY`（0–1，仅有效值生效）；刷新/深链恢复，关闭/Escape 清理 `pdf*` 参数并保留底层列表参数。
- 标题栏 PDF 多标签：打开多个 PDF 自动缩短标签宽度；选中标签仅文字高亮、无背景色块或顶部色条；hover 背景反馈；点击切换，X 关闭当前标签切换到相邻标签，关闭最后一个才卸载阅读器；点击左侧栏切换页面隐藏覆盖层但保留标签与阅读器实例及阅读状态。
- 精简工具栏与快捷键：
  - 工具栏控件抽取为 `PdfToolbarControls.vue`：仅保留标注与备注、分离/还原切换、最右 info 元信息按钮；上一页/下一页与缩放组已移除，缩放改为左下角半透明胶囊，不再提供独立的主题（复用全局标题栏）、全屏、下载或独立窗口关闭按钮。
  - 键盘快捷键（焦点在备注输入框/输入控件时不拦截）：`PageUp` / `←` 上一页，`PageDown` / `→` 下一页，`↑` / `↓` 平滑上下滚动（约 120px），`+` / `=` 放大，`-` / `_` 缩小，`0` 适应宽度，`F11` 切换全屏，`Escape` 退出全屏（主覆盖层普通模式下再按返回并关闭覆盖层）；工具按钮 tooltip 标注对应快捷键。
- 独立 PDF 窗口（`pages/PdfWindowPage.vue`）：
  - 工具栏的 `#pdf-window-toggle` 按钮复用为“分离到独立窗口 / 还原到主窗口”切换，不再分别占用两个按钮；主窗口分离时先完整 flush 备注，再由 `open_pdf_window` IPC 创建 `pdf-*` 独立窗口并从主窗口标签中移除该 PDF（保留其它标签/底层页面状态）。
  - 独立窗口不用系统装饰，而是渲染同一个 `DesktopTitleBar` 自绘标题栏的极简模式：不显示单独的 PDF 标签与采集进度，只在应用图标后显示省略号截断的 PDF 文件名与紧随其后的页数胶囊（如 `2 / 34`），右侧为设计化的 PDF 控件集群、light/dark 按钮、分隔线与窗口最小化/最大化还原/关闭按钮。
  - PDF 控件通过 `Teleport defer` 放入标题栏的 `#desktop-titlebar-pdf-tools`，页数放入文件名后的 `#desktop-titlebar-pdf-status`；独立窗口 PDF 页面本身不渲染工具栏，内容直接从标题栏下方开始。窗口关闭/标题栏关闭在关闭请求时 flush 备注；页面不提供独立关闭/全屏/下载按钮，关闭使用标题栏关闭按钮，全屏仅通过 F11。
  - 独立窗口仅渲染 `PdfViewer`（`standalone`）与本窗口状态/Toast，复用同一份本地 PDF 字节、标注/备注与界面样式；路由 `/pdf-window?pdf=<id>&pdfTitle=<标题>&...` 携带页码、缩放/适合宽度、备注面板、选中标注与阅读锚点。
  - `#pdf-window-toggle` 在独立窗口调用 `restore_pdf_window` 将当前实时阅读视图（页面、缩放/适合宽度、页面内锚点位置、备注面板、选中标注）通过 `pdf-restore-to-main` 事件还原到主窗口并聚焦主窗口，随后关闭独立窗口；主窗口沿用同一 `PdfViewer` 应用并恢复相同位置与状态。
- 全屏沉浸阅读：
  - 仅通过 `F11` 在普通/独立窗口切换 Tauri 全屏（移除工具栏全屏按钮）；进入后主窗口隐藏自绘标题栏与侧栏、PDF 覆盖层铺满视口；独立窗口隐藏标题栏并在全屏空闲后自动收起，鼠标移到窗口顶部、聚焦标题栏控件时重新显示（标题栏即控件面板）。
  - 主覆盖层全屏时其 PDF 工具栏浮于文档上方并在空闲后自动隐藏，鼠标移到顶部或聚焦工具栏时重新显示；标注/备注侧栏与阅读状态保持。
  - `Escape` 优先退出全屏（不关闭 PDF）；独立窗口普通模式下 Escape 不关闭窗口（使用标题栏关闭按钮），主覆盖层普通模式下 Escape 返回并隐藏覆盖层；退出全屏/关闭覆盖层/卸载时恢复应用 chrome 与布局。


## DP-031：PDF 页面缩略图、页码输入与工具栏精简

- 工具栏 `PdfToolbarControls.vue` 移除 `#pdf-fit-width`（适应宽度/宽屏显示）按钮、`fit-width` 事件与 `zoomMode` prop；内部 `fitWidth()`、快捷键 `0` 与 URL `pdfFit` 仍保留兼容。
- `PdfViewer.vue` 在 `.pdf-reader-shell` 左侧新增页面缩略图侧栏 `#pdf-thumbnails-panel`：
  - 通过 `kernel.tryCapability(RenderToken, documentId)` 获取 `RenderCapability`，以最多 2 个 worker 顺序调用 `renderThumbnail(pageIndex)`，用 `PageImageHandle.objectUrl()` 生成缩略图 URL，并在切换论文/重试/卸载或会话递增时 `revoke()` 旧 URL；单页渲染失败保留占位页码。
  - 缩略图可点击跳转页面，当前页高亮并随当前页滚动到可视区域；默认宽 180px、最小 96px、最大 360px，右边缘拖拽手柄 `#pdf-thumbnails-resizer` 调整宽度；拖拽到小于 96px 自动隐藏（`v-show`），隐藏后最左侧 `#pdf-thumbnails-reveal` 细条可向右拖出（双击恢复/展开）；宽度写入 `localStorage`（`dailypaper.pdfThumbnailWidth`），当前会话保留隐藏状态。
  - 主覆盖层与独立窗口共用缩略图/标注侧栏布局；窄屏（≤720px）隐藏缩略图控件。
- 新增 `PdfPageInput.vue` 替换主覆盖层与独立窗口的只读页码：显示可输入页码 + `/ 总页数`，Enter/失焦提交并夹取到 `1..pageCount`，非法值恢复当前页，Escape 恢复并停止冒泡（不关闭 PDF/退出全屏），焦点时全选；页码变化经 `goToPage(n - 1)` 驱动及 URL 同步。
- 数据目录选择：引导页与设置页不再提供手动路径输入，改为只读路径展示 + “选择文件夹”按钮，通过 `tauri-plugin-dialog` 的 `open({ directory: true, multiple: false })` 选择绝对路径。
- 验证记录：`npm run typecheck`、`npm run build`、`cargo fmt --all -- --check`、`cargo check --workspace --all-targets --offline`、`cargo clippy --workspace --all-targets --offline -- -D warnings`、`cargo test --workspace --offline` 全部通过。


## DP-031 追加：卡片聚合筛选、PDF 标注与视觉细化

- **论文卡片聚合**：期刊名与发表日期均为按钮（`data-action="aggregate-journal"` / `aggregate-published"`），点击分别进入论文池按 `journal` 精确期刊或 `published` 精确发表日期聚合筛选；论文池后端 `get_pool_page` 新增 `published` 参数（`get_pool_page_with_published`）与响应 `published` 字段，空白去除、最长 32 字符，按 `paper.published.trim() == published` 精确过滤；日期筛选与关键词/期刊一样支持 URL 同步和聚合 chip 单独清除。
- **缩略图与页码**：缩略图按页面原始宽高比自然显示，不设固定比例/黑底/默认边框，选中态仅用蓝色描边框住预览图本身而不包含页码标签；页码输入保持扁平透明无边框、足够宽度显示完整页码与总页数（`PdfPageInput` 与独立窗口共用）。
- **标注与备注**：高亮区域移除选中黑色描边且可点击；下划线/删除线追加透明加宽 hit line（`pdf-mark-hit`），任意标记点击后打开备注面板并滚动定位到对应 `.pdf-note-card`；备注卡片移除左侧颜色条/色块，仅显示页码、类型与引文；无备注时隐藏文本框并在右下角显示铅笔按钮（`domain/icons.ts` 新增 `pencil`，`editingNoteId` 控制按需展开编辑区），失焦保存且空备注自动收起。
- **PDF 局部样式**：标注工具栏按钮展开/激活态改为中性浅底 + 蓝色图标（不再整块蓝色填充）；备注面板无圆角（仅左侧细分隔线）；独立窗口标题栏 PDF 关闭按钮 hover 仅加深叉号颜色，不显示文字 tooltip；主/独立窗口 reader 布局与全屏沉浸保持不变。


## DP-032：卡片标签简写、1 秒 tooltip、后端元信息与缩放胶囊

- **卡片简写与 tooltip**：英文模式 `PaperCard.vue` 三行字段标签使用 `paperCard.abstractShort`/`methodShort`/`contributionShort`（`Abs.` / `Meth.` / `Contrib.`）与紧凑列宽，hover 1 秒后经全局 `data-tooltip` 浮层显示完整英文；`domain/tooltip.ts` 对所有 hover tooltip 统一增加 1000ms 延迟（用户手动调整确认），移除/按下/滚动/Escape 取消待显示，键盘 focus-visible 即时显示。
- **PDF 元信息**：`PdfToolbarControls.vue` 最右新增 info（圆圈 i）按钮，`PdfViewer.vue` 渲染居中元信息弹窗；点击时经 `get_pdf_metadata` IPC 由后端 `dailypaper-pdf::metadata` 用 `pdf_oxide` 读取并返回标题/作者/主题/关键词/创建程序/生成器/创建时间/修改时间/页数/文件大小/文件名（前端不解析 PDF），支持 loading、失败重试、空文档提示，Escape/点击遮罩/关闭按钮关闭；切换论文/卸载时递增请求序号防止竞态。
- **缩放胶囊**：移除工具栏上一页/下一页和缩放组，PDF 页面左下角新增 `.pdf-zoom-dock` 胶囊（缩小/百分比/放大），默认半透明、hover/focus-within 不透明；中间百分比为按钮，点击调用 `stage.zoomTo(1)` 恢复 100% 并同步 URL/视图。
- **多标签保活补充**：每个 PDF 标签常驻独立 `PdfViewer` 实例并按论文隔离标注缓存，隐藏标签不响应快捷键/不污染 URL/不产生重复 DOM ID；标注/备注、滚动、缩放、缩略图状态在切换标签与页面后保留。

## DP-036：Library 多 PDF 附件阅读

- 论文卡片/论文池筛选仍面向采集论文；Library 中的多 PDF 附件通过 `PdfViewer` 的附件选择（`ui.pdfAttachmentByPaper`）按论文打开对应附件，读取字节经 `resolve_pdf_source_url` 获取回环 URL 后 `fetch`，元信息弹窗走 `library_attachment_metadata`；无附件选择时仍由同一命令解析本地 PDF 回环 URL，元信息走 `get_pdf_metadata`。
- 同一论文切换附件会重新加载查看器并按新附件更新 `documentId`；PDF 多标签仍以论文 ID 为键，批注数据沿用 `pdf_annotations.paper_id`。分离独立窗口与还原时 `PdfWindowViewState`/URL query 的 `pdfAttachment` 随页码、缩放、锚点、备注面板与选中标注一起传递并恢复。

## DP-048：PDF 阅读 Agent 侧栏

- **入口与布局**：工具栏 `PdfToolbarControls.vue` 在 `agentEnabled` 时显示 Agent（sparkles）按钮 `#pdf-agent-toggle`，点击展开/折叠 `PdfViewer.vue` 右侧 `.pdf-agent-panel` 侧栏；宽度持久化到 `localStorage` 的 `dailypaper.pdfAgentWidth`（默认 380px，最小 300px，最大为 `.pdf-reader-shell` 宽度的 70%，阅读区尺寸变化时重新夹取），拖拽 `.pdf-agent-resizer` 调整、双击恢复默认，窄屏（≤900px）为覆盖式面板；`AgentPanel` 头部可切换全屏/退出全屏（覆盖阅读区并隐藏拖拽条，Escape 优先退出全屏），主窗口与独立 PDF 窗口均可用，`AgentPanel` 仅按当前论文 `agentPaperId` 作为 key，切换论文时重置上下文，同一论文切换 PDF 时保留侧栏与历史并按当前附件更新页/选区上下文。
- **上下文与快照**：侧栏向 Agent 传递当前 0-based 页码、页面尺寸、页面/视图 `rotation`、可见 viewport、选区引文与 `page-v1` rect、选中标注 focus（DP-066 起这些几何字段仅用于快照渲染与旧客户端兼容，不进入模型提示词或工具输出）；`AgentPanel` 内以可移除 chip 展示当前页/选区上下文。Agent 发出 `snapshot-request` 时，前端经 EmbedPDF `renderPage`/`renderThumbnail` 渲染整页（scale 1.5）或后端内部计算的裁剪区域（scale 2，最长边 2048px）PNG 并通过 `submit_agent_snapshot` 回传；切换论文/附件或关闭时取消，采集失败显示错误且不提交空数据。
- **对话与标注**：侧栏支持新对话、续问、只显示当前论文的历史对话/跨对话搜索与消息定位、思考强度、流式文本/reasoning/工具卡片、停止/取消；同一论文多份 PDF 共享历史并可继续提问，跨论文历史仅只读、显示对应提示并禁用 composer；每次回复在消息底部显示完成时间、耗时与 token 摘要，hover 查看输入/输出/推理/缓存 token 与模型；长对话默认只加载最近 40 条，支持“加载更早”或滚到顶部分页并保持阅读位置，搜索旧消息时自动翻页定位。回答中的引用显示为柔和下划线超链接（页/段落/图表与多个目标），hover 查看原文与目的地，点击以纯边框定位并高亮所有目标（文字段落叠加绿色半透明背景并随边框同步淡出，不使用渐变发光），多目标可在 PDF 顶部用“下一个”循环查看；对话内图片与 SVG 支持点击放大，SVG 代码块右上角可切换 `Image`/`Source`；长对话流式更新按 32ms 合并 delta，历史消息与已冻结 Markdown 块使用 memo 与 `content-visibility`，避免内容过长时页面卡死。工具 `focus-pdf` 驱动阅读器定位页面/区域，`annotations-changed` 触发标注重载。Agent 通过 `highlight_passage` 创建的标注以 `pending` 状态显示（琥珀色虚线、`!` 徽标与备注卡片 pending 标记），支持完整多句/多行引文与跨 span 标注，可在 Agent 面板逐条或按当前会话保留（`confirmed`）或丢弃（`discarded`），丢弃后从 PDF 隐藏，确认/丢弃状态会回写历史会话工具输出。完整实现、数据契约与验证点见 [reading-agent.md](reading-agent.md)。

## DP-053：Agent 侧栏宽度上限与聚焦高亮

- **侧栏最大 70%**：`PdfViewer.vue` 以 `.pdf-reader-shell` 宽度为基准计算 `AGENT_MAX_WIDTH_RATIO = 0.7`，`clampAgentWidth` 同时约束默认/拖拽/重置/本地存储恢复与 `ResizeObserver` 触发的阅读区尺寸变化；`src/styles/pdf.css` 的 `.pdf-agent-panel` 使用 `min-width: min(300px, 70%)` 与 `max-width: 70%`，≤900px 覆盖式面板同样受限，全屏模式仍为 100%。
- **聚焦高亮**：`PdfViewer.vue` 不再渲染 `.pdf-agent-focus-highlight__glow`；`src/styles/pdf.css` 仅保留透明填充的纯边框描边，`is-kind-passage` 为文字选区追加绿色半透明填充，并与边框共用同一个 2.2 秒 opacity 动画同步淡出；多目标非当前项整体降低透明度，不叠加渐变或发光。

## DP-066：Agent 多轮缓存与原文驱动定位

- **无轮数硬上限与多轮缓存**：Agent 工具循环移除 12 轮硬上限（以 `UNLIMITED_AGENT_TURNS = usize::MAX` 表达），保留 300 秒整次运行超时、取消信号与快照 25 秒超时；系统提示词只保留论文身份与稳定规则，当前页/语言/Library 状态/参考文献/选区焦点移入用户上下文，用户消息持久化 `metadata.modelPrompt` 以保持前缀一致；`GenerationOptions` 对原生 OpenAI、Anthropic、Gemini 启用 `CacheRetention::Short`、会话 `cache_key` 与 `OnUnsupported::Ignore` 以复用 Provider 缓存，对 OpenCode 等自定义 OpenAI-compatible/completions 端点省略 `prompt_cache_retention` 并保留 `prompt_cache_key`，避免 portable Responses 路由因不支持的 retention 字段返回 400。
- **历史完整回放与去重读取**：历史消息不再截断 40 条，按 `step-start` 重建 Assistant 文本与工具调用并生成配对 tool results，失败/中断调用补齐错误结果，旧会话中的坐标与元素 ID 在回放前剥离并通过 Rig 配对校验；`read_page`/`search_paper` 在会话内缓存成功结果并从同附件历史预热，命中返回 `cacheHit` 与 `reuseHint`，提示词要求模型复用历史读取与缓存结果；自动 compact 摘要包含工具步骤与精简后的无几何输出；DP-071 起自动 compact 按模型上下文 token 预算动态触发并裁剪历史，摘要不可用时确定性回退覆盖整个被压缩区间，每次模型调用前还会按剩余上下文预算只读裁剪本次请求的累计历史。
- **模型只读原文，坐标后端计算**：提示词、工具 schema 与工具输出移除 `bbox`/`rect`/`quads`/`elementId`/`imageId`；`read_page` 返回有序原文与 `[Image]` 占位，`search_paper` 只返回页码/quote/score，`get_figure`/`locate_region` 按图号/图注/quote 定位，`highlight_passage` 只收精确 quote 并由后端跨 span 匹配后写入 quads/bbox，`focus_pdf` 以 quote/图号/zoom 驱动前端搜索定位，`request_snapshot` 由后端内部计算裁剪区域；前端保留旧 rect 兼容，并在无几何 pending 标记卡片上用 `pageIndex + quote` 跳转。
