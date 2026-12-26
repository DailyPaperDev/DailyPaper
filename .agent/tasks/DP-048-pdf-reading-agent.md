---
id: DP-048
title: PDF 阅读 Agent、预解析索引与 Agent UI Kit
status: in_progress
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
3. **后端 Agent 与工具循环**：新增 `dailypaper-agent` crate 与 `dailypaper-api` Agent IPC；扩展 `dailypaper-ai` 支持 `rig` 多轮工具调用、流式增量与思考强度（off/low/medium/high）。提供 `read_page`、`search_paper`、`get_figure`、`locate_region`、`get_references`、`lookup_reference`、`highlight_passage`、`focus_pdf`、`open_cited_paper` 工具；支持取消、超时、最大步数与事件流。被引论文复用 Library 附件或隔离的 `agent-citations` 缓存，不写入论文池。
4. **JSONL 对话与搜索**：对话与完整消息快照追加到 `<dataDir>/agent/conversations/<conversationId>.jsonl`；artifacts 保存快照与图片且 JSONL 不存 base64。历史对话永久保留，支持新建、切换、续问、自动 compact（仅影响模型上下文，不删除原始消息）和跨对话搜索（SQLite 可重建镜像 + FTS，点击定位消息）。
5. **待确认 Agent 标注**：迁移 `pdf_annotations` 增加 `attachment_id`、`source`、`status`、`conversation_id`、`run_id`、`tool_call_id`；Agent 自动标记为 pending，PDF 与 Agent 面板支持单条/全部保留或丢弃，已有标注默认 user/confirmed。
6. **Agent UI Kit**：根项目启用 npm workspaces，新增私有包 `packages/agent-ui-core`、`packages/agent-ui-vue`、`packages/agent-ui-tools`、`packages/agent-ui-tauri`；核心 reducer/协议不依赖 Vue/DOM，Vue 包不依赖 Tauri/i18n/模型 provider，参考 Vercel AI `UIMessage.parts` 与 chunk 事件模型实现可复用对话、工具、思考、审批与历史 UI。
7. **PDF 侧栏集成**：`PdfViewer` 右侧增加可调宽、可折叠 Agent 面板，工具栏新增 Agent 图标，宽度持久化（`dailypaper.pdfAgentWidth`，默认 380px，300–640px），窄屏覆盖式，主窗口与独立 PDF 窗口均支持；传递当前页/视口/选区/焦点上下文，使用 EmbedPDF 前端快照作为视觉输入并支持按需快照请求；待确认标注在 PDF 中区别显示并确认。UI 默认简洁，仅按需展开来源、详情与工具轨迹，支持思考强度、历史会话、搜索与加入 Library。

## 验收标准

- 打开/下载/导入 PDF 后可在缓存目录看到按页索引；重复打开不重复解析；Library 多附件以附件维度隔离索引。
- 在 PDF 侧栏可新建/切换/续问对话，发送当前页问题或选区问题；模型可读取索引、请求页面快照、搜索论文、查看图表/引用并流式返回文本、reasoning 与工具状态。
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

## 验证

- 待实现完成后补齐 Rust workspace 检查/测试、前端 typecheck/Vitest/CSS 测试/构建以及真实桌面手动验证记录。
