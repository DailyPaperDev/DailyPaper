---
id: DP-048
title: PDF 阅读 Agent、预解析索引与 Agent UI Kit
status: done
priority: P0
area: ai
created: 2026-12-26
dependencies:
  - DP-024
  - DP-036
  - DP-045
  - DP-047
owner: dwpeng
branch: task/DP-048-pdf-reading-agent
claimed_at: 2026-12-26
---

# DP-048 PDF 阅读 Agent、预解析索引与 Agent UI Kit

## 目标

为 PDF 阅读器增加面向论文阅读的本地优先 Agent：提前按页解析并缓存 PDF 文本、图片、bbox 与阅读顺序；通过右侧可调宽侧栏与用户多轮对话；支持当前页/选区上下文、前端页面快照视觉输入、自动待确认标记、被引论文追问、工具调用、思考强度、历史对话、自动 compact 与跨对话搜索。模型调用、密钥、工具循环与对话持久化全部留在 Rust 后端，前端 Agent UI 以仓库内部多 package UI Kit 实现。

## 范围与实现

1. **PDF 预解析索引**：新增 `pdf-index` 缓存，按论文/附件与 PDF 哈希、解析器版本和配置哈希隔离；保存 `manifest.json`、逐页 JSON、Markdown 与按内容哈希去重的图片；记录页码、可见页尺寸、旋转、文字 span、图片 bbox 和阅读顺序；通过 staging 原子落盘并复用现有私有文件权限。PDF 入库、下载与打开路径异步触发索引。
2. **坐标与查询契约**：前端传递 `page-v1` 可见页坐标（原点左上、y 向下、point）；后端映射 PDF user space 并查询文本、图片、图注和邻近块。Agent 仅提交页码、元素 ID、引文或图片 ID，后端计算标注 quads。
3. **后端 Agent 与工具循环**：新增 `dailypaper-agent` crate 与 `dailypaper-api` Agent IPC；`dailypaper-agent` 持有 `rig` 多轮工具循环、流式增量与思考强度（off/low/medium/high），并通过 `dailypaper-ai` 的共享 `completion_model` 获取当前 Provider 模型。提供 `read_page`、`search_paper`、`get_figure`、`locate_region`、`get_references`、`lookup_reference`、`highlight_passage`、`focus_pdf`、`open_cited_paper`、`request_snapshot`、`list_paper_conversations`、`read_paper_conversation` 12 个工具；支持取消、超时、最大步数与事件流。被引论文复用 Library 附件或隔离的 `agent-citations` 缓存，不写入论文池。
4. **JSONL 对话与搜索**：对话与完整消息快照追加到 `<dataDir>/agent/conversations/<conversationId>.jsonl`；artifacts 保存快照与图片且 JSONL 不存 base64。历史对话永久保留并按 `paperId` 划分（同一论文多份 PDF 共享同一历史域，仅显示当前论文），支持新建、切换、续问、自动 compact（仅影响模型上下文，不删除原始消息）和按论文过滤的跨对话搜索（SQLite 可重建镜像 + FTS，点击定位消息）。
5. **待确认 Agent 标注**：迁移 `pdf_annotations` 增加 `attachment_id`、`source`、`status`、`conversation_id`、`run_id`、`tool_call_id`；Agent 自动标记为 pending，PDF 与 Agent 面板支持单条/全部保留或丢弃，已有标注默认 user/confirmed。
6. **Agent UI Kit**：根项目启用 npm workspaces，新增私有包 `packages/agent-ui-core`、`packages/agent-ui-vue`、`packages/agent-ui-tools`、`packages/agent-ui-tauri`；核心 reducer/协议不依赖 Vue/DOM，Vue 包不依赖 Tauri/i18n/模型 provider，参考 Vercel AI `UIMessage.parts` 与 chunk 事件模型实现可复用对话、工具、思考、审批与历史 UI。
7. **PDF 侧栏集成**：`PdfViewer` 右侧增加可调宽、可折叠 Agent 面板，工具栏新增 Agent 图标，宽度持久化（`dailypaper.pdfAgentWidth`，默认 380px，300–640px），窄屏覆盖式，主窗口与独立 PDF 窗口均支持；传递当前页/视口/选区/焦点上下文，使用 EmbedPDF 前端快照作为视觉输入并支持按需快照请求；待确认标注在 PDF 中区别显示并确认；正文引用显示为基线对齐的柔和下划线超链接，支持原文 tooltip 与页/段落/图表及多目标跳转（多目标与 PDF 导航实现见 DP-049）。UI 默认简洁，仅按需展开来源、详情与工具轨迹，支持思考强度、历史会话、搜索与加入 Library。侧栏支持全屏/退出全屏，对话图片支持点击放大，SVG 代码块支持 `Image`/`Source` 切换；针对长对话采用流式 delta 合并、增量 Markdown 解析缓存与消息/块级 memo，避免内容过长时页面卡死。

## 验收标准

- 打开/下载/导入 PDF 后可在缓存目录看到按页索引；重复打开不重复解析；Library 多附件以附件维度隔离索引。
- 在 PDF 侧栏可新建/切换/续问当前论文对话，发送当前页问题或选区问题；同一论文多份 PDF 共享历史并可从任一附件继续，历史列表与搜索只显示当前论文；模型可读取索引、请求页面快照、搜索论文、查看图表/引用并流式返回文本、reasoning 与工具状态，回答中的引用可 hover 查看原文并点击跳转到对应 PDF 位置。
- Agent 自动 highlight 以 pending 状态显示，用户可保留或丢弃；确认后的标注与现有用户标注共存。
- 历史 JSONL 完整保留且可跨对话搜索定位；长对话 compact 后保留最近消息并继续对话；思考强度可配置并安全降级。
- 现有 PDF 阅读、标注、Library、论文池行为不回归；前端与 Rust 测试、类型检查和构建通过。

## 计划修改的共享文件

- `package.json`, `package-lock.json`, `tsconfig.json`, `vite.config.ts`, `vitest.config.ts`
- `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, `src-tauri/src/lib.rs`
- `src-tauri/crates/dailypaper-api/src/lib.rs`
- `src-tauri/crates/dailypaper-ai/src/lib.rs`, `src-tauri/crates/dailypaper-pdf/src/lib.rs`, `src-tauri/crates/dailypaper-storage/src/lib.rs` 与 migrations
- `src/types/api.ts`, `src/services/desktop.ts`, `src/stores/ui.ts`, `src/stores/pdf.ts`
- `src/components/paper/PdfViewer.vue`, `src/components/paper/PdfToolbarControls.vue`, `src/styles/pdf.css`
- `README.md`, `AGENTS.md`, `docs/README.md` 与相关架构/功能/验证文档

## 实现结果

- **后端**：新增 `dailypaper-pdf/src/index.rs` 逐页预解析索引（`manifest.json`/逐页 JSON/Markdown/内容寻址图片，按 source 与 PDF SHA-1 隔离，Library 附件使用 `attachment:<attachmentId>`，按文字 span 与图片 bbox 版面位置生成图文交错 `readingOrder`）；新增 `dailypaper-agent` crate（`AgentService`、`runner` 直接驱动 Rig 多轮工具循环并输出唯一一套 `AgentStreamChunk`/part accumulator、JSONL 对话回放、artifacts、自动 compact、按 `paperId` 过滤的跨对话搜索索引、12 个工具、快照 hub、被引论文隔离缓存、同论文多 PDF 续问支持与跨论文续问拒绝，以及 pending 标注确认/丢弃状态回写 JSONL 工具输出）；`dailypaper-ai` 仅保留 provider 校验/脱敏/错误分类与共享 `completion_model`/`map_provider_error`，不再承载 Agent 循环或重复事件类型；`dailypaper-storage` 新增 `0011_agent.sql`、Agent 会话 SQLite 镜像/FTS（含 LIKE 回退、按 `paper_id` 过滤与原子重建）、pending 标注生命周期及旧标注 `attachment_id=NULL` 兼容；`dailypaper-api` 新增 `agent.rs` 并注册 9 个 Tauri 命令（列表与搜索接受可选 `paperId`）；`src-tauri/src/lib.rs` 初始化并 `manage(AgentService)`。
- **前端**：新增 npm workspaces 私有包 `packages/agent-ui-core`、`packages/agent-ui-vue`、`packages/agent-ui-tools`、`packages/agent-ui-tauri`；新增 `components/agent/AgentPanel.vue`、`stores/agent.ts`、`services/agent.ts`、`i18n/modules/agent.ts` 与 `tests/agent-ui/**`、`tests/agent/**`；`PdfViewer.vue` 集成右侧可调宽 Agent 侧栏（`dailypaper.pdfAgentWidth`，380px 默认、300–640px、≤900px 覆盖式）、工具栏 Agent 按钮、当前页/选区/焦点上下文、EmbedPDF 页面快照与 `focus-pdf`/`annotations-changed` 事件；`AgentPanel` 仅按当前论文 key，切换同论文 PDF 不卸载，历史面板与搜索只显示当前论文；同论文多 PDF 可续问，跨论文历史只读、显示对应提示并禁用 composer；正文引用渲染为基线对齐的柔和下划线超链接，tooltip 显示原文摘录与跳转说明，点击跳转并高亮/框选对应页/图表/选区；`AgentPanel` 支持全屏/退出全屏（覆盖阅读区、隐藏拖拽条、Escape 优先退出），Markdown 行内图片、SVG 代码块与 file 图片支持 lightbox 点击放大，SVG 右上角支持 `Image`/`Source` 切换；长对话优化包括 32ms 流式 delta 合并、`IncrementalAgentMarkdownParser` append-only 增量规范化与稳定 frozen 快照、`AgentMarkdown` 逐块 `v-memo`、`AgentConversation` 消息 `v-memo` 与长距离 `auto` 滚动、`AgentMessage` 引用/source 缓存及 `content-visibility: auto`；pending 标注在 `PdfViewer.vue`/`pdf.css` 中以琥珀色虚线与 `!` 徽标区分，支持面板内保留/丢弃。
- **文档**：同步更新 `docs/features/reading-agent.md`、`docs/features/paper-reading.md`、`docs/features/library.md`、`docs/architecture/frontend.md`、`docs/workflows/verification.md`、`AGENTS.md` 与本任务记录。

## 验证记录

- Rust 静态检查：`cargo fmt --all -- --check`、清除代理后 `cargo clippy --workspace --all-targets --offline --locked -- -D warnings` 通过。
- Rust 相关 crate 测试：清除代理后 `cargo test -p dailypaper-pdf -p dailypaper-storage -p dailypaper-ai -p dailypaper-agent --offline --locked` 全部通过（含 `dailypaper-pdf/tests/pdf_index.rs` 6 项、`dailypaper-storage/tests/agent.rs` 5 项与 `annotations.rs` 9 项、`dailypaper-ai` 12 项、`dailypaper-agent` 49 项；覆盖图文交错顺序、同论文跨附件续问隔离与标注状态回写 JSONL）。
- `dailypaper-api` 测试（必须单线程避免 SQLite `PoolTimedOut`）：`env -u ALL_PROXY -u HTTP_PROXY -u HTTPS_PROXY -u http_proxy -u https_proxy -u all_proxy cargo test -p dailypaper-api --offline --locked -- --test-threads=1` 通过（`tests/agent.rs` 1 项、`tests/library.rs` 21 项、`tests/pdf_window.rs` 6 项）。
- 前端：`npm run typecheck`、`npm test`（74 个文件 / 1033 项）、`npm run test:css`（8 个文件 / 135 项）、`npm run build`、`git diff --check` 全部通过；新增回归覆盖全屏切换、图片 lightbox、SVG 图片/源码切换、流式 delta 合并、稳定 frozen 快照与流式 block 更新。
- 真实桌面手动验收（待完成）：开发者已启动 `npm run tauri:dev` 供用户手动检查；需手动确认 Agent 侧栏开关/调宽/持久化与窄屏覆盖式、全屏切换与 Escape 退出、当前页/选区上下文、页面快照采集与错误提示、流式文本/reasoning/工具卡片/停止取消、长对话流式输出与滚动不卡顿、对话图片点击放大与 SVG `Image`/`Source` 切换、仅当前论文历史列表与搜索、同论文多 PDF 共享历史并续问、跨论文只读提示/禁用 composer、正文下划线引用 tooltip 与单/多目标跳转高亮、pending 标注保留/丢弃与历史状态同步、Library 多附件索引隔离与旧标注可见，以及主窗口/独立 PDF 窗口一致性。
