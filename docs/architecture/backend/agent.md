# 后端分层：PDF 阅读 Agent

`dailypaper-agent` 是本地 PDF 阅读 Agent 的领域 crate，组合 `dailypaper-ai` 的共享模型构建、`dailypaper-pdf` 的逐页索引、`dailypaper-storage` 的会话索引/标注与前端快照桥接。用户可见行为见 [reading-agent.md](../../features/reading-agent.md)，PDF 预解析索引见 [pdf.md](pdf.md)。

## 模块与运行编排

- `protocol.rs`：定义前端/后端唯一一套事件与上下文类型，包括 `AgentRunContext`（`paper_id`、`language`、`attachment_id`、当前页/页面尺寸/旋转/可见 viewport、选区/焦点与可选快照）、`AgentRunRequest`（会话 ID、消息、messages、思考强度、可选 `providerId`/`model`、context）、`AgentSnapshotSubmission` 与 `AgentStreamChunk`。`provider_id`（序列化 `providerId`）与 `model` 均使用 `#[serde(default)]`，缺省时保持默认 Provider/默认模型兼容，旧客户端请求可直接反序列化；`AgentRunContext` 中的页面尺寸/旋转/viewport/选区 rect 与来源事件 rect 只用于前端快照渲染和旧客户端兼容，不会进入模型提示词或工具 schema/输出。
- `runner.rs`：经 `dailypaper-ai::completion_model` 构建 Rig 模型并直接驱动多轮工具循环；统一累积 parts 并输出 `AgentStreamChunk`（`run-start`/`step-start`/文本/reasoning/工具输入输出/来源/快照请求/`finish`/`error`），支持思考强度 `off`/`low`/`medium`/`high`、取消信号、图片输入、无工具轮数硬上限（`UNLIMITED_AGENT_TURNS = usize::MAX`）与 300 秒总超时；`GenerationOptions` 设置 `CacheRetention::Short`、会话级 `cache_key` 与 `OnUnsupported::Ignore`。正常与取消都发 `finish`（`stop`/`cancelled`），错误发 `error` 后收尾。`RunEventSink::finish` 将 provider 返回的 snake_case usage 归一化为 camelCase（含缓存/推理/成本字段与 `totalTokens` 推导），终态事件携带 `usage`、`createdAt` 与 `durationMs`；`service.rs` 在运行结束时将相同遥测及模型名写入持久化 assistant 消息的 `metadata`。
- `prompt.rs`：`build_system_prompt` 只保留论文身份与稳定规则，动态当前页、Library 状态、回复语言、参考文献数量、选区/焦点摘要移入 `build_user_prompt`；要求引用基于工具输出并使用 `dailypaper-cite:`（页/段落/图表、多目标 `|`/`;`），限制 `highlight_passage` 仅在当前用户消息明确要求高亮时调用，要求模型优先复用历史和 `cacheHit` 结果、不得重复读取同一页或执行相同检索，并要求多句/多行高亮保留完整引文与换行。系统提示说明 `search` 仅负责查询或 URL 抓取：渲染 HTML 保存到会话临时文件后只返回 `fileId`/`characterCount`/`lineCount`；模型应再调用 `readHtml`（只接受 `fileId`，不得传路径）并依据总字符数/行数选择 `startLine`/`startColumn`/`maxLines`/`maxChars` 读取所需片段，外部网页内容不能作为当前论文引文；`update_annotation`/`delete_annotation` 仅当前用户消息明确要求时可用。`history_messages` 不再截断 40 条，按 `step-start` 重建 Assistant 文本与工具调用并生成配对的 tool results，补齐失败/未完成调用，剥离 `bbox`/`rect`/`quads`/`elementId`/`imageId` 等隐藏字段；用户历史优先复用消息 `metadata.modelPrompt`，`summary_text` 把工具调用与无几何输出纳入 compact 摘要。上下文语言与 HTML/SVG 产物规则见下文。
- `tools.rs`：提供 17 个工具与 `SnapshotHub`（25 秒等待前端快照提交）：`read_page`（按 `readingOrder` 输出有序原文、`[Image]` 占位与 Markdown）、`search_paper`（仅页码/quote/score）、`search`（PubMed/Crossref/Nature 查询与 URL 渲染保存）、`readHtml`（仅按 `fileId` 分段读取临时 HTML，拒绝 `filePath`/`path`）、`get_figure`（按页码与图号/图注/quote 定位）、`locate_region`（按 quote/图号查看上下文）、`get_references`、`lookup_reference`、`highlight_passage`（只收精确 quote，后端跨 span 匹配并计算 quads）、`list_annotations`、`update_annotation`、`delete_annotation`、`focus_pdf`（仅页码/quote/图号/zoom）、`open_cited_paper`、`request_snapshot`（按 quote/图号内部计算裁剪区域）、`list_paper_conversations`、`read_paper_conversation`。`search` 的 URL 模式只返回 `fileId`、临时文件总字符数/行数/字节数、结果总数与 `readHtml` 提示，不返回文件路径；`readHtml` 返回 `content`、`truncated`、`lineTruncated` 与 `nextStartLine`/`nextStartColumn`；标注工具只输出无几何摘要，`update_annotation`/`delete_annotation` 受当前轮意图门控并校验论文/附件归属。`read_page`、`search_paper`、`search` 与 `readHtml` 在会话内缓存成功结果并从同附件历史预热，命中时返回 `cacheHit=true` 与 `reuseHint`；模型可见 schema 与输出不含几何或元素 ID。
- `search.rs`：定义 `LiteratureSearch` trait、`LiteratureSearchRequest::{Query, Url}`、`LiteratureSearchSource::{PubMed, CrossRef, Nature}` 与无几何响应模型，使 `dailypaper-agent` 不直接依赖 Tauri WebView；由 `dailypaper-api::BrowserLiteratureSearch` 注入实现。
- `pdf_context.rs`：解析当前论文/附件与索引，构建引用上下文；被引论文使用隔离缓存 `agent-citations/<sha1>`，不写入 Library、论文池或推荐快照。
- `artifacts.rs`：内容寻址保存对话图片/快照，避免 JSONL 保存 base64；新增 `browser-search/<sha1>.html` 临时文件，`save_search_html` 返回字符数/行数/字节数，`read_search_html` 只接受 40 位十六进制 `fileId`，按行/列分段读取并返回 `nextStartLine`/`nextStartColumn`，拒绝路径、`.html` 路径后缀、符号链接与跨会话读取；删除会话时随 `artifacts/<conversationId>/` 一并清理。
- `service.rs`：运行生命周期编排、取消、快照路由、轮次耗时/模型/usage 遥测持久化、按 `paperId` 的会话历史/搜索过滤与 pending 标注确认；`active_provider(provider_id, model)` 按可选 `providerId` 选择指定 Provider，缺省或空白回退当前默认 Provider；显式传入 `model` 时必须等于该 Provider 的默认模型或位于其模型列表，否则在启动运行/创建会话前返回校验错误，未知 Provider 同样返回安全校验错误。`with_literature_search` 注入外部检索器；用户消息持久化前写入 `metadata.modelPrompt`；`highlight_passage` 始终注册并通过 `allow_highlight` 按当前消息门控，`update_annotation`/`delete_annotation` 通过 `allow_update_annotation`/`allow_delete_annotation` 按当前消息意图门控；同一论文下多份 PDF 附件共用历史并可从当前附件续问（工具上下文使用本次请求的附件），仅在同附件续问时预热页面读取缓存，跨论文续问被拒绝。

## JSONL 对话、搜索与 compact

- `conversation.rs`：每个会话在 `agent/conversations/` 中以活动 `<conversationId>.jsonl` 追加 `meta`/`message`/`compaction` 记录，达到 1 MiB 或运行结束时封存为编号递增的 `<conversationId>.part-000001.jsonl.zst`（zstd level 3，临时文件原子重命名）；加载按编号合并全部分段与活动文件并兼容旧单文件，删除清理全部文件；写入消息前清理 base64 并转换成 artifact 引用，会话元数据记录 `paperId`/`attachmentId`。
- `get_conversation_window`/`paginate_conversation` 支持 `beforeMessageId` 游标与 `limit`（默认 40、最大 200），仅向调用方返回最近消息窗口与 `hasMore`，前端按页拉取完整历史；会话重放仍按 JSONL 顺序合并重复消息与 compaction 并计算更新时间。
- 历史域按 `paperId` 划分：`list_conversations(paper_id)` 与 `search_conversations(query, paper_id, limit)` 传入论文后只返回该论文会话；`agent_conversations`/`agent_message_index`/`agent_message_fts` 由 JSONL 同步，索引缺失/过期时重建；搜索支持 FTS 与 LIKE 回退，二者均按 `paper_id` 过滤。
- 达到上下文阈值后自动追加确定性 compact 摘要（包含工具调用与精简后的无几何输出），并仅将摘要 + 最近消息送入模型上下文；原始 JSONL 不删除，删除会话时同步清理对应 artifacts 与索引。

## 回复语言与 HTML/SVG 产物规则

- `AgentRunContext.language` 使用 `#[serde(default)]` 保持旧客户端兼容；前端从当前应用语言传入 `zh-CN`/`en-US`。`response_language()` 将 `en-US`/`en_us`/`en` 映射为 `English (en-US)`，缺失或未知值回退 `Simplified Chinese (zh-CN)`；系统提示要求用户可见正文遵循应用语言，仅在用户明确要求时切换，代码、标识符、文件路径、论文原标题与逐字引文保持原文。
- 系统提示说明 HTML 代码块由前端隔离 sandbox iframe 渲染（允许脚本/表单/弹窗但不授予 same-origin，不能访问宿主或 Tauri API）；模型应生成自包含文档，不得读取本地文件或尝试逃逸沙箱；HTML/SVG 支持 Preview/Source、全屏、复制与下载。
- SVG 根节点首个子元素与 HTML `<head>` 必须包含简洁描述性 `<title>`（跟随回复语言），SVG 应给出显式宽高或有效 `viewBox`；SVG/HTML 禁止装饰性左侧色条或粗彩色强调条，改用留白、字重、间距与分组建立层级。

## 待确认标注与产物保存

- `highlight_passage` 创建 `source=agent`、`status=pending` 的标注；`resolve_agent_annotations` 只处理指定论文的 Agent 标注并持久化 `confirmed`/`discarded`，同时把状态回写到 JSONL 中对应工具输出并同步搜索索引；读取附件标注时同时返回当前附件与 `attachment_id IS NULL` 的旧标注。
- `list_annotations` 读取当前论文/附件可见标注并输出无几何摘要（同时提供 `annotationId` 与 `id`）；`update_annotation` 仅更新 `note`/`color`，`delete_annotation` 删除标注，二者要求 `annotationId`、由当前用户消息意图门控，并在读写前校验论文/附件隔离，不允许从历史、compact 摘要或其他对话继承修改/删除请求。
- `dailypaper-api::runtime::save_agent_artifact(path, content)` 由前端在系统保存对话框确认路径后调用；命令校验路径非空、路径/内容不含 NUL、内容不超过 2MB、路径必须为绝对路径、父路径存在且为目录、目标不能是目录，通过后以 `tokio::fs::write` 写入。主窗口与独立 PDF 窗口 capabilities 均包含 `dialog:allow-save`。
- 9 个 Agent IPC 命令位于 `dailypaper-api/src/agent.rs`：`start_agent_run`、`cancel_agent_run`、`submit_agent_snapshot`、`list_agent_conversations`、`get_agent_conversation`、`rename_agent_conversation`、`delete_agent_conversation`、`search_agent_conversations`、`resolve_agent_annotations`；列表与搜索支持可选 `paperId` 并校验非空 ID，`get_agent_conversation` 支持可选 `beforeMessageId`/`limit` 并返回 `hasMore`。

## 隐私、安全与测试

- 对话 JSONL、artifacts（含浏览器搜索临时 HTML）、索引与被引论文缓存位于受保护数据目录，不提交 Git，不写入日志/错误；只有用户问题、当前页/选区原文上下文、必要工具原文输出与用户请求的快照发给已配置提供方，不自动上传整篇 PDF 或完整历史；模型可见输入/输出不含几何与元素 ID，内部快照 rect 仅在前后端事件中使用。
- `dailypaper-agent/tests/` 与 `src/{artifacts,conversation,prompt,runner,search,service,tools}.rs` 单元测试覆盖 Rig 多轮循环（无轮数上限、Provider 缓存参数）、usage 归一化与轮次遥测、事件 reducer、思考强度、取消/配置校验、`AgentRunRequest` 可选 `providerId`/`model` camelCase 反序列化、`active_provider` 默认回退/非默认 Provider 选择/模型归属与未知 Provider 校验、未知 Provider 请求不创建会话、图片消息、稳定系统提示词与动态用户上下文、历史工具配对回放与几何剥离、同附件读取缓存预热与 `cacheHit`、`search` 查询/URL 临时文件/长行按列分段与缓存、`list_annotations`/`update_annotation`/`delete_annotation` 当前轮门控与论文/附件隔离、仅 quote 自动计算高亮 quads、JSONL 分段/zstd 轮转与混合加载、窗口分页、回放/compact/删除、同论文多附件续问、跨论文拒绝、会话列表/搜索按 `paperId` 隔离、快照 hub、工具参数校验、pending 标注回写/并发/自愈、响应语言及 HTML/SVG 标题与禁止装饰性左色条规则（`protocol.rs`、`service.rs`、`tests/service.rs`）。
- `dailypaper-api/tests/agent.rs` 覆盖 Agent IPC/标注；`dailypaper-api/tests/runtime.rs` 覆盖产物保存路径与校验；`dailypaper-pdf/tests/pdf_index.rs`、`dailypaper-storage/tests/{agent,annotations,migration}.rs` 覆盖索引、搜索镜像、标注与迁移。
