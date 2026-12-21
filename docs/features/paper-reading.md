# 论文卡片、AI 解读与阅读工具

## 统一论文卡片

`frontend/src/components/paper/PaperCard.vue` 对所有论文（含候选/`poolOnly`）使用同一卡片结构：

1. 顶部元信息：期刊、在线发表日期；主题关键词 `tags`（最多 4 个）位于同一元信息行右侧（移动端换行），去掉“主题：”前缀并以低对比度展示；每个关键词是 `.entry-tag-btn` 可点击控件（`data-action="aggregate-keyword"`、`data-keyword`），点击跳转到论文池关键词聚合视图 `/daily?keyword=<词>`，悬停/聚焦显示“聚合关键词…的相关论文”上方 tooltip。
2. 标题：唯一的 DOI 入口（新窗口打开），悬停/键盘聚焦时显示轻微外链图标；不再显示独立 DOI 文本行、`.doi-link` 或 `.doi-stack`。
3. 推荐解释：`entry-fit`（偏好匹配百分比与理由）+ `.fit-dimensions` 多维标签（仅未评分且有信号时显示；逻辑见 [recommendations.md](recommendations.md)）。
4. 正文固定顺序：**摘要 → 方法 → 贡献**，缺失字段使用一致的占位文案，不计为不同卡片布局；摘要、方法要点与贡献要点保持现有完整多行展示、行数限制与“显示全部/收起”，不压缩为单行。
5. 字段操作：展开/收起、摘要翻译、AI 生成使用 `28px` 图标按钮（`data-tooltip` + `aria-label`，共享 tooltip 层在图标上方显示完整标题；不再使用原生 `title`），翻译/生成中显示旋转加载图标；图标不挤压正文宽度，并在 hover/focus 时按类型高亮图标本身（展开/收起为强调绿，翻译为青色，AI 生成为紫色）。
6. 底部 `.entry-actions`：左侧评分，右侧 `.entry-tools` 图标工具（PDF、资源链接、直达补充材料、收藏；移动端自动换行）；`favoriteTools` 为 true 且已收藏时在底部显示 `FavoriteTools`（收藏夹页使用）。

### 卡片图标与资源识别

- `frontend/src/domain/icons.ts` 提供本地内联 SVG（无运行时外链/CDN、无图标包依赖）：通用操作图标来自 Lucide（ISC）；品牌资源图标主体来自 Simple Icons（CC0，商标归各品牌所有）；Zenodo 使用 Academicons 方形 `ze` 标记（OFL-1.1，清晰可辨而非微小字标）、Kaggle 使用 Font Awesome Free 6 Brands 的 `k` 标记（CC BY 4.0）、PDF 使用 Material Design Icons 的 `file-pdf` 图标（Apache 2.0）；不同 viewBox 的图标按各自比例适配 `16px` 容器。
- 资源链接按 URL 域名、DOI 前缀（`10.5281/zenodo`、`10.6084/m9.figshare`、`10.17605/osf.io`、`10.5061/dryad`）、NCBI 路径规则（PubMed/PMC、GEO/SRA/BioProject 等）与原 `label`/URL 关键词依次识别：
  - 品牌图标：GitHub、GitLab、Gitee、Bitbucket、Hugging Face、Kaggle、Zenodo、Figshare、OSF、Mendeley、ORCID、arXiv、PubMed（GitHub 与 GitLab 使用不同图形；Zenodo `ze` 方形与 Kaggle `k` 在 `16px` 下仍清晰）。
  - 通用类型：代码仓库/软件包用 `code`，数据集/NCBI 数据资源用 `database`，文档与网站/其他外链用 `external-link`。
  - 无对应品牌/类型图标时使用单字徽标：附件/补充材料 `附`、Dryad 等无品牌图标的数据来源 `数`、无法识别链接 `链`。
- **资源图标 hover/focus 与 tooltip**：所有图标按钮不再使用原生 `title`，统一以 `data-tooltip` + `aria-label` 提供完整标题；`domain/tooltip.ts` 的全局委托 tooltip 以 `position: fixed` 显示在图标**上方**、按视口水平夹紧且 `pointer-events: none`，因此不会被鼠标指针遮挡或溢出屏幕。资源 tooltip 由“类型说明 · 完整链接标题/紧凑 URL”组成（如 `GitHub 代码仓库 · GitHub 主程序`，裸品牌名/空白标签回落到 URL，类型与标签相同不重复拼接），不会只显示图标名。图标自身 hover/focus 高亮按其类型着色（PDF 红色、GitHub 深色、GitLab 橙红、Gitee 红、Bitbucket 蓝、Hugging Face 琥珀、Kaggle 蓝、Zenodo 蓝、Figshare 灰蓝、OSF 蓝、Mendeley 红、ORCID 绿、arXiv 红、PubMed 蓝、Dryad/数据绿、补充材料紫、代码/外链蓝灰等），背景使用对应的浅色。
- **同类型重复链接分组**：共享同一图标/徽标的多个链接（例如多个 GitHub 链接、多个 Zenodo 链接）只显示一个图标，并在其右上角显示 `.resource-count-badge` 数量角标；单链接仍直接以链接图标打开。分组图标在鼠标悬停、键盘聚焦时在图标上方展示固定定位的 `.resource-panel` 面板，列出标题（类型 + 数量）、每个链接的名称与紧凑 URL（每条均为 `target="_blank" rel="noopener noreferrer"` 可点击链接）；鼠标可从图标移入面板不关闭，移出延迟关闭；点击分组图标可固定/收起面板（触屏与点击可用），点击外部、滚动、缩放、`Escape` 关闭（`Escape` 将焦点还给分组按钮）；键盘 `Tab` 从分组按钮进入面板链接，`aria-expanded`/`aria-controls` 标记状态。面板位置按按钮矩形计算并夹紧在视口内，不被卡片或屏幕边缘裁切。
- **PDF 图标**：本地 PDF 与远程开放获取 PDF 统一使用可辨识的专用 `file-pdf`（PDF 标记）图标并红色高亮（`icon-color-pdf`）：已有本地 PDF 点击打开本地查看器，仅远程开放获取 PDF 新窗口打开，tooltip 分别显示“打开本地 PDF”/“打开开放获取 PDF（新窗口）”；两者都没有时不显示 PDF 图标。收藏工具的下载/查找加载状态同样使用 PDF 红色高亮。
- 补充材料仅在有经核实的直达 `supplementaryUrl` 时显示 `附` 图标，`data-tooltip`/`aria-label` 为“打开补充材料（新窗口）”；不再在没有直达链接时回落到 DOI 页面重复入口（标题已经是 DOI 入口）。
- 所有资源/工具图标均有 `data-tooltip`/`aria-label`、键盘焦点样式与可见 hover/focus 图标高亮；收藏为星形图标（默认暖色，hover 琥珀高亮，空心/实心及 `aria-pressed` 表示状态）。

保留的交互细节：

- 摘要仅按需翻译：点击翻译图标才触发，加载中显示旋转图标；已有缓存直接切换，不重复调用。设置中关闭“摘要翻译”后不显示翻译图标，且即使已有 `abstractZh` 缓存也只展示英文原文。
- 方法与贡献仅在点击各自 Sparkles 图标（提示“AI 生成方法解读”/“AI 生成贡献解读”）时按需生成；已有内容直接展示为要点列表。关闭“AI 总结与解读”后不渲染方法/贡献两个解读区（含 AI 生成标记、生成图标与已生成解读内容）及收藏工具的复制提示词图标；原始字段与缓存保留，重新开启后恢复显示。
- 点击评分/收藏/打开 PDF 等操作不导致卡片重新排序或跳动；评分折叠与悬停/聚焦动画展开重选规则见 [recommendations.md](recommendations.md)。
- 1 档评分后卡片默认隐藏，偏好页可展开显示（隐藏数据仍保留）。

### 卡片视图 URL 状态

- 摘要/方法/贡献展开与中文译文切换会同步到 URL：`open=<paperId>.abstract|method|contribution`（逗号分隔、排序去重）与 `zh=<paperId>`（逗号分隔、排序去重）；参数解析/校验见 [frontend.md](../architecture/frontend.md#url-状态同步)。切换控件即时 `router.replace`，刷新/深链恢复展开字段与译文视图（译文仍需 `aiFeatures.translation` 开启且存在 `abstractZh`）。
- `open`/`zh` 仅在 `recommend`/`favorites`/`daily` 卡片路由生效；离开卡片路由（如设置/偏好）自动从 URL 清除，浏览器后退回到卡片路由时按 URL 恢复。无效 token、重复项与超长列表被忽略/规范化；左侧 `hidden=1` 全局隐藏显示状态与卡片视图共用同一套 URL 同步机制。

## AI 功能开关与界面裁剪

设置页 `#ai-feature-toggles` 提供三个独立开关（默认全开，保存在 `ai_features` JSON 设置中）：

- **摘要翻译**（`translation`）：论文卡片显示翻译按钮与译文；关闭时隐藏 `.abstract-actions` 的语言切换按钮，`stores/reading.ts` 的 `translateAbstract` 直接返回，`POST /api/translate` 在任何缓存/provider 检查前返回 400“摘要翻译已在设置中关闭”。
- **AI 总结与解读**（`insights`）：论文卡片显示方法/贡献解读区与生成按钮；关闭时整段不渲染，`generateInsight` 直接返回，`POST /api/interpret` 返回 400“AI 总结与解读已在设置中关闭”，不获取全文、不调用模型，已有生成缓存仅隐藏不删除。
- 关闭/开启后 `stores/content.ts` 的响应式 `aiFeatures` 立即生效；其他已打开标签页通过 bootstrap `signature` 中的功能开关在轮询/聚焦时同步。
- provider 配置区（`#ai-settings-form` 中的状态、列表与表单）保留在开关下方，供后续启用 AI 功能时配置。

## UI 与 API 开关映射

## 按需摘要翻译

- 前端：`stores/reading.ts` 的 `translateAbstract` 只在点击摘要翻译图标时触发（且仅在 `aiFeatures.translation` 开启时可用）；未配置 AI（`content.aiConfigured` 为 false，来自轻量 bootstrap/偏好/设置同步）时提示“请先配置 API Key”，记录 `pendingTranslationPaperId` 并跳转 `/settings`；保存 provider/API Key 后恢复待翻译摘要。
- 后端：`POST /api/translate` 接受 `paperId`、`field`（仅支持 `abstract`）：
  - 摘要源文本在采集入库或启动修复时已转为纯文本；翻译只发送清洗后的英文摘要，历史 `Paper.abstractZh` 中的残留 HTML/JATS 标签也会被幂等清除（不改变译文时间、模型等元数据）。
  - 已有 `abstractZh` 直接返回缓存（`cached: true`），不调用模型。
  - 无摘要返回 400；未配置活动 provider/API Key 返回 400。
  - 调用活动 provider 翻译英文摘要，成功后将译文、模型与时间写入 `Paper.abstractZh` / `translationModel` / `translatedAt`，返回 `cached: false` 与模型名。
  - 错误分类为安全消息（key、rate、connection、model 等），不暴露 provider 原始错误细节或 API Key。
- 翻译提示要求准确完整、保留专业术语英文原名、不总结不添加信息，只输出译文正文。
- Tauri 模式下 `services/translation.ts`、`services/settings.ts`、`services/aiproviders.ts` 与评分/收藏变更（`feedback.ts`/`favorites.ts` 的 `save_feedback`/`archive_feedback`/`restore_feedback_archive`/`delete_feedback_archive` 与 `set_favorite`/`save_favorite_note`）切换到 typed IPC：`translate_paper` 在 Tauri 后端校验功能开关、按 `paperId:abstract` 串行化、读取论文摘要源与已缓存译文（缓存命中返回 `cached: true` 及模型，空缓存模型回落到默认模型）、调用当前默认 provider 的 `rig` 任务并写入 `abstract_zh`/`translation_model`/`translated_at`；错误文案与 Python 兼容（功能关闭、论文不存在、无英文摘要、未配置 provider/Key、无权限等）。AI provider 增删改/默认切换/连接测试与功能开关同样通过 `desktop.ts` typed invoke，公开响应不包含明文 Key；`services/insights.ts` 的全文方法/贡献解读也在 Tauri 下切换到 `interpret_paper`（功能开关、按论文/字段串行、缓存命中、全文获取、模型生成与写缓存语义与 Python 对齐）；尚未迁移的推荐 AI 服务继续使用 `/api/*` 兼容路径。

## AI 方法与贡献解读

### 后端

- `POST /api/interpret` 接受 `paperId` 与 `field`（`method` 或 `contribution`）；其他字段返回 400。
- 通过论文加字段的 `asyncio.Lock` 防止重复并发生成；`store.get_insight_source` 只提供标题、已有生成内容与缓存元数据。
- 若 `Paper.method` / `Paper.contribution` 已有正文，直接返回缓存（`cached: true`），不覆盖已有内容、不调用模型。
- 未配置活动 provider/API Key 返回 400；未知论文返回 404。
- 需要生成时必须先通过 `fulltext.load_full_text` 取得论文全文（在 `asyncio.to_thread` 中执行，不阻塞事件循环）：
  - 优先读取已下载的本地 PDF，并用 guttersnipe 的 Python API（`guttersnipe.parse(..., plain=False, write_files=True, include_blocks=False, image_summary=False, workers=1)`）解析为带结构与图片引用的 Markdown；进程强制 `PDF_NO_LLM=1`，PDF 解析阶段不使用视觉 LLM，也不外发论文内容。
  - 解析产物持久化到 `<dataDir>/fulltext-cache/<paperId sha1 前 24 位>/`：`<pdf-stem>.md`、`extracted_assets/*.png` 与 `meta.json`（schema 版本、guttersnipe 版本、PDF 大小与 `mtime_ns`、Markdown 文件名/字符数、图片相对路径清单）；Markdown 内的图片引用保持相对路径。
  - `load_pdf_markdown` 命中有效缓存时直接读取 Markdown（不重复解析、不重写文件）；PDF 大小/修改时间变化、guttersnipe 版本或缓存 schema 变化、Markdown 缺失/过短或清单中的图片缺失/为空时重新解析。构建在缓存父目录的 staging 目录中完成，成功后原子替换目标目录；解析异常、`failures > 0` 或正文过短时不发布缓存。
  - 否则读取已缓存的开放获取 PDF 链接，或在需要时通过 OpenAlex/Unpaywall 查询并用 `pdfstore.ensure_download` 下载开放获取 PDF（成功后同步本地 PDF 状态）后走同一解析/缓存流程；PDF 来源失败或提取不到正文时，再尝试 Europe PMC 按 DOI 查询并读取 JATS `fullTextXML` 的 `<body>` 正文（该路径不写入本地 PDF Markdown 缓存）。
  - 所有来源都拿不到可用正文（下载失败、扫描版/空文本、解析失败等）时返回 400 安全错误，提示「无法获取论文全文，暂时无法生成方法与贡献解读」，不调用模型、不写入 AI 缓存，也不得回退到摘要生成。
- 成功后向 `generate_insight` 只传标题与全文。提示词分别约束：
  - **方法**：使用 3–6 个要点说明算法、模型/工具、数据集、实验设计或分析流程；不写结论与意义。
  - **贡献**：使用 2–5 个要点说明主要结论、关键发现、支持结论的证据与意义；不展开方法细节。
  - 两者均要求仅依据论文全文、不推测原文未说明的细节、专业术语保留英文原词（必要时括号简注中文）、不要硬译/猜测/自问自答/输出思考过程，每个要点单独一行以 `- ` 开头。
- 成功结果写入 `Paper.method` 或 `Paper.contribution`；`PaperInsight` 保存 `methodGeneratedAt` / `contributionGeneratedAt` / `insightModel`（同一论文共用 `insightModel`）。生成失败不写入空内容。成功响应包含可选 `localPdf`（全文流程触发的本地 PDF 结果，供前端立即更新）和 `source`（`local_pdf` / `open_access_pdf` / `europepmc_xml`）。
- 全文超出模型上下文长度时归类为安全错误，不会误报为模型名称问题；provider 原始错误细节不外泄。
- **Rust/Tauri 实现**：Rust 后端使用 `pdf4rag` 将本地 PDF 转为 Markdown（`FullTextService`），保留本段定义的本地优先、不发论文全文到视觉模型、缓存校验/原子替换、图片相对路径与全文不可得时拒绝生成等不变量；`interpret_paper` IPC 已接入。当前 Python 兼容后端仍使用 `guttersnipe`；`pdf4rag` 与真实论文全文的质量/兼容性仍需继续用真实样本验收。
- AI 生成的方法/贡献文本只作展示：`recommend.py` 对带生成时间戳的字段跳过特征提取与关键词匹配，生成过程不得改变推荐分数、特征数、提示或每日推荐快照顺序。
- 当前页论文响应（`/api/pool`、`/api/recommendations`、`/api/favorites/page`）暴露 `methodGeneratedAt`、`contributionGeneratedAt`、`insightModel`（以及可选 `supplementaryUrl`）；`GET /api/data` 仅返回轻量 bootstrap。

### 前端

- `stores/reading.ts` 维护 `generatingInsights`、`pendingInsight`：
  - 摘要不再是生成门槛；点击后直接请求，是否能生成由后端全文结果决定。
  - 仅在 `aiFeatures.insights` 开启时显示按钮/响应；未配置 AI 时提示并跳转设置页，保存 provider 后 `stores/settings.ts` 恢复 `pendingInsight` 并自动返回继续生成对应字段。
  - 成功后直接更新 `content` 中对应论文的 `method` / `contribution`、生成时间戳与模型；若响应带 `localPdf` 则同步本地 PDF 状态，原地显示，不重排卡片。
  - 全文获取失败用现有 toast 显示后端「无法获取论文全文」等安全错误；其他失败同样显示安全错误。
- `domain/insights.ts` 将 AI 输出的 `- `、编号或列表行整理为要点数组；`PaperCard.vue` 用 `<ul class="insight-points">` 渲染，保留长列表“显示全部/收起”，并显示“AI 生成 · 仅供参考”标记。
- `PaperCard.vue` 的 AI 提示文案为「根据论文全文生成，仅供参考」。
- 旧标签页同步：轻量 bootstrap 的 `signature` 包含 `aiConfigured`（以及评分/收藏/档案/偏好/每日快照等摘要变更），设置页保存 provider 也会同步 `content.setAiConfigured`，使已打开的页面在轮询或窗口聚焦时能感知其他标签页完成的 AI 配置；AI 配置变化后当前页按需加载数据，不再拉取全量状态。

## 补充材料链接

- 仅当论文有经核实的直达 `supplementaryUrl` 时，在卡片工具图标区显示 `附` 单字徽标（新标签页、`noopener noreferrer`，`title`/`aria-label` 为“补充材料”）。
- 不把 `https://doi.org/{doi}` 作为补充材料回落入口重复展示：无直达链接时隐藏入口，标题本身已打开 DOI/出版商页面；不拼接或伪造直达链接。
- `PaperInsight.supplementary_url` 缓存已核实 URL，页面级论文响应序列化为 `supplementaryUrl`；无缓存时不生成回落链接。
- 链接打开不触发列表重排或卡片跳动。

## 收藏夹、笔记与阅读工具

- 收藏切换、文件夹/笔记保存与 Markdown 导出保持既有行为；收藏数据存于 `Favorite`（paperId、folder、note、时间戳）。收藏夹页通过 `GET /api/favorites/page` 分页获取当前页条目、评分/推荐分数/本地 PDF 状态与总数/隐藏数；顶部提供 `#favorites-page-size`（10/20/50）与 `.pagination-bar` 翻页，导出按钮点击时才请求 `GET /api/favorites/export`（Tauri 下经 `services/favorites.ts` 切换到 `export_favorites_markdown` IPC）获取服务端生成的 Markdown。
- 收藏/笔记变更接口（Tauri 下经 `services/favorites.ts` 切换到 `set_favorite`/`save_favorite_note` IPC，存储层校验论文存在、默认“待精读”、笔记仅限已收藏与 10000 字符上限）只返回 `paperId` 与受影响 `favoriteRecord`（或 `favorite` 布尔值），前端更新缓存并调整收藏计数；在收藏夹页取消收藏后只重载当前页。PDF 查找/下载只返回链接、检查时间与 `localPdf`，不附带完整状态。
- PDF 查找（`POST /api/favorites/pdf`）按 DOI 查找开放获取链接，结果缓存到 `Paper.pdfUrl`/`oaUrl`/`pdfCheckedAt`；已有缓存不重复外查。
- 收藏后展开的 `FavoriteTools.vue` 不再重复 PDF 打开/远程 PDF 文本入口：主卡片 PDF 图标负责打开本地或远程 PDF；收藏工具仅在有远程 PDF 且无本地文件时显示下载图标（`download`），在没有可用 PDF 时显示查找/重新查找图标（`search`），复制提示词为 `copy` 图标，保存笔记为 `check` 图标并保留笔记输入框与明确 `aria-label`；AI 总结关闭时复制提示词图标同样隐藏。解读提示词复制保持既有模板与行为。
- 桌面收藏页在 Tauri 下直接改用 Rust `get_favorites_page` IPC（`fetchFavoritesPageApi` 不再读取 HTTP 兼容响应），由 storage 从同一 SQLite 读取收藏/评分/论文分页并处理 `showHidden`、隐藏计数与总数，再由 `PdfService::local_pdfs_state` 合并当前页 status=`ready` 且文件存在非空的 `localPdfs`；响应不携带 `recommendation` 以保留共享推荐状态，未显示推荐解释时不覆盖其他页面的推荐分数。论文池与每日推荐页在桌面下仍使用兼容 HTTP 页面响应时，会经 `list_favorites` IPC 叠加 Rust SQLite 全量收藏记录，确保收藏星标不因旧兼容响应回退。收藏切换成功后若收藏页已加载会在后台重新加载当前页（当前正在收藏页时等待完成），因此从其他页面收藏后再切到收藏页（KeepAlive 缓存）也能立即看到新条目，重开应用/数据库后收藏与下载状态保持；取消收藏、分页和隐藏评分筛选与 Python 兼容语义一致。缺失的 PDF 文件不会作为本地文件暴露。

## 桌面端外链与 PDF 多标签页

- 仅在 Tauri 桌面模式（`document.documentElement.dataset.shell === "desktop"`）启用：
  - `App.vue` 在捕获阶段监听左键 `click` 与中键 `auxclick`，命中 `a[href]` 且目标为 HTTP(S)、具有 `target="_blank"` 或跨源时阻止 WebView 默认跳转，经 `services/desktop.ts` 调用 `open_external_url` IPC 使用系统默认浏览器打开（DOI、远程开放获取 PDF、资源链接、资源分组面板、补充材料等 `<a>` 均覆盖；`blob:`/下载/站内相对链接不拦截）。后端 `ExternalUrl::parse` 只接受无凭据的 `http`/`https` 绝对 URL、拒绝控制字符与超长输入；`open` crate 以 detached 方式启动系统浏览器，失败显示安全 toast 文案；浏览器模式保持原链接行为。
  - 标题栏 `DesktopTitleBar.vue` 在品牌与窗口操作按钮之间渲染 Chrome 风格 PDF 标签栏：`ui.pdfTabIds` 记录已打开 PDF，`ui.openPdfViewer` 新增/复用标签并激活，点击标签切换 `ui.pdfViewerId`（标题优先 `shortTitle`，完整标题作 tooltip），标签关闭按钮调用 `ui.closePdfTab` 移除当前/非当前标签；关闭当前标签时优先切换到相邻标签，最后一个关闭后关闭覆盖层。多标签打开时标签宽度随数量自适应收缩（最小 64px，超出可横向滚动），静态选中标签仅文字高亮与字重变化、无背景色块或顶部色条，鼠标悬停/键盘聚焦标签时显示 `--surface-hover` 背景反馈；标题栏本身只保留应用图标，不显示 DailyPaper 或当前页面名称。
  - PDF 覆盖层在桌面下从标题栏下方、侧栏右侧开始，保留侧栏可操作；点击左侧侧栏会隐藏覆盖层但保留已打开 PDF 标签与已挂载的 `PdfViewer` 实例（用 `opacity: 0`/`visibility: hidden`/`z-index: -1`/禁用指针与 `inert` 隐藏而非卸载，避免子层 visibility 覆盖导致 PDF 残留覆盖页面），返回页面后可继续打开其他 PDF 形成多标签。阅读器左上返回按钮与 `Escape` 仅隐藏覆盖层（标签仍保留在标题栏，点击标签可重新打开），标签 X 才关闭标签；重新显示同一 PDF 标签时保留之前的页码、缩放、侧栏/标注选中与阅读位置，不重建 PDF 引擎/不重新读取 PDF，隐藏时清理 URL `pdf*` 参数，重新显示时写回 `pdf=<paperId>` 并由查看器恢复当前视图参数；切换标签加载对应本地 PDF/标注并同步 URL `pdf=<paperId>`。关闭最后一个标签才卸载查看器并回收 Blob URL。浏览器模式不渲染多标签栏。

## 论文池与列表展示

- 页签、页面标题与文档标题统一为“论文池”，按业务命名：页面 `PaperPoolPage.vue`、筛选控件 `components/pool/PoolControls.vue`、状态 `stores/pool.ts`、API 客户端 `services/pool.ts`；路由保留 `/daily/:date?` 与别名 `/pool/:date?`，DOM ID 保留 `#daily-view`、`#archive-pagination`、`#archive-page-size`、`#run-select`、`#journal-select`、`#sort-select`。
- `GET /api/pool` 是论文池唯一数据源，**完整展示全部论文**：不排除 `poolOnly` 论文、不隐藏 1 档（不感兴趣）论文，也不受全局 `showHidden` 影响。查询参数：`date`（按 `collectedDate` 采集日筛选，缺省为整个论文池）、`q`（引号短语 tokens）、`keyword`（规范化关键词聚合）、`journal`、`sort`、`page`、`pageSize`；响应返回当前页论文及当前页 ratings/scores/favorites/localPdfs、`dateOptions`（全部日期与各采集日计数，含仅含 `poolOnly` 的日期）、`journalOptions`（当前日期范围内的期刊计数）、`baseTotal`（当前日期范围总数）、`poolTotal`（全池总数）、`keyword`（规范展示名）、`runLine`、总数与总页数。旧 `/api/archive` 兼容路由与 `scope`/`eligibleTotal`/`hiddenScope`/`availability`/`runs`/`journals` 字段已移除。
- 排序：`published`（发表时间新→旧，默认）、`published_asc`（发表时间旧→新，空日期置后）、`collected`（采集时间新→旧）、`interest`（兴趣程度）、`curated`（收录顺序）、`journal`（期刊名称）；未知排序回落默认。按天口径、日期分组与排序统一由 `paper_pool.py` 提供，论文池页面与每日推荐候选/状态共用同一规则。
- 前端筛选项：`#run-select` 按天筛选（“全部日期（N）”与各采集日“YYYY-MM-DD（N）”选项，切换同步 `/daily/:date` 或 `/daily` 路由）、`#journal-select` 按期刊筛选（带计数）；`#sort-select` 默认“发表时间（新→旧）”并含旧→新与采集时间选项。列表顶部保留 `#archive-page-size`、`#archive-pagination`；切换筛选/排序/条数回到第 1 页，分页状态与竞态保护由共享 `usePagedRequest` 维护。
- 论文池 URL 状态：日期在路径 `/daily/:date?`，其余筛选 `q`、`keyword`、`journal`（非 `all`）、`sort`（非 `published`）、`page`（>1）、`pageSize`（非默认 10/20/50）在查询串；`PaperPoolPage.vue` 在挂载与路由变化时解析并调用 `pool.applyRouteState`，`PoolControls.vue` 只更新 store，页面再写回规范化 URL。刷新、直接打开深链与浏览器前进/后退恢复相同日期/筛选/排序/分页；日期切换保留搜索/期刊/排序/关键词，关键词清除保留日期，越界页码收敛到有效页，无效/重复参数被忽略或清理。搜索输入防抖后仅请求一次页面，URL 写回不会覆盖正在输入的值。
- 评分后论文池当前页顺序保持冻结、卡片原地更新：1 档论文不隐藏、不重排、不扣减分页/总数，只提示“已标记不感兴趣”；收藏夹与推荐页既有的 1 档隐藏行为保持不变。空状态区分“该日期没有论文”（查看全部日期）、“论文池还没有论文”和“没有匹配的论文”（重置搜索与筛选）。
- 旧 `/YYYY-MM-DD/` 链接仍重定向到 `/daily/YYYY-MM-DD`，日期切换同步路由与筛选状态。

### 关键词聚合

- 数据库以规范化 `Keyword`/`PaperKeyword` 表承载关键词聚合（见 [data.md](../architecture/data.md)）：`Paper.tags_json` 写入采集时及 `init_db` 启动回填时同步，规范化采用 NFKC + 小写 + 合并空白并去重，同时清理过期关联。
- `GET /api/keywords` 返回按论文数降序的 `{name, normalized, count}` 聚合列表；`GET /api/pool?keyword=<词>` 通过关联表筛选当前论文池，保持完整池语义（不排除 `poolOnly`/1 档），可与 `date`、`q`、`journal`、`sort`、`page`、`pageSize` 组合；响应新增 `keyword` 字段返回服务端规范展示名（未知关键词返回裁剪后的输入且匹配 0 篇）。关键词过长（>200）返回 400。
- 卡片关键词点击通过 `PaperCard.vue` 的 `openKeyword` 路由跳转到 `/daily?keyword=<词>`（清除日期参数以聚合全部日期）；`PaperPoolPage.vue` 监听 `route.fullPath` 将 `route.query.keyword` 与日期参数一起写入 `stores/pool.ts` 的 `applyRouteState`，不会重复请求。
- 论文池顶部 `PoolControls.vue` 在关键词激活时显示 `#keyword-filter`（“关键词聚合 #词 共 N 篇 清除”）；`data-action="clear-keyword"` 清除关键词并保留当前日期，结果行显示 `关键词聚合：#词`，搜索 token 以“搜索：”区分；切换日期/期刊/排序时保留关键词查询，日期同步写入 `/daily/:date?keyword=...`；重置筛选（空状态按钮）同时清除关键词并保留日期。触屏、键盘与 390px 布局均可用。

## 回到顶部按钮

- `App.vue` 在页面滚动超过 120px 且距页面底部 ≤160px 时，在视口右下角显示圆形 `.back-to-top` 按钮（40px 桌面，38px 移动端；`right: 24px` 桌面 / `16px` 移动端，`border-radius: 50%`，向上箭头 `arrow-up`），`data-action="back-to-top"`、`data-tooltip="回到顶部"`、`aria-label="回到顶部"`。
- 页面中部不显示；点击平滑滚动到顶部并立即隐藏（`prefers-reduced-motion: reduce` 时无动画直接跳转），滚动/缩放/路由变化通过 `requestAnimationFrame` 节流更新；PDF 查看器打开时隐藏，打印时隐藏；不新增组件、不改变页签/路由。

## 本地 PDF 查看器与标注

### PDF 引擎、清晰渲染与操作

- PDF 查找/下载：`pdf.py` 负责开放获取查询与安全 URL 校验；`pdfstore.py` 负责本地 PDF 文件名安全校验、下载验证（PDF 文件头）、元数据与按需内容读取。本地下载没有固定文件大小上限（删除原 30MB 限制），自动下载与手动下载共用同一链路；仍保留安全 URL、重定向次数、超时、Content-Type 与 `%PDF-` 文件头校验及临时文件原子替换。全文解读的 PDF 解析依赖 guttersnipe Python API（Windows 等平台由 `pypdfium2` 提供 PDFium）。
- `POST /api/favorites/pdf` 查找开放获取 PDF，若 `AppSetting` 开启自动下载则尽力下载本地文件，下载失败不使查询本身失败。
- `POST /api/papers/{paperId}/pdf/download` 下载/重试本地 PDF；`GET /api/papers/{paperId}/pdf` 与 `HEAD` 受控返回已校验本地 PDF；`GET/POST /api/pdf/settings` 读写自动下载开关。
- 前端阅读器位于 `App.vue` 覆盖层 `PdfViewer.vue`（`ui.pdfViewerId` 控制，不新增路由、不改变页签），通过 `defineAsyncComponent` + `<Suspense>` 懒加载；加载占位为 `#pdf-loader`。关闭后回到原列表，不因下载或打开 PDF 而重排或跳动；无本地 PDF 时仍回退到开放获取链接。
- PDF URL 视图状态：打开本地 PDF 后写入 `pdf=<paperId>`；页码（1 基）、缩放百分比、适合宽度、备注侧栏开合与选中标注分别同步 `pdfPage`、`pdfZoom`、`pdfFit=1`、`pdfNotes=0/1`、`pdfAnnotation`（覆盖层仍不新增路由）。刷新或深链时重新打开同一 PDF，文档就绪后一次性恢复页码/缩放或适合宽度，标注加载后恢复选中标注并跳转其页（标注不存在则移除 `pdfAnnotation`）；窄屏未指定 `pdfNotes` 时默认关闭侧栏并规范化为 `pdfNotes=0`。关闭（按钮或 `Escape`）清理全部 `pdf*` 参数并保留底层列表查询参数；无效 `pdf`/越界页码/缩放值被忽略并清理，PDF 纸面保持白底原色。
- 渲染/文本选择使用 `@embedpdf/engine` + `@embedpdf/vue` headless 插件（版本精确锁定，Apache-2.0；底层 PDFium WASM 运行在 Web Worker）：`stagePlugin`、`renderPlugin`/`RenderLayer`、`interactionPlugin`、`selectionPlugin`/`SelectionLayer`/`SelectionMenu`/`SelectionHandles` 与 `Scrollbar`。WASM、字体与 worker 均由 Vite 构建到本地静态资源，运行时零外部 CDN 请求；`Viewer` 在浏览器兼容模式以 `/api/papers/{id}/pdf` 字节打开 PDF，在 Tauri 下经 `read_local_pdf` IPC 获取 `ArrayBuffer` 并生成 Blob URL（工具栏与兼容 iframe 复用，切换/关闭时回收），原文件不被改写。
- 清晰渲染：`RenderLayer` 整页底图不超过 640 设备像素，超过后由 512 设备像素瓦片按可见区域覆盖并重绘，高倍缩放不拉伸底图；缩放以左上角（`zoomAlign: {x:'start', y:'start'}`）保持当前阅读位置，连续滚动、上一页/下一页、适应宽度与 100% 基准。横向/纵向 `Scrollbar` 可拖动，宽页面缩放后不丢失左列。
- 触摸仲裁使用 Stage 手势：单指平移/滚动、双指捏合缩放、轻点、长按选择单词（进入文本选择）；鼠标拖选文本；双击/三击选择词/行由 selection 插件处理。缩放/滚动后标注坐标随 `page.transform.toPixels` 实时重算。
- 顶部工具栏只保留图标按钮（`#pdf-close-btn`、`#pdf-prev-page`/`#pdf-next-page`、`#pdf-zoom-out`/`#pdf-zoom-in`、`#pdf-fit-width`、`#pdf-theme-toggle`、`#pdf-notes-toggle`、`#pdf-new-window`、`#pdf-download-link`），每个按钮用 `data-tooltip` + `aria-label` 提供操作名；页码状态 `#pdf-page-status` 为 `当前页 / 总页数`，缩放显示 `#pdf-zoom-level` 百分比。无原生 `title`，无冗余说明文字。

### 划线与备注

- 拖选文本后，`<SelectionMenu>` 在选区上方（上方空间不足时在下方）显示紧凑浮动工具条 `#pdf-selection-menu`：左侧画笔只显示一个当前色圆点 `#pdf-mark-color-trigger`（鼠标悬停展开色板；点击/Enter/触屏轻点切换 `#pdf-color-palette`），色板包含黄/绿/蓝/粉 4 个 `data-mark-color` 色块（tooltip `画笔颜色：黄` 等），选择色块只切换画笔颜色与当前选区预览、不创建标注；鼠标移出、选择颜色、点击外部或 Escape 收起（Escape 先收起色板，不关闭阅读器）。分隔线右侧为 4 个文字操作图标 `data-mark-action="highlight|underline|strikeout|note"`（高亮/下划线/删除线/添加备注），均有 `aria-label`/`data-tooltip`；无可见操作文字。选区高亮颜色实时跟随当前画笔色（overlay 内联 `--epdf-text-selection = withAlpha(markColor, 0.32)`）。选区在同一次拖选手势结束时缓存快照，点击文字动作时以缓存的选区 quads/quote 创建标注。
- 点击“高亮/下划线/删除线”文字动作创建对应 `kind` 标注（当前画笔颜色），清除选区、选中新标注并更新侧栏；`creating` 期间忽略重复点击；色板打开时选择色块不会写入标注。点击“添加备注”创建高亮标注后自动打开备注面板并聚焦对应该标注的 textarea。支持跨页选区：选区快照按页聚合 quads 并通过 `pages` 创建单个标注，quote 截断至 4000 字符；每页绘制该页的 quads。
- 标注绘制层为每页内的 `<svg class="pdf-mark-layer">`：高亮为四角 `polygon`（`fill-opacity: 0.42` 直接半透明着色，不使用 `mix-blend-mode`），下划线沿 quad 基线，删除线沿 quad 中线；数据坐标是 page-space 四角（每个 quad 8 个数），缩放/滚动/旋转时由 `page.transform.toPixels` 换算。标记本身 `pointer-events: none`，不影响在已有标记上继续选字；带备注的标注在最后一页选区右上方显示“注”徽标（`.pdf-mark-note-badge`，可点击/Enter 聚焦侧栏对应备注）。选中标注有更明显描边，侧栏卡片同步高亮；卡片页码对多页标注显示 `第 A–B 页` / `第 A、B 页`。
- 自定义滚动条：纵向/横向 `Scrollbar` 桌面与窄屏均不自动隐藏（`auto-hide=false`、`min-thumb-size=36`），`styles.css` 统一轨道 14px 与 `z-index: 8`；Stage 的紧凑断点（≤600px）使用 `padding: {top:12, right:20, bottom:12, left:12}`，避免滚动条覆盖页面。PDF 覆盖层打开时 `html` 加 `pdf-viewer-open` 锁定背景滚动并隐藏原生滚动条（不出现底层页面原生竖滚动条），关闭后恢复打开前的页面滚动位置；标注侧栏 `.pdf-notes-body` 仍可用滚轮/触摸滚动但隐藏原生滚动条，查看器只保留 PDF 内容区的内部自定义滚动条。
- 右侧 `标注` 面板（`#pdf-notes-panel`，桌面默认展开/可收起，≤900px 为右侧抽屉，初始关闭）：标题“标注”+数量徽标+关闭图标；空状态只显示“暂无标注”；加载/错误有 `#pdf-notes-loading`/`#pdf-notes-error` 与重试。每张卡片显示页码、类型色点与类型名、引用摘要、备注 textarea（占位“备注…”）和删除图标（`data-tooltip="删除标注"`/`aria-label`）。
- 备注交互：输入时 650ms 防抖保存，失焦立即保存（`PATCH`）；保存请求期间再次输入会排队，成功后保持草稿（不截掉用户刚输入的尾随空格，避免连续输入丢失空格）并显示“已保存”，失败显示“保存失败”并 toast；删除清除草稿与未触发定时器并更新标注/徽标计数。点击卡片按该页 quads 的 page-space 包围盒经 `stage.reveal` 平滑滚动并把对应标记居中并选中（跨页卡片定位首页，不改变缩放）；点击“注”徽标聚焦对应备注并定位当前页标记。笔记由 `stores/pdf.ts` 维护并在加载/创建/更新/删除后同步，切换论文或卸载时清理草稿并尽力刷新未保存修改。
- 标记颜色保存到 `localStorage`（`dailypaper.pdfMarkColor`，容错读写），默认黄色 `#ffd84d`；可选 `#7fd68a`、`#71b7ff`、`#ff8fb3`。后端也接受任意 `#rrggbb` 并规范为小写。
- 移动端选中文本后的高亮/下划线/删除线不会自动打开抽屉；添加备注会打开抽屉。390px 下工具栏为两行图标按钮，不横向溢出，页面按自动适应宽度渲染，可缩放/滚动。

### 标注数据模型、API 与校验

- 数据独立存于 SQLite `pdf_annotations`（`PdfAnnotation`，定义见 [data.md](../architecture/data.md)）；不修改 `LocalPdf` 文件或 PDF 内容。删除论文时由外键级联删除标注；备份/恢复/迁移随数据库自动包含标注。
- API（均在 `api.py`，业务校验与 CRUD 在 `annotations.py`）：

| 方法 | 路径 | 行为 |
| --- | --- | --- |
| GET | `/api/papers/{paper_id}/annotations` | 校验论文存在，按 `page_index` 升序（同页按创建时间、id）返回 `{ok, paperId, annotations}` |
| POST | `/api/papers/{paper_id}/annotations` | 校验论文和本地 PDF 存在；创建并返回 `{ok, annotation}` |
| PATCH | `/api/papers/{paper_id}/annotations/{annotation_id}` | 校验标注归属该论文；可部分更新 `note` 与/或 `color`，返回 `{ok, annotation}` |
| DELETE | `/api/papers/{paper_id}/annotations/{annotation_id}` | 校验归属后删除，返回 `{ok, annotationId}` |

- 输入校验（失败返回 400 安全文案；Pydantic 未知字段/类型错误返回 422；不泄露 traceback）：创建时需提供 `pages`（每页 `{pageIndex, quads}`）或旧字段 `pageIndex`+`quads`，同时提供时首页必须一致；`pageIndex` 非负整数且 ≤100000（拒绝 bool）；`pages` 非空、最多 100 页、页码不重复、每页 `quads` 非空，全部页 quads 总数最多 2000、每个 quad 8 个有限数字、范围 `0..1000000` 并保留四位小数，结果按 `pageIndex` 排序；`kind` ∈ `highlight`/`underline`/`strikeout`；`color` 匹配 `^#[0-9a-fA-F]{6}$` 并转小写；`quote` 去首尾空白且 ≤4000 字符；`prefix`/`suffix` ≤256 字符（不裁剪内部/边缘空白）；`note` 去首尾空白且 ≤10000 字符；未知字段拒绝。论文/标注不存在或标注属于其他论文返回 404；`PATCH/DELETE` 可对无本地 PDF 的旧标注清理，`GET` 仅要求论文存在。
- 标注响应字段：`id`、`paperId`、`pageIndex`（首页索引）、`kind`、`color`、`quads`（首页 `number[][]`，page-space 四角，顺序 upperLeft → upperRight → lowerRight → lowerLeft）、`pages`（`[{pageIndex, quads}]`，按页升序；旧单页数据自动派生为单页列表）、`quote`、`prefix`、`suffix`、`note`、`createdAt`、`updatedAt`。存储层 `quads_json` 单页保持旧数组格式，跨页保存版本化 `{"version":2,"pages":[...]}`，读取兼容两种格式。

### 全局 light/dark 主题、错误与降级

- 阅读器跟随全局 `stores/theme.ts`（主题偏好 `system`/`light`/`dark` 存 `localStorage.dailypaper.theme`，初始跟随 `prefers-color-scheme`，旧的 `dailypaper.pdfTheme` 自动迁移；根元素设置 `data-theme`）；`PdfViewer` 不再维护独立主题状态，点击 `#pdf-theme-toggle` 调用全局 `toggle()`，与顶部 `#theme-toggle` 同步并持久化。`styles.css` 通过 CSS 变量（`--pdf-*` 与 EmbedPDF 的 `--epdf-accent`、`--epdf-page-background`、`--epdf-page-shadow`、`--epdf-text-selection`、`--epdf-scrollbar-thumb` 等）驱动工具栏、侧栏、卡片、输入、选区、滚动条和阴影，深色值由 `:root[data-theme="dark"] .pdf-overlay` 覆盖；**PDF 纸面在两种主题下都保持白底原色**，不做默认反色/滤镜，保证论文图表颜色和高精度阅读保真。
- 加载/错误状态：`#pdf-engine-loading`、`#pdf-loading`；引擎启动失败（`Viewer #error`）自动显示浏览器原生 `iframe` 兼容查看器并报错/重试；PDF 读取失败（`DocumentGate #error`，如 404/非 PDF）显示 `#pdf-error`、重试与“兼容模式”按钮；加密/锁定 PDF（`#locked`）提示后“兼容模式”按钮真实切换为显示原生 `iframe` 与重试；重试会重建 Viewer（保留共享引擎）。`App.vue` 只在 `ui.pdfViewerId` 存在时渲染异步查看器与加载占位，关闭后释放内核。

## 功能 API

| 方法 | 路径 | 用途 |
| --- | --- | --- |
| GET/POST | `/api/ai/features` | 读取/部分更新 AI 功能开关（`translation`/`insights`/`recommendation`），拒绝未知字段 |
| POST | `/api/translate` | 按需翻译摘要并缓存；功能关闭时 400 且不调用模型 |
| POST | `/api/interpret` | 按需生成/缓存方法或贡献解读；功能关闭时 400 且不获取全文/调用模型 |
| GET | `/api/pool` | 服务端按天/期刊/搜索/关键词聚合筛选、排序、分页获取完整论文池与当前页状态 |
| GET | `/api/keywords` | 返回规范化关键词及其关联论文数（按数量降序） |
| POST | `/api/favorites` | 收藏/取消收藏，返回受影响记录 |
| POST | `/api/favorites/note` | 保存收藏笔记，返回受影响记录 |
| POST | `/api/favorites/pdf` | 查找开放获取 PDF 链接并可选自动下载，返回链接与本地 PDF 摘要 |
| GET | `/api/favorites/page` | 分页获取收藏夹条目与当前页状态 |
| GET | `/api/favorites/export` | 生成并返回收藏夹 Markdown |
| GET/POST | `/api/pdf/settings` | 读取/保存 PDF 自动下载设置 |
| POST | `/api/papers/{id}/pdf/download` | 下载/重试本地 PDF |
| GET/HEAD | `/api/papers/{id}/pdf` | 读取本地 PDF 文件 |
| GET/POST | `/api/papers/{id}/annotations` | 读取/创建本地 PDF 标注与备注（POST 需本地 PDF 就绪） |
| PATCH/DELETE | `/api/papers/{id}/annotations/{annotationId}` | 更新备注/颜色或删除标注（校验论文归属） |

## Rust AI 能力（迁移中）

- `frontend/src-tauri/crates/dailypaper-ai/` 通过 `rig` 调用用户配置的 OpenAI-compatible（Responses）、Anthropic 与 Gemini provider：`complete` 统一构建请求并按 provider 路由；`translate_abstract`、`generate_insight`、`analyze_recommendation_profile` 保留现有提示词、温度（0.1/0.1/0.2）、输入前置校验与安全错误分类（401/403→Key、上下文超限→Length、404/model→Model、429/rate/quota→Rate、超时/连接→Connection、其他→Unknown，绝不回显原始异常或 API Key）。`AiProviderConfig` 的 Debug 与序列化均不暴露 Key；离线 mock HTTP 验证 rig Responses 调用成功、401 与连接失败。storage crate 已提供 AI provider CRUD/legacy 迁移同步/脱敏、功能开关与译文/解读缓存 API；`translate_paper` 与 `interpret_paper` IPC 已接入 Tauri 前端设置/翻译/解读服务（解读使用 `FullTextService` 全文、按论文/字段锁、功能开关门控与缓存）。推荐偏好 AI 的 IPC 后续接入。

## Rust PDF 能力（迁移中）

- `frontend/src-tauri/crates/dailypaper-pdf/` 通过 `reqwest` 流式下载开放获取 PDF：仅允许安全 http(s) URL，最多 3 次重定向并在每次重定向校验目标 URL，12 秒超时，校验 Content-Type 与 `%PDF-` 文件头，无固定文件大小上限；写入目标同目录 `create_new` 临时文件后 `flush`/`sync_all` 并原子替换，失败清理临时文件且不破坏已有 PDF。
- `parse_pdf_to_markdown` 使用 `pdf4rag` 将本地 PDF 解析为 Markdown（可选 `plain`/`include_blocks`），默认 `num_workers=1` 在进程内使用内嵌 PDFium 解析、`llm=None` 与 `image_summary=false`（不调用视觉 LLM/不外发论文内容）；输出 Markdown、图片资产目录与页数。PDFium 内嵌库会增大桌面包体积，正式打包前需在目标 OS 验证。Rust 已实现 OpenAlex/Unpaywall 开放获取查找（404 非 OA、失败安全文案）、`PdfService` 每论文异步锁/幂等下载/收藏夹查找缓存与自动下载/本地 PDF 校验读取、storage `LocalPdf`/开放获取缓存与 `pdf_annotations` CRUD（旧单页与跨页格式兼容、校验），并通过 `dailypaper-api` 暴露 PDF 设置/下载/收藏夹查找/本地 PDF 字节与标注 IPC，前端 `pdf.ts`/`favorites.ts`/`PdfViewer.vue` 已在 Tauri 下切换。`FullTextService` 已实现本地/开放获取 PDF 的 `pdf4rag` 全文解析与 `fulltext-cache` 校验/原子缓存、Europe PMC JATS XML 正文回退，并经 `interpret_paper` 接入前端 `insights.ts`。

## 相关测试与验证

- `tests/test_keyword_aggregation.py`：规范化关键词回填与幂等、标签变更/NFKC/大小写/重复清理、`/api/keywords` 聚合计数、`/api/pool?keyword=` 组合筛选与未知/超长关键词。
- `tests/test_unified_paper_card.py`：schema/初始化、翻译缓存与按需调用。
- `tests/test_paper_insights.py`：全文来源选择、guttersnipe Markdown/图片缓存及其命中与失效、解析失败不落缓存、JATS 文本提取、全文不可得时拒绝生成且不调用模型、生成/缓存/错误、不同字段提示词、补充材料序列化、生成不改变推荐结果。
- `tests/test_pdf_download.py`：安全 URL/文件名/重定向、超过原 30MB 的 PDF 下载、本地状态与瘦身 PDF 响应。
- `tests/test_pdf_annotations.py`：标注创建/列表/更新备注与颜色/删除、单页旧格式与跨页 `pages` 往返（含乱序页码、quote/note 保留、刷新后 PATCH 保持 pages）、本地 PDF 前置要求、输入校验（kind/color/空或畸形 quads/负坐标/pageIndex/超长 note/quote/prefix/suffix/未知字段/空 pages/重复页码/101 页/2001 quads/pages 与旧字段不一致）、跨论文隔离、删除后不可重复删除、原 PDF 字节不变。
- `tests/test_ai_providers.py`：provider CRUD、默认 provider、密钥掩码、翻译与连接测试。
- `tests/test_ai_feature_toggles.py`：开关默认值/持久化/校验/bootstrap 签名，翻译与解读关闭时接口拒绝且不调用模型，缓存保留与重新开启恢复。
- - Rust `crates/dailypaper-storage/tests/favorites.rs`、`tests/papers.rs`：收藏创建/取消、默认文件夹、笔记裁剪与仅已收藏/长度校验、未知论文拒绝，以及论文/洞察字段映射、`collectedDate` 转换、关键词聚合计数与收藏夹 Markdown 导出。
- `tests/test_page_data.py`：页面级响应裁剪与分页、完整论文池（含 `poolOnly` 与 1 档）、按天/期刊/搜索、发表时间与其他排序、推荐候选来自池、收藏夹与偏好紧凑数据、导出与瘦身响应，以及已移除旧端点返回 404。
- 浏览器回归：卡片移除独立 DOI/重复 PDF/无直达补充材料回落、全部图标（含 Zenodo `ze`、Kaggle `k`、PDF `file-pdf`）在 16px 下正常渲染、完整标题 tooltip 在图标上方且不被指针遮挡、按类型图标高亮色、同类型双/三链接合并为计数角标并在悬停/点击/聚焦时显示可点击链接面板（保持移入、外部/Escape 关闭、键盘 Tab 链接）、关键词点击聚合 `/daily?keyword=` 与清除/日期/期刊/搜索组合、回到顶部在底部出现并可平滑回顶、摘要方法与贡献保持完整多行与展开、评分折叠/悬停动画展开/重选/取消、翻译/全文解读图标与错误提示、AI 开关切换后翻译图标/方法贡献区即时隐藏与恢复、论文池按天/期刊筛选与发表时间排序/分页及 1 档原地保留、收藏工具图标与 PDF 覆盖层关闭后不重排、内容签名同步、1280/390px 无溢出与 Console 无错误。
- PDF 阅读器浏览器回归：打开本地 PDF 不出现 iframe（主路径为 PDFium 瓦片图像），加载网络仅本机资源；底部原生竖滚动条不出现且覆盖层占满宽度，关闭后恢复原页面滚动位置；自定义纵向/横向滚动条可见、按 14px 轨道且可拖动，390px 下滚动条不覆盖页面；拖选文本显示图标工具条且选区高亮预览随所选颜色切换，高亮/下划线/删除线以选区颜色保存并渲染在正确坐标（高亮不使用 blend 模式）；跨页拖选创建单个标注，各页标记均渲染、列表显示页范围、备注徽标仅在最后一页且点击聚焦、刷新/重开 PDF 仍完整恢复；备注输入（含停顿后的尾随空格续写）自动保存、点击“注”徽标聚焦备注、删除同步 API/侧栏/页码徽标；“备注”动作创建高亮并聚焦侧栏；适应宽度/150% 缩放保留页首与左边缘、瓦片以 1:1 设备像素显示；锁定/读取失败时兼容模式 iframe 真实显示；主题切换（`#pdf-theme-toggle` 或顶部 `#theme-toggle`）时界面 token 更新且两者同步持久化、纸面保持 `rgb(255,255,255)`，再切回浅色；Escape 关闭后重开标注仍在；390px 布局两行图标工具栏、无横向溢出、触摸长按选词出现浮动工具条、点高亮新增标注且不强行弹出抽屉、抽屉可开合；Console 无错误。
