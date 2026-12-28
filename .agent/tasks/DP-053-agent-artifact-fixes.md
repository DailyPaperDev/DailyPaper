---
id: DP-053
title: Agent 产物原生保存、HTML/SVG 渲染修复、侧栏 70% 上限与 PDF 聚焦高亮优化
status: done
priority: P1
area: ai
created: 2026-12-28
dependencies:
  - DP-048
  - DP-049
owner: dwpeng
branch: task/DP-053-agent-artifact-fixes
claimed_at: 2026-12-28
---

# DP-053 Agent 产物与 PDF 交互修复

## 目标

修复 PDF 阅读 Agent 生成 SVG/HTML 产物后的下载、沙箱隔离、渲染尺寸、卡片布局与标题展示问题；限制 Agent 侧栏宽度不超过阅读区的 70%；为 SVG 提供全屏缩放；并将 PDF 聚焦高亮改为无渐变发光的纯边框，文字目标同步叠加随边框淡出的背景高亮。

## 范围

1. 产物下载：SVG/HTML 下载不再直接触发浏览器 Blob 下载，而是通过 `@tauri-apps/plugin-dialog` 的系统保存对话框让用户确认路径后调用 `save_agent_artifact` 写入；取消不写入，成功/失败显示 toast。
2. HTML 沙箱隔离：注入的桥接脚本在捕获阶段拦截 `#` 开头链接，阻止宿主路由/加载页跳转，并在 iframe 内按 id/name 滚动；PDF 页面链接仍通过受信任 iframe 的 `postMessage` 桥接。
3. 侧栏与 HTML 卡片：Agent 侧栏宽度最大为 `.pdf-reader-shell` 的 70%，拖拽/恢复/窗口变化都重新夹取；HTML 卡片支持底部拖拽调整高度，并提供快捷按钮一次性撑满 sidebar 可用宽度与对话可视区域高度。
4. SVG 渲染：兼容小写 `viewbox`，按 `viewBox`/显式宽高补全像素宽高与内联尺寸，无尺寸回退 300×150；允许安全 `#id` 和 `data:image/...;base64` 引用；移除图片预览 `loading="lazy"`，避免空白或零高度。
5. 聚焦高亮：移除 `.pdf-agent-focus-highlight__glow` 和渐变发光动画，保留纯边框；文字段落（passage）叠加绿色半透明填充，与边框使用同一个 2.2 秒 opacity 动画一起淡出。
6. 产物标题与提示词：SVG 优先读取根节点直接子 `<title>`，HTML 优先 `head > title`，回退 `title`/`h1`/`h2`，替换通用 `SVG`/`HTML`/图片 badge；系统提示词要求生成简洁描述性标题，并禁止 SVG/HTML 使用装饰性左侧色条，改用留白、字重、间距与分组建立层级。
7. SVG 全屏：SVG block 工具栏新增全屏按钮，复用图片 lightbox，支持 25%–400% 缩放、拖拽平移与 `Escape` 关闭。

## 验收标准

- 点击 SVG/HTML 下载会弹出系统保存对话框；取消不产生 IPC 写入，确认后文件内容写入所选路径。
- HTML 内的 `#section`、`#page=3` 等链接不会把 iframe 导航到 DailyPaper 加载页；普通锚点在 iframe 内滚动，PDF 页面链接仍能跳转阅读器。
- Agent 侧栏在任意窗口宽度下不超过阅读区 70%，拖动和重置都遵守上限；HTML 卡片可拖拽调高，点击快捷按钮后宽度撑满侧栏可用宽度、高度贴合对话可视区域。
- 仅含 `viewBox`、仅含 `width` 或 `height`、小写 `viewbox`、带 `#id` 渐变或 base64 图片的 SVG 都能显示并具有高度；SVG 全屏后可缩放。
- PDF Agent 聚焦高亮没有发光/渐变，只有清晰边框；文字目标显示半透明背景并与边框同步消失。
- SVG/HTML block 左上角显示产物题目而非无意义类型 badge；无题目时不显示通用类型文字。

## 验证

- 前端：`npm run typecheck`、`npm test -- --run`、`npm run test:css`、`npm run build`、`git diff --check`。
- Rust：`cargo fmt --all -- --check`、`cargo clippy -p dailypaper-api -p dailypaper-agent --all-targets --offline --locked -- -D warnings`、`cargo test --offline -p dailypaper-agent`、`cargo test --offline -p dailypaper-api`。
- 文档：同步 `README.md`、功能文档、按端/数据拆分后的架构分层文档、测试与 UI 规范、前后端二级索引与任务索引。

## 验证结果

- 前端类型检查：`npm run typecheck` 通过。
- 前端全量测试：`npm test -- --run` 通过（77 个文件 / 1082 项）；重点相关测试 6 个文件 / 124 项通过。
- CSS 契约测试：`npm run test:css` 通过（8 个文件 / 135 项；沙箱内 Vite 绑定 24678 被拒，按权限升级后在沙箱外通过）。
- 前端构建：`npm run build` 通过。
- Rust 格式与 lint：`cargo fmt --all -- --check` 与 `cargo clippy -p dailypaper-api -p dailypaper-agent --all-targets --offline --locked -- -D warnings` 通过。
- Rust Agent 测试：`cargo test --offline -p dailypaper-agent` 通过（45 单元 + 5 conversation + 3 pdf_context + 13 service = 66 项）。
- Rust API 测试：`cargo test --offline -p dailypaper-api` 通过（agent 1 + library 21 + pdf_window 6 + runtime 4 = 32 项）。
- 测试覆盖：`tests/agent-ui/artifacts.test.ts`、`vue.test.ts`、`tests/agent/agent-panel.test.ts`、`agent-service.test.ts`、`pdf-agent-css.test.ts` 与 `src-tauri/crates/dailypaper-api/tests/runtime.rs` 覆盖原生保存、取消/失败、标题与 SVG 归一化、HTML 锚点隔离/撑满/拖拽、SVG 全屏缩放、侧栏 70% 上限及纯边框/文字背景高亮契约。
- 文档整理：前后端/数据架构按功能拆分并建立分层文档；新增 `docs/workflows/testing.md` 与 `docs/ui/design.md`；`AGENTS.md` 仅保留入口与检索约束，文件索引拆为 `docs/frontend-index.md` 与 `docs/backend-index.md`，索引只保留路径、简短职责与详情入口。
- `git diff --check` 通过。
- 真实桌面手动验收（待用户检查）：本任务未运行 `npm run tauri:dev`；需确认系统保存对话框行为、HTML 内 `#` 链接滚动、HTML 卡片撑满后视觉贴合、SVG 全屏缩放与 PDF 聚焦高亮淡出效果。
