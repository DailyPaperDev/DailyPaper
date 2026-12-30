---
id: DP-071
title: Agent 运行时复用、长对话记忆优化与结束总结 UI
status: in_progress
priority: P1
area: agent
created: 2026-12-30
owner: dwpeng
branch: task/DP-071-agent-memory-telemetry-ui
claimed_at: 2026-12-30
---

# DP-071 Agent 运行时复用、长对话记忆优化与结束总结 UI

## 目标

强化 PDF 阅读 Agent 的长对话能力与可观测性：复用 Rig Agent，将每次运行状态与工具实例解耦；使用 Rig memory 的 token 计数、最近消息窗口和压缩算法控制历史体积；补全 token、耗时、步骤、工具调用和模型 telemetry；在每轮对话结束后由前端展示清晰的信息总结，而不只依赖底部小字 footer。

## 当前基线

- `runner.rs` 每次运行都重新构建 `Agent` 与工具闭包；`ToolRuntime` 被固化进 `DynamicTool`，无法安全复用跨会话 Agent。
- `history_messages` 回放最后一次 compact 之后的全部历史，没有 token budget 窗口；自动 compact 只按消息数量（24 条）和字符上限触发，无法根据模型上下文预算控制输入规模。
- `RunOutput` / `AgentStreamChunk::Finish` 只有 usage 与 duration，前端无法展示模型、步骤数、工具调用数、缓存命中率等运行级指标。
- `AgentMessage.vue` 结束时只有一行 footer，缺少专门的“本轮总结”信息区。

## 范围与验收标准

- 启用 Rig `memory` feature，复用 `rig::memory::recent::TokenBudget` 与 `rig_memory` 的 token 估算/压缩阈值逻辑，按 token 预算保留最近消息并保持工具调用/结果配对。
- `history_messages` 支持 token budget：优先保留 recent compaction 摘要，再从最新消息向前裁剪；不会把工具结果与其调用拆开；保留 `metadata.modelPrompt` 前缀缓存语义。
- 自动 compact 基于 token/消息阈值触发，保留最近工具步骤和较新的对话轮次；摘要长度受控，且不会反复压缩已覆盖内容。
- 缓存并复用 Rig `Agent`：按 provider/model/preamble/reasoning 等稳定维度复用；单次运行的 `ToolRuntime`、emit、cancel、run_id、snapshot 通过 `ToolContext` scope 注入，禁止跨会话串状态。
- 运行 telemetry 包含 `model`、`durationMs`、`usage`（input/output/total/cache/reasoning）、`stepCount`、`toolCallCount`、`finishReason`，并写入 assistant message metadata 与 finish/error chunk；Rig 聚合 usage 不重复累加。
- 前端在 assistant 消息结束后展示更明确的总结区/卡片：状态、耗时、总 token、输入/输出/推理、缓存命中/写入、模型、步骤与工具调用数；流式期间不展示最终总结，旧消息缺字段时保持兼容，旧 footer 保留兼容。
- 同步更新 `docs/features/reading-agent.md`、`docs/architecture/backend/agent.md`、`docs/architecture/frontend/reading-agent.md` 与任务索引。

## 计划修改的共享文件

- `src-tauri/Cargo.toml`、`src-tauri/crates/dailypaper-agent/src/{runner,service,prompt,tools,protocol}.rs`
- `packages/agent-ui-core/src/{types,reducer,messages}.ts`
- `packages/agent-ui-vue/src/{components/AgentMessage.vue,labels.ts}`
- `src/components/agent/AgentPanel.vue`、`src/i18n/modules/agent.ts`
- `tests/agent-ui/`、`tests/agent/`、`src-tauri/crates/dailypaper-agent/` 测试
- `docs/features/reading-agent.md`、`docs/architecture/{backend/agent,frontend/reading-agent}.md`、`.agent/tasks/README.md`

## 实现记录

- Rig Agent 复用与长对话：按 provider/model/preamble/reasoning 复用 Agent，单次运行的 `ToolRuntime`/emit/cancel/run_id/snapshot 通过运行上下文注入；历史回放使用 token budget 窗口并保持工具调用/结果配对，自动 compact 纳入工具摘要与无几何输出。
- 轮次遥测与前端总结：归一化并持久化 usage/duration/model/steps/toolCalls，新增消息结束后的总结卡片，同时保留兼容 footer；长对话采用消息/块级 memo、合并流式 delta 与分页加载。
- 文献搜索与临时 HTML：`search` 工具仅查询 PubMed/Crossref/Nature 或通过内置隐藏 WebView 渲染指定 URL；渲染 HTML 保存在 `<dataDir>/agent/artifacts/<conversationId>/browser-search/<fileId>.html`，只向模型返回 `fileId`/`characterCount`/`lineCount`，不返回文件路径。新增 `readHtml` 工具只接受 `fileId`（明确拒绝 `filePath`/`path`），按 `startLine`/`startColumn`/`maxLines`/`maxChars` 自主分段读取，长单行通过列继续并缓存相同范围。浏览器层共享串行锁、限速/退避/冷却、挑战检测与 15 分钟搜索缓存；未知公网主机仅在 `DAILYPAPER_BROWSER_ROBOTS=off` 且精确白名单命中时允许。
- 标注工具：新增 `list_annotations`、`update_annotation`、`delete_annotation`，输出不含几何；修改/删除受当前用户消息意图门控并校验论文/附件隔离。
- 前端与文档：`agent-ui-tools` 扩充到 17 个工具描述与摘要，补齐中英文文案；`AgentPanel` 在标注更新/删除后触发 `annotations-changed`；同步更新 README、功能/架构文档、前后端索引与测试。
- 消息复制：抽取 `agent-ui-vue/src/clipboard.ts` 统一剪贴板 API + `execCommand` 回退；用户输入与 assistant 文本消息新增 28px 复制操作条，支持正文拼接、copied/copy failed 反馈与 1.5 秒复位，按 DeepSeek Harness 对齐 hover/focus-within 显隐、`hover: none` 常驻以及用户/助手操作顺序。

## 验证结果

- `cargo fmt --all`：通过。
- `cargo check --workspace --all-targets --offline --locked`：通过。
- `cargo test -p dailypaper-agent --offline --locked -- --test-threads=1`：71 个单元测试、6 个 conversation、3 个 pdf_context、13 个 service 测试全部通过。
- `cargo test -p dailypaper-browser -p dailypaper-api --offline --locked -- --test-threads=1`：browser 全部测试（含新增 `search.rs`、发布商查找/URL 校验）与 API 测试（含检索 URL 策略、`SearchCache` TTL/淘汰）全部通过。
- `npm run typecheck`：通过。
- `npx vitest run tests/agent-ui tests/agent --testTimeout=15000`：15 个测试文件、218 个测试全部通过。
- `git diff --check`：通过。
- 待桌面环境手工验证：真实隐藏 WebView 访问 PubMed/Crossref/Nature 与出版社页面时的渲染抓取、限流与挑战处理。
