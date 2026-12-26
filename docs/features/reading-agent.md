# PDF 阅读 Agent、预解析索引与 Agent UI Kit

阅读 Agent 是嵌入 PDF 阅读器的本地优先助手：它不要求模型每次重新解析整篇 PDF，而是先由 Rust 将文档解析为按页缓存的文本、图片、阅读顺序与几何索引，再让模型通过工具查询索引、请求前端页面快照并生成待确认标注。模型调用、密钥、工具循环、对话持久化与索引计算全部留在 Rust 后端；前端只负责渲染对话、传递当前阅读上下文、采集快照与响应工具动作。

## PDF 预解析索引

- **落盘位置**：`<dataDir>/pdf-index/<source>/<pdfSha1>/`。论文本地 PDF 使用 `paper_id` 作为 source；Library 附件使用 `attachment:<attachmentId>`；被引论文缓存使用 `citation:<sha1>`。同一 PDF 的索引按 SHA-1 隔离，PDF 内容变化会生成新缓存，解析器版本/配置变化也会触发重建。
- **文件结构**：`manifest.json` 保存 `schemaVersion`、解析器与版本、配置哈希、`sourceId`、`pdfSha1`、页数、页面尺寸与创建时间；`pages/page-0001.json` 保存每页索引；`markdown/page-0001.md` 保存逐页 Markdown；`images/<imageId>.png` 按内容哈希去重。目录先写入同父级 staging，再原子替换目标缓存；私有目录/文件由 `dailypaper-paths` 权限辅助保护。
- **逐页内容**：每个页面记录未旋转页面宽高、`rotation`、`visibleBox`、`mediaBox`、文字 span（文本、bbox、字体、字号、旋转）、图片引用（bbox、尺寸）和 `readingOrder` 元素 ID 列表；解析器按文字 span 与图片 bbox 的版面位置生成真实的图文交错顺序，`read_page` 按该顺序输出元素；图片可经缓存相对路径安全读取并按内容去重。
- **坐标契约 `page-v1`**：原点位于可见页面左上角，x 向右、y 向下，单位 PDF point。索引保存 PDF 未旋转页面尺寸与 rotation，前端传递当前页尺寸与旋转时不得把屏幕 CSS 像素直接当成 `page-v1`；后端负责将可见页坐标映射到 PDF user space，并为 Agent 标注计算 quads。
- **触发与去重**：PDF 下载成功后、打开本地 PDF/Library 附件时、Library 导入/自动下载/DOI 添加/复制附件后均异步触发索引。进行中的同 source 任务通过进程内 in-flight 表去重；`PdfService::ensure_index_for_paper`/`ensure_index_for_attachment` 在已有完整索引时直接复用，不重复 `pdf_oxide` 解析。PDF 写入与索引均在阻塞线程池执行，不阻塞 Tauri UI 线程。

## Agent 运行与工具

- **上下文**：`AgentRunRequest` 携带当前 `paperId`/`attachmentId`、0-based 当前页 `pageIndex`、页面尺寸、`rotation`、可见视口、选区（引文与 `page-v1` rect）、焦点元素，以及可选的前端页面快照（base64 + media type + 尺寸/区域）。Agent 只读取当前论文或附件对应的预解析索引；切换论文/附件时前端重置页上下文。
- **模型流式事件**：`dailypaper-ai::run_agent_stream` 基于 `rig` 输出 `run-start`、`step-start`、`text-*`、`reasoning-*`、`tool-input-*`、`tool-output-*`、`source-document`、`snapshot-request`、`finish`、`error` 事件；支持 `off`/`low`/`medium`/`high` 思考强度、图片输入与取消信号。Agent 运行默认最多 12 轮、总超时 300 秒，快照等待超时 25 秒。正常结束推送 `finish`（`finishReason=stop`），取消推送 `finish`（`finishReason=cancelled`），模型或运行错误推送 `error` 后收尾（不把错误伪装成正常 finish）。
- **工具**：
  - `read_page`：按 `readingOrder` 的图文交错顺序读取指定页的元素、Markdown 与图片。
  - `search_paper`：在当前论文的预解析索引中检索段落、术语或图表。
  - `get_figure`：读取指定页图片及其邻近图注/上下文。
  - `locate_region`：将 `page-v1` 区域映射到文字 span、图片与邻近块。
  - `get_references`：列出论文来源元信息中的参考文献（0-based 序号）。
  - `lookup_reference`：按序号、DOI、标题或检索词查询被引论文元信息与开放获取可用性。
  - `highlight_passage`：根据精确引文或元素 ID 由后端解析几何并创建 `pending` 标注；Agent 不自行提交 quads。
  - `focus_pdf`：请求前端滚动到指定页/区域并可选设置缩放。
  - `open_cited_paper`：打开被引论文，优先复用 Library 附件，否则在隔离的 `agent-citations/` 缓存下载并索引 PDF；不会写入 Library 或论文池。
  - `request_snapshot`：请求前端用 EmbedPDF 渲染指定页或 `page-v1` 裁剪区域的 PNG；前端经 `submit_agent_snapshot` 回传后，Agent 将图片作为视觉输入。
- **快照链路**：后端工具发出 `snapshot-request` -> 前端按请求页码/区域、统一 `page-v1` 坐标与 rotation 渲染 -> 前端提交 `{ requestId, pageIndex, mediaType, data, width, height, rect, reason }` -> 后端按会话保存到 artifacts 并作为图片输入发送给模型。快照采集失败会显示错误，不会把空数据提交为有效图片。
- **被引论文**：参考文献来自 `paper_sources.extra_json`；查询元信息使用 Crossref/OpenAlex（失败回退规则与 Library 一致），下载候选复用开源 PDF 候选链与直接/落地页策略。缓存位于 `<dataDir>/agent-citations/`（`citation.json` 与 `by-sha1/<sha1>.pdf`），索引 source 为 `citation:<sha1>`。

## JSONL 对话、artifacts 与搜索

- **权威存储**：每个会话对应 `<dataDir>/agent/conversations/<conversationId>.jsonl`，按行追加 `meta`、`message`、`compaction` 记录。消息保存完整的 `UIMessage` parts（文本、reasoning、工具输入/输出/错误、来源、文件引用），但写入前会剥离 base64 图片载荷；图片/快照改为保存到 `<dataDir>/agent/artifacts/<conversationId>/<sha1>.<ext>` 并在消息中引用 `artifactId`。
- **列表与重放**：加载会话时按 JSONL 顺序回放，合并最新 meta 与 compaction，计算消息数/预览/更新时间；重复消息与 compaction ID 去重。会话元数据记录所属 `paperId`/`attachmentId`，续问时要求论文与附件上下文都一致；前端加载跨论文或同论文不同附件的历史会话时仅只读展示，显示对应不匹配提示并禁用 composer，可点击“新建对话”回到当前论文/附件，后端 `AgentService::run` 同样拒绝跨论文或跨附件续问。
- **SQLite 镜像与跨对话搜索**：`agent_conversations`、`agent_message_index` 与 `agent_message_fts`（FTS5）由 JSONL 同步，索引文件数/时间与数据库计数不一致时从 JSONL 重建；搜索支持 FTS 与降级 LIKE，返回会话 ID、消息 ID、片段、角色与时间。JSONL 始终是完整历史的唯一权威来源，删除/重建索引不会丢失对话。
- **自动 compact**：消息数达到 24 且新增消息达到 16 时，将除最近 8 条外的更早历史生成确定性摘要追加为 `compaction` 记录（摘要最多保留 8000 字符）；模型上下文只使用最新 compaction 摘要 + 最近消息，原始 JSONL 消息不会删除，用户仍可查看完整历史并继续提问；同一会话后续 compact 会合并前次摘要并覆盖更新的 `upToIndex`。

## 待确认 Agent 标注

- `pdf_annotations` 新增 `attachment_id`、`source`（`user|agent`）、`status`（`pending|confirmed|discarded`）、`conversation_id`、`run_id`、`tool_call_id`；历史标注默认 `source=user`、`status=confirmed`、`attachment_id=NULL`。
- Agent 调用 `highlight_passage` 创建的标注初始为 `pending`，在 PDF 中与普通用户标注区分显示；用户可在 Agent 面板保留或丢弃单条/当前会话的 pending 标注，`resolve_agent_annotations(paperId, action, annotationIds?, conversationId?)` 仅更新属于该论文的 agent 标注并返回最新列表；保留/丢弃结果同时回写 JSONL 历史中对应 `highlight_passage` 工具输出的 `confirmed`/`discarded` 状态，并同步会话搜索索引，使历史会话与当前标注状态一致。
- 读取附件标注时按当前 `attachmentId` 精确匹配，同时保留 `attachment_id IS NULL` 的旧标注以兼容升级前数据；`discarded` 标注不会返回给阅读器。

## IPC 与 Agent UI Kit

- **Tauri 命令**：`start_agent_run`、`cancel_agent_run`、`submit_agent_snapshot`、`list_agent_conversations`、`get_agent_conversation`、`search_agent_conversations`、`resolve_agent_annotations`。`start_agent_run` 通过 Tauri `Channel<AgentStreamChunk>` 持续推送流式事件；正常/取消以 `finish` 收尾，运行错误推送 `error`，前端按事件闭环收尾。
- **多 package 内部库**：根项目启用 npm workspaces，`packages/agent-ui-core` 提供无 Vue/DOM/Tauri 依赖的 `UIMessage` 类型、chunk reducer、消息规范化与流式更新；`agent-ui-vue` 提供 `AgentConversation`、`AgentMessage`、`AgentToolPart`、`AgentComposer`、`AgentHistoryPanel`、`AgentSidebar` 组件与可覆盖 labels；`agent-ui-tools` 提供 10 个工具描述、图标/分类/输入输出摘要与审批元数据；`agent-ui-tauri` 提供基于 Tauri `Channel`/`invoke` 的 transport、取消、快照请求回传与命令名配置。
- **页面接入**：`AgentPanel.vue` 组合 UI Kit 组件，管理当前会话、新对话、历史抽屉、跨对话搜索与消息定位、当前页/选区上下文 chip、思考强度、发送/停止、流式文本/reasoning/工具卡片、页面快照采集与错误提示、pending 标注保留/丢弃、`focus-pdf` 与 `annotations-changed` 事件；`stores/agent.ts` 封装会话列表/加载/搜索/标注确认 API 状态，`services/agent.ts` 封装 7 个 typed IPC。PDF 阅读器通过工具栏 Agent 图标 `#pdf-agent-toggle` 打开/折叠右侧可调宽侧栏（`dailypaper.pdfAgentWidth`，默认 380px，300–640px，≤900px 覆盖式），`AgentPanel` 以 `paperId:attachmentId` 为 key 在切换论文/附件时重置上下文，并在主窗口与独立 PDF 窗口保持一致。

## 安全与本地优先

- 对话 JSONL、artifacts、PDF 索引与被引论文缓存都位于受保护的本机数据目录；不提交 Git，不写入日志/错误信息，不返回未掩码 API Key。
- 只有用户当前问题、当前所选页/选区上下文、必要的工具输出与用户请求的前端快照会发送到已配置的 AI provider；不自动上传整篇 PDF 或完整对话历史。
- 被引论文下载只经现有 URL 安全策略、动态代理与候选去重链；`agent-citations/` 不进入 Library、论文池或推荐快照。

## 验证点

- `dailypaper-pdf`：索引目录结构、缓存复用、按 PDF 哈希隔离、图片去重、文字/图片交错阅读顺序与 `page-v1` 几何映射测试。
- `dailypaper-storage`：Agent 会话 JSONL 索引/FTS 搜索、pending 标注生命周期、旧标注兼容与数据目录迁移（`agent/`、递归 `pdfs/library/`）。
- `dailypaper-agent`：JSONL 回放/compact、快照 hub、工具参数校验、多附件选择、同论文跨附件续问隔离、pending 标注确认状态回写 JSONL、未配置 provider/无 PDF 时不留下空会话、取消与流式 reducer 测试。
- `dailypaper-ai`：Agent 流式文本/reasoning/工具/图片输入与取消事件。
- `dailypaper-api`：7 个 Agent 命令的集成测试、会话读取/搜索、pending 标注保留/丢弃与旧附件标注兼容。
- 前端：`agent-ui-core`/`agent-ui-vue`/`agent-ui-tools`/`agent-ui-tauri` reducer、transport、工具摘要与 `AgentPanel` 页面交互测试；PDF 侧栏/快照/标注联动测试与全量类型检查、Vitest、CSS 契约、Vite 构建。
