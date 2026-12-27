---
id: DP-049
title: Agent UI 交互增强：表格滚动、全屏列宽、粘性折叠、图片缩放、HTML 沙箱与全屏工具栏
status: in_progress
priority: P1
area: ai
created: 2026-12-27
dependencies:
  - DP-048
owner: dwpeng
branch: task/DP-049-agent-ui-enhancements
claimed_at: 2026-12-27
---

# DP-049 Agent UI 交互增强

## 目标

在 DP-048 阅读 Agent UI Kit 基础上打磨长内容阅读与交互体验：宽表格横向滚动避免挤压、全屏对话列宽可调且不影响侧栏宽度、超长可折叠块滚动时折叠头吸附视口顶部、图片预览支持缩放与快捷键、HTML/JS/CSS 沙箱渲染与全屏预览、Agent 全屏时隐藏 PDF 工具栏仅保留应用标题栏与 Agent 头部。

## 范围

1. Markdown 表格：列单元格保留最小可读宽度、限制单列最大换行宽度、表格整体按内容宽度并在窄容器横向滚动，避免单元格逐字竖排。
2. 全屏对话列宽：`AgentConversation` 支持受控列宽与拖拽调整（双击恢复默认），`AgentPanel` 在 Agent 全屏时启用并独立持久化全屏列宽；退出全屏或侧栏模式仍以侧栏面板宽度（`dailypaper.pdfAgentWidth`）为准。
3. 粘性折叠头：reasoning `summary`、SVG/HTML 块工具栏与工具卡片头部在长内容滚动时吸附对话视口顶部，背景不透明，便于随时收起；SVG 与 HTML 块支持折叠/展开。
4. 图片缩放：图片 lightbox 支持缩放按钮、`+`/`=`/`-`/`_`/`0` 快捷键与 Ctrl/⌘+滚轮缩放；事件阻止冒泡，不触发 PDF 缩放，PDF 键盘处理忽略已 `defaultPrevented` 的事件。
5. HTML 沙箱：识别 ```html/htm 等代码块，提供渲染（sandboxed iframe，`allow-scripts allow-forms allow-modals`，无 `allow-same-origin`）与源码切换、全屏展示；SVG/HTML 共用右上角运行态切换与折叠体验；后端提示词告知模型可生成自包含 HTML（含内联 CSS/JS）代码块。
6. 全屏工具栏：Agent 全屏时隐藏主窗口 `.pdf-overlay-bar`；独立窗口隐藏标题栏内 PDF 工具集群，确保只剩应用标题栏与 Agent 头部两层；退出全屏恢复。

## 验收标准

- 窄侧栏下宽表格可横向滚动，表头与单元格不被压成竖排。
- Agent 全屏可拖拽调整对话列宽并持久化，退出全屏后侧栏宽度保持 `dailypaper.pdfAgentWidth`。
- 长 reasoning、长 SVG/HTML 源码/工具输出滚动时，对应折叠头保持在对话视口顶部并可点击折叠。
- 图片预览中 `+`/`-`/`0`、按钮与 Ctrl+滚轮缩放生效且不改变 PDF 页面缩放；Escape 仅关闭当前层。
- HTML 代码块可渲染、切回源码、全屏查看并在全屏中正常运行脚本；SVG 行为保持兼容。
- Agent 全屏时主窗口与独立 PDF 窗口均只显示应用标题栏 + Agent 头部两层。

## 验证

- 前端：`npx vue-tsc --noEmit --pretty false`、`npm test`、`npm run test:css`、`npm run build`、`git diff --check`。
- Rust：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline --locked -- -D warnings`、`cargo test -p dailypaper-agent --offline --locked`。
- 文档：同步 `docs/features/reading-agent.md`、`docs/architecture/frontend.md`、`AGENTS.md`、任务索引与验证记录。
