# 前端分层：PDF 阅读 Agent 与产物渲染

覆盖 `packages/agent-ui-*`、`src/components/agent/{AgentPanel,AgentMessageFeed}.vue`、`stores/agent.ts`、`services/agent.ts`、`PdfViewer.vue` 的 Agent 侧栏与 `styles/pdf.css` 的 Agent 样式。行为与工具契约见 [reading-agent.md](../../features/reading-agent.md)。

## UI Kit 与面板

- 四个内部 package：`agent-ui-core` 提供无 Vue/DOM/Tauri 依赖的 `UIMessage`、消息规范化、chunk reducer 与工具状态；`agent-ui-vue` 提供 `AgentConversation`/`AgentMessage`/`AgentToolPart`/`AgentComposer`/`AgentHistoryPanel`/`AgentSidebar`/Markdown 组件、labels、custom renderer 与 `clipboard.ts` 共享剪贴板回退；`agent-ui-tools` 提供 17 个工具的描述、分类/图标/摘要/审批元数据（含 `search` 检索与 URL 保存摘要、`readHtml` 按 `fileId` 分段读取行数/字符数摘要、`list_annotations`/`update_annotation`/`delete_annotation` 标注摘要），工具摘要展示页码、quote、图号/图注、检索计数与标注状态而不展示坐标；`agent-ui-tauri` 封装 Tauri Channel/invoke transport、取消、快照提交、会话与标注命令。
- `AgentPanel.vue` 组合 UI Kit：当前会话/新对话/续问、仅当前论文的历史抽屉、220ms 防抖跨对话搜索（limit 30，透传 `paperId`）、消息定位高亮、历史重命名/删除、模型与思考强度菜单、当前页/选区 chip、流式文本/reasoning/工具卡片、页面快照采集与错误提示、pending 标注保留/丢弃、`focus-pdf` 与 `annotations-changed`、产物保存对话框；`highlight_passage`、`update_annotation` 与 `delete_annotation` 的工具输出会去重后触发 `annotations-changed`，`list_annotations` 不触发刷新。
- **模型选择器与 Composer 交互**：`AgentComposer` 新增 `groupedModelOptions?: AgentComposerModelOption[]`（`providerId`/`providerName`/`model`）与 `providerId` prop，同时保留旧 `modelOptions?: string[]`；存在有效分组选项时优先使用并按 `providerId + model` 去重，旧平铺列表仍可渲染且发送时不携带 `providerId`。触发按钮显示 `Provider / model`（Provider 名缺失时回退 ID）；模型菜单按 Provider 分组并标记当前项，搜索对 Provider 名称/ID、model 及组合字段做不区分大小写的子串与子序列匹配（空格分词需全部命中），无结果时显示空态。方向键循环、Home/End、Enter 选择，`Escape` 在模型/思考强度子面板先返回根菜单、在根菜单关闭并恢复触发按钮焦点，外部点击或禁用/运行中也会关闭菜单；选择时发出 `update:model`，分组模式另发 `select-model`（含 `providerId`、`providerName`、`model`），发送载荷同时携带非空 `providerId` 与 `model`。
- **跨 Provider 路由与选择状态**：`AgentPanel` 从 `settingsStore.providers` 过滤 `configured` 且模型非空的 Provider 生成 `AgentComposerModelOption[]`（`models` 为空时回退 `[model]`），优先已配置 Provider，无则回退 `activeProvider`；初始读取 `dailypaper.agentProviderId` / `dailypaper.agentModel`（`localStorage`）并在选择变化时持久化。已保存的 Provider + model 无效时回退默认可路由选项（优先 `activeProvider` 的默认模型）；仅有旧 model 且属于其他已配置 Provider 时解析到该 Provider。挂载与窗口 `focus` 时刷新 Provider，通过按 store 共享的 Promise 单飞去重并在卸载时移除监听；切换选择只更新本地状态，不触发模型请求。`onSend` 在 `startRun` 前捕获当前 `providerId`/`model`（优先发送载荷值），请求包含非空字段，运行中切换只影响下一次请求；`agent-ui-tauri` 的 `AgentTauriRunRequest` 同步支持可选 `providerId`/`model`。
- 同一论文多 PDF 共用历史并携带当前 `attachmentId` 续问；跨论文历史只读提示并禁用 composer，后端同样拒绝跨论文续问；`stores/agent.ts` 按 `conversationsPaperId` 清空与忽略过期响应。
- 流式更新将连续 `text-delta`/`reasoning-delta`/`tool-input-delta` 按 32ms 合并，非 delta 与停止/收尾前强制 flush；消息列表使用 `shallowRef` 并交由 `AgentMessageFeed.vue` 渲染，隔离高频更新与面板壳层。缺省 `AgentPanel` 传当前 locale 到 `AgentRunContext.language`。
- `services/agent.ts` 封装 9 个 typed IPC 与 `saveAgentArtifactWithDialog`：调用系统 `save()` 选择路径，取消不写 IPC，确认后调用 `save_agent_artifact`，缺少扩展名时补 `.svg`/`.html`；成功/失败 toast。
- **长对话分页与消息遥测**：`getAgentConversationApi` 支持 `beforeMessageId`/`limit`，`stores/agent.ts` 暴露 `loadConversationWindow` 并读取 `hasMore`；`AgentPanel` 打开会话时默认只请求最近 40 条，顶部通过 `AgentConversation` 的“加载更早”按钮或滚到顶部触发前向翻页，prepend 旧页后按 `scrollHeight` 差值恢复滚动位置；搜索命中未加载消息时循环分页直到目标进入列表。`packages/agent-ui-core` 归一化 snake_case/camelCase usage、duration 与消息元数据；`agent-ui-vue` 的 labels 与 `AgentMessage` 在消息底部渲染完成时间、耗时和 token 摘要，hover title 展示输入/输出/reasoning/缓存 token 与模型；用户输入与 assistant 正文另提供 28px 图标复制操作，经 `clipboard.ts` 写入剪贴板并显示 copied/copy failed 状态，操作条在 hover/focus-within 显示、`hover: none` 常驻并保留布局槽位。

## Markdown、SVG/HTML 产物与引用

- `IncrementalAgentMarkdownParser` 对 append-only 流仅规范化新增片段并缓存稳定 frozen 快照；`AgentMarkdown` 对 block 使用 `v-memo`（含 SVG/HTML 模式/折叠/复制/流式占位依赖），长对话消息用 `v-memo`、`content-visibility: auto` 与 rAF 合并滚动；block 复制与消息级复制共用 `clipboard.ts` 的 clipboard API + `execCommand` 回退及反馈时长常量。
- 表格容器横向滚动、`width: max-content; min-width: 100%`、单元格最小/最大宽度；reasoning/工具卡片 header sticky，最终正文出现后自动折叠已完成中间过程，pending/待审批保持可见。
- 正文引用渲染为基线对齐的柔和下划线按钮，支持页/段落/图表、多目标 `|`/`;`、URL 编码回退与原文 tooltip；点击解析为单/多目标 focus payload，多目标去重后传给 PDF。
- 图片、SVG 与 file 预览共用 lightbox：25%–400% 缩放、按钮/快捷键/Ctrl/⌘+滚轮、拖拽平移、Escape 关闭并恢复焦点，capture 阶段阻断 PDF 快捷键与滚轮冒泡；SVG 代码块可切 `Image`/`Source`；SVG block 工具栏新增全屏按钮复用 lightbox。
- HTML 沙箱 iframe 使用 `sandbox="allow-scripts allow-forms allow-modals"`（无 same-origin），支持 `Preview`/`Source`、全屏对话框、复制与原生保存下载；`buildHtmlDocument` 注入桥接脚本：PDF 页面链接经仅接受自身 iframe 的 `postMessage` 跳转，`#` 开头锚点在捕获阶段 `preventDefault()` 并在 iframe 内按 id/name 滚动，`href="#"`/缺失目标/外链不改变宿主路由。未闭合 SVG/HTML fence 显示流式占位，闭合后渲染产物。
- `extractSvgTitle` 优先根节点直接子 `<title>`、回退 `<title>`/`aria-label`；`extractHtmlTitle` 优先 `head > title`、回退 `title`/`h1`/`h2`；工具栏用标题替代通用 SVG/HTML badge。`svg.ts` 兼容小写 `viewbox`，按 `viewBox`/显式宽高补全像素尺寸与根节点内联尺寸，无尺寸回退 300×150，允许安全 `#id` 与 `data:image/...;base64`；SVG/图片预览移除 `loading="lazy"` 并保证最小 1px 尺寸。
- HTML 卡片底部 `.agent-markdown__html-resizer` 支持拖拽高度（pointer capture、拖动期间禁用 iframe 指针、双击恢复）；`.agent-markdown__block-fit-height` 按 `.agent-conversation__scroller` 宽度与 `.agent-conversation__viewport` 高度撑满 sidebar，`ResizeObserver` 在侧栏/窗口变化时重算，再次点击恢复。

## PDF 侧栏、快照与聚焦高亮

- `PdfToolbarControls` 在 `agentEnabled` 时显示 `#pdf-agent-toggle`；`PdfViewer` 右侧 `.pdf-agent-panel` 宽度持久化 `dailypaper.pdfAgentWidth`，默认 380px、最小 300px、最大 `.pdf-reader-shell` 70%，拖拽/重置/恢复/ResizeObserver 均夹取；≤900px 覆盖式。`AgentPanel` 仅按当前论文 `agentPaperId` 为 key，同论文切换附件不卸载。
- 拖动 `.pdf-agent-resizer` 缓存边界/宽度，pointermove 只写 CSS 变量并合并 rAF，释放才提交；拖拽期间冻结 `.pdf-reader-stage` 并将面板绝对定位 `.is-resizing`。
- `AgentPanel` 头部全屏切换：`.pdf-agent-panel.is-fullscreen` 覆盖阅读区、隐藏 resizer，`html.pdf-agent-fullscreen` 隐藏主窗口 PDF 覆盖层工具栏与独立窗口标题栏 PDF 控件；Escape 优先退出全屏，关闭侧栏重置。全屏对话列宽由 `AgentConversation` 的 `columnWidth`/`resizable` 与 rAF 拖拽实现，持久化 `dailypaper.agentFullscreenColumnWidth`（默认 748px），不改写侧栏宽度。非全屏侧栏模式不设置固定列宽，`.agent-conversation__column` 以 `width: 100%; max-width: none` 铺满面板，用户气泡使用 `--agent-column-width`（无值时回退 `100%`）按列宽比例计算。
- 上下文协议仍可向 Agent 传 0-based 当前页/页面尺寸/旋转/可见 viewport、选区引文与 `page-v1` rect、选中标注 focus，用于快照渲染与旧后端兼容；后端模型提示词只消费当前页、语言、Library 状态、参考文献数量、选区/焦点原文或图号，不消费页面尺寸、rotation、viewport、rect 等几何字段。`captureSnapshot` 经 EmbedPDF `renderPage`/`renderThumbnail` 渲染整页（scale 1.5）或后端内部给出的裁剪区域（scale 2，最长边 2048）PNG，切换/关闭 abort，失败不提交。
- `PdfViewer` 响应 `focus-pdf`（单/多目标 `targets` 去重）：新 payload 由 `quote`/`figureNumber`/`figureLabel`/`figure` 与 `kind` 驱动，前端自行搜索原文或规范化图号（兼容 `Figure 2`、`Figure 3A`、`Fig. 2` 等）；旧 payload 的 `rect` 仍被解析并优先使用，搜索失败回退整页。多目标同时显示，非当前项降 opacity，顶部 `.pdf-agent-focus-nav` 显示当前/总数并可循环“下一个”。单目标 2.2 秒自动清除；多目标在重跳、关闭侧栏/阅读器、切 PDF、卸载时清除。高亮只保留纯边框与文字段绿色半透明背景，共用 2.2 秒淡出，无渐变/发光。
- `source=agent`、`status=pending` 标注使用琥珀色虚线与 `!` 徽标/备注卡 pending 样式，保留后 `confirmed`，丢弃后 `discarded` 并隐藏；`AgentToolPart` 的待确认跳转只要求 `pageIndex` + `quote`（旧数据兼容 `bbox/quads`），经 `focus-source` 交给 `AgentPanel` 与 `PdfViewer` 搜索定位。

## 测试入口

- `tests/agent-ui/` 覆盖 reducer、usage/duration 归一化、消息遥测 footer、Markdown/引用/HTML 沙箱与锚点隔离/标题与 SVG 归一化/原生保存/HTML 卡片撑满与拖拽/全屏缩放/lightbox/长对话 memo/17 个无几何工具摘要（含 `search` 检索/URL 保存、`readHtml` 临时文件行数/字符数与标注 CRUD）、`AgentComposer` Provider 分组/搜索（大小写、子串/子序列）/键盘与 Escape/`select-model`/旧 `modelOptions` 兼容；`tests/agent/` 覆盖 AgentPanel 默认分页/加载更早/旧消息搜索翻页、`quote`/图号 `focus-pdf` 解析与旧 rect 兼容、pending 标记 quote 跳转、标注更新/删除后 `annotations-changed` 去重刷新、跨 Provider 切换/请求 `providerId` 与 `model`/持久化/旧模型解析/无效选择回退/已配置优先与 active 回退/focus 单飞刷新/发送前选择捕获、服务/store 分页参数、全屏列宽、侧栏 70% 上限、快照与 pending 标注、图号查询规范化、PDF 聚焦高亮 CSS；`tests/css/pdf.test.ts` 校验样式契约。
