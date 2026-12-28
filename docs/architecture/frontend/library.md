# 前端分层：Library 文献库

覆盖 `pages/LibraryPage.vue`、`components/library/*`、`composables/useLibraryColumns.ts`/`useLibraryImport.ts`、`stores/library.ts`、`services/library.ts`、`domain/library.ts`/`libraryIcons.ts` 与 `styles/library.css`。行为约束见 [library.md](../../features/library.md)。

## 页面布局与状态

- `LibraryPage.vue` 为 Zotero 风格三栏布局：左侧分组/标签侧栏 + 中间表格 + 右侧 `LibraryDetailsPanel`；列宽由 `--library-sidebar-width`/`--library-details-width` 驱动，`html.library-sidebar-resizing`/`html.library-details-resizing` 提供拖拽状态。
- 侧栏宽度持久化 `dailypaper.librarySidebarWidth`，可见约 33–360px，仅 ≤32px 折叠；折叠后边界 reveal 细线悬停高亮，向右拖拽连续展开；双击重置。详情面板宽度 260–640px，持久化 `dailypaper.libraryDetailsWidth`，双击恢复响应式默认。
- 主标题按选择显示“全部文献”/分组名，同时选择标签时追加蓝色 `#标签名`；不显示篇数统计行，仅搜索词保留可清除 chip；侧栏顶部 `Library` 不显示数字。
- `stores/library.ts` 管理筛选/排序/分页（`usePagedRequest` + 防抖 + URL 状态）、集合/标签列表、导入与 DOI 添加状态、重复决策参数、回收站、CrossRef 刷新、无附件 PDF 下载防重入与按论文缓存的 PDF 来源。

## 表格、菜单与导入

- `useLibraryColumns` 管理列定义/可见列/宽度持久化/相邻列补偿拖拽/双击自动适配/排序与视口观察；表头右键 `ContextMenu` 切换列与恢复默认，列头排序，`PagerBar` 固定 50 篇且仅总数 > 50 时显示。
- 行仅左键单击打开详情、空白点击收起、右键不打开、双击打开首个附件；行右键菜单根据附件状态显示“打开 PDF”或“下载 PDF”，并提供分组、标签、添加标签（已有未分配标签建议）、添加 PDF、更新元信息与删除记录。
- `useLibraryImport` 统一顶部添加 PDF、DOI 输入、拖拽批量导入与重复决策流；Tauri `onDragDropEvent` 显示全页拖入提示层与进度；检测重复时暂停并展示 `LibraryDuplicateDialog`，用户确认后携带 `decision`/解析后的 `metadata` 重试，导入自动归入当前分组。
- 顶部 `+` 菜单包含添加 PDF 与通过 DOI 添加；DOI 输入浮层绝对定位，提交显示旋转 loading，外部点击/Escape 关闭（加载中不关闭）。顶部不再保留常驻 DOI 输入与刷新/列选择按钮。
- 分组图标由 `domain/libraryIcons.ts` 的 20 项调色板映射，`CollectionIconPicker` 用 `AppModal` 展示 5 列紧凑图标网格并立即提交；分组右键可更换图标；分组保持单层，不支持嵌套或拖拽分组。
- 回收站视图显示删除记录与删除日期，支持恢复与确认后的彻底删除；点击任意分组/标签或“全部文献”退出回收站。

## 详情面板与 PDF 来源

- `LibraryDetailsPanel.vue` 展示标题/作者/摘要/链接折叠、作者外链、摘要翻译、资源分组浮层、详细信息开关、参考文献、附件、分组/标签与 PDF 来源；`showDetailedInfo` 默认隐藏卷期/ISSN/出版商/类型/语言/日期/关键词及 PDF 来源区。
- 参考文献无需展开详细信息即可显示，默认前三条、可展开全部；题目优先 `reference.title`，旧记录从 `unstructured` 解析，有 URL 时题目自身为外链；无法解析题目的裸链接不展示。
- 分组/标签默认只展示已有 chips 与 `+`；点击 `+` 后在当前区域就地展开 `.library-relation-editor`（输入框 + 仅在存在未分配候选时渲染的 `AppSelect`），支持创建新分组、批量/选择标签，添加成功、再次点击、Escape 或切换论文关闭并清空。
- PDF 来源区经 `dedupeLibraryPdfSources` 防御性去重，默认选中期刊优先项，显示类型 badge/站点/复制 URL/刷新/下载为新增附件及加载/空/错误/下载中状态；`stores/library.ts` 的 `loadPdfSources`/`invalidatePdfSources` 管理缓存，`downloadPdf(paperId, sourceUrl?)` 透传来源。
- `domain/library.ts` 提供作者/期刊/DOI/日期规范化、`libraryAvailableTags` 标签建议去重、`libraryPdfSourceKey`/`dedupeLibraryPdfSources` URL 归一与去重。

## 测试入口

- `tests/pages/library.test.ts`、`tests/components/{library-details-panel,library-duplicate-dialog,collection-icon-picker}.test.ts`、`tests/unit/stores/library.test.ts`、`tests/unit/domain/library.test.ts` 与 `tests/css/library.test.ts` 覆盖三栏拖拽/折叠、列菜单、导入重复决策、详情按需编辑、PDF 来源去重/下载与 CSS 契约。

