# Library 文献库

Library 位于 `/library`（侧栏 `Library` 图标），提供 Zotero 风格的本地文献管理：以“库成员”为范围管理分组、标签、元信息与 PDF 附件，并支持导入本地 PDF、根据 DOI 自动添加论文与自动下载开放获取 PDF。页面采用可拖拽调宽/折叠的左侧筛选栏 + 中间列表 + 右侧可拖拽边界调宽的详情面板三栏布局，表格占满除侧栏外的全部宽度；组件、浅/深主题、中英文文案与 `AppSelect` 下拉保持一致风格。

## 数据模型与存储

- 增量迁移 `0004_library.sql` 新增：
  - `library_collections(id PK, name UNIQUE COLLATE NOCASE, created_at, updated_at)`；
  - `library_collection_papers(collection_id, paper_id, added_at, PRIMARY KEY(collection_id, paper_id))`；
  - `library_tags(id PK, name UNIQUE COLLATE NOCASE, created_at)`；
  - `library_paper_tags(paper_id, tag_id, added_at, PRIMARY KEY(paper_id, tag_id))`；
  - `library_attachments(id PK, paper_id, file_name UNIQUE, display_name, source_url, kind uploaded|downloaded, size_bytes, page_count, added_at)`。
- 增量迁移 `0005_library_membership.sql` 新增 `library_papers(paper_id PRIMARY KEY, added_at)`：Library 仅展示库成员论文，与每日采集的论文池/推荐数据分离。迁移按“文献库导入”标记论文、已有附件/分组关联/标签关联回填成员，并按 `added_at` 建索引。
- 增量迁移 `0006_paper_aliases.sql` 新增 `paper_aliases(paper_id, alias_type=doi|title, alias_key, created_at)`（按类型/键建索引）：在预印本与期刊版本合并、或替换 PDF 更新元信息后保留旧 DOI/旧标题作为别名，继续参与去重和重复检测。
- 增量迁移 `0007_library_trash.sql` 新增 `library_trash(paper_id PK, added_at, deleted_at)`（按 `deleted_at` 建索引）：Library 删除记录为软删除（从 `library_papers` 移入回收站），保留其分组/标签关联、附件记录与 PDF 文件；恢复时按原 `added_at` 写回 `library_papers` 并删除回收站行；彻底删除时清理回收站行、PDF 附件记录与磁盘文件、分组关联、标签关联及无引用标签，保留底层 `papers` 记录与评分/收藏；论文重新加入 Library 时（`ensure_library_member`）自动清理同 ID 回收站记录。
- 增量迁移 `0008_nested_library_collections.sql` 与 `0009_revert_nested_library_collections.sql`：`0008` 曾为 `library_collections` 增加可空 `parent_id` 自引用外键及索引，`0009` 删除该索引与列；最终分组表保持单层，不支持嵌套分组，保留 `0008` 仅用于兼容已应用该迁移的本地数据库。
- 增量迁移 `0010_library_collection_icons.sql` 为 `library_collections` 增加 `icon TEXT NOT NULL DEFAULT 'folder'`：保存分组图标 ID（后端白名单校验 20 种图标，非法值拒绝），旧数据默认 `folder`；前端 `domain/libraryIcons.ts` 映射为彩色 SVG 图标（含文件夹/星标/爱心/书本/烧瓶/地球/学位帽/显微镜/代码/数据库/书库/灯泡/火箭/叶子/调色板/指南针及科研图标原子/DNA/望远镜/试管）。
- 手动通过 PDF 导入的新论文写入 `papers`：确保存在“文献库导入” run 与 `Library` 期刊，使用 `pool_only=1`、`availability='unverified'` 与 `data_code` 标记；没有可识别 DOI 时写入 `local:<paper_id>` 合成 DOI，避免与真实 DOI 唯一索引冲突。已存在的论文按规范化 DOI 复用并补全缺失元信息，不重复插入。论文池与每日推荐仅读取 Collector 来源（Europe PMC/PubMed/bioRxiv/arXiv/OpenAlex/Frontiers/MDPI）或无来源旧数据，因此 Library 手动 PDF/DOI 入库论文不会出现在论文池。
- 论文来源元信息：`paper_sources.issn` 保存来源返回的 ISSN（多个以 `, ` 连接）；`paper_sources.extra_json` 保存 `volume/issue/pages`、`publisher`、`articleType`、`language`、`publishedOnline`、`publishedPrint`、`authorLinks`（作者名与 ORCID/个人主页 URL）与 `references`（key/DOI/title/unstructured/author/journal/year/volume/issue/pages/url，最多 500 条）；`reference.title` 优先取 CrossRef `article-title`，缺失时从 `unstructured` 引文按期刊/年份边界与作者前缀解析题目，详情面板仅展示题目与期刊。`LibraryPaperItem` 随分页返回这些字段（`issn`、`volume`、`issue`、`pages`、`publisher`、`articleType`、`language`、`publishedOnline`、`publishedPrint`、`authorLinks`、`references`），`Paper` 序列化返回可选 `volume/issue/pages`。
- 附件文件保存在 `<dataDir>/pdfs/library/<safe_file_name(attachment_id)>`（只存安全文件名，不存绝对路径或用户原始文件名）；删除附件时先删除数据库记录再清理磁盘文件。
- 存储方法位于 `dailypaper-storage/src/library.rs`：分组 CRUD、标签 CRUD（含 `rename_library_tag` 与大小写不敏感去重）、论文分组成员/标签设置（清理无引用标签）、附件新增/查询/删除、`add_library_paper`/`add_library_paper_to_collection`/`library_collection_ids_for_paper` 库成员维护、`delete_library_paper`/`restore_library_paper`/`purge_library_paper`/`library_trash` 回收站读写与彻底删除、`library_refresh_target`/`refresh_library_paper_metadata` 从外部元信息刷新文献库论文、`upsert_library_paper` 与 `library_page` 分页读模型（标题、DOI、期刊、摘要、作者、用户标签与元数据关键词匹配；支持分组/标签过滤、`added`/`published`/`title`/`rating`/`authors`/`journal` 及其 `_asc`/`_desc` 方向排序与分页）。`add_library_attachment`、非空分组/标签设置也会自动确保库成员；`create_library_collection` 默认 `folder` 图标，`rename_library_collection` 保留原图标，`set_library_collection_icon` 校验图标白名单并更新 `icon`/`updated_at` 后返回分组。

## 元信息与 PDF 下载

- `dailypaper-pdf/src/paper_metadata.rs` 通过共享 `dailypaper-net::SharedClient`（自动跟随动态代理）调用 Crossref：`lookup_metadata_by_doi` 与 `lookup_metadata_by_query` 返回 `{ ok, found, metadata, source, error }`，解析标题、作者与 ORCID/个人主页链接、期刊、ISSN、出版商、文献类型、语言、发表日期/在线/印刷日期、卷/期/页码（缺失时回退 article-number）、摘要（去除 JATS 标记）、URL、主题关键词与参考文献（含 DOI/链接/题目与期刊；CrossRef 无 `article-title` 时从 `unstructured` 提取题目）；查询检索的 `select` 字段覆盖上述可用字段；OpenAlex 回退同样映射 ISSN/出版商/类型/语言/作者 ORCID/关键词/卷期页码与引用链接（仅 URL 的引用在 UI 中以 URL 作为可点击题目）；默认不附加占位 `mailto`（避免 CrossRef 对保留示例邮箱返回 429），CrossRef 网络失败/限流/未收录时自动回退 OpenAlex（DOI 与 `search` 检索）并标注 `source`；`extract_doi` 可从自由文本提取 DOI。网络错误映射为安全中文提示。
- 顶部“添加 PDF”：系统文件选择器（过滤 `.pdf`）选择本地 PDF；后端校验文件存在、读取前 5 字节为 `%PDF-`，通过 `pdf_oxide` 合并 Info/XMP 读取 PDF 标题/作者/主题/关键词与 DOI（识别 `prism:doi`/`pdfx:doi`/`crossmark:DOI`/`dc:identifier`/自定义 `/doi` 等），优先按 DOI 查 Crossref，否则按“标题 + 第一作者”检索；查找失败时使用 PDF 内嵌标题/作者/关键词回退并提示未匹配在线元信息。随后复制 PDF 到 `pdfs/library/` 并创建附件记录；入库后自动 CrossRef 刷新该论文全部数据库字段。若当前停留在某个分组，导入的新论文会自动加入该分组。
- 详情面板内“添加 PDF”：直接关联到当前论文并读取 PDF 页数/大小，随后自动按该论文 DOI/标题执行 CrossRef 刷新并更新全部元信息字段（查询失败保留既有元信息）；同样自动加入当前分组。
- 页面拖拽添加：在 Library 页面通过 Tauri 原生 `onDragDropEvent` 捕获文件拖入/放下事件；拖入 `.pdf` 文件时显示覆盖全页的“松开即可添加 PDF”提示层（不阻挡底层交互），松开后忽略非 PDF 文件并依次调用与顶部“添加 PDF”相同的导入流程（元信息匹配/回退、入库、写附件、重载当前页），支持一次拖入多个 PDF 并显示进度与成功/部分失败摘要；拖离或离开 Library 页面时清除提示；PDF 覆盖层打开时不接收拖放。
- 顶部 DOI 输入：规范化 DOI 后查询 Crossref；未找到或网络不可用显示错误且不写入半成品。添加/复用论文后默认自动尝试下载 PDF：
  1. 并发查询 OpenAlex 与 Unpaywall 并合并 `best_oa_location` 与全部 `locations`/`oa_locations`，再结合出版商固定规则（Nature/Springer/Wiley/Taylor & Francis/SAGE/ScienceDirect/IEEE/MDPI/PMC/arXiv 等）、bioRxiv/medRxiv、论文来源记录与已有缓存 PDF，形成去重候选链；候选排序始终把期刊/正式版本放在预印本之前，直接 PDF 放在文章落地页之前，发布版本优先于 accepted/submitted 版本；
  2. 直接候选失败时，按 Zotero 风格解析文章落地页（跟随重定向与 HTML `meta refresh`、提取 `citation_pdf_url`、出版商下载锚点/内嵌查看器及常见 URL 规则），发现 PDF 后携带页面 `Referer` 下载；
  3. 校验 URL 安全策略后经动态代理下载到 `pdfs/library/`；候选链最多按 3 轮重试（每轮间隔约 300ms）；
  4. 下载成功创建 `downloaded` 附件并写入论文 PDF 缓存；所有轮次及候选失败时保留已入库论文并在响应中返回 `downloadError`，前端提示“已添加论文但自动下载 PDF 失败”。
- 发送论文到 Library 同样自动执行 CrossRef 元信息刷新；若 Library 尚无附件且论文存在 DOI/本地 PDF 信息，会按同一自动重试链尝试下载附件，成功写入 `attachment`，失败保留已加入论文并在响应中返回 `attachmentError`。
- 对已入库但没有附件的论文，行右键菜单提供“下载 PDF”操作（有附件时隐藏，改为“打开 PDF”）：调用 `library_download_pdf`，复用开放获取查找、来源固定 URL、论文缓存链接与最多 3 轮重试的下载链；空 DOI 或 `local:` 合成 DOI 跳过 OpenAlex/Unpaywall 查询，直接尝试固定/缓存候选，已有附件时拒绝重复下载。请求期间前端显示加载提示并防重入，成功后刷新当前页并提示“PDF 已下载”，失败提示具体原因。
- 详情面板的“PDF 来源”区域调用 `library_pdf_sources` 展示后端排序后的全部候选（默认选中首个、期刊优先），按期刊/出版商、开放获取、预印本、已缓存、文章页面、其他来源标注类型并显示来源站点；该区域默认不显示，只有点击详情面板右上角“详细信息”按钮后才展开，再次点击收起；每条候选提供复制 URL 链接按钮，复制完整链接后以 toast 提示成功或失败且不改变当前选中项；用户可切换到任意候选后点击“下载所选 PDF”，调用 `library_download_pdf(paperId, sourceUrl)` 下载为**新增附件**（即使已有附件也不覆盖，且显式选择来源不会改写自动下载缓存 URL）；加载失败/无候选/加载中分别展示错误、空态与加载态，支持手动刷新候选列表。
- **PDF 来源去重**：候选在进入排序与展示前先规范化合并：忽略协议、`www.`、fragment、尾斜杠、追踪/下载类查询参数与 bioRxiv/medRxiv/arXiv 版本后缀；PMC 与 Europe PMC 按同一 PMC ID、PubMed 与 Europe PMC 按同一 PMID 合并；Nature/Springer/Wiley/T&F/SAGE/ScienceDirect/IEEE/MDPI 的 PDF 直达链接与文章页归为同一来源；存在非 DOI 文章页时隐藏冗余 `doi.org` 落地页。去重后同一站点/标签的直接 PDF 优先于落地页，同时保留期刊版本与预印本两个不同来源并让期刊排在前面。前端 `dedupeLibraryPdfSources` 按同样规则再做一次防御性去重，确保详情面板不会列出大量等价来源。
- 同一论文支持多个 PDF 附件；附件显示显示名、来源（本地上传/自动下载）、页数与大小，可分别打开或删除（删除前弹出应用内确认弹窗）。附件列表随分页返回在 `LibraryPaperItem.attachments`。

## 去重与重复提醒

- 统一规范化：DOI 去前缀/大写与首尾标点；标题使用 Unicode NFKD、去组合标记、保留中英文数字并规范标点空白；采集、Library 与 PDF 导入共用同一套规则。
- **上传 PDF 重复检测**（仅匹配 Library 成员）：新增 PDF 导入（顶部“添加 PDF”、拖拽）先用 PDF 内嵌信息/文件名及 Crossref 解析元信息，再按“DOI 相同、规范化标题相同、或标题高相似（编辑距离相似度 ≥ 0.92 且标题足够长）”查询 Library 成员。无匹配时直接导入；有匹配时返回 `needsConfirmation` 与候选论文（含匹配原因、作者/期刊/年份/DOI、已有分组与全部 PDF 附件），前端弹出 `LibraryDuplicateDialog`：
  - 候选可单选，每个候选提供“打开详情”跳转按钮：关闭弹窗、将该论文定位到列表并打开右侧详情面板（必要时清空搜索/筛选、用标题检索定位）。
  - 所选候选没有 PDF：默认“添加为该论文的 PDF 附件”；有 PDF：默认“替换已有 PDF”，可具体选择要替换的某一个附件，或选择“作为新的 PDF 附件添加”；另提供“仍然作为新论文新增”（若此 PDF 的 DOI 与所选论文相同则禁用，后端也会拒绝重复 DOI）。
  - **替换**：新 PDF 先复制落盘并登记，随后用此次 PDF 解析出的元信息更新该论文（标题、作者、期刊、发表日期、DOI、摘要、链接、关键词、卷期页码，旧 DOI/旧标题保留为别名），再删除旧附件记录及磁盘文件；保留原论文分组/标签/笔记/评分/收藏与 PDF 标注。替换、添加新附件或新建时都可自动归入当前分组。
  - 详情面板内对指定论文“添加 PDF”仍直接追加附件，不走重复询问。
- **自动入库去重与版本合并**：
  - DOI 添加、PDF 导入复用与采集入库均按 DOI（含别名）和规范化标题检查已有论文；DOI 添加/PDF 导入匹配到已有论文时复用同一论文 ID。
  - 预印本（bioRxiv/medRxiv/arXiv/Research Square 等 DOI 或期刊名）与期刊版本自动合并：期刊版本到来时**以期刊为准**覆盖标题、期刊、发表日期、摘要、DOI、标签与卷期页码并更新来源元数据，旧预印本 DOI/标题保留为别名；预印本晚于期刊版本到达时不会降级期刊元数据，只记录别名并跳过重复。
  - 采集器对已有预印本的标题/DOI 去重键标记为“可升级”：期刊版本候选可绕过已知过滤进入写入阶段完成升级合并；同版本预印本仍按重复跳过，升级后再次采集不再重复。

## 页面交互

- 左侧边栏：全部文献（计数）、分组列表（单层、不支持嵌套；每项左侧显示与图标 ID 对应的彩色图标；悬停不显示三点按钮，右键分组弹出 `ContextMenu` 提供“更换图标”/重命名/删除，点击“更换图标”打开 `CollectionIconPicker` 弹窗，在无说明文字的紧凑彩色图标网格中点击立即保存并提示；分组标题行 `+` 仅在鼠标悬停整个分组区块或键盘聚焦时显示，位置与分组数字右边缘对齐）、标签列表（悬停不显示三点按钮，右键标签弹出 `ContextMenu` 重命名/删除）、底部回收站入口（删除记录计数）；主区域标题按当前选择动态显示：全部文献显示“全部文献”，选择分组显示分组名，若同时选择标签则在后面追加 `#标签名`（如 `Group Name #Tag`、`全部文献 #Tag`），标签名与分组名之间保留间距并以蓝色字体与分组名区分；回收站显示“回收站”；侧栏顶部仅显示 `Library` 标题、不显示右侧总数；右侧标题区不显示“共多少篇文献/显示多少篇”等篇数统计行，筛选条中的搜索关键词 chip 也不显示篇数计数；不再显示带“清除”的筛选 chip，仅搜索关键词保留可清除 chip；筛选可叠加，当前筛选同步到 URL query（`q`、`collection`、`tag`、`sort`、`page`），刷新/前进后退/旧链接保持状态（旧 `pageSize` 参数忽略并清理）。
- 左侧边栏宽度/折叠：拖拽侧栏右边缘 resizer 连续调整宽度并持久化到 `localStorage`（`dailypaper.librarySidebarWidth`），可见宽度范围约 33–360px；仅当拖到 ≤32px 的折叠阈值时才完全隐藏侧栏，折叠后不保留空白条，仅在应用侧栏右边界叠加一条与边框重合的细线（`position: fixed` 对齐 `--desktop-sidebar-width`），鼠标悬停该细线时高亮描边，向右拖拽时侧栏随指针连续展开（双击展开把手或 resizer 可恢复/清除自定义宽度，恢复响应式 CSS 默认列宽 214/196/184px）；布局使用 `--library-sidebar-width`/`--library-details-width` 变量驱动网格，隐藏时第一列为 `0` 且侧栏主列固定在第 2 列，详情面板宽度与响应式断点保持正常。
- 详情面板宽度/拖拽：详情面板打开时在详情与列表之间显示左边界 resizer（`role="separator"`、`aria-orientation="vertical"`、`aria-label="调整详情面板宽度"`），向左/右拖动在 260–640px 间调整详情宽度并持久化到 `localStorage`（`dailypaper.libraryDetailsWidth`）；拖动期间 `html.library-details-resizing` 全局使用 `col-resize` 光标并禁止选中文本；双击边界清除自定义宽度并恢复响应式 CSS 默认宽度（336/300/280px）；关闭详情面板后隐藏 resizer，侧栏折叠/拖拽不影响已设置的详情宽度。
- 中间列表（Zotero 风格表格）：
  - 顶部为紧凑单行：标题与统计、搜索框、`+` 图标菜单；点击 `+` 展开“添加 PDF / 导入 DOI”，选择“导入 DOI”后弹出 DOI 输入浮层，Enter 或点击提交图标进入加载动画并禁用重复提交直到完成；不再提供刷新与列按钮；
  - 列默认 `Title / Authors / Published / Added / Attachments`，可勾选显示作者、发表日期、添加日期、附件、评分、期刊、DOI、卷期、页码等列，可随时恢复默认；选中列始终按比例撑满可用宽度，同时保留 1px 防伪滚动条余量，避免右侧空白或多余滚动条；
  - 支持点击列头切换排序方向（URL `sort` 同步）；右键表头弹出可复用 `ContextMenu`，以复选菜单项切换显示列并可“恢复默认”，点击菜单项保持菜单打开、点击外部或 Escape 关闭；鼠标拖动列边界调整相邻列宽并持久化到 `localStorage`（`dailypaper.library.columnWidths.v1`），超过可用宽度时出现横向滚动条；双击列边界基于克隆表头与单元格测量自然宽度自动适配最佳宽度，再次双击恢复原始宽度；
  - 仅鼠标左键单击行选中并在右侧打开详情面板（右键/中键不打开详情）；双击行直接打开详情中第一个 PDF 附件进入 PDF 阅读器；点击 Library 详情与交互控件之外的空白区域自动收起详情面板；行不显示 hover 完整字段 tooltip；附件列/行内 PDF 按钮可直接打开首个附件；
  - 列表分页：默认每页 50 篇（`LIBRARY_PAGE_SIZE = 50`），当前列表文献数不超过 50 时一次显示全部且不渲染分页栏；超过 50 篇时才显示简洁分页栏（总数/页码与上一页/下一页，不显示每页数量选择器）。
  - 右键行弹出可复用 `ContextMenu`：存在附件时显示打开 PDF，无附件时显示下载 PDF（复用自动下载候选链并防重入）、添加到分组（列出已有分组并标记已加入）、添加标签（内联输入，支持一次以分隔符输入多个标签，并展示当前论文尚未分配的已有标签建议，点击直接添加）、添加 PDF、更新元信息（按 DOI 优先、标题回退查询 Crossref/OpenAlex 并刷新标题/作者与 ORCID 链接/期刊/ISSN/出版商/文献类型/语言/发表日期与在线/印刷日期/摘要/关键词/卷期页码/DOI/参考文献与来源元信息，失败 toast 提示）、删除记录（经 `ConfirmDialog` 确认后移入回收站）。
  - 右键菜单、表头列菜单与导入菜单等浮层经 `Teleport` 挂载到 `body` 或绝对定位，支持视口夹取/边界保护、点击外部与 Escape 关闭。
- 右侧详情面板：
  - 右上角提供详细信息开关与关闭按钮；作者行中有个人主页/ORCID 链接的作者渲染为可点击外链；
  - 标题、作者、摘要、链接均最多显示 5 行，超出时在内容后显示展开/折叠 chevron 图标；摘要后提供与论文卡片一致风格的彩色翻译图标（切换中文/原文，复用 `reading`/`content` store）；
  - 链接区复用论文卡片资源图标风格（GitHub/Zenodo/arXiv/PubMed 等）与多链接分组浮层，静止态即使用对应资源彩色、hover/focus 显示对应浅色背景与高亮色，但不包含收藏与 PDF 图标；
  - 元信息默认显示期刊、发表日期、DOI，作者行初始即可折叠且个人主页/ORCID 作者渲染为可点击外链；详细信息开关开启后额外展示卷、期、页码、ISSN、出版商、文献类型（期刊论文/预印本/会议论文等本地化）、语言、在线发表日期与印刷发表日期（与主发表日期不同时）、关键词与添加日期。
  - 参考文献始终在详情面板默认显示（无需打开详细信息开关），标题显示总篇数，默认最多列出前三篇并支持“展开其余 N 篇/收起”；每条前显示从 `1.` 开始的顺序编号，正文仅显示题目与期刊名两行，有 DOI 或 URL 时题目本身为可点击外链（点击题目跳转到对应 DOI/链接，hover tooltip 显示链接，不额外显示 DOI/URL 文本），无链接时题目以纯文本显示；CrossRef 未返回 `article-title` 时由后端从 `unstructured` 引文提取题目，旧记录缺少 `title` 字段时前端同样从 `unstructured` 解析题目并过滤无可解析题目的纯 URL 引用（如 OpenAlex `referenced_works` 裸链接不展示）。
  - 附件区列出全部 PDF（打开/删除/添加）；分组区与标签区默认只展示已有 chips 与末尾的 `+` 按钮，不展示常驻下拉列表或空态文案；点击 `+` 后在对应位置就地展开 `[输入框][已有项下拉]`：分组输入回车可创建并归入新分组，选择已有分组直接加入；标签输入支持逗号/分号/顿号/换行一次添加多个标签，下拉仅列出当前论文尚未分配的已有标签（大小写不敏感去重）并可直接选择添加；添加或选择后编辑区自动收起，再次点击 `+`、按 Escape 或切换论文时会取消并清空草稿，没有可用已有项时只显示输入框。
- 所有入库路径（PDF 导入/追加/替换、DOI 添加、从推荐/收藏发送到 Library）成功后均自动执行 CrossRef 元信息刷新：优先按 DOI 查询，缺失或未收录时按标题查询（Crossref 失败/限流/未收录回退 OpenAlex），将标题、作者与作者链接、期刊、ISSN、出版商、文献类型、语言、发表日期/在线/印刷日期、摘要、DOI、链接、关键词、卷期页码与参考文献（含解析题目、期刊与 DOI/URL）写入 `papers` 与 `paper_sources`（旧 DOI/标题保留为别名）；查询失败或不支持时不阻断入库。
- 所有写操作调用 storage 后重新读取当前页，保证分组/标签计数、筛选结果与附件列表一致；失败通过 toast 提示。删除分组/标签/附件、带采集任务的关闭窗口等二次确认统一使用全局 `ConfirmDialog`（`stores/confirm.ts` 的 `useConfirmStore().ask(...)`），不再使用原生 `window.confirm`。
- 点击附件打开现有 PDF 阅读器：`ui.pdfAttachmentByPaper` 记录每篇论文当前选择的附件，`PdfViewer` 据此通过 `resolve_pdf_source_url` 获取短时令牌回环 URL 并 `fetch` 字节、通过 `library_attachment_metadata` 获取元信息；同一论文切换附件会重新加载查看器。PDF 多标签仍以论文为标签键；分离到独立窗口与还原时 `pdfAttachment`/视图状态携带附件 ID（旧 `pdfWindow` 路由仍兼容无附件论文）。批注仍存储在 `pdf_annotations.paper_id` 维度，按论文共享。
- 回收站视图：点击侧栏回收站进入 `library-trash` 列表（标题/作者/期刊/DOI/删除日期），每条提供“恢复”按钮快速还原误删记录与危险色“彻底删除”按钮（经 `ConfirmDialog` 确认后永久删除附件记录/PDF 文件/分组与标签关联，无法恢复；底层论文记录/评分/收藏保留）；恢复或彻底删除后重新加载当前页与回收站计数；点击“全部文献”或任意分组/标签退出回收站视图。
- 论文卡片（`PaperCard`）底部左侧提供纯图标“发送到 Library”按钮（保留 aria-label/tooltip）：无分组直接加入库；仅一个分组直接发送到该分组；多个分组弹出分组选择菜单；发送时若论文已有本地 PDF（且 Library 中尚无附件）会自动复制为 Library 附件，并 toast 提示发送结果。

## IPC 与前端边界

- `dailypaper-api/src/library.rs` 暴露命令：`library_get_page`、`library_create_collection`、`library_rename_collection`、`library_set_collection_icon`（校验图标 ID 并更新分组图标）、`library_delete_collection`、`library_set_paper_collections`、`library_set_paper_tags`、`library_rename_tag`、`library_delete_tag`、`library_delete_paper`、`library_restore_paper`、`library_purge_paper`、`library_get_trash`、`library_refresh_metadata`、`library_import_pdf`（支持可选 `collectionId` 自动归入当前分组；支持 `decision` 重复处理决策 `new`/`addToPaper`/`replaceAttachment`、复用的已解析 `metadata` 与 `metadataMatched`；无决策且检测到 Library 重复候选时返回 `needsConfirmation` 而不落盘）、`library_send_paper`（库成员/分组加入与已有本地 PDF 复制，返回 `LibrarySendResponse`）、`library_pdf_sources`（返回按期刊优先排序并去重的 `LibraryPdfSource[]` 及查找错误，供详情面板选择）、`library_download_pdf`（支持可选 `sourceUrl`；未指定来源时为无附件活跃库成员手动尝试自动候选，指定来源时可追加为新增附件，返回 `LibraryPdfDownloadResponse`）、`library_add_by_doi`、`library_attachment_metadata`、`library_delete_attachment`；均校验 ID/路径/长度并注册到 `src-tauri/src/lib.rs`。PDF 字节改由 `pdf_source.rs` 的 `resolve_pdf_source_url` 返回短时令牌回环地址，兼容保留的 `library_read_attachment` 不再由阅读器使用。
- 前端：`services/desktop.ts` 统一 `invoke`，`services/library.ts` 提供功能封装，`services/system.ts` 提供 `pickPdfFile`（`dialog:allow-open`）；`stores/library.ts` 管理筛选/分页/导入状态、集合懒加载、变更后重载、`locatePaper`（按标题定位并打开详情）及按论文缓存的 PDF 来源列表/加载/错误状态（`loadPdfSources`/`invalidatePdfSources`）；`pages/LibraryPage.vue` + `components/library/LibraryDetailsPanel.vue` + `LibraryDuplicateDialog.vue` + `components/ui/ContextMenu.vue`/`ConfirmDialog.vue` + `styles/library.css` 实现布局、重复检测决策与交互；`i18n/modules/library.ts` 提供中英文文案。
- 回收站与 Crossref 更新后端：`library_delete_paper` 移入 `library_trash`；`library_restore_paper` 按原 `added_at` 恢复；`library_get_trash` 返回带 `deletedAt` 的 `LibraryTrashItem`（复用 `LibraryPaperItem` 关系装配与附件/标签/分组信息）；`library_purge_paper` 经 `purge_library_paper_with_service` 删除回收站记录关联数据与合法 PDF 文件；`library_refresh_metadata` 通过可测试的 `refresh_library_paper_metadata_with_lookup` 注入 Crossref DOI/标题查询，找到后用 `refresh_library_paper_metadata`（`source=crossref`）更新主表与来源元数据（作者/卷期页码等），仅允许活跃 Library 论文。
- 标题栏关闭：`DesktopTitleBar.close()` 在采集任务进行中先经 `ConfirmDialog` 确认；启用“关闭时最小化到托盘”且托盘可用、非独立 PDF 窗口时调用 `currentWindow.hide()`，后端 `on_window_event` 同时拦截主窗口 `CloseRequested` 并在托盘启用时 `prevent_close()` + `hide()`；无托盘宿主或托盘创建失败时不隐藏窗口，关闭降级为普通最小化并提示。标题栏最小化按钮始终调用 `window.minimize()` 最小化到任务栏。

## 与推荐/论文池合并的关系

推荐页（`/recommend`）顶部提供“推荐 / 论文池”分段开关：推荐视图保持原每日推荐功能，论文池视图复用 `PoolView`/`PoolControls`/`pool` store。论文池日期使用 `poolDate` query 与推荐视图 `date` 隔离，共享 `page` 与 `pageSize`；旧 `/daily/:date?`、`/pool/:date?` 与 `/:date` 链接重定向到 `/recommend?view=pool&poolDate=...`。论文卡片的期刊/关键词/发表日期聚合跳转到推荐页论文池视图。导航不再保留独立论文池页签。论文池与每日推荐均只包含 Collector 来源论文，Library 手动添加的 PDF/DOI 论文不会出现在论文池。

## DP-038：Library 回收站、右键操作与交互细化

- **删除与回收站**：新增 `0007_library_trash.sql` 与 `library_delete_paper`/`library_restore_paper`/`library_purge_paper`/`library_get_trash`；删除记录保留附件/分组/标签并由 `ConfirmDialog` 确认，回收站列表显示已删除文献元信息与“恢复”/“彻底删除”按钮，支持一键恢复或确认后永久清理 Library 关联数据与 PDF 文件并刷新页面与计数。
- **右键菜单**：行右键菜单新增“从 CrossRef 更新元信息”（`library_refresh_metadata`，DOI 优先、标题回退，刷新作者/卷期页码/摘要/关键词等来源元数据）与危险色“删除记录”；右键不再打开右侧详情。
- **标签菜单**：左侧标签行改为与分组一致的悬停三点菜单，支持重命名（`library_rename_tag`）与删除标签，并复用内联重命名表单。
- **详情与选择交互**：仅左键单击行打开详情，右键/中键不打开；点击 Library 详情与交互控件之外的空白区域自动折叠详情；详情链接图标静止态为对应资源彩色，hover/focus 显示资源色背景与高亮色（与 PaperCard 一致）。
- **论文卡片与收藏页**：“发送到 Library”按钮改为 28×28 纯图标按钮；收藏页 PaperCard 与推荐页保持一致，移除笔记输入、保存笔记与复制 AI 解读提示词，仅保留收藏 PDF 工具行；小红花评分维持原方案（按评分显示对应数量整朵填充小红花，不改为单花花瓣填充）。
- **侧栏与设置交互**：侧栏折叠按钮重置原生按钮背景为透明；折叠侧栏导航/收起/更新图标选中与悬停仅高亮图标、不再显示圆形背景；设置页 AI 功能开关乐观更新并在失败时回滚，避免保存期间 checkbox 回跳。

## DP-039：元信息查询回退与托盘关闭

- 元信息查询参照 Zotero `Crossref REST` 翻译器使用 Crossref `/works`（DOI 与 `query.bibliographic` 检索）；移除默认占位 `mailto=research@example.org`（该保留示例域名会触发 CrossRef 429），保留动态代理与安全请求头。
- CrossRef 返回 429/5xx/超时或 404 未收录时自动回退 OpenAlex：`https://api.openalex.org/works/https://doi.org/<doi>` 与 `?search=<query>&per-page=1`，解析作者、期刊、发表日期、摘要倒排索引、关键词与卷期页码；两路都失败时保留原主查询的安全错误提示。
- Library 右键“从 CrossRef 更新元信息”、PDF 导入元信息解析、DOI 添加与 DOI 查询统一使用该回退查找链。

## DP-040：详情面板展开后无法折叠修复

- 修复详情面板标题、作者、摘要、链接区域在点击展开后折叠按钮消失的问题：`expandable()` 测量溢出时，展开状态保留此前测得的 `overflow` 状态与折叠按钮，仅在折叠状态重新测量 `scrollHeight > clientHeight`。
- 链接区域在未展开时始终应用 `is-collapsed` 限高以参与溢出测量，展开后移除限高并保留折叠按钮；再次点击可恢复 5 行/140px 限制与展开按钮状态。
- 新增 `tests/components/library-details-panel.test.ts` 覆盖四个区域展开→折叠闭环及收起后不再溢出时隐藏按钮。

## DP-041：Library 顶部工具栏简化与表头右键列菜单

- **顶部单行布局**：标题与统计内联，搜索框与 `+` 图标按钮合并到头部右侧；移除列表与回收站刷新按钮、旧“列”文字按钮及第二行 `.library-toolbar`。
- **`+` 添加菜单**：点击 `+` 展开浮层，提供“添加 PDF”和“导入 DOI”；添加 PDF 直接调用文件选择器；DOI 模式切换为输入浮层，Enter 或点击提交图标触发 `library.addByDoi`，期间显示旋转加载图标与“正在查询并下载…”状态并禁用输入/重复提交，完成后关闭浮层并 toast 提示结果。
- **表头右键列菜单**：表格 `<thead>` 右键使用 `ContextMenu` 展示列复选菜单（`menuitemcheckbox` + `aria-checked`）与“恢复默认”；点击项保持菜单打开便于连续切换，点击外部/Escape 关闭；`useLibraryColumns` 移除旧列菜单状态与文档监听，仅保留列显隐持久化/排序/列宽逻辑。
- **表格斑马纹**：表格行使用奇偶交替的轻微背景差（奇数 `var(--paper)`、偶数 `color-mix(in srgb, var(--surface-subtle) 45%, var(--paper))`），hover 与选中态保持原有覆盖色。
- **测试**：更新页面/CSS/单元测试覆盖 `+` 菜单、DOI 加载态与表头右键列切换/重置/关闭；`domain/icons.ts` 新增 `link` 图标供 DOI 菜单项使用。

## DP-044：分组/标签筛选标题与侧栏拖拽折叠

- **分组/标签标题**：`LibraryPage.vue` 的 `activeFilters` 仅保留搜索关键词 chip（带“清除”）；分组与标签筛选不再生成清除 chip，改由主区域标题显示当前选择（全部文献/分组名，并在同时选择标签时追加 `#标签名`），移除标题下的篇数统计行与搜索筛选条的结果计数；侧栏顶部 `Library` 标题右侧不再显示总数字。
- **侧栏拖拽折叠**：参照 PDF 缩略图侧栏交互，新增侧栏右边缘 resizer（`role="separator"`）与隐藏态边界 reveal 细线把手；拖拽连续调整宽度并持久化（可见宽度约 33–360px，仅 ≤32px 完全折叠），折叠后细线与左侧应用侧栏右边框重合、悬停高亮，向右拖拽时侧栏随指针连续展开，双击把手展开，双击 resizer 清除自定义宽度并恢复响应式默认宽度；拖拽期间全局 `html.library-sidebar-resizing` 设置列宽光标并禁止选中文本。
- **样式与文案**：`styles/library.css` 将三栏列宽变量化并新增隐藏态网格、resizer/reveal 样式，媒体查询仅覆盖宽度变量；`i18n/modules/library.ts` 增加侧栏调整/展开/提示文案。
- **测试**：更新页面测试验证仅查询显示清除 chip、分组/标签标题切换无清除 chip，以及拖拽调宽/持久化/折叠/reveal 展开/双击重置；更新 CSS 契约测试覆盖变量网格、隐藏态、resizer/reveal 与响应式变量。

## DP-045：PDF 元信息解析切换 pdf_oxide 与入库自动 CrossRef 刷新

- 后端 PDF 元信息与全文解析由 `pdf4rag`/`pdfium-render` 切换为纯 Rust `pdf_oxide`：`metadata.rs` 使用 `effective_metadata()` 合并 Info 与 XMP 字段，并从 Info 自定义项与 XMP 的自定义属性（`prism:doi`/`pdfx:doi`/`crossmark:DOI`/`dc:identifier` 等）提取 DOI，返回 `PdfFileMetadata.doi`；`resolve_pdf_metadata` 优先使用该 DOI 查询 Crossref，修复 Nature PDF（如 `s41586-026-11434-2.pdf`）无法解析元信息的问题。
- `fulltext.rs` 使用 `pdf_oxide` 将整份 PDF 转换为 Markdown 并把图片写入 `extracted_assets/`；`fulltext_service.rs` 的缓存解析器标识为 `pdf_oxide`/`0.3.82`（随依赖升级同步更新），旧缓存因解析器版本变化自动重建。
- 所有 Library 入库路径统一自动 CrossRef 刷新：`library_import_pdf`（含新增、追加附件、替换附件）、`library_add_by_doi` 与 `library_send_paper` 经注入式测试包装在入库成功后按论文 DOI/标题查询并调用 `refresh_library_paper_metadata` 更新全部数据库字段；查询失败仅忽略刷新、不阻断导入，且 `library_add_by_doi` 即使命中非 Library 采集论文也会用 CrossRef 覆盖其字段。
- 新增离线测试覆盖 XMP/Info 自定义 DOI 提取、PDF 提取 DOI 优先查询、PDF 导入/DOI 添加/发送到 Library 自动刷新全部字段与查询失败降级。

## DP-045 补充：来源字段、作者链接、参考文献与详情展示

- 根据 CrossRef/OpenAlex 实际返回字段，`LibraryPaperMetadata` 新增 `issn`、`publisher`、`article_type`、`language`、`published_online`、`published_print`、`author_links`（作者名 + ORCID/个人主页 URL）与 `references`（key/DOI/title/unstructured/author/journal/year/volume/issue/pages/url）；CrossRef 的 `ISSN/issn-type/publisher/type/language/reference`、作者 ORCID 与 `published-online`/`published-print` 均被解析，`page` 缺失时回退 `article-number`，查询接口 `select` 同步扩展且 OpenAlex 回退映射对应字段与 `referenced_works` 链接。CrossRef `reference` 实际不含 `article-title`，后端优先读取 `article-title` 并在缺失时从 `unstructured` 提取题目（支持 `et al.`、多作者 `&`/首字母缩写与机构作者格式；按 `journal-title` 或 `(year)` 截断期刊卷页部分）。
- 存储层扩展 `paper_sources.extra_json`（出版商/文献类型/语言/在线与印刷发表日期/作者链接/参考文献）并写入 `paper_sources.issn`；刷新时保留缺失字段的旧值，`LibraryPaperItem` 与前端类型返回上述全部字段。若来源未提供 ISSN/出版信息等则保留空值或旧值。
- `LibraryDetailsPanel.vue`：作者行按 `authorLinks` 渲染可点击外链；详细信息开关展开卷、期、页码、ISSN、出版商、文献类型、语言、在线/印刷发表日期、关键词与添加日期；参考文献无需打开详细信息即默认展示，每条前为从 `1.` 开始的顺序编号，仅显示题目与期刊，题目带 DOI/URL 时本身作为可点击跳转链接（不单独显示 DOI/链接文本），默认前三篇并支持“展开其余 N 篇/收起”；旧记录缺少 `title` 时前端从 `unstructured` 解析题目，无题目可解析的裸链接引用不展示；右侧详情面板左边界新增拖拽 resizer，260–640px 调宽并持久化 `dailypaper.libraryDetailsWidth`，双击恢复响应式默认宽度。
- 分组交互与列表分页：侧栏分组/标签移除三点按钮，改为右键 `ContextMenu`（分组右键“更换图标”/重命名/删除，标签右键重命名/删除）；分组支持选择彩色图标（`CollectionIconPicker` 网格点击保存，含原子/DNA/望远镜/试管等科研图标，初始文件夹图标；重命名保留图标）；分组保持单层，不支持嵌套或拖拽分组；Library 列表固定每页 50 篇且仅在列表总数超过 50 时显示分页栏（无每页数量选择器），旧 URL `pageSize` 参数被忽略并清理。
- 右键菜单文案改为“更新元信息”/“Update metadata”，toast 仍提示刷新结果。

## DP-047：Library 无 PDF 行右键手动下载

- `dailypaper-api/src/library.rs` 新增 `library_download_pdf` 与可注入 OA 查询的 `library_download_pdf_with_service_and_lookup`：只允许活跃 Library 成员且无任何附件时下载，成功后写入 `downloaded` 附件并返回 `LibraryPdfDownloadResponse`；复用 `auto_download_attachment` 的 OpenAlex/Unpaywall、来源固定 URL、论文缓存 URL 候选与最多 3 轮重试。`auto_download_attachment` 对空 DOI 与 `local:` 合成 DOI 跳过 OA 查询，避免把本地合成标识当作真实 DOI 请求。
- 前端 `types/api.ts`、`services/desktop.ts`、`services/library.ts` 增加 `LibraryPdfDownloadResponse` 与 `downloadLibraryPdfApi`；`stores/library.ts` 新增 `pdfDownloadingIds` 防重入集合与 `downloadPdf`（成功后按需重载当前页）；`LibraryPage.vue` 行右键菜单仅在无附件时显示“下载 PDF”，请求期间禁用并显示旋转加载图标，成功/失败均 toast；`i18n/modules/library.ts` 增加中英文文案。
- 测试：`dailypaper-api/tests/library.rs` 新增手动下载 3 轮重试、已存在附件拒绝与 `local:` 缓存 PDF 跳过 OA 查询测试；前端 store 测试覆盖防重入/重载/失败清理，页面测试覆盖无附件显示下载、有附件隐藏、成功调用与失败提示。

## DP-047 补充：Zotero 风格 PDF 来源发现与详情页来源选择

- **来源候选、排序与去重**：`dailypaper-pdf/src/sources.rs` 新增 `PdfSourceCandidate`、`collect_pdf_candidates`、`collect_auto_pdf_candidates`、`sort_pdf_candidates`、`canonical_source_key` 与 `dedupe_pdf_candidates`，来源覆盖 OpenAlex/Unpaywall 全部位置（`best_oa_location` + `locations`/`oa_locations`）、出版商固定 URL 规则、bioRxiv/medRxiv、arXiv、PMC/Europe PMC、ScienceDirect/Nature/Springer/Wiley/T&F/SAGE/IEEE/MDPI、正文链接、来源记录、缓存 PDF 与 DOI 落地页；`PaperPdfInfo` 增加 `journal` 与 `links` 供候选分类使用。排序键为“非预印本优先 → 直接 PDF 优先 → 发布版本优先 → 出版商/开放获取/缓存/其他 → 预印本 → 落地页”，保证同时存在预印本与期刊版本时优先下载期刊版本。`dedupe_pdf_candidates` 合并等价 URL 变体、同 PMC/PMID、出版商 PDF 与文章页、arXiv/bioRxiv 版本及冗余 DOI/落地页；`collect_pdf_candidates` 用于详情页来源列表时启用完整去重，`collect_auto_pdf_candidates` 保留去重后的可信落地页作为直接 PDF 失败后的回退。
- **OpenAlex/Unpaywall 合并**：`lookup.rs` 并发请求两服务并合并全部候选、按规范化键去重后统一选择最佳直接 PDF，记录实际胜出服务；任一服务返回出版商版本时不会被另一服务的预印本位置覆盖。
- **Zotero 风格落地页解析**：新增 `resolver.rs`（参照 Zotero 附件解析思路）跟随最多 10 次重定向、处理 `Content-Type: application/pdf` 与 `application/octet-stream` 的 `%PDF-` 嗅探、解析 HTML `citation_pdf_url`、延迟 ≤15 秒的 `meta http-equiv="refresh"`、Nature `data-track-action="download pdf"`、ScienceDirect `/pdfft?download=true`、PMC/arXiv/IEEE/HighWire/MDPI 等回退规则；`download.rs` 新增可携带安全 `Referer` 的 `download_pdf_with_policy_and_referrer`。`PdfService::new()` 默认开启页面发现，测试用 `new_with_policy()` 默认关闭以避免离线测试访问真实网络。
- **API 与下载策略**：`library.rs` 新增 `library_pdf_sources`（可注入 `library_pdf_sources_with_service_and_lookup`）返回按排序结果映射的 `LibraryPdfSource`；`library_download_pdf` 增加可选 `source_url`，指定来源时按规范化 URL 匹配候选并允许追加为新附件，不覆盖已有附件且不改写自动下载缓存；自动链路在直接候选失败后解析落地页并以 `Referer` 下载，最多 3 轮。
- **详情面板 UI**：`LibraryDetailsPanel.vue` 在附件区下方展示 `.library-pdf-sources` 单选列表（默认选中首个期刊版本并显示“默认优先”）、类型 badge、来源站点与手动刷新按钮，渲染前经 `dedupeLibraryPdfSources` 防御性去重；已有附件时提示“下载为新增附件，不覆盖已有 PDF”；支持加载中/空态/错误态与下载中禁用旋转态。`LibraryPage.vue` 监听 `selectedPaperId` 加载来源并传递 `pdfSources*`/`downloadingPdf`，下载所选来源后 toast 提示；`stores/library.ts` 新增 `pdfSourcesByPaper`/`pdfSourcesErrors`/`pdfSourcesLoadingIds`/`pdfSourcesLoadedIds`、`loadPdfSources(force)` 与 `invalidatePdfSources`（删除/彻底删除/元信息刷新后失效），`downloadPdf(paperId, sourceUrl)` 透传来源。
- **文档与测试**：`dailypaper-pdf` 单元与集成测试覆盖全部位置收集、URL/版本/PMC/PMID/出版商/DOI 落地页去重和期刊优先，`lookup.rs`/`lookup` 集成测试覆盖全部位置合并去重与期刊优先，`download.rs` 覆盖 `Referer`，`resolver.rs` 覆盖 `citation_pdf_url`/meta refresh/octet-stream/无 PDF 错误；`dailypaper-api/tests/library.rs` 覆盖来源去重排序、等价 URL 变体去重、指定来源追加附件、自动下载期刊优先与落地页 Referer 下载；前端 domain/组件/store/页面/CSS 测试覆盖去重键、等价来源折叠、来源列表渲染、默认选中、切换下载、加载/空/错误态与来源缓存。

## DP-047 补充：详情页分组/标签按需就地编辑

- `LibraryDetailsPanel.vue` 将分组/标签编辑从常驻长下拉与建议列表改为按需就地编辑：已有 chips 后显示 `.library-chip-add` `+`，点击后在对应 chip 列表内展开 `.library-relation-editor`，横向排列 `.library-relation-input` 与（存在未分配已有项时才渲染的）`.library-relation-select` `AppSelect`；分组输入回车创建，选择已有分组加入；标签输入支持逗号/分号/顿号/换行批量添加，选择已有标签直接加入；添加成功、再次点击 `+`、输入框 Escape 或切换论文都会关闭并清空草稿。
- 无已有项且未展开时不显示旧空态文案，无未分配候选项时不渲染下拉；`i18n/modules/library.ts` 新增中英文 `addCollection`/`selectCollection`/`newCollectionPlaceholder`/`addTag`/`selectTag`；`styles/library.css` 移除旧 `.library-details-add-collection`/`.library-tag-input`/`.library-tag-suggestions`/`.library-collection-select`，新增 chips 末尾 `+` 与就地编辑器样式。
- 测试：`tests/components/library-details-panel.test.ts` 覆盖分组/标签 `+` 展开、选择已有项、创建新项、无候选时不渲染下拉与收起；CSS 契约测试同步更新。行右键菜单的已有标签建议保持不变。

## DP-048：Library 附件与阅读 Agent 兼容

- **附件级索引**：每个 Library 附件以 `attachment:<attachmentId>` 作为独立 source 构建预解析索引（`<dataDir>/pdf-index/attachment:<attachmentId>/<pdfSha1>/`），与论文本地 PDF（`paper_id`）及被引论文缓存（`citation:<sha1>`）隔离；Library 导入 PDF、追加/替换附件、DOI 添加自动下载与复制已有本地 PDF 完成后均异步触发附件索引，重复打开复用已有索引。
- **附件上下文解析**：Agent 打开 Library 附件时优先使用显式 `attachmentId`（后端校验附件属于当前论文），切换论文会重置 PDF 侧栏上下文；同一论文切换附件时保留侧栏与历史，但更新当前附件索引/标注上下文；未显式指定附件时先尝试论文本地 PDF，再依次尝试该论文的 Library 附件，多附件不会互相覆盖索引或标注。
- **会话按论文隔离**：Agent 会话元数据同时记录 `paperId` 与创建时的 `attachmentId`，但历史域按 `paperId` 划分；同一论文下的多份 Library 附件共用同一套历史并可从当前 PDF 继续提问（运行请求携带当前 `attachmentId` 作为工具上下文），历史列表与搜索只显示当前论文；跨论文会话只读展示、显示论文不匹配提示并禁用 composer，后端 `AgentService::run` 同样拒绝跨论文续问。
- **标注兼容与生命周期**：`pdf_annotations` 经 `0011_agent.sql` 增加 `attachment_id`/`source`/`status`/`conversation_id`/`run_id`/`tool_call_id`；读取某篇论文的附件标注时，指定 `attachmentId` 返回该附件标注并同时保留 `attachment_id IS NULL` 的升级前论文级旧标注，不混入其它附件标注；不指定附件时返回论文全部未丢弃标注。旧标注默认 `source=user`、`status=confirmed`；Agent 标注初始 `source=agent`、`status=pending`，保留后为 `confirmed`、丢弃后为 `discarded` 且默认读取隐藏。后端创建/读取附件标注时校验附件归属与安全文件，Library 详情与附件打开路径保持兼容。
