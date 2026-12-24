# Library 文献库

Library 位于 `/library`（侧栏 `Library` 图标），提供 Zotero 风格的本地文献管理：在现有论文池论文之上管理分组、标签与 PDF 附件，并支持导入本地 PDF、根据 DOI 自动添加论文与自动下载开放获取 PDF。页面采用左侧筛选栏 + 右侧双列自适应卡片布局，在宽屏充分利用页面宽度；组件、浅/深主题、中英文文案与 `AppSelect` 下拉保持一致风格。

## 数据模型与存储

- 增量迁移 `0004_library.sql` 新增：
  - `library_collections(id PK, name UNIQUE COLLATE NOCASE, created_at, updated_at)`；
  - `library_collection_papers(collection_id, paper_id, added_at, PRIMARY KEY(collection_id, paper_id))`；
  - `library_tags(id PK, name UNIQUE COLLATE NOCASE, created_at)`；
  - `library_paper_tags(paper_id, tag_id, added_at, PRIMARY KEY(paper_id, tag_id))`；
  - `library_attachments(id PK, paper_id, file_name UNIQUE, display_name, source_url, kind uploaded|downloaded, size_bytes, page_count, added_at)`。
- Library 展示数据库中的全部论文（包含每日采集论文与手动导入论文）。手动通过 PDF 导入的新论文写入 `papers`：确保存在“文献库导入” run 与 `Library` 期刊，使用 `pool_only=1`、`availability='unverified'` 与 `data_code` 标记；没有可识别 DOI 时写入 `local:<paper_id>` 合成 DOI，避免与真实 DOI 唯一索引冲突。已存在的论文按规范化 DOI 复用并补全缺失元信息，不重复插入。
- 附件文件保存在 `<dataDir>/pdfs/library/<safe_file_name(attachment_id)>`（只存安全文件名，不存绝对路径或用户原始文件名）；删除附件时先删除数据库记录再清理磁盘文件。
- 存储方法位于 `dailypaper-storage/src/library.rs`：分组 CRUD、标签 CRUD 与大小写不敏感去重、论文分组成员/标签设置（清理无引用标签）、附件新增/查询/删除、`upsert_library_paper` 与 `library_page` 分页读模型（标题、DOI、期刊、摘要、作者、用户标签与元数据关键词匹配；支持分组/标签过滤、`added`/`published`/`title`/`rating` 排序与分页）。

## 元信息与 PDF 下载

- `dailypaper-pdf/src/paper_metadata.rs` 通过共享 `dailypaper-net::SharedClient`（自动跟随动态代理）调用 Crossref：`lookup_metadata_by_doi` 与 `lookup_metadata_by_query` 返回 `{ ok, found, metadata, source, error }`，解析标题、作者、期刊、发表日期、摘要（去除 JATS 标记）、URL 与主题关键词；`extract_doi` 可从自由文本提取 DOI。网络错误映射为安全中文提示。
- 顶部“添加 PDF”：系统文件选择器（过滤 `.pdf`）选择本地 PDF；后端校验文件存在、读取前 5 字节为 `%PDF-`，尝试从 PDF 内嵌元信息/文件名提取 DOI 并查 Crossref，否则按“标题 + 第一作者”检索；查找失败时使用 PDF 内嵌标题/作者/关键词回退并提示未匹配在线元信息。随后复制 PDF 到 `pdfs/library/` 并创建附件记录。
- 卡片内“添加 PDF”：直接关联到当前论文并读取 PDF 页数/大小，不改变该论文的既有元信息。
- 页面拖拽添加：在 Library 页面通过 Tauri 原生 `onDragDropEvent` 捕获文件拖入/放下事件；拖入 `.pdf` 文件时显示覆盖全页的“松开即可添加 PDF”提示层（不阻挡底层交互），松开后忽略非 PDF 文件并依次调用与顶部“添加 PDF”相同的导入流程（元信息匹配/回退、入库、写附件、重载当前页），支持一次拖入多个 PDF 并显示进度与成功/部分失败摘要；拖离或离开 Library 页面时清除提示；PDF 覆盖层打开时不接收拖放。
- 顶部 DOI 输入：规范化 DOI 后查询 Crossref；未找到或网络不可用显示错误且不写入半成品。添加/复用论文后默认自动尝试下载 PDF：
  1. 查询 OpenAlex/Unpaywall 开放获取链接，结合 bioRxiv/Nature 固定 URL 候选链与论文已有缓存链接；
  2. 校验 URL 安全策略后经动态代理下载到 `pdfs/library/`；
  3. 下载成功创建 `downloaded` 附件并写入论文 PDF 缓存；所有候选失败时保留已入库论文并在响应中返回 `downloadError`，前端提示“已添加论文但自动下载 PDF 失败”。
- 同一论文支持多个 PDF 附件；附件行显示显示名、来源（本地上传/自动下载）、页数与大小，可分别打开或删除（删除前显示原生确认弹窗）。附件列表随分页返回在 `LibraryPaperItem.attachments`。

## 页面交互

- 左侧边栏：全部文献（计数）、分组列表（新建、悬停重命名/删除、论文计数）、标签列表（点击筛选、悬停删除）；筛选可叠加，当前筛选同步到 URL query（`q`、`collection`、`tag`、`sort`、`page`、`pageSize`），刷新/前进后退/旧链接保持状态。当前筛选在顶部显示 chip 并可单独清除。
- 右侧主区：
  - 标题显示当前分组/标签或 Library 与文献/匹配计数；顶部提供“添加 PDF”、DOI 输入与刷新按钮；
  - 工具栏提供全文搜索与排序下拉（添加时间、发表时间、标题、评分）；
  - 卡片显示标题、作者、期刊、发表日期与可点击 DOI、可展开/收起摘要（默认两行截断）、已加入分组 chip（可移除，并可通过 `AppSelect` 加入其他分组）、用户标签 chip（可移除，输入框回车/分隔符添加多个）、PDF 附件列表与“添加 PDF”；
  - 空库、筛选无结果、加载中与错误状态分别展示；分页栏复用 `usePagedRequest` 与全局每页数量设置。
- 点击附件打开现有 PDF 阅读器：`ui.pdfAttachmentByPaper` 记录每篇论文当前选择的附件，`PdfViewer` 据此通过 `library_read_attachment` 读取字节、通过 `library_attachment_metadata` 获取元信息；同一论文切换附件会重新加载查看器。PDF 多标签仍以论文为标签键；分离到独立窗口与还原时 `pdfAttachment`/视图状态携带附件 ID（旧 `pdfWindow` 路由仍兼容无附件论文）。批注仍存储在 `pdf_annotations.paper_id` 维度，按论文共享。
- 所有写操作调用 storage 后重新读取当前页，保证分组/标签计数、筛选结果与附件列表一致；失败通过 toast 提示。

## IPC 与前端边界

- `dailypaper-api/src/library.rs` 暴露命令：`library_get_page`、`library_lookup_metadata`、`library_create_collection`、`library_rename_collection`、`library_delete_collection`、`library_set_paper_collections`、`library_set_paper_tags`、`library_delete_tag`、`library_import_pdf`、`library_add_by_doi`、`library_read_attachment`、`library_attachment_metadata`、`library_delete_attachment`；均校验 ID/路径/长度并注册到 `src-tauri/src/lib.rs`。
- 前端：`services/desktop.ts` 统一 `invoke`，`services/library.ts` 提供功能封装，`services/system.ts` 增加 `pickPdfFile`（`dialog:allow-open`）；`stores/library.ts` 管理筛选/分页/导入状态与变更后重载；`pages/LibraryPage.vue` + `components/library/LibraryCard.vue` + `styles/library.css` 实现布局、卡片与交互；`i18n/modules/library.ts` 提供中英文文案。
- `capabilities/default.json` 增加 `dialog:allow-confirm` 与 `dialog:allow-message`，使原生 `window.confirm` 确认框（删除分组/标签/附件等）正常显示与返回。

## 与推荐/论文池合并的关系

推荐页（`/recommend`）顶部提供“推荐 / 论文池”分段开关：推荐视图保持原每日推荐功能，论文池视图复用 `PoolView`/`PoolControls`/`pool` store。论文池日期使用 `poolDate` query 与推荐视图 `date` 隔离，共享 `page` 与 `pageSize`；旧 `/daily/:date?`、`/pool/:date?` 与 `/:date` 链接重定向到 `/recommend?view=pool&poolDate=...`。论文卡片的期刊/关键词/发表日期聚合跳转到推荐页论文池视图。导航不再保留独立论文池页签。
