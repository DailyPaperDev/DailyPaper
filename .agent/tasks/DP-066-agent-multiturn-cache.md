---
id: DP-066
title: Agent 多轮上下文缓存、去重读取与原文坐标自动计算
status: done
priority: P1
area: agent
created: 2026-12-29
owner: dwpeng
branch: task/DP-066-agent-multiturn-cache
claimed_at: 2026-12-29
---

# DP-066 Agent 多轮上下文缓存、去重读取与原文坐标自动计算

## 目标

增强 PDF 阅读 Agent 的多轮能力与上下文缓存效率，并让模型只接触论文原文：取消 12 轮硬上限，保留工具调用与结果的完整历史，稳定系统提示词与工具列表以复用 Provider 前缀缓存，缓存并复用已读取的页面/检索结果，同时把高亮、导航与快照的坐标计算全部收口到后端，模型只传入精确原文。

## 当前基线

- `runner.rs` 固定 `MAX_AGENT_TURNS = 12`，长任务会被硬截断。
- `prompt.rs::history_messages` 只回放 user/assistant 纯文本、丢弃所有 `dynamic-tool` 调用与结果，并在超过 40 条时截断；上一轮实际发送给模型的 `[Current PDF context]` 用户提示没有持久化，下一轮无法保持前缀一致。
- `build_system_prompt` 把当前页、响应语言、Library 状态与参考文献数量放进系统提示词；`highlight_passage` 又根据当前消息是否要求高亮而动态注册，导致多轮请求的 system/tools 前缀频繁变化，破坏 Provider 缓存。
- `read_page`/`search_paper`/`get_figure`/`locate_region`/`highlight_passage`/`focus_pdf`/`request_snapshot` 的工具输出或输入暴露 `bbox`/`rect`/`quads`/`elementId`/`imageId`，模型需要读取并回传坐标；同一只读调用也没有结果缓存，历史被丢弃后每轮都会重新读取论文。
- `GenerationOptions` 未设置 `CacheRetention` 或 `cache_key`，OpenAI Responses 等 Provider 无法按会话路由前缀缓存。

## 范围与验收标准

- 取消 Agent 工具循环的 12 轮硬限制（以 `usize::MAX` 表达无轮数上限），保留 300 秒整次运行超时、取消信号与防御性 `MaxTurns` 错误映射。
- 系统提示词只保留稳定文档身份与规则；当前页、语言、Library 状态、参考文献数量、选区/焦点摘要移入每轮用户上下文；工具列表始终注册 `highlight_passage`，仅在 handler 内校验当前消息是否明确要求高亮。
- `GenerationOptions` 使用 `CacheRetention::Short`、会话 `cache_key` 与 `OnUnsupported::Ignore`，并在 runner 测试中验证。
- 用户消息持久化时在 `metadata.modelPrompt` 保存本轮实际发送的完整用户提示；历史重建优先复用该提示以保持前缀一致。
- `history_messages` 不再截断 40 条，按 `step-start` 重建每步 Assistant 文本与工具调用，并追加配对的 `Message::tool_results`；错误/未完成调用补齐错误结果；忽略 reasoning 与 `source-document` 几何；对旧会话中的坐标/元素 ID 字段在回放前剥离，并通过 `rig::conversation::pairing::validate` 验证。
- 只读工具 `read_page`/`search_paper` 增加会话内与跨轮历史预热的结果缓存；重复完全相同的读取返回缓存结果并附带复用提示，避免重复解析与重复读取。
- 自动 compact 摘要包含工具调用与精简结果，不再只保留纯文本；保留最近消息与工具步骤。
- 模型可见的工具输入/输出不再包含 `bbox`/`rect`/`quads`/`elementId`/`imageId`/页面尺寸/元素 ID：`read_page` 只返回有序原文与图片占位；`search_paper`、`open_cited_paper` 只返回页码与原文；`highlight_passage` 只接受精确 `quote`，后端自动定位并写入 quads/bbox；`focus_pdf`/`request_snapshot`/`locate_region`/`get_figure` 改为按页码与引文/图号/图注定位，内部计算坐标但不回传模型。
- 前端兼容旧会话中的几何字段；新 `focus_pdf` 输出通过 `quote`/`figureNumber` 驱动 `PdfViewer` 自行搜索定位；pending 高亮卡片在无 `bbox/quads` 时通过 `pageIndex + quote` 跳转。
- 更新 `README.md`、`docs/features/reading-agent.md`、`docs/features/paper-reading.md`、`docs/architecture/backend/agent.md`、`docs/architecture/frontend/reading-agent.md` 与任务索引。

## 计划修改的共享文件

- `src-tauri/crates/dailypaper-agent/src/{runner,prompt,tools,service}.rs`
- `packages/agent-ui-tools/src/index.ts`、`src/components/agent/AgentPanel.vue`、`src/components/paper/PdfViewer.vue`、`src/i18n/modules/agent.ts`
- `tests/agent-ui/`、`tests/agent/`、`src-tauri/crates/dailypaper-agent/tests/`
- `README.md`、`docs/features/{reading-agent,paper-reading}.md`、`docs/architecture/{backend/agent,frontend/reading-agent}.md`、`.agent/tasks/README.md`

## 实现记录

- `runner.rs`：取消 12 轮硬上限，改为 `UNLIMITED_AGENT_TURNS = usize::MAX`；保留 300 秒整次运行超时、取消信号与 `PromptError::MaxTurns` 防御性映射；`GenerationOptions` 设置 `CacheRetention::Short`、会话级 `cache_key` 与 `OnUnsupported::Ignore`。
- `prompt.rs`：系统提示只保留论文身份与稳定规则，动态上下文移入 user prompt；移除模型输入中的页面尺寸/rotation/viewport/rect/elementId 等几何；用户历史优先复用 `metadata.modelPrompt`；历史不再截断 40 条，按 `step-start` 重建 Assistant 文本/工具调用并配对 tool results，补齐失败调用，剥离旧几何字段并通过 Rig 配对校验；`summary_text` 将工具步骤与精简输出纳入 compact；系统提示明确要求复用历史与 `cacheHit` 结果。
- `tools.rs`：`ToolRuntime` 增加会话 `read_cache`，`read_page`/`search_paper` 成功结果缓存并在命中时返回 `cacheHit=true`、`reuseHint`；`prewarm_read_cache` 从历史成功调用预热并按输出推断默认页；模型可见工具 schema 与输出全部移除 `bbox`/`rect`/`quads`/`elementId`/`imageId`；`highlight_passage` 始终注册并按当前消息门控，只接受精确 `quote`，由后端跨 span 匹配并计算 quads/bbox；`get_figure`/`locate_region`/`focus_pdf`/`request_snapshot` 改用 quote 或图号/图注选择器，内部计算坐标但不回传模型。
- `service.rs`：接入稳定系统提示与动态用户上下文；用户消息持久化 `metadata.modelPrompt`；仅在同附件续问时预热读取缓存；compact 使用含工具步骤的摘要；高亮工具保持注册并通过 `allow_highlight` 门控。
- 前端：`agent-ui-tools` 摘要改为 quote/图号/图注且移除坐标摘要；`AgentPanel` 解析 `focus_pdf` 的 quote/figure/kind 并兼容旧 rect；`PdfViewer` 规范化 `Figure 2`/`Figure 3A` 等图号查询；i18n 工具描述改为原文与图号语义；pending 标记卡片在无几何时使用 `pageIndex + quote` 跳转。
- 文档：同步 `README.md`、`docs/features/{reading-agent,paper-reading}.md`、`docs/architecture/{backend/agent,backend/pdf,frontend/reading-agent}.md` 与任务索引。

## 验证结果

- `http_proxy= ... cargo test -p dailypaper-agent --offline --locked -- --test-threads=1`：57 个单元测试 + 6 个 conversation 集成测试 + 3 个 pdf_context 集成测试 + 13 个 service 集成测试全部通过。
- `cargo fmt --all -- --check`、`cargo metadata --offline --no-deps --locked`、`cargo check --workspace --all-targets --offline --locked`、`cargo clippy --workspace --all-targets --offline --locked -- -D warnings` 全部通过。
- `http_proxy= ... cargo test --workspace --offline --locked -- --test-threads=1`：workspace 全部测试通过。
- `npm run typecheck`、`npm run build` 通过。
- `npm run test:css -- --testTimeout=15000`：8 个文件、140 个测试通过。
- `npm test -- --testTimeout=15000`：83 个文件、1201 个测试通过。
- `git diff --check` 通过。

## 待确认项

无。
