---
id: DP-072
title: AI Provider 设置 UI 对齐 DeepSeek Harness
status: done
priority: P1
area: settings
created: 2026-12-31
owner: dwpeng
branch: task/DP-072-ai-provider-ui-alignment
claimed_at: 2026-12-31
---

# DP-072 AI Provider 设置 UI 对齐 DeepSeek Harness

## 目标

参考 `deepseek-harness` 的模型服务设置交互，重构 DailyPaper 设置页的 AI Provider 配置 UI：Provider 行内展开、统一 Apply 保存、折叠模型列表、单行模型摘要与展开编辑、模型排序与发现弹窗、删除确认；视觉结构和交互对齐参考实现，但所有颜色、圆角、边框与焦点样式必须使用 DailyPaper 现有主题 token，不引入 `--dsw-*` 或照搬 DeepSeek 配色。

## 当前基线

- `AiProvidersSection.vue` 使用 Provider 卡片行与行内编辑，展开态用 `--surface-subtle`；已配置点硬编码为 `#16a34a`。
- `AiProviderEditor.vue` 为纵向表单，模型列表常驻展开并同时展示每条模型的 ID 与上下文/输出限制；模型发现为内嵌面板。
- 设置页保存与 API Key 保存分离，Provider 删除走全局确认弹窗；模型列表不支持拖拽排序。
- 首次引导复用 `ProviderForm.vue`，需保持引导页可独立完成 Provider 配置和模型发现。

## 范围

1. Provider 列表与编辑卡：对齐单卡展开、行头信息层级、行操作、吸底 footer 与统一 Apply/Cancel 语义；已配置状态与危险操作使用 DailyPaper token。
2. API Key：保留掩码展示、替换、清除与显隐，保存随 Apply 统一提交；移除设置页独立的“保存 API Key”按钮/事件。
3. 模型列表：折叠区 + Fetch Models 入口；标题右侧仅显示实际非空模型数量（空列表显示 `0`，不设固定数量上限）；模型默认单行摘要，展开编辑模型 ID、上下文、最大输出与默认/删除；支持键盘可访问的拖动排序与添加模型。
4. 模型发现：改为模态选择器，支持搜索、当前筛选结果全选/全不选、保留未发现的已配置模型、截断提示、应用空选择与过期响应丢弃；不设模型数量上限。
5. 首次引导：复用同一模型列表/发现交互，保留 onboarding 的提交流程与视觉变量。
6. 文档与测试：更新 `docs/features/onboarding-settings.md`、`docs/architecture/frontend/onboarding-settings.md`、`docs/ui/design.md`（如视觉规范变化）以及组件/页面/CSS 测试。
7. 补充修复：Agent 对自定义 OpenAI-compatible/completions 端点不再发送 `prompt_cache_retention`，保留会话级 `prompt_cache_key`，修复 OpenCode 等 portable Responses 网关的 400 `invalid_request_error`。
8. 补充修复：Agent 图表定位输出全局 `figureLocations` 并在旧缓存命中时补全，修复跨页图注导致图表引用页码偏大一页；消息尾栏删除重复“本轮总结”并对齐用时/用量/操作布局；运行态增加实时耗时、页面图标与 shimmer；Markdown 表格随容器铺满且不设最大宽度。
9. 严格论文依据：系统提示要求回答严格且仅依据论文原文、图注与当前论文附件，每一句话都必须有直接依据；无直接证据时明确说明，不得推测、补全或引入论文外知识。
10. 附件分析工具：新增 `analyze_paper_attachments`，支持列出当前论文全部 PDF 附件、跨附件或单附件搜索、按页读取；单附件索引失败隔离，跨论文附件拒绝访问，指定附件的读取/搜索复用会话缓存。
11. 文档与测试：同步 Agent 功能/架构/索引/README、中英文工具文案与 19 个工具 descriptor，覆盖附件隔离/缓存/无几何输出与严格提示词断言。
12. 通用临时文本读取：将原临时 HTML 读取工具升级为通用 `Read` 并移除旧工具名，支持 `fileId` 校验、`startLine`/`startColumn`/`maxLines`/`maxChars` 按行与字符切片、旧 `browser-search` 临时文件兼容和会话缓存；`search` URL 模式保存通用临时文本并返回 `Read` 提示。
13. 论文章节批量读取：新增章节检测与 `read_paper_sections` 工具，支持先列目录、再按 `section`/`sectionId`/`sections` 批量读取完整标准章节并按字符偏移续读；模型输入输出不暴露坐标、bbox、elementId 或 imageId，章节结果复用会话缓存并补全 `figureLocations`。
14. 前端读取聚合与目录：同一章节的连续读取卡片聚合为“正在读取/已读取章节”可展开卡片；Agent 头部新增目录按钮，列出会话消息摘要与时间，点击后按需分页加载旧消息并定位高亮；样式使用 DailyPaper 主题 token 与 reduced-motion 处理。
15. 回复后延伸问题：主回复仅在成功 `stop` 且 AI 功能开关 `agentFollowUps` 开启时，由前端异步调用 `generate_agent_follow_up_questions`；后端复用当前对话、论文元数据与 compaction 摘要生成最多 3 个随应用语言变化的去重问题并持久化到 assistant metadata，关闭功能、取消或失败时不请求/不展示；前端在最后一条 assistant 消息下方展示问题，点击只填入输入框并聚焦、不自动发送，历史会话直接复用已保存问题。

## 验收标准

- Provider 编辑一次只展开一张卡，Save/Apply 同时提交配置与 API Key，Cancel 不落盘。
- 模型列表默认折叠为摘要行，标题右侧只显示实际非空数量（空列表显示 `0`，不设固定上限），可展开编辑、添加、删除、设为默认和拖拽排序；校验与模型 spec 重命名规则不回退。
- Fetch Models 使用模态弹窗，支持搜索、筛选结果全选/全不选、保留未发现的已配置模型，并允许应用空选择。
- Agent 通过 `AiProviderConfig::supports_prompt_cache_retention` 仅在原生 OpenAI、Anthropic、Gemini 上启用 retention；OpenAI-compatible/completions 自定义端点省略该字段且仍发送会话级缓存 key。
- 图表页码来自 `figureLocations` 的图片所在页而非续页图注；消息尾栏、用量弹层、运行动画和表格宽度符合 DailyPaper UI 规范。
- 延伸问题最多 3 个、随系统语言生成、仅在成功回复后异步触发，不进入工具循环或新建会话；关闭 `agentFollowUps` 时前后端均不请求，历史打开不重新生成，点击建议问题只填入并聚焦而不自动发送。
- 系统提示强制每句话有论文依据；`analyze_paper_attachments` 仅访问当前论文附件，支持列表/跨附件搜索/按页读取且模型输出无几何字段。
- 删除 Provider 有明确确认，失败信息可见。
- 所有新增样式只使用 DailyPaper 主题 token（`--paper`、`--surface-subtle`、`--ink`、`--muted`、`--line-*`、`--blue`、`--red`、`--green` 等），并兼容 light/dark、960px 最小宽度与 `prefers-reduced-motion`。
- 相关 Vitest、typecheck、build 与 `git diff --check` 通过。

## 延伸问题补充验证（2026-12-31）

- Rust 格式化：`cargo fmt --all --manifest-path src-tauri/Cargo.toml -- --check` 通过。
- Rust 静态检查：`cargo clippy --manifest-path src-tauri/Cargo.toml -p dailypaper-agent -p dailypaper-storage -p dailypaper-api --all-targets --no-deps --offline --locked -- -D warnings` 通过；完整 workspace clippy 仍被既有无关告警 `dailypaper-browser/src/search.rs:282`（redundant closure）阻断。
- Rust 测试：`cargo test --manifest-path src-tauri/Cargo.toml -p dailypaper-agent -p dailypaper-storage -p dailypaper-api --offline --locked -- --test-threads=1` 通过；其中 `dailypaper-agent` 143 个单元测试（含 7 个 `followups` 测试）以及 `conversation`/`pdf_context`/`service` 集成测试、`dailypaper-storage` 与 `dailypaper-api` 全部集成测试均通过。
- 前端测试：`npx vitest run tests/agent-ui tests/agent tests/unit/stores tests/pages/settings.test.ts --testTimeout=15000`（28 文件 / 518 项）、`npm test -- --testTimeout=15000`（86 文件 / 1292 项）、`npm run test:css -- --testTimeout=15000`（8 文件 / 143 项）全部通过。
- 静态与构建：`npm run typecheck`、`npm run build`、`git diff --check` 通过。
- 延伸问题覆盖：后端严格 JSON/按行回退解析、去重与 3 题上限、对话/论文/compaction 上下文裁剪、输入输出与超时预算、关闭功能不请求 Provider、metadata 复用与持久化、目标消息校验；前端 `AgentConversation` 问题卡片/加载态/reduced-motion、`AgentPanel` 成功 `stop` 后才请求、关闭/取消/失败不请求、相同消息与历史消息不重复生成、点击只填入并聚焦不发送，以及 service/store 校验与截断。

## 验证

- `npm test`：86 个测试文件、1276 项测试全部通过。
- `npm run typecheck`：通过。
- `npm run build`：通过。
- `cargo test --manifest-path src-tauri/Cargo.toml -p dailypaper-storage --offline --locked`：通过。
- `cargo test --manifest-path src-tauri/Cargo.toml -p dailypaper-ai --offline --locked`：23 项测试通过。
- `cargo test --manifest-path src-tauri/Cargo.toml -p dailypaper-agent -p dailypaper-api`：`dailypaper-agent` 133 个单元测试、6 个 conversation 测试、3 个 pdf_context 测试、16 个 service 测试，以及 `dailypaper-api` 19 个单元测试、1 个 agent 测试、21 个 library 测试、6 个 pdf_window 测试、4 个 runtime 测试全部通过。
- `npx vitest run tests/agent-ui tests/agent`：15 个测试文件、234 项测试通过。
- `npm run test:css`：8 个测试文件、143 项测试通过。
- `cargo clippy -p dailypaper-agent --all-targets -- -D warnings`：通过。
- `cargo fmt --all --manifest-path src-tauri/Cargo.toml -- --check`：通过。
- `git diff --check`：通过。
- AI Provider 相关组件源码检索不含 `--dsw-*`、十六进制颜色与 `rgb/rgba/hsl/hsla` 硬编码，颜色全部使用 DailyPaper 主题令牌；引导窗口模型列表使用 `--ob-*`。
- 验证覆盖：默认折叠“添加 AI 服务”入口、Provider 单卡展开与统一 Save/Cancel、API Key 随 Apply 提交且失焦不保存、折叠模型摘要、实际非空数量与无固定上限、展开编辑、拖拽与 `ArrowUp`/`ArrowDown` 排序、模型规格重命名/删除同步、`AppModal` 模型发现（搜索、全选/全不选、空选择应用、保留未发现的已配置模型、截断与空/错误态）、首次引导复用共享模型列表与发现弹窗、主窗口/引导窗口主题令牌 CSS 契约，以及非原生 OpenAI-compatible Responses 请求省略 `prompt_cache_retention` 且保留会话 `prompt_cache_key`；图表跨页图注页码、单行消息尾栏与用量弹层、运行态计时/shimmer、表格宽度、严格原文依据提示词、`analyze_paper_attachments` 当前论文隔离/单附件错误隔离/缓存预热/跨附件检索与指定附件读取、通用 `Read` 按行列切片与旧临时文件兼容、`read_paper_sections` 目录/批量读取/续读/缓存/无几何输出、章节读取卡片聚合与展开、Agent 头部目录及未加载消息分页跳转、19 个工具 descriptor 摘要均通过自动化测试。
