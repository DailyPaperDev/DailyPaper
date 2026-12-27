---
id: DP-049
title: Agent UI 交互增强：表格滚动、全屏列宽、粘性折叠、图片缩放、HTML 沙箱、复制下载、回复语言、待确认标记跳转与多粒度引用
status: done
priority: P1
area: ai
created: 2026-12-27
dependencies:
  - DP-048
owner: dwpeng
branch: task/DP-049-agent-ui-enhancements
claimed_at: 2026-12-27
---

# DP-049 Agent UI 交互增强与多粒度引用

## 目标

在 DP-048 阅读 Agent UI Kit 基础上打磨长内容阅读与交互体验：宽表格横向滚动避免挤压、全屏对话列宽可调且不影响侧栏宽度、超长可折叠块滚动时折叠头吸附视口顶部、图片预览支持缩放与快捷键、HTML/JS/CSS 沙箱渲染与全屏预览、待确认高亮可在确认前点击跳转查看、Agent 全屏时隐藏 PDF 工具栏仅保留应用标题栏与 Agent 头部，并将正文引用升级为页/段落/图表/多目标的多粒度下划线超链接。

## 范围

1. Markdown 表格：列单元格保留最小可读宽度、限制单列最大换行宽度、表格整体按内容宽度并在窄容器横向滚动，避免单元格逐字竖排。
2. 全屏对话列宽：`AgentConversation` 支持受控列宽与拖拽调整（双击恢复默认），`AgentPanel` 在 Agent 全屏时启用并独立持久化全屏列宽；退出全屏或侧栏模式仍以侧栏面板宽度（`dailypaper.pdfAgentWidth`）为准。
3. 粘性折叠头：reasoning `summary`、SVG/HTML 块工具栏与工具卡片头部在长内容滚动时吸附对话视口顶部，背景不透明，便于随时收起；SVG 与 HTML 块支持折叠/展开。
4. 图片缩放：图片 lightbox 支持缩放按钮、`+`/`=`/`-`/`_`/`0` 快捷键与 Ctrl/⌘+滚轮缩放；事件阻止冒泡，不触发 PDF 缩放，PDF 键盘处理忽略已 `defaultPrevented` 的事件。
5. HTML 沙箱：识别 ```html/htm 等代码块，提供渲染（sandboxed iframe，`allow-scripts allow-forms allow-modals`，无 `allow-same-origin`）与源码切换、全屏展示；SVG/HTML 共用右上角运行态切换与折叠体验；后端提示词告知模型可生成自包含 HTML（含内联 CSS/JS）代码块。
6. 全屏工具栏：Agent 全屏时隐藏主窗口 `.pdf-overlay-bar`；独立窗口隐藏标题栏内 PDF 工具集群，确保只剩应用标题栏与 Agent 头部两层；退出全屏恢复。
7. 产物复制/下载：SVG 与 HTML 工具栏（以及 HTML 全屏顶栏）提供复制与下载按钮，复制包含剪贴板 API + `execCommand` 回退与 `copied`/`copy failed` 状态反馈，下载为 `diagram.svg` 与 `preview.html` 并释放 Blob URL。
8. 回复语言：`AgentRunContext.language` 从应用语言设置传递 `zh-CN`/`en-US`；后端系统提示词体现中文/英文回复规则，仅用户显式要求时切换语言，代码、路径、原论文标题和逐字引文保持原文。
9. 待确认标记跳转：Agent 对话中 pending 的 `highlight_passage` 工具卡片提示可点击，按工具输出/annotation 的 `pageIndex/pageNumber` 与 `bbox/quads` 解析页面和矩形，复用 `focus-source` → `focus-pdf` 定位并高亮；缺少定位信息时按钮禁用，不改变保留/丢弃动作。
10. 流式产物与中间过程：SVG/HTML fence 未闭合时显示带终端点与骨架闪光的占位动画，闭合后统一渲染；assistant 最终正文出现且过程结束时自动折叠之前已完成的 reasoning/工具/来源步骤，pending 高亮与待审批工具保持可见。
11. HTML 页面跳转与图片平移：HTML 沙箱注入页面链接桥接脚本，识别 `data-pdf-page`/`pdf-page:N`/`#page=N` 等并安全转发到 PDF 阅读器；图片 lightbox 按 stage 适配显示，放大后支持鼠标拖拽平移、锚点缩放与独立滚动，不穿透 PDF。
12. 长对话与调宽性能：`AgentPanel` 使用 `shallowRef` + 独立 `AgentMessageFeed` 隔离流式消息渲染；全屏列宽与 PDF Agent 侧栏拖拽缓存几何、直接写 DOM 并以 `requestAnimationFrame` 合并，PDF 拖拽期间冻结阅读区尺寸，非全屏不订阅 scroller 宽度变化。
13. 多粒度引用：Markdown 解析 `[结论文本](dailypaper-cite:...)` 与旧简写，正文引用改为与正文基线对齐的柔和下划线超链接（不再使用圆圈 `c`），支持页/段落/图表、自定义结论文本、`|`/`;` 多目标、引号内分隔符与括号保护、URL 编码回退与无效目标回退普通文本；`AgentMessage` 为每个目标匹配 source 的 `pageIndex/rect/quote/kind/figure` 并按 `page+rect` 或目标特征去重，单目标保持原 payload 形状，多目标附带 `targets`；`AgentPanel` 归一化转发，`PdfViewer` 同时渲染多目标高亮并在顶部提供“当前 / 总数 + 下一个”循环导航；Prompt 优先输出 `dailypaper-cite:` 并说明多目标写法。

## 验收标准

- 窄侧栏下宽表格可横向滚动，表头与单元格不被压成竖排。
- Agent 全屏可拖拽调整对话列宽并持久化，退出全屏后侧栏宽度保持 `dailypaper.pdfAgentWidth`。
- 长 reasoning、长 SVG/HTML 源码/工具输出滚动时，对应折叠头保持在对话视口顶部并可点击折叠。
- 图片预览中 `+`/`-`/`0`、按钮与 Ctrl+滚轮缩放生效且不改变 PDF 页面缩放；Escape 仅关闭当前层。
- HTML 代码块可渲染、切回源码、全屏查看并在全屏中正常运行脚本；SVG 行为保持兼容。
- Agent 全屏时主窗口与独立 PDF 窗口均只显示应用标题栏 + Agent 头部两层。
- SVG/HTML 可复制源码并在 1.5 秒后恢复图标状态，剪贴板与回退均失败时显示错误提示；SVG/HTML 下载得到正确文件名与 MIME，全屏 HTML 内也可复制/下载。
- 应用语言为中文或英文时，Agent 运行上下文分别携带 `zh-CN`/`en-US`，系统提示词同步体现对应回复语言规则。
- 待确认高亮提示框点击后跳转到对应 PDF 页并高亮/框选原文（有坐标优先矩形，否则回退引文搜索）；缺少定位数据时按钮禁用，保留/丢弃行为不受影响。
- 流式生成 SVG/HTML 时显示稳定占位，不会反复创建半成品 iframe/SVG；最终回答出现后中间步骤自动收起且可手动展开，pending 高亮仍可直接操作。
- HTML 沙箱内页面链接只接受受信任 iframe 消息并跳转当前 PDF；图片放大后拖拽平移不会触发 PDF 页面拖动或缩放。
- 长对话流式更新不重渲染 `AgentPanel` 壳层；拖拽全屏列宽与 PDF Agent 侧栏宽度时每帧至多一次 DOM 写入，不触发布局读取或整页响应式更新。
- 正文引用显示为基线对齐的柔和下划线，hover 显示原文与精确跳转说明；单目标点击定位并高亮，2.2 秒后自动淡出；多目标点击同时高亮所有位置，PDF 顶部显示“当前 / 总数”与“下一个”按钮并可循环跳转；点击新引用、关闭侧栏、切换 PDF 或卸载时清理高亮。

## 验证

- 前端：`npx vue-tsc --noEmit --pretty false`、`npm test`、`npm run test:css`、`npm run build`、`git diff --check`。
- Rust：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline --locked -- -D warnings`、`cargo test -p dailypaper-agent --offline --locked`。
- 文档：同步 `docs/features/reading-agent.md`、`docs/architecture/frontend.md`、`AGENTS.md`、任务索引与验证记录。

## 验证结果

- 前端类型检查与构建：`npm run typecheck`、`npm run build` 通过。
- 前端测试：`npx vitest run --testTimeout=15000` 通过（77 个文件 / 1069 项）；`npm run test:css` 通过（8 个文件 / 135 项）。Vite CSS 转换用例在机器高负载下可能超过默认 5 秒超时，串行或放宽超时后通过。
- Rust 格式与静态检查：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline --locked -- -D warnings` 通过。
- Rust Agent 测试：`cargo test -p dailypaper-agent --offline --locked` 通过（45 单元 + 5 conversation + 3 pdf_context + 13 service = 66 项）。
- 待确认标记跳转：`tests/agent-ui/vue.test.ts` 与 `tests/agent/agent-panel.test.ts` 覆盖 `bbox/quads/pageNumber` 解析、无定位禁用及点击后 `focus-pdf` 精确 payload。
- 性能与交互：`tests/agent/agent-panel.test.ts` 验证流式增量不重渲染面板壳层；`tests/agent/fullscreen-layout.test.ts` 验证列宽拖拽每帧合并、无 pointermove 布局读取与无响应式宽度提交；`tests/agent-ui/{artifacts,markdown,message-interactions,vue}.test.ts` 覆盖流式产物占位、HTML 页面桥接、图片 stage 适配/拖拽平移、中间过程自动折叠与滚动 rAF 合并。
- 多粒度引用：`tests/agent-ui/markdown.test.ts` 覆盖 `dailypaper-cite:` 单/多目标、中文/编码目标、引号内分隔符与括号、原文含 `@` 保留与无效目标回退；`tests/agent-ui/vue.test.ts` 覆盖下划线引用 UI、无圆圈 `c`、内嵌富文本无嵌套链接、source 匹配与多目标 payload；`tests/agent/agent-panel.test.ts` 覆盖多目标 `focus-pdf` 转发与单目标兼容；`tests/agent/pdf-agent-css.test.ts` 覆盖多目标高亮与 `.pdf-agent-focus-nav` 契约。
- 代码检查：`git diff --check` 通过。
- 真实桌面手动验收（待用户检查）：本任务未运行 `npm run tauri:dev`；需确认表格横向滚动、粘性折叠头、全屏列宽拖拽与退出全屏恢复侧栏宽度、全屏隐藏 PDF 工具栏、图片缩放不影响 PDF、HTML 预览/源码/全屏/沙箱及复制下载、SVG 复制下载、中英文回复语言，以及下划线引用 hover、单目标 2.2 秒淡出、多目标同时高亮与顶部“下一个”循环跳转、关闭侧栏或切换 PDF 后高亮清理。
