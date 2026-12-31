---
id: DP-071
title: Agent 运行时复用、长对话记忆优化与结束总结 UI
status: done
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

- Provider 模型规格：每个模型支持可选 `contextWindow`/`maxOutputTokens`（迁移 `0015_ai_provider_model_specs.sql` 持久化到 `model_specs_json`），后端严格校验写入、容错读取并注入 `AiProviderConfig`；`contextWindow` 决定自动 compact 阈值（未配置时沿用旧版 48K/32K/12K 回退，不受 `maxOutputTokens` 影响）；`maxOutputTokens` 约束有效输出与摘要输出上限，配置上下文窗口时还影响输入/历史预算与尾部保留。
- 使用 `rig_memory::HeuristicTokenCounter` 估算 token，并在 `dailypaper-agent` 内以 `CompactPolicy` 计算动态阈值与历史预算；按 token 预算保留最近消息并保持工具调用/结果配对；自动 compact 不再按固定消息数触发。
- 历史回放按当前模型 token budget 裁剪：优先从最新消息向前选择消息组，最新组超预算时按 UTF-8 字节预算截断文本、工具参数/结果并逐级丢弃附件或可选块，仍无法容纳则省略，始终保持工具调用/结果配对；预算允许时非法工具参数写为 `_truncated`（预算不足时降级为空参数对象），图片被丢弃的工具结果保留占位文本；再把最新 compaction 摘要（重放时按 `up_to_index` 排序并选择最大 checkpoint）按剩余预算裁剪纳入或省略；保留 `metadata.modelPrompt` 前缀缓存语义。运行保持无工具轮数硬上限，但每次模型调用前通过 Rig completion-call 钩子仅裁剪该次请求的累计历史到剩余上下文预算（优先最近消息组、保持配对；若当前 prompt 是工具结果则为配对保底保留最小前置调用结构，不改写持久化会话）。
- 自动 compact 在续聊新一轮请求开始前（当前用户消息落盘前）触发：当前模型 `contextWindow` 决定 `CompactPolicy`（未配置时沿用 48K/32K/12K 回退，不受 `maxOutputTokens` 影响）；配置上下文窗口时按扣除请求开销（system prompt、工具 schema、当前用户 prompt）后的有效历史预算检查压力。同一会话 run 通过按会话运行锁串行化，注册后即发出 `RunStart` 再等待锁（排队阶段可取消），锁表弱引用并清理空闲条目；尾部预算可容纳时保留最近工具步骤和较新轮次，最新消息自身超过尾部预算时将其纳入压缩以持续推进；摘要长度受控，且不会反复压缩已覆盖内容；LLM 摘要不可用时确定性回退覆盖整个被压缩区间并有界预算（无 24 条消息截断），`contextWindow = 1` 不下发 `max_tokens: 0`。
- 缓存并复用 Rig `Agent`：按 Provider 类型、Base URL、模型与 API Key hash 复用缓存条目；preamble、reasoning 等作为每次运行参数传入。单次运行的 `ToolRuntime`、emit、cancel、run_id、snapshot 通过 `ToolContext` scope 注入，禁止跨会话串状态。
- 运行 telemetry 包含 `model`、`durationMs`、`usage`（input/output/total/cache/reasoning）、`stepCount`、`toolCallCount`、`finishReason`，并写入 assistant message metadata 与 finish/error chunk；Rig 聚合 usage 不重复累加。
- 前端在 assistant 消息结束后展示更明确的总结区/卡片：状态、耗时、总 token、输入/输出/推理、缓存命中/写入、模型、步骤与工具调用数；流式期间不展示最终总结，旧消息缺字段时保持兼容，旧 footer 保留兼容。
- 前端设置页与首次引导支持逐模型上下文/输出长度编辑与校验、重命名/删除同步与模型发现字段级合并；同步更新 `README.md`、`docs/features/{reading-agent,onboarding-settings}.md`、`docs/architecture/{backend/{agent,ai,storage},data/sqlite,frontend/onboarding-settings}.md`、前后端索引与任务记录。

## 计划修改的共享文件

- `src-tauri/Cargo.toml`、`src-tauri/crates/dailypaper-agent/src/{runner,service,prompt,tools,protocol}.rs`
- 动态 compact 与 per-call 预算：新增 `src-tauri/crates/dailypaper-agent/src/compact.rs`，修改 `src-tauri/crates/dailypaper-agent/src/{conversation,service,runner,prompt}.rs` 与相关 Rust 测试
- Provider 模型规格与模型配置 UI：新增 `src-tauri/crates/dailypaper-storage/migrations/0015_ai_provider_model_specs.sql`，修改 `src-tauri/crates/dailypaper-storage/src/ai/providers.rs`、`src-tauri/crates/dailypaper-api/src/ai.rs`、`src/types/api.ts`、`src/composables/useProviderForm.ts`、`src/components/settings/{ProviderForm,ProviderModelDiscovery,ProviderModelList,AiProviderEditor}.vue`、`src/pages/{OnboardingPage,SettingsPage}.vue`、`tests/components/provider-model-list.test.ts`
- `packages/agent-ui-core/src/{types,reducer,messages}.ts`
- `packages/agent-ui-vue/src/{components/AgentMessage.vue,labels.ts}`
- `src/components/agent/AgentPanel.vue`、`src/i18n/modules/agent.ts`
- `tests/agent-ui/`、`tests/agent/`、`src-tauri/crates/dailypaper-agent/` 测试
- 受影响文档：`README.md`、`docs/features/{reading-agent,onboarding-settings}.md`、`docs/architecture/backend/{agent,ai,storage}.md`、`docs/architecture/{data/sqlite,frontend/onboarding-settings}.md`、`docs/frontend-index.md`、`docs/backend-index.md`、`.agent/tasks/{DP-071-agent-memory-telemetry-ui,README}.md`

## 实现记录

- Rig Agent 复用与长对话：按 Provider 类型、Base URL、模型与 API Key hash 复用 Agent，preamble/reasoning 为每次运行参数，单次运行的 `ToolRuntime`/emit/cancel/run_id/snapshot 通过运行上下文注入；历史回放使用 token budget 窗口并保持工具调用/结果配对，自动 compact 纳入工具摘要与无几何输出。
- 轮次遥测与前端总结：归一化并持久化 usage/duration/model/steps/toolCalls，新增消息结束后的总结卡片，同时保留兼容 footer；长对话采用消息/块级 memo、合并流式 delta 与分页加载。
- 文献搜索与临时 HTML：`search` 工具仅查询 PubMed/Crossref/Nature 或通过内置隐藏 WebView 渲染指定 URL；渲染内容当时保存在 `<dataDir>/agent/artifacts/<conversationId>/browser-search/<fileId>.html`，只向模型返回 `fileId`/`characterCount`/`lineCount`，不返回文件路径。当时的临时 HTML 读取工具仅接受 `fileId`（明确拒绝 `filePath`/`path`），按 `startLine`/`startColumn`/`maxLines`/`maxChars` 自主分段读取，长单行通过列继续并缓存相同范围；该工具现统一为通用 `Read` 并兼容旧 `browser-search` 临时文件。浏览器层共享串行锁、限速/退避/冷却、挑战检测与 15 分钟搜索缓存；未知公网主机仅在 `DAILYPAPER_BROWSER_ROBOTS=off` 且精确白名单命中时允许。
- 标注工具：新增 `list_annotations`、`update_annotation`、`delete_annotation`，输出不含几何；修改/删除受当前用户消息意图门控并校验论文/附件隔离。
- 前端与文档：`agent-ui-tools` 扩充到 17 个工具描述与摘要，补齐中英文文案；`AgentPanel` 在标注更新/删除后触发 `annotations-changed`；同步更新 README、功能/架构文档、前后端索引与测试。
- 消息复制（已提交于 `fbbeefd`）：抽取 `agent-ui-vue/src/clipboard.ts` 统一剪贴板 API + `execCommand` 回退；用户输入与 assistant 文本消息新增 28px 复制操作条，支持正文拼接、copied/copy failed 反馈与 1.5 秒复位，按 DeepSeek Harness 对齐 hover/focus-within 显隐、`hover: none` 常驻以及用户/助手操作顺序。

## 验证结果

- `cargo fmt --all`：通过。
- `cargo check --workspace --all-targets --offline --locked`：通过。
- `cargo test -p dailypaper-agent --offline --locked -- --test-threads=1`：71 个单元测试、6 个 conversation、3 个 pdf_context、13 个 service 测试全部通过。
- `cargo test -p dailypaper-browser -p dailypaper-api --offline --locked -- --test-threads=1`：browser 全部测试（含新增 `search.rs`、发布商查找/URL 校验）与 API 测试（含检索 URL 策略、`SearchCache` TTL/淘汰）全部通过。
- `npm run typecheck`：通过。
- `npx vitest run tests/agent-ui tests/agent --testTimeout=15000`：15 个测试文件、218 个测试全部通过。
- `git diff --check`：通过。
- 待桌面环境手工验证：真实隐藏 WebView 访问 PubMed/Crossref/Nature 与出版社页面时的渲染抓取、限流与挑战处理。

## Provider 预设、模型发现与 Agent 模型切换（2026-12-30）

### 实现记录

- 提交状态：消息复制功能已提交于 `fbbeefd`；本轮 Provider 预设、模型发现与 Agent 模型切换改动已随 `DP-071: feat: add provider discovery and agent model switching` 提交。
- Provider 预设：新增 19 个内置预设（OpenCode Go、OpenAI、Anthropic、Gemini、DeepSeek、OpenRouter、Moonshot/Moonshot CN、Z.ai/Z.ai CN、MiniMax/MiniMax CN、Groq、Mistral、Together、xAI、NVIDIA、Cerebras、Hugging Face），自动填充名称、协议与 Base URL，并保留自定义编辑能力。
- 协议区分：新增 `openai-completions`（Rig `completion()`，走 `/chat/completions`），既有 `openai-compatible` 继续使用 Rig `responses()`；新增正式迁移 `0014_ai_provider_completions.sql` 重建 `ai_providers` 以扩展旧 SQLite `CHECK` 约束并保留既有 provider 行。
- 模型自动发现：新增 `dailypaper-ai/src/discovery.rs` 与 IPC `discover_ai_models`，支持 OpenAI-compatible / OpenAI-completions、Anthropic、Gemini；请求支持通过 `providerId` 复用已保存 Provider 的配置与 Key，显式 `providerType`/`baseUrl`/`apiKey` 覆盖存储值；15 秒超时、空 ID 过滤、保序去重、最多 500 条并返回 `total`/`truncated`；错误安全分类且不泄露 API Key 或响应体，发现结果不持久化。
- 设置与引导 UI：新增 `ProviderModelDiscovery.vue`，手动触发发现，展示加载/空/失败/截断状态，支持搜索、全选/取消、32 个模型上限并保留未出现在发现结果中的已配置模型；候选模型需确认应用后才写回表单，手工模型编辑保留为兜底；编辑已有 Provider 且 Key 留空时通过 `providerId` 复用已保存 Key；切换不同预设会清空旧模型列表，选择“自定义服务”保留当前字段并显式保持自定义显示。
- Agent 对话框跨 Provider 模型切换：`AgentTauriRunRequest` / 后端 `AgentRunRequest` 新增可选 `providerId`；`AgentComposer` 支持按 Provider 分组的模型选项、忽略大小写与子序列搜索、键盘上下/Enter/Escape、`select-model` 事件，并兼容旧字符串 `modelOptions`；`AgentPanel` 从设置 Store 实时构建模型列表，持久化 `dailypaper.agentProviderId` 与 `dailypaper.agentModel`，选择失效时回退默认 Provider 有效模型，发送前捕获 Provider/model 并同时上报，窗口聚焦刷新 Provider 且共享单飞去重；Store 以代际计数忽略晚到的旧 refresh 响应。
- 文档同步：更新 `README.md`、Onboarding/Settings 与 Reading Agent 功能及架构文档、AI 与 Agent 后端架构文档、`docs/ui/design.md`、前后端索引。

### 主要文件与测试入口

- Rust 后端：`src-tauri/crates/dailypaper-ai/src/{provider,client,lib}.rs`、新增 `src-tauri/crates/dailypaper-ai/src/discovery.rs` 与 `tests/{provider,client,discovery}.rs`；`dailypaper-storage/src/ai/providers.rs`、`tests/ai_providers.rs`、新增迁移 `migrations/0014_ai_provider_completions.sql`；`dailypaper-agent/src/{protocol,service}.rs`、`tests/service.rs`；`dailypaper-api/src/{ai,lib}.rs`、`src-tauri/src/lib.rs`。
- 前端设置与引导：新增 `src/domain/aiProviderPresets.ts`、`src/components/settings/ProviderModelDiscovery.vue`；修改 `src/types/api.ts`、`src/services/{desktop,aiproviders}.ts`、`src/domain/providers.ts`、`src/components/settings/{AiProviderEditor,ProviderForm,AiProvidersSection}.vue`、`src/pages/{SettingsPage,OnboardingPage}.vue`、`src/i18n/modules/settings.ts`。
- 前端 Agent：`packages/agent-ui-tauri/src/index.ts`、`packages/agent-ui-vue/src/{types,index}.ts`、`packages/agent-ui-vue/src/components/AgentComposer.vue`、`src/components/agent/AgentPanel.vue`。
- 新增测试入口：`src-tauri/crates/dailypaper-ai/tests/discovery.rs`（7 项）、`tests/unit/domain/aiProviderPresets.test.ts`（4 项）、`tests/components/provider-model-discovery.test.ts`（9 项）。
- 扩展测试：`src-tauri/crates/dailypaper-ai/tests/{client,provider}.rs`、`dailypaper-storage/tests/ai_providers.rs`、`dailypaper-agent/tests/service.rs`、`tests/components/provider-form.test.ts`、`tests/pages/{settings,onboarding}.test.ts`、`tests/agent-ui/vue.test.ts`、`tests/agent/agent-panel.test.ts`。
- 文档：`README.md`、`docs/features/{onboarding-settings,reading-agent}.md`、`docs/architecture/backend/{ai,agent}.md`、`docs/architecture/frontend/{onboarding-settings,reading-agent}.md`、`docs/ui/design.md`、`docs/frontend-index.md`、`docs/backend-index.md`。

### 验证结果

- `npm run typecheck`：通过。
- `npx vitest run --testTimeout=15000`：85 个测试文件、1239 项测试全部通过。
- `npm run build`：通过。
- `cargo fmt --all -- --check`：通过。
- `cargo test -p dailypaper-ai -p dailypaper-storage -p dailypaper-agent -p dailypaper-api -- --test-threads=1`：全部通过（agent 100 项、ai 21 项、api 50 项、storage 76 项，共 247 项）。
- `git diff --check`：通过。

## 模型上下文/输出限制与动态 compact（2026-12-30）

### 实现记录

- 提交状态：Provider 模型规格、输出限制、动态 compact、per-call 预算、锁/取消修复、超预算最新组裁剪与前端模型规格 UI 改动已完成验证，并拆分为逻辑提交推送至任务分支；PR 状态见 #64。
- Provider 模型规格：新增迁移 `0015_ai_provider_model_specs.sql`，在 `ai_providers` 增加 `model_specs_json`；`AiProviderModelSpec` 保存每模型可选 `contextWindow`/`maxOutputTokens`（u32 正整数 `1..=4_294_967_295`）。写入路径严格校验并拒绝未知模型、空 ID、`0`、超出 `1..=4_294_967_295` 的值、同时提供时输出不小于上下文以及超过 32 条，重复模型 ID 去重；读取路径容错，过滤非法/未知/重复条目，损坏 JSON 回退空数组，超过 32 条截断。更新 Provider 省略 `modelSpecs` 且主模型变化时，存储会将旧主模型规格迁移到新主模型（即使同时提供 `models` 也执行）；旧主模型仍在最终列表时不迁移，新主模型已有规格时保留既有规格不覆盖；之后规格过滤为最终模型集合。`dailypaper-api::provider_config` 与 Agent `active_provider` 按当前选中模型读取规格并注入 `AiProviderConfig`。
- token 限制语义：`context_window` 决定自动 compact 阈值（未配置时沿用旧版 48K/32K/12K 回退，`max_output_tokens` 不改变这些回退值）；`max_output_tokens` 约束有效输出与压缩摘要输出上限，并在配置上下文窗口时影响输入预算、历史预算与尾部保留。自动 compact 不再按固定消息数触发。
- 输出限制与职责边界：`AiProviderConfig` 新增可选 `context_window`/`max_output_tokens` 与 `with_limits`；单轮完成通过 `CompletionRequest::max_tokens` 应用显式限制。Agent 服务层在运行时由 `CompactPolicy` 推导默认输出与策略，并把有效 `max_tokens` 传给 runner；runner 只按收到的值调用 Rig `.max_tokens`（仅测试用的 `execute_agent_run` 直接透传配置中的显式 `max_output_tokens`）。`context_window = 1` 等极端配置不会下发 `max_tokens: 0`。
- 动态 compact 与压缩触发：新增 `dailypaper-agent/src/compact.rs`，`CompactPolicy` 计算阈值、输入/历史预算、尾部保留与默认输出上限；续聊新一轮请求开始前、当前用户消息落盘前按 token 压力触发，配置上下文窗口时触发检查计入 system prompt、工具 schema 与当前用户 prompt 开销并使用扣除开销后的有效历史预算，未配置时按 48K 回退阈值检查；同一会话 run 由按会话运行锁串行化，注册 run 后先发出 `RunStart` 再等待锁（等待锁可响应取消，锁表保存弱引用并清理空闲条目），要求压缩区间包含 assistant、`up_to_index` 单调推进；`compaction_cutoff` 在最新消息自身超过尾部预算时纳入该消息，避免 assistant 检查阻断推进；`conversation.rs` 重放按 `up_to_index` 排序并选最大 checkpoint。LLM 摘要请求配置上下文窗口时按窗口裁剪 transcript；摘要输出上限受 `max_output_tokens` 限制，配置上下文窗口时还与窗口共同收敛；60 秒超时并支持取消；取消不写且不回退（写锁内、落盘前再次检查取消），无 Key/配置无效/超时/失败/空响应回退覆盖整个被压缩区间（无 24 条消息截断）的有界确定性摘要并合并前次摘要，最多 8000 字符。
- per-call 历史预算：运行保持无工具轮数硬上限，但 runner 在每次模型调用前通过 Rig completion-call 钩子（`on_completion_call`）按剩余上下文预算裁剪仅该次请求的累计 history（`RequestPatch::history`），最新组超预算时按 UTF-8 字节预算截断文本、工具参数/结果并逐级丢弃附件/可选块，无法容纳则省略（预算允许时非法参数写为 `_truncated`，不足时降级为空参数对象；图片被丢弃的工具结果保留占位文本），保持工具调用/结果配对并优先最近消息组；若当前 prompt 是工具结果，则为配对保底保留最小前置调用结构；仅消息数量或内容指针变化时 patch，不修改持久化会话历史或 Agent 基线。`service.rs` 每轮另用 `history_budget_for_overhead` 从输入预算扣除 system preamble、工具 schema 估算、当前用户 prompt（含图片）与安全余量，再调用 `history_messages_with_budget` 优先从最新存储消息向前选择消息组，排除本轮用户消息，超预算最新组按字节预算截断/省略；最新 checkpoint 摘要按剩余 token 预算裁剪纳入，剩余不足时省略；保留 `metadata.modelPrompt` 前缀语义。
- 前端配置：`AiProvider`/`AiProviderInput` 增加 `modelSpecs`；设置页逐模型编辑上下文/输出长度，首次引导为默认模型提供长度输入；校验 `1..=4_294_967_295` 正整数及同时填写时输出小于上下文；首次引导与设置页保存前均校验；模型重命名按行跟踪，临时重名、目标模型已存在或暂时清空时保留源规格且不覆盖已有目标，冲突消失且名称唯一后再迁移，默认切换不丢规格，删除同步清理；模型发现按字段合并候选 `contextWindow`/`maxOutputTokens`（有效候选字段优先、缺失字段保留已有值，合并后输出不小于上下文则丢弃已有最大输出长度）并保留未变化模型旧规格。
- 文档同步：更新 `README.md`、`docs/features/{reading-agent,onboarding-settings}.md`、`docs/architecture/backend/{agent,ai,storage}.md`、`docs/architecture/frontend/onboarding-settings.md`、`docs/architecture/data/sqlite.md`、`docs/frontend-index.md`、`docs/backend-index.md` 与本任务记录。

### 主要文件

- Rust：`src-tauri/crates/dailypaper-agent/src/{compact,lib,prompt,runner,service}.rs`、`dailypaper-agent/tests/service.rs`、`dailypaper-ai/src/client.rs`、`dailypaper-ai/tests/client.rs`、`dailypaper-storage/migrations/0015_ai_provider_model_specs.sql`、`dailypaper-storage/src/ai/{mod,providers}.rs`、`dailypaper-storage/src/lib.rs`、`dailypaper-storage/tests/ai_providers.rs`、`dailypaper-api/src/ai.rs`、`dailypaper-recommend/tests/preferences.rs`。
- 前端：`src/types/api.ts`、`src/composables/useProviderForm.ts`、`src/components/settings/{AiProviderEditor,ProviderForm,ProviderModelDiscovery,ProviderModelList}.vue`、`src/pages/{OnboardingPage,SettingsPage}.vue`、`src/i18n/modules/settings.ts` 及对应 Vitest（含 `tests/components/provider-model-list.test.ts`）。

### 验证结果

- `cargo fmt --all --manifest-path src-tauri/Cargo.toml -- --check`：通过。
- `cargo check --manifest-path src-tauri/Cargo.toml --workspace --all-targets --offline --locked`：通过。
- `cargo test --manifest-path src-tauri/Cargo.toml --workspace --offline --locked -- --test-threads=1`：633 项 Rust 测试全部通过。
- `cargo clippy --manifest-path src-tauri/Cargo.toml --workspace --all-targets --offline --locked -- -D warnings`：被既有无关告警 `src-tauri/crates/dailypaper-browser/src/search.rs:282`（`clippy::redundant_closure`）阻断；加 `-A clippy::redundant_closure` 后 workspace clippy 通过，本轮未修改该既有告警。
- `npx vitest run --testTimeout=15000`：86 个测试文件、1264 项测试全部通过。
- `npm run typecheck`：通过。
- `npm run build`：通过。
- `git diff --check`：通过。
