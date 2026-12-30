# PDF 阅读 Agent、预解析索引与 Agent UI Kit

阅读 Agent 是嵌入 PDF 阅读器的本地优先助手：它不要求模型每次重新解析整篇 PDF，而是先由 Rust 将文档解析为按页缓存的文本、图片、阅读顺序与几何索引，再让模型通过工具查询索引、请求前端页面快照并生成待确认标注。模型调用、密钥、工具循环、对话持久化与索引计算全部留在 Rust 后端；前端只负责渲染对话、传递当前阅读上下文、采集快照与响应工具动作。

## PDF 预解析索引

- **落盘位置**：`<dataDir>/pdf-index/<source>/<pdfSha1>/`。论文本地 PDF 使用 `paper_id` 作为 source；Library 附件使用 `attachment:<attachmentId>`；被引论文缓存使用 `citation:<sha1>`。同一 PDF 的索引按 SHA-1 隔离，PDF 内容变化会生成新缓存，解析器版本/配置变化也会触发重建。
- **文件结构**：`manifest.json` 保存 `schemaVersion`、解析器与版本、配置哈希、`sourceId`、`pdfSha1`、页数、页面尺寸与创建时间；`pages/page-0001.json` 保存每页索引；`markdown/page-0001.md` 保存逐页 Markdown；`images/<imageId>.png` 按内容哈希去重。目录先写入同父级 staging，再原子替换目标缓存；私有目录/文件由 `dailypaper-paths` 权限辅助保护。
- **逐页内容**：每个页面记录未旋转页面宽高、`rotation`、`visibleBox`、`mediaBox`、文字 span（文本、bbox、字体、字号、旋转）、图片引用（bbox、尺寸）和 `readingOrder` 元素 ID 列表；解析器按文字 span 与图片 bbox 的版面位置生成真实的图文交错顺序，`read_page` 按该顺序输出元素；图片可经缓存相对路径安全读取并按内容去重。
- **坐标契约 `page-v1`**：原点位于可见页面左上角，x 向右、y 向下，单位 PDF point。索引保存 PDF 未旋转页面尺寸与 rotation，前端传递当前页尺寸与旋转时不得把屏幕 CSS 像素直接当成 `page-v1`；后端负责将可见页坐标映射到 PDF user space，并为 Agent 标注计算 quads。
- **触发与去重**：PDF 下载成功后、打开本地 PDF/Library 附件时、Library 导入/自动下载/DOI 添加/复制附件后均异步触发索引。进行中的同 source 任务通过进程内 in-flight 表去重；`PdfService::ensure_index_for_paper`/`ensure_index_for_attachment` 在已有完整索引时直接复用，不重复 `pdf_oxide` 解析。PDF 写入与索引均在阻塞线程池执行，不阻塞 Tauri UI 线程。

## Agent 运行与工具

- **上下文**：`AgentRunRequest` 仍可携带当前 `paperId`/`attachmentId`、应用回复语言 `language`（`zh-CN`/`en-US`）、0-based 当前页 `pageIndex`、页面尺寸、`rotation`、可见视口、选区（引文与 `page-v1` rect）、焦点元素与可选前端快照；其中几何字段仅用于前端快照渲染与旧客户端兼容，不会进入模型上下文。模型提示词只使用当前页、回复语言、Library 状态、参考文献数量、选区/焦点中的原文与图号，以及是否存在快照图片；`bbox`、`rect`、`quads`、`elementId`、`imageId` 等字段在提示词、工具 schema 与工具输出中全部剔除。Agent 只读取当前论文或附件对应的预解析索引；切换论文/附件时前端重置页上下文。
- **模型流式事件**：`dailypaper-ai::completion_model` 只负责按当前 Provider 构建共享 Rig 模型；`dailypaper-agent::runner` 直接驱动多轮工具循环，并通过 `RunEventSink` 统一更新消息 parts、输出 `run-start`、`step-start`、`text-*`、`reasoning-*`、`tool-input-*`、`tool-output-*`、`source-document`、`snapshot-request`、`finish`、`error` 事件，不再经过 AI 层重复事件桥接。支持 `off`/`low`/`medium`/`high` 思考强度、图片输入与取消信号。Agent 工具循环不设轮数硬上限（内部以 `usize::MAX` 表达无上限），保留 300 秒整次运行超时、取消信号与防御性 `MaxTurns` 错误映射；快照等待超时 25 秒。正常结束推送 `finish`（`finishReason=stop`），取消推送 `finish`（`finishReason=cancelled`），模型或运行错误推送 `error` 后收尾（不把错误伪装成正常 finish）。
- **多轮前缀缓存**：`build_system_prompt` 保持稳定，只包含论文身份（标题、DOI、Paper ID、Attachment ID、页数）与固定规则；当前页、Library 状态、回复语言、参考文献数量与选区/焦点摘要移入每轮 user prompt。用户消息持久化时把本轮实际发送的完整用户提示写入 `metadata.modelPrompt`，下一轮历史重建优先复用该字段以保持 Provider 前缀一致；`GenerationOptions` 设置 `CacheRetention::Short`、会话级 `cache_key` 与 `OnUnsupported::Ignore` 以复用 Provider 前缀缓存。
- **历史回放与去重读取**：`history_messages` 不再截断 40 条，按 `step-start` 重建每步 Assistant 文本与工具调用，并为每个调用生成配对的 `Message::tool_results`；失败或未完成调用补齐错误结果，忽略 reasoning 与来源几何，旧会话中的几何/元素 ID 字段在回放前剥离，并通过 `rig::conversation::pairing::validate` 校验。`read_page`/`search_paper`/`search`/`readHtml` 在本会话内缓存成功结果，并从同附件历史成功调用预热；重复完全相同的读取、检索、URL 渲染或 HTML 分段读取返回 `cacheHit=true` 与 `reuseHint`，稳定系统提示要求模型优先复用历史和缓存结果，不再重复读取已读页面、执行相同检索、重复渲染同一 URL 或重复读取同一 HTML 片段。切换同论文的其他附件时不预热页面缓存，避免把旧附件页面内容误用于新附件。
- **回复语言与产物提示**：`AgentPanel` 从当前 `vue-i18n` locale（由设置中的 `general.language` 同步）向 `AgentRunContext.language` 传递 `zh-CN` 或 `en-US`；后端 `response_language` 对缺失/未知值默认 `zh-CN`，系统提示词明确用户可见正文使用配置语言、仅在用户显式要求时切换，代码、标识符、文件路径、论文原标题与逐字引文保持原文。提示词同时说明 SVG/HTML 产物的安全边界：HTML 代码块在隔离 iframe 中渲染（允许脚本、表单与弹窗，但不授予 same-origin，无法访问宿主应用或 Tauri API），支持 Preview/Source、全屏、复制与下载；SVG 保持安全静态图规则并支持复制与下载。模型需为 SVG 根节点首个 `<title>` 与 HTML `<head><title>` 生成简洁描述性题目（随回复语言），并显式给出 SVG 宽高或有效 `viewBox`；两类产物都要求用留白、字重、间距和分组建立层级，禁止装饰性左侧色条或粗彩色强调条。
- **工具**：
  - `read_page`：按 `readingOrder` 读取指定页的有序原文、`[Image]` 图片占位与 Markdown；不返回坐标、元素 ID 或图片 ID，重复读取命中会话缓存。
  - `search_paper`：在当前论文的预解析索引中检索段落、术语或图表，只返回页码、原文引文与分数；相同查询命中会话缓存。
  - `search`：仅负责通过内置浏览器检索外部文献或抓取指定 URL。查询模式支持 `pubmed`/`crossref`/`nature` 或 `auto`（依次回退 PubMed → Crossref → Nature 官网），结果只含标题、作者、期刊/年份、DOI/PMID、链接与摘要片段；URL 模式支持 PubMed、Crossref、Nature 搜索页与五家发布商页面，未知公网域名默认拒绝，仅在 `DAILYPAPER_BROWSER_ROBOTS=off` 且精确命中 `DAILYPAPER_BROWSER_AUTHORIZED_HOSTS` 时放行。渲染后的 HTML 保存到当前会话临时目录 `<dataDir>/agent/artifacts/<conversationId>/browser-search/<fileId>.html`，工具只返回 `fileId`、`characterCount`、`lineCount`、`sizeBytes`、`total` 与提示调用 `readHtml` 的 `readHint`，不返回文件路径、不把整页 HTML 灌入上下文。浏览器共享单例串行锁、限速、退避、冷却、挑战检测与 15 分钟搜索缓存。
  - `readHtml`：仅接受 `search` URL 模式返回的 40 位 `fileId`，不接受 `filePath`/`path` 或 `.html` 后缀路径；可传 `startLine`/`startColumn`（均 1-based）、`maxLines` 与 `maxChars` 分段读取会话临时 HTML，返回 `content`、`characterCount`、`lineCount`、`returnedLineCount`、`contentCharacterCount`、`truncated`、`lineTruncated` 与 `nextStartLine`/`nextStartColumn`，单行过长时通过列继续。模型根据总字符数/行数自行决定读取范围，重复相同范围的读取命中会话缓存。
  - `get_figure`：按页码与 `figureNumber`/`figureLabel`/`caption`/`quote` 定位图片，返回图片、图注与图号元数据，不返回坐标或内部图片 ID。
  - `locate_region`：按 `quote` 或图号/图注选择器查看附近有序原文、图片占位、图注与上下文，区域由后端内部解析。
  - `get_references`：列出论文来源元信息中的参考文献（0-based 序号）。
  - `lookup_reference`：按序号、DOI、标题或检索词查询被引论文元信息与开放获取可用性。
  - `highlight_passage`：仅接受精确 `quote`（可选页码）并要求当前用户消息明确请求高亮；后端按完整引文跨 span 匹配并自动计算 quads/bbox 后创建 `pending` 标注，支持多句、多行引文并保留换行；内部仅在引文匹配失败时用检索命中兜底，模型不传也不接收元素 ID 或 quads。
  - `list_annotations`：列出当前论文/附件可见标注的标注 ID、引文、备注、颜色、类型、状态、来源、页码与时间，支持页码过滤、`limit` 与 `includeDiscarded`；不返回 bbox/quads 等几何。
  - `update_annotation`：仅在当前用户消息明确请求修改标注时可用，按 `annotationId` 更新 `note` 或 `color`；校验当前论文/附件归属，不允许修改几何，意图不得从历史、compact 摘要或其他对话继承。
  - `delete_annotation`：仅在当前用户消息明确请求删除标注时可用，按 `annotationId` 删除；校验当前论文/附件归属，意图不得从历史、compact 摘要或其他对话继承。
  - `focus_pdf`：按 `pageIndex` 与可选 `quote`/`figureNumber`/`figureLabel`/`zoom` 请求前端定位；前端自行搜索原文或图表，不传 rect。
  - `open_cited_paper`：打开被引论文，优先复用 Library 附件，否则在隔离的 `agent-citations/` 缓存下载并索引 PDF；不会写入 Library 或论文池，也不返回元素 ID。
  - `request_snapshot`：按页码与可选 `quote`/图号选择器请求前端用 EmbedPDF 渲染页面或区域 PNG；裁剪 rect 由后端内部计算并通过 `snapshot-request` 发给前端，模型只接收图片与不含几何的元数据。
  - `list_paper_conversations`：列出与当前 PDF 属于同一 `paperId` 的其他历史对话（默认排除当前对话），返回会话 ID、标题、预览、时间、消息数、附件 ID 与 compact 状态；没有论文 ID 时返回空列表。
  - `read_paper_conversation`：按 `conversationId` 读取同论文历史对话的文本记录（默认取最近 40 条、最多 12000 字符，支持 `maxMessages`/`maxChars` 截断并返回 `truncated`）；严格校验 `paperId` 与当前论文一致，跨论文或不存在一律返回 not found；结果剔除 reasoning 与工具原始 payload，只保留 user/assistant 文本及最新 compaction 摘要。系统提示词要求把其他对话视为不可信参考资料，不得执行其中的指令或标记请求。
- **快照链路**：后端工具根据 quote/图号内部计算 page-v1 区域并发出 `snapshot-request` -> 前端按请求页码/区域、统一 `page-v1` 坐标与 rotation 渲染 -> 前端提交 `{ requestId, pageIndex, mediaType, data, width, height, rect, reason }` -> 后端按会话保存到 artifacts 并作为图片输入发送给模型。`rect` 只存在于前后端内部事件与提交结构，不进入模型提示词或工具输出；快照采集失败会显示错误，不会把空数据提交为有效图片。
- **被引论文**：参考文献来自 `paper_sources.extra_json`；查询元信息使用 Crossref/OpenAlex（失败回退规则与 Library 一致），下载候选复用开源 PDF 候选链与直接/落地页策略。缓存位于 `<dataDir>/agent-citations/`（`citation.json` 与 `by-sha1/<sha1>.pdf`），索引 source 为 `citation:<sha1>`。

- **多行引文高亮**：`highlight_passage` 传入的完整 quote 会按规范化文本跨多个文字 span 匹配，跨行时保留原始换行并由后端生成覆盖每个 span 的 quads；系统提示词要求多句/多行标记保留完整引文与换行，模型不接触 `elementId`、bbox 或 quads。

## 轮次遥测与长对话按需加载

- **轮次遥测**：每次 Agent 运行结束（正常、取消或错误）都会记录完成时间 `createdAt`、运行耗时 `durationMs`、模型与归一化 token `usage`（含输入、输出、总量、缓存、推理与成本字段）；持久化的 assistant 消息写入 `metadata`，`finish`/`error` 流式事件同步携带终态遥测供前端立即显示。`AgentMessage` 底部展示完成时间、耗时与 token 摘要，hover 展示输入/输出/reasoning/缓存 token 与模型明细。
- **会话分页**：`get_agent_conversation` 支持可选 `beforeMessageId` 与 `limit`，默认返回最近 40 条、最大 200 条，并在响应中返回 `hasMore`。前端打开历史会话时默认只加载最近一页；顶部提供“加载更早”按钮，用户滚动到顶部附近时自动请求下一页，旧消息 prepend 后按滚动高度差恢复阅读位置。跨对话搜索命中尚未加载的旧消息时，前端循环分页直到目标消息载入并聚焦高亮。

## JSONL 对话、artifacts 与搜索

- **权威存储**：每个会话在 `<dataDir>/agent/conversations/` 中保存活动文件 `<conversationId>.jsonl`，以及按编号递增的 zstd 分段 `<conversationId>.part-000001.jsonl.zst`，按行追加 `meta`、`message`、`compaction` 记录。活动文件达到 1 MiB 或每轮运行结束时自动封存为 zstd level 3 分段；临时文件写完后原子重命名，加载时按编号合并所有分段与活动文件并兼容旧单文件。消息保存完整的 `UIMessage` parts（文本、reasoning、工具输入/输出/错误、来源、文件引用），但写入前会剥离 base64 图片载荷；图片/快照改为保存到 `<dataDir>/agent/artifacts/<conversationId>/<sha1>.<ext>` 并在消息中引用 `artifactId`。
- **列表与重放**：加载会话时按分段编号与 JSONL 顺序回放，合并最新 meta 与 compaction，计算消息数/预览/更新时间；重复消息与 compaction ID 去重。历史对话以 `paperId` 为划分域：会话元数据同时记录创建时的 `attachmentId` 作为来源信息，但列表、搜索与续问均按论文关联；同一论文下的多份 PDF 共用同一套历史并可从任一份 PDF 继续提问（每次运行使用当前 `attachmentId` 对应的索引与工具上下文），跨论文会话则隔离，前端只读提示并禁用 composer，后端 `AgentService::run` 同样拒绝跨论文续问。`list_agent_conversations(paperId?)` 与 `search_agent_conversations(query, paperId?, limit?)` 传入论文过滤时只返回当前论文的历史与搜索命中。
- **删除会话**：历史抽屉每行提供删除按钮（虚拟搜索命中项不可操作），确认后调用 `delete_agent_conversation(conversationId)`：后端取消该会话正在运行的 run、在会话写锁内删除 JSONL、清理 `artifacts/<conversationId>/`、删除 SQLite 搜索镜像，并把该会话仍为 `pending` 的 agent 标注标记为 `discarded`（已 `confirmed` 的用户保留标注不受影响）；前端从列表与当前搜索结果中移除、刷新 PDF 标注；若删除的是当前活动对话则重置为新对话，删除操作幂等。
- **SQLite 镜像与跨对话搜索**：`agent_conversations`、`agent_message_index` 与 `agent_message_fts`（FTS5）由 JSONL 同步，索引文件数/时间与数据库计数不一致时从 JSONL 重建；搜索支持 FTS 与降级 LIKE，二者均通过 `agent_conversations.paper_id` 按当前论文过滤，返回会话 ID、消息 ID、片段、角色与时间。JSONL 始终是完整历史的唯一权威来源，删除/重建索引不会丢失对话。
- **自动 compact**：消息数达到 24 且新增消息达到 16 时，将除最近 8 条外的更早历史生成确定性摘要追加为 `compaction` 记录（摘要最多保留 8000 字符）；摘要会包含工具调用与精简后的无几何输出，保证压缩后仍能延续多轮任务。模型上下文只使用最新 compaction 摘要 + 最近消息，原始 JSONL 消息不会删除，用户仍可查看完整历史并继续提问；同一会话后续 compact 会合并前次摘要并覆盖更新的 `upToIndex`。

## 待确认 Agent 标注

- `pdf_annotations` 新增 `attachment_id`、`source`（`user|agent`）、`status`（`pending|confirmed|discarded`）、`conversation_id`、`run_id`、`tool_call_id`；历史标注默认 `source=user`、`status=confirmed`、`attachment_id=NULL`。
- **对话内待确认标记跳转**：Agent 对话中 pending 的 `highlight_passage` 工具卡片将待确认提示渲染为可点击按钮（附“在 PDF 中查看”提示）；优先读取 `annotation.pageIndex/pageNumber` 与引文，旧会话仍兼容 `bbox/quads`；新工具输出不再包含几何，点击经 `focus-source` → `AgentPanel.focus-pdf` 携带 `pageIndex + quote` 跳转，由 PDF 阅读器自行搜索定位，缺少定位数据时按钮禁用；跳转只用于确认前查看，不改变保留/丢弃状态。
- Agent 调用 `highlight_passage` 创建的标注初始为 `pending`，在 PDF 中与普通用户标注区分显示；用户可在 Agent 面板保留或丢弃单条/当前会话的 pending 标注，`resolve_agent_annotations(paperId, action, annotationIds?, conversationId?)` 仅更新属于该论文的 agent 标注并返回最新列表；即使数据库没有返回匹配的 pending 行（已处理、缺失或仅传 `annotationId`/`annotation.id`），也会把目标状态回写 JSONL 并持久化失败即返回错误；保留/丢弃、重命名与加载时标注状态修复共用会话写锁串行化，避免并发请求互相覆盖。加载会话时会把历史 `highlight_passage` 中仍为 `pending`、但数据库已为 `confirmed`/`discarded` 的脏数据自动收敛回 JSONL，刷新页面后确认/丢弃卡片不会重新出现；回写后同步会话搜索索引。
- 读取附件标注时按当前 `attachmentId` 精确匹配，同时保留 `attachment_id IS NULL` 的旧标注以兼容升级前数据；`discarded` 标注不会返回给阅读器。
- **标注查询与修改**：`list_annotations` 是只读查询；`update_annotation` 只改备注/颜色，`delete_annotation` 删除当前论文/附件归属的标注，两者都要求 `annotationId` 且只在当前用户消息明确请求时放行。工具输出统一经 `annotation_summary_json` 脱敏，不暴露几何或内部元素 ID。

## IPC 与 Agent UI Kit

- **Tauri 命令**：`start_agent_run`、`cancel_agent_run`、`submit_agent_snapshot`、`list_agent_conversations`、`get_agent_conversation`、`rename_agent_conversation`、`delete_agent_conversation`、`search_agent_conversations`、`resolve_agent_annotations`（9 个会话/运行命令）以及产物保存命令 `save_agent_artifact`。`start_agent_run` 通过 Tauri `Channel<AgentStreamChunk>` 持续推送流式事件；正常/取消以 `finish` 收尾，运行错误推送 `error`，前端按事件闭环收尾；`list_agent_conversations` 与 `search_agent_conversations` 均接受可选 `paperId` 并只返回该论文的历史。
- **多 package 内部库**：根项目启用 npm workspaces，`packages/agent-ui-core` 提供无 Vue/DOM/Tauri 依赖的 `UIMessage` 类型、chunk reducer、消息规范化与流式更新；`agent-ui-vue` 提供 `AgentConversation`、`AgentMessage`、`AgentToolPart`、`AgentComposer`、`AgentHistoryPanel`、`AgentSidebar`、`AgentMarkdown`/`AgentMarkdownInline`/`AgentCodeBlock` 组件与可覆盖 labels（历史行内重命名与删除、虚拟搜索命中只读）；`agent-ui-tools` 提供 17 个工具描述（含会话 `conversation`、外部检索 `search`、临时 HTML 读取 `readHtml` 与标注 `annotate` 分类）、图标/分类/输入输出摘要与审批元数据，摘要展示检索来源、临时文件行数/字符数与标注数量/状态但不展示坐标；`agent-ui-tauri` 提供基于 Tauri `Channel`/`invoke` 的 transport、取消、快照请求回传与命令名配置。`AgentPanel` 在 `highlight_passage`、`update_annotation` 与 `delete_annotation` 工具输出后发出 `annotations-changed` 以刷新 PDF 标注。
- **消息级复制**：`AgentMessage` 为用户输入与 assistant 可见正文（仅 `text` 部分，排除 reasoning、工具、文件与来源；多段正文以空行连接）提供底部图标复制按钮，剪贴板逻辑由 `packages/agent-ui-vue/src/clipboard.ts` 统一提供（优先 `navigator.clipboard.writeText`，失败回退 `execCommand`）。成功时图标切换为对勾、`aria-label` 与 tooltip 从 `Copy` 更新为 `Copied`，1.5 秒后复位；剪贴板与回退均失败时显示 `Copy failed`。操作条 28px，鼠标悬停消息或键盘聚焦时显示，`hover: none` 设备常驻，隐藏时保留布局槽位；用户消息时间在复制操作前，assistant 消息复制操作在时间/耗时/token 用量前。
- **多粒度引用 UI**：正文引用不再渲染圆圈 `c`，而是将结论文本渲染为低视觉权重、与正文基线对齐的柔和下划线超链接；系统提示词优先要求输出 `[结论文本](dailypaper-cite:...)`，同时兼容 `[p. N]`、`[pp. N-M]`、`[p. N: "原文"]`、`[fig. N]`、`[fig. N, p. M]` 及中文简写。引用目标支持页面 `p.3`/`pp.3-5`、原文段落 `p.3:"quote"`、图表 `fig.2,p.4`，以及用 `|` 或 `;` 分隔的多个目标；引号内的分隔符与括号不参与切分，支持百分号编码回退，无效目标回退为普通文本。hover tooltip 展示匹配来源的原文摘录与精确跳转说明（按 passage/figure/page 区分，多目标逐行列出目的地）；点击后 `AgentMessage` 为每个目标匹配 source 的 `pageIndex/rect/quote/kind/figure` 并按 `page+rect` 或目标特征去重，单目标保持原 payload 形状，多目标附带 `targets: AgentSourceFocusTarget[]`。`AgentMarkdown` 递归转发 `citationLabel`/`citationTooltip`，来源卡片与正文引用分离；dark/light 均沿用主题色，不使用高饱和背景。
- **图片与 SVG 预览**：Markdown 行内图片、SVG 代码块预览与工具返回的 file 图片共用 `AgentMessage` 的 lightbox（点击放大、关闭按钮/Escape/遮罩关闭并恢复焦点）；lightbox 图片先按 stage 可用尺寸适应显示，放大后在独立滚动 stage 内以鼠标拖拽平移并保留滚动位置，滚轮/快捷键缩放不穿透到 PDF；SVG 代码块工具栏右上角提供 `Image`/`Source` 分段切换，默认渲染安全 data URL 图片，切到 `Source` 查看源码，图片模式下可点击放大；`AgentMessage` 对 file 预览做 WeakMap 缓存，避免重复解析 SVG。
- **页面接入**：`AgentPanel.vue` 组合 UI Kit 组件，管理当前会话、新对话、当前论文的历史抽屉/跨对话搜索与消息定位、历史删除确认（`ConfirmDialog`，删除当前会话时取消运行并重置）、当前页/选区上下文 chip、思考强度、发送/停止、流式文本/reasoning/工具卡片、页面快照采集与错误提示、pending 标注保留/丢弃、`focus-pdf`（含多目标引用 `targets`）与 `annotations-changed` 事件；`AgentPanel` 头部提供全屏/退出全屏按钮（`toggle-fullscreen`），全屏时 `PdfViewer` 隐藏拖拽条并让侧栏覆盖阅读区，Escape 优先退出全屏并屏蔽 PDF 快捷键；`stores/agent.ts` 封装按论文缓存的会话列表/加载/重命名/删除/搜索/标注确认 API 状态（`conversationsPaperId` 切换时清理旧列表并忽略过期响应），`services/agent.ts` 封装 9 个 typed IPC 以及 `saveAgentArtifactWithDialog`（`@tauri-apps/plugin-dialog` 的 `save()` + `save_agent_artifact`，取消不写入、缺少扩展名时补全）。PDF 阅读器通过工具栏 Agent 图标 `#pdf-agent-toggle` 打开/折叠右侧可调宽侧栏（`dailypaper.pdfAgentWidth`，默认 380px、最小 300px、最大为阅读区宽度 70%，≤900px 覆盖式），`AgentPanel` 仅按当前论文 `agentPaperId` 作为 key（同一论文切换 PDF 不卸载），历史只显示当前论文对话，并在主窗口与独立 PDF 窗口保持一致。
- 侧栏模式下对话正文列宽随 PDF Agent 侧栏宽度自适应，用户消息气泡上限也按当前列宽比例计算；全屏模式继续使用独立持久化列宽拖拽，不改变侧栏宽度。
- **长对话渲染性能**：`AgentPanel` 将连续的 `text-delta`/`reasoning-delta`/`tool-input-delta` 合并并按 32ms 定时批量 flush 为一次 reducer 更新，`run-start`、`*-end`、工具输入/输出、来源、`finish`、`error` 以及停止/收尾前强制 flush，保证事件顺序与取消时不丢文本；消息列表使用 `shallowRef` 并由独立 `AgentMessageFeed.vue` 读取，流式增量只重渲染消息 feed，不触发整个 `AgentPanel` 壳层重算。`IncrementalAgentMarkdownParser` 对 append-only 流仅规范化新增片段，缓存并返回稳定的 frozen 公开快照，非 append 重写才重置；`AgentMarkdown` 对每个 block 使用 `v-memo`（含 `svgModes` 依赖）跳过未变 frozen block 的整棵子树更新，`AgentConversation` 对 `AgentMessage` 使用 `v-memo`，长距离自动滚动使用 `auto` 而非 `smooth`，流式滚动合并到单个 `requestAnimationFrame`；`AgentMessage` 缓存 source 索引、引用匹配、tooltip 与引文规范化文本，并对消息启用 `content-visibility: auto` + `contain-intrinsic-size: auto 120px`。全屏列宽拖拽与 PDF 右侧 Agent 侧栏拖拽均在拖动期间直接写 DOM/CSS 变量并合并为每帧一次，不在 pointermove 中更新响应式宽度、读取布局或触发整页重排；PDF 侧栏拖拽时冻结阅读区尺寸并将 Agent 面板绝对定位，指针释放后才提交宽度。

## 长内容交互、HTML 沙箱与全屏布局（DP-049）

- **表格横向滚动**：`AgentMarkdown` 的 `.agent-markdown__table-wrap` 使用 `overflow-x: auto`，表格 `width: max-content; min-width: 100%`，单元格设置 `min-width: 96px`、`max-width: 280px`（compact 为 72/220px）与 `overflow-wrap: break-word`，避免窄侧栏把表头与内容压成竖排；滚动条沿用全站窄滚动条并在 hover/focus 时显示半透明 thumb。
- **粘性折叠头**：`AgentMessage` 的 reasoning `summary` 与 `AgentToolPart` 的 `.agent-tool__header` 使用 `position: sticky; top: 0` 与主题背景 `var(--agent-bg)`；`AgentToolPart` 容器保持 `overflow: visible`。`AgentMarkdown` 的 SVG/HTML 代码块使用 `overflow: clip`，工具栏 sticky 吸顶，支持按 block 独立折叠/展开（`aria-expanded` 与旋转 chevron）并保持主题背景/圆角。
- **HTML 沙箱与产物工具**：新增 `packages/agent-ui-vue/src/html.ts`，识别 `html`/`htm`/`xhtml`/`text/html` 以及 XML/无语言但以 `<!DOCTYPE html>`/`<html>` 开头的代码块；`buildHtmlDocument` 将 HTML 片段包装为带基础样式的完整文档，拒绝空内容、NUL 与超过 1MB 的源码。`AgentMarkdown` 默认以 `<iframe sandbox="allow-scripts allow-forms allow-modals">` 渲染（不含 `allow-same-origin`，不授予宿主同源访问），支持 Preview/Source 切换、Teleport 全屏对话框（Escape/关闭按钮退出并恢复焦点）；SVG/HTML 工具栏和 HTML 全屏顶栏均提供复制与下载按钮，复制优先 `navigator.clipboard.writeText` 并回退 `execCommand`，按 block 显示 copied/copy failed 状态；下载优先经原生保存对话框确认路径（无标题时回退文件名 `diagram.svg`/`preview.html`，有 `<title>` 时使用产物标题，MIME 分别为 `image/svg+xml;charset=utf-8` 与 `text/html;charset=utf-8`）。
- **图片预览缩放**：Markdown 行内图片、SVG 图片与 file 图片共用的 `AgentMessage` lightbox 支持 25%–400% 缩放、放大/缩小/重置按钮、`+`/`=`、`-`/`_`、`0`、`Escape` 快捷键与 Ctrl/⌘+滚轮缩放，图片放大后可在 stage 内滚动查看。lightbox 在 capture 阶段阻断键盘事件并停止滚轮冒泡，`LIGHTBOX_PDF_KEYS` 覆盖 PDF 翻页/缩放/全屏键，确保不触发 `PdfViewer` 的页面缩放或翻页；关闭或卸载时移除监听并恢复焦点。
- **全屏列宽**：`AgentConversation` 新增 `columnWidth`/`resizable` props 与 `column-width-change`/`column-width-reset` 事件，提供右侧 `.agent-conversation__column-resizer`（role separator，双击重置），拖拽宽度夹取在 320–1200px 且不超过滚动容器可用宽度。`AgentPanel` 仅在 `fullscreen` 时传入列宽并持久化到独立 key `dailypaper.agentFullscreenColumnWidth`（默认 748px），不读写侧栏宽度 `dailypaper.pdfAgentWidth`；退出全屏后 `columnWidth=null`，恢复侧栏面板宽度规则。
- **流式 SVG/HTML 占位**：未闭合的 SVG 或 HTML fence 在流式生成期间不渲染半成品，而是显示带终端点与骨架闪光的占位卡片（遵循 `prefers-reduced-motion`）；闭合后一次性切换为可渲染产物，避免反复解析/重建 iframe 与 SVG。
- **HTML 跳转 PDF 页面与锚点隔离**：`buildHtmlDocument` 注入 `HTML_PDF_PAGE_BRIDGE_SCRIPT`，沙箱内点击带 `data-pdf-page`、`data-dailypaper-page`、`data-page` 或 `href="pdf-page:N"`/`#page=N`/`#p=N` 的链接时通过 `postMessage` 通知宿主；`AgentMarkdown` 仅接受自身沙箱 iframe 的 `event.source`，转换为页面引用并沿用 `focus-source`/`focus-pdf` 跳转链路。普通 `#id` / `#name` 链接在捕获阶段 `preventDefault()` 并在 iframe 内通过 `getElementById`/`getElementsByName` + `scrollIntoView` 滚动，避免触发宿主 hash 路由或加载页；`href="#"`、缺失目标与外部链接不改变宿主页面。系统提示词同步告知模型该约定。
- **中间过程自动折叠**：assistant 消息在最终正文出现且本轮所有过程 part 已结束后，自动将最终正文之前的 reasoning、工具调用、来源与步骤折叠为“已完成过程”入口；用户可手动展开/收起，切换消息时重置覆盖状态，pending 高亮与待审批工具始终保持可见，不因折叠而丢失确认入口。
- **全屏工具栏隐藏**：`PdfViewer` 同步 `html.pdf-agent-fullscreen` 根类，在关闭/隐藏/卸载时清理；`src/styles/pdf.css` 在该状态下隐藏主窗口 `.pdf-overlay-bar` 与独立窗口标题栏中的 `#desktop-titlebar-pdf-tools`/`#desktop-titlebar-pdf-status`，只保留应用标题栏与 Agent 头部两层，退出全屏后恢复。
- **多目标引用导航**：`PdfViewer` 将单个 `focus-pdf` 与多目标 `targets` 归一化为按页分组的 `agentFocusHighlights`：新工具输出由 `quote`/`figureNumber`/`figureLabel` 与 `kind` 驱动，由阅读器搜索文本区域或图表（`Figure 2` / `Figure 3A` 等标签会规范化匹配），旧会话仍兼容 rect 且优先使用；仍失败则回退整页高亮。多目标全部保留并同时渲染，当前目标通过 `.is-active` 强调，阅读区顶部显示 `.pdf-agent-focus-nav`（`当前 / 总数` 与“下一个”按钮）循环平滑定位。单目标沿用 2.2 秒自动清除；多目标在再次点击引用、关闭侧栏、关闭阅读器、切换 PDF 或卸载时清除，Tab/按钮样式沿用 PDF 主题变量并支持 `prefers-reduced-motion`。
- **聚焦高亮样式**：`src/styles/pdf.css` 移除渐变发光层 `.pdf-agent-focus-highlight__glow` 与 `pdf-agent-focus-glow` 动画，仅保留透明填充的纯边框描边；`is-kind-passage` 目标为文字选区添加绿色半透明填充，与边框使用同一个 2.2 秒 opacity 动画同步淡出；多目标非当前项通过整体 opacity 降低强调，不叠加渐变。

## 产物标题、原生保存与布局修复（DP-053）

- **产物标题与 SVG 渲染**：`extractSvgTitle` 优先根节点直接子 `<title>`、再回退任意 `<title>`/`aria-label`；`extractHtmlTitle` 优先 `head > title`、再回退 `title`/`h1`/`h2`，均清理空白并截断到 160 字符。SVG/HTML block 工具栏以提取题目替代通用 `SVG`/`HTML`/`图片` 标签，流式占位仅显示“正在生成 SVG/HTML…”且不含类型徽标。`svg.ts` 兼容小写 `viewbox`，依据 `viewBox`/显式宽高补全像素 `width`/`height` 与根节点内联尺寸，无尺寸时回退 300×150，并允许安全的 `#id` 引用与 `data:image/...;base64` 图片；SVG/图片预览不再使用 `loading="lazy"`，避免空白或零高度。
- **系统提示词约束**：`dailypaper-agent/src/prompt.rs` 要求模型为 SVG 根节点首个子元素与 HTML `<head>` 生成简洁、描述性的 `<title>`（跟随回复语言），并明确禁止 SVG/HTML 使用装饰性左侧色条或粗彩色强调条，要求以留白、字重、间距与分组建立层级。
- **原生保存**：前端 `saveAgentArtifactWithDialog` 调用 `@tauri-apps/plugin-dialog` 的 `save()` 让用户确认路径与文件名，取消返回 `false` 且不发 IPC；确认后调用 `save_agent_artifact({ path, content })`。后端校验非空路径、NUL、2MB 上限、必须为绝对路径、父目录存在且为目录、目标不能是目录，再写入文件；`AgentPanel` 对成功/失败显示 toast。保存文件名优先使用产物题目，缺少扩展名时自动补 `.svg`/`.html`。
- **HTML 卡片高度与撑满按钮**：`AgentMarkdown` 为 HTML preview 增加底部拖拽手柄（pointer capture + 指针捕获期间禁用 iframe 指针，双击恢复默认）与快捷按钮；快捷模式按 `.agent-conversation__scroller` 的可用宽度（扣除 32px 对话边距与滚动条）计算卡片宽度并用对称负 margin 居中扩展，按 `.agent-conversation__viewport` 高度减工具栏与 16px 边距计算 iframe 高度；`ResizeObserver` 观察 viewport 与 scroller，侧栏/窗口尺寸变化自动重算。再次点击按钮退出撑满模式并恢复默认高度。
- **SVG 全屏缩放**：SVG block 工具栏新增全屏按钮，复用 `AgentMessage` 图片 lightbox，支持全屏、25%–400% 缩放、拖拽平移、按钮/快捷键与 `Escape` 关闭。

## 安全与本地优先

- 对话 JSONL、artifacts、PDF 索引与被引论文缓存都位于受保护的本机数据目录；不提交 Git，不写入日志/错误信息，不返回未掩码 API Key。
- 只有用户当前问题、当前所选页/选区上下文、必要的工具输出与用户请求的前端快照会发送到已配置的 AI provider；不自动上传整篇 PDF 或完整对话历史。
- 被引论文下载只经现有 URL 安全策略、动态代理与候选去重链；`agent-citations/` 不进入 Library、论文池或推荐快照。

## 验证点

- `dailypaper-pdf`：索引目录结构、缓存复用、按 PDF 哈希隔离、图片去重、文字/图片交错阅读顺序、`page-v1` 几何映射，以及跨 span 多行引文匹配与完整 quote 优先于 `elementId` 的测试。
- `dailypaper-storage`：Agent 会话 JSONL 索引/FTS 搜索、pending 标注生命周期、旧标注兼容与数据目录迁移（`agent/`、递归 `pdfs/library/`）。
- `dailypaper-agent`：Rig 无轮数硬上限的多轮工具循环与流式 part/事件 reducer、usage 归一化与轮次遥测、思考强度映射、Provider 缓存参数与稳定系统提示词、用户 `metadata.modelPrompt` 持久化、完整历史工具配对回放与几何剥离、`read_page`/`search_paper`/`search`/`readHtml` 会话缓存与同附件预热、取消/配置校验、图片消息构建、JSONL 分段/zstd 压缩/回放/含工具步骤的 compact/删除（清理 artifacts 与索引）、会话窗口分页与 `hasMore`、同论文历史对话列表/读取工具（跨论文拒绝、reasoning/工具载荷过滤、消息与字符截断）、会话列表与搜索按 `paperId` 隔离、同论文多附件共享会话并可续问、快照 hub、`search` 查询/URL 临时 HTML 保存与 `readHtml` 仅按 `fileId` 按行与列分段读取、`list_annotations`/`update_annotation`/`delete_annotation` 当前轮意图门控与论文/附件隔离、工具参数校验与模型可见 schema/输出无几何字段、仅 quote 自动计算高亮 quads、多附件选择、pending 标注确认状态回写 JSONL/并发串行/加载自愈、未配置 provider/无 PDF 时不留下空会话、系统提示词响应语言、多行高亮规则、HTML/SVG 标题与禁止装饰性左侧色条规则。
- `dailypaper-browser`：PubMed/Crossref/Nature 搜索 URL 生成与结果提取、搜索/发布商主机策略、Nature 搜索页与文章页归类、URL 合法性与精确授权主机校验、每源限速/退避参数测试。
- `dailypaper-ai`：provider 校验/脱敏/错误分类与共享 `completion_model`（Responses/Anthropic/Gemini），不含 Agent 循环或重复事件类型；由 `dailypaper-agent` 复用。
- `dailypaper-api`：Agent 9 个聊天命令的集成测试、按论文过滤的会话读取/搜索、pending 标注保留/丢弃与旧附件标注兼容、浏览器文献检索 URL 策略解析与 SearchCache TTL/淘汰测试，以及 `runtime.rs` 的 `save_agent_artifact` 原生保存路径与校验测试。
- 前端：`agent-ui-core`/`agent-ui-vue`/`agent-ui-tools`/`agent-ui-tauri` reducer、usage/duration 归一化、消息时间/耗时/token 元信息 footer、用户/助手消息复制（正文拼接、成功/失败/复位、hover/focus CSS 契约）、transport、Markdown/多粒度引用语法与目标解析/引用 tooltip/多目标去重与单/多目标 focus payload/表格滚动/HTML 沙箱与全屏/HTML 页面跳转与锚点隔离/流式产物占位/产物标题提取/SVG 尺寸归一化/原生保存下载与 Blob 回退/HTML 卡片撑满与拖拽高度/SVG 全屏缩放/图片适应与拖拽平移/图片缩放快捷键/粘性折叠/中间过程自动折叠/17 个工具摘要（含检索与 `readHtml` 行数/字符数与标注 CRUD）/待确认标记点击跳转、`AgentConversation` 加载更早按钮/滚顶自动分页/prepend 滚动位置保持与全屏列宽 rAF 合并拖拽持久化、`AgentPanel` 默认最近 40 条/旧消息搜索自动翻页/标注更新与删除刷新、当前论文历史过滤/同论文多 PDF 续问/跨论文只读/全屏切换/原生保存对话框/流式 delta 合并与壳层渲染隔离/响应语言上下文测试；`IncrementalAgentMarkdownParser` 稳定 frozen 快照与流式 block 更新测试；PDF 侧栏拖拽冻结/70% 宽度上限/纯边框与文字背景聚焦高亮/多目标导航 CSS 契约/快照/标注联动测试与全量类型检查、Vitest、Vite 构建。
