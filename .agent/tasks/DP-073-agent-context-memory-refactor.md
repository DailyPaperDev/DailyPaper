---
id: DP-073
title: Agent 上下文引擎与长期记忆系统重构
status: done
priority: P0
area: agent
created: 2026-12-31
owner: dwpeng
branch: task/DP-073-agent-context-memory-refactor
claimed_at: 2026-12-31
---

# DP-073 Agent 上下文引擎与长期记忆系统重构

## 目标

将当前分散在 `compact.rs`、`prompt.rs`、`runner.rs`、`service.rs` 和 `tools.rs` 中的上下文处理，重构为一套分层、可解释、可恢复的上下文引擎，并从头设计不需要 embedding 依赖的长期记忆系统，整体对齐 Codex 和 DeepSeek Harness 的核心做法：

- 原始会话日志永久追加保存；模型看到的是可重建的上下文投影，压缩和裁剪不删除原始历史。
- 系统前缀、论文上下文、固定目标、召回记忆、压缩 checkpoint、最近消息和当前轮上下文分层组装，并优先复用 prompt cache。
- 工具结果统一经过 token 预算治理：超限先确定性裁剪，再落盘并通过 `Read` 按需回读，不把大结果直接塞进上下文。
- 上下文压力在请求前、工具循环中、provider 溢出后和用户手动触发时都能处理；溢出可恢复且不会无限重试或重复执行工具。
- 记忆按 `user / paper / conversation` 作用域组织，支持证据引用、去重、更新、冲突保留和混合召回；中文和英文都能获得稳定召回。
- 前端可查看上下文占用、压缩状态、压缩前后的 token 和本轮使用的记忆，并可手动压缩、管理记忆。

## 当前基线

- `compact.rs` 已有 `CompactPolicy`、按上下文窗口推导的阈值/历史/尾部预算、LLM compaction summary、旧 summary 合并、确定性 fallback、取消和压缩输入输出预算；token 估算仍统一使用 `HeuristicTokenCounter`。
- `prompt.rs` 已把稳定系统规则与当前页/选区等动态用户上下文分开，并能按 token 预算从新到旧回放历史、保持 tool-call/tool-result 配对。
- `runner.rs` 已有 Rig 多轮工具循环、无轮数硬上限、300 秒总超时、`ContextBudgetHook` 单次请求历史裁剪、会话级 cache key 和部分 provider 的 `CacheRetention::Short`。
- `service.rs` 已在新一轮开始前触发自动 compact，按会话串行化 run，LLM 摘要不占用全局写锁，并在取消和并发写时做一致性检查。
- `conversation.rs` 使用追加式 JSONL 分段 + zstd，保留原始消息和 compaction 记录；目前没有显式的上下文事件（prune/spill/overflow/pinned state）。
- `tools.rs` 有 19 个工具；`Read` 已统一读取临时文本并只接受 `fileId`；各工具有各自的字符/行数上限，但没有统一的工具结果治理策略。
- `dailypaper-storage` 已有 `agent_conversations`、`agent_message_index` 和 `agent_message_fts`（FTS5 `unicode61` + LIKE 回退），用于会话列表和消息搜索；没有论文级长期记忆、实体索引或记忆来源表。
- `followups.rs` 已有回复后最多 3 个延伸问题的隐藏补全、对话/论文/compaction 上下文裁剪、并发去重与 metadata 持久化；目前是独立请求，尚未与长期记忆提取合并为 post-turn maintenance。
- 前端已有工具卡片、usage/耗时展示和压缩字段类型，但没有 context meter、手动压缩入口、compaction checkpoint 卡片或记忆管理 UI。

## 非目标与硬约束

- 本次不引入 embedding 或向量数据库；召回先用 SQLite FTS5、实体索引、元数据和词法混合排序实现。保留 `MemoryRetriever` 抽象，后续可替换为其他检索后端，但不作为本任务依赖。
- 外部搜索/网页内容不能作为当前论文的 proof，不得因为写入记忆而绕过论文引用依据；记忆只是线索和索引，生成引用前仍需回读原始论文/附件证据。
- 原始 JSONL 消息、工具载荷和 compaction 记录不删除；prune、spill、compact 只替换模型可见投影，或把完整内容移到可回读的 artifact。
- 不设模型工具轮数硬上限；上下文压力通过 token budget、请求超时和溢出恢复控制，不能通过“跑够 N 轮就停”规避。
- 保持旧 JSONL 可读、旧会话可继续；新增字段使用 serde 默认值，未知事件行在旧读取逻辑中应被安全跳过。
- 不照搬 DeepSeek Harness 的配色或视觉语言；新增 UI 使用 DailyPaper 主题 token，兼容 light/dark、最小宽度和 reduced-motion。

## 目标架构

```text
Conversation JSONL (append-only, authoritative)
  ├─ Meta / Message
  ├─ Compaction checkpoints
  └─ ContextEvent: prune / spill / overflow / pinned-state / memory-recall
                 │
                 ├── SQLite message search mirror (FTS5)
                 └── SQLite memory store (FTS5 word + trigram + entities)
                                  │
                                  ▼
                          ContextManager
        ┌───────────────────┼────────────────────┐
        │                   │                    │
   BudgetPolicy       ToolResultGovernor   CompactionEngine
   UsageAnchor         (spill / prune)      (auto / manual / overflow)
        │                   │                    │
        └───────────────────┴────────────────────┘
                            │
                            ▼
                      ContextView
              (ordered layers + token census)
                            │
                            ▼
                    Rig Agent completion
```

### 1. 上下文投影分层

每次模型请求都从原始日志和外部记忆重建 `ContextView`，固定按以下顺序组装：

1. **全局系统前缀**：Agent 身份、引用规则、工具使用规则；尽量静态，并带 `PROMPT_VERSION`。
2. **论文工作区**：当前论文/附件元数据、DOI、页数、可用附件摘要；同一论文会话保持稳定。
3. **固定状态**：当前阅读目标、用户显式约束（语言、只依据原文等）、未完成任务、待确认标注。
4. **召回记忆**：本轮按需召回的论文级/会话级/用户级记忆，带 memory ID 和证据来源摘要。
5. **最新 compaction checkpoint**：摘要、覆盖的消息范围、保留的关键证据和未解决问题。
6. **最近原始消息**：从新到旧装入预算，保持 tool-call/tool-result 配对；旧工具结果先经过裁剪/落盘。
7. **当前轮上下文**：当前用户消息、当前页、选区、焦点、语言、附件图片引用和运行时状态。

稳定层在前，易变层在后；`current page/selection` 只进入当前轮，不进入系统前缀。每次请求保存 `ContextView` 的层大小和 token 估算（不持久化完整 prompt 到普通日志），供 UI 和调试使用。

### 2. 预算与 token 估算

统一由 `BudgetPolicy` 计算：

```text
W = context_window
O = max_output_tokens 或 min(W / 8, 8192)
headroom = clamp(W / 4, 1024, 32768)
threshold = min(0.9 * W, W - max(headroom, O))
input_budget = min(threshold, W - O)
safety = clamp(input_budget / 10, 256, 4096)
history_budget = max(0, input_budget - request_overhead - safety)
retain_tail = min(clamp((W - O) * 0.16, 0, threshold / 2), history_budget)
```

- 未配置 `context_window` 时保持旧版兼容回退：threshold 48K、history 32K、retain 12K。
- `request_overhead` 至少包含系统前缀、工具 schema、当前轮 prompt；工具 schema 随动态工具分组实时计算。
- 工具结果内联上限：`clamp(history_budget / 8, 512, 6000)` tokens；旧工具结果保留目标：`clamp(inline_limit / 4, 128, 1500)` tokens。
- 记忆注入预算：`clamp(history_budget / 20, 200, 1200)` tokens，最多注入 6–8 条；固定状态单独限制在约 300 tokens。
- compaction 输入和输出分别受剩余输入预算、`max_output_tokens` 和摘要字符/token 上限约束，不能再次把摘要请求撑爆。
- 估算器在 `HeuristicTokenCounter` 基础上增加 CJK 友好计法（中文按字符估算，ASCII 按字节估算），并接入 provider 返回的 `prompt_tokens` 作为 `UsageAnchor` 校准；使用 EWMA 更新估算比例，避免中文和长工具结果严重低估。
- 每次 provider usage 返回后更新校准状态；溢出错误同时作为保守上限信号，下一次请求降低可用历史预算。

### 3. 工具结果治理

在工具注册表中为每个工具声明 `ToolResultPolicy`：

- `max_inline_tokens`：单次结果进入模型上下文的上限。
- `critical_fields`：即使超限也必须保留的结构字段，例如 `pageNumber`、`figureLocations`、`matches` 数量、`cacheHit`、`evidenceRefs`。
- `spill_enabled`：是否允许把完整结果写入会话 artifact。
- `prune_priority`：上下文压力下先裁剪哪些旧工具结果。
- `image_policy`：图片只保留 artifact/fileId 引用，不把 base64 或大图重复塞入历史。

统一输出 envelope 保留工具原有语义字段，并在超限时增加：

```json
{
  "truncated": true,
  "fileId": "spill-...",
  "characterCount": 123456,
  "lineCount": 2048,
  "tokenEstimate": 31200,
  "head": "...",
  "tail": "...",
  "omitted": "...",
  "readHint": "Call Read with this fileId and choose startLine/maxLines/maxChars."
}
```

- 完整原始结果保存到会话级 artifact，`Read` 继续是唯一通用文本回读工具，只接受 `fileId`，不接受路径。
- 在大结果进入模型前执行确定性的 `prune`：较旧的结果超过阈值时保留有序 head/tail，中间替换为明确的 omission marker；原始内容仍在 JSONL/artifact 中。
- 先做无需模型的确定性 prune，再考虑 LLM compaction；不把所有大结果都交给摘要模型。
- `read_page`、`search_paper`、`read_paper_sections`、`analyze_paper_attachments`、`search` 和 `Read` 共享这套治理；工具自己的旧截断逻辑收敛到 policy，不保留多套不一致规则。

### 4. Compaction 与溢出恢复

将 `compact.rs` 升级为 `CompactionEngine`，自动、手动和溢出恢复共用同一套契约：

- **触发点**：续聊前、`AgentHook::on_completion_call` 每次模型调用前（Rig 0.47.2 的该 hook 是 async）、provider 返回长度错误后、用户手动触发时。
- **选择范围**：只压缩已覆盖区间之后、且不拆分工具调用/结果的连续消息段；默认保留尾部 `retain_tail`，最新消息自身超预算时纳入压缩以保证推进。
- **摘要要求**：保留用户目标、关键结论、证据引用（页码/引文/图表/附件）、未解决问题、待执行任务和仍需使用的 fileId；合并前次摘要中仍有效的事实；禁止编造证据。
- **Checkpoint**：`AgentCompaction` 在保留旧字段的同时新增可选的 `coveredMessageIds`、`sourceMessageIds`、`tokenBefore`、`tokenAfter`、`toolResultLimits`、`policyVersion`、`usage`、`status`。
- **事务与锁**：JSONL 增加 `compaction/start` 与 `compaction/end` 事件，配合进程内会话锁；崩溃遗留的无 end start 在下次加载时识别为 orphan 并忽略，不阻塞会话。LLM 摘要期间不持有全局写锁，只在提交 checkpoint 时短暂持有。
- **失败回退**：LLM 摘要不可用、超时、格式错误或取消时，按约定回退到覆盖整个压缩区间的确定性摘要；取消不写入任何新 checkpoint。
- **溢出恢复**：识别 provider 的 length/context-overflow 错误（不仅是 `AiErrorCategory::Length`，也包括兼容 provider 返回的文本模式）。恢复顺序为：裁剪旧工具结果 → compact → 丢弃附件/可选块 → 以缩减后的 `max_tokens` 重试一次。若工具循环已经执行过步骤，从 `RunLedger` 继续，不能重新执行已完成的工具调用。单次请求最多恢复一次，单次 run 设置恢复上限，避免死循环。
- **手动压缩**：与自动压缩共用引擎，但可在低于阈值时强制压缩已有区间；不压缩当前未回答的用户消息，返回压缩前后的 status 给 UI。

### 5. 长期记忆系统

不依赖 embedding，采用“结构化记忆 + 证据来源 + 双 FTS5 索引 + 实体/元数据混合召回”。

#### 作用域与类型

- `conversation`：当前会话的临时决策、未解决问题、用户本轮偏好。
- `paper`：同一论文跨会话共享的事实、方法、结果、图表解释、用户关注点、标注决策。
- `user`：全局语言、引用风格、阅读目标和稳定偏好。

记忆类型：`fact`、`decision`、`preference`、`question`、`summary`、`entity`。每条记忆至少包含：

- `id`、`scope`、`scopeId`、`kind`、`text`、`normalizedText`、`fingerprint`。
- `importance`（0–1）、`confidence`（0–1）、`status`（`active` / `superseded` / `archived`）。
- `sources`：`paper_page`、`paper_section`、`figure`、`attachment_page`、`annotation`、`message`、`compaction`、`web`；每个来源包含可回读的 ID、页码、引文或消息 ID。
- `createdAt`、`updatedAt`、`lastRecalledAt`、`supersededBy`、`metadata`。

论文级事实必须至少有一个 `paper/attachment` 来源；没有可验证论文来源的候选只保存为草稿或丢弃，不进入自动召回。`web` 来源不能作为论文 scope 的 proof。

#### 写入与去重

- 新增 `PostTurnMaintenance`（主回答成功且未被取消后异步运行）：当延伸问题或记忆至少一个开启时，复用同一次隐藏补全调用，输出结构化 `followUpQuestions` 和 `memoryCandidates`；两个开关都关闭时不发请求。字段独立校验，任一字段失败不影响主回答或另一个字段。
- 候选记忆由后端绑定 `paperId`、`conversationId`、`runId` 和当前工具证据 ledger；验证页码/引文/附件/消息存在后才写入。用户明确说“记住”时，Agent 可调用 `remember` 工具，来源绑定当前用户消息和当前轮证据。
- 去重：先用规范化文本 + kind + scope 的 fingerprint 精确合并，再用 token Jaccard 近似去重；合并时补全来源、取较高 importance/confidence。
- 冲突不静默覆盖：同一实体/问题出现冲突事实时保留双方并标记 `conflict`，高置信/较新记录优先注入，`read_memory` 可看到双方和来源。
- 删除会话时删除该会话的 conversation memory，并移除其作为 paper memory 的来源；paper memory 在没有其他来源时归档/删除。用户级偏好不随会话删除。

#### 召回

1. 查询构造：当前用户消息 + 最近 1–2 轮对话 + 当前论文标题/DOI + 当前选区/页 + 当前轮工具证据。避免把整段旧历史当作查询。
2. 候选生成：`agent_memory_fts_word`（`unicode61 remove_diacritics 2`）处理英文词/短语，`agent_memory_fts_trigram`（`trigram`）处理中文和子串；短于 3 字符或 FTS 不可用/报错时回退 `LIKE`；实体表做精确实体匹配。
3. 混合排序：初始权重建议为 `0.45 * lexical + 0.20 * scope + 0.10 * recency + 0.10 * importance + 0.07 * confidence + 0.08 * entity`（另加证据完整度小权重），BM25 分数先归一化、时间使用半衰期衰减、实体同时匹配规范化名称与论文别名；去重后做多样性抑制，不依赖 embedding。权重通过离线评测调整，不写死在 prompt 中。
4. 注入：只把前 6–8 条、总预算内的短记忆注入“召回记忆”层，并附 memory ID 和来源摘要；完整记录通过 `read_memory` 查看，原始证据通过论文/附件/会话工具回读。
5. 默认不调用 LLM rerank；后续如发现复杂查询召回不足，再增加可选 rerank 开关，不能把额外模型调用放在默认关键路径。
6. 评测：建立中英文混合的离线查询/记忆基准，记录 Recall@5、MRR、nDCG@5 和引用证据覆盖率；合并前要求相对现有 LIKE/FTS 基线无指标回退。

### 6. 工具面决策

新增：

- `search_memory`：按查询、作用域、类型返回短记忆命中、分数、来源数量和 memory ID。
- `read_memory`：按 `memoryId` 返回完整记忆、冲突状态和全部证据来源。
- `remember`：仅在用户明确要求记住，或 Agent 需要保存已由当前工具证据验证的长期结论时调用；后端校验并可合并去重。
- `search_history`：在同论文历史对话中按消息检索，返回 conversationId、messageId、role、snippet 和分数。

重构：

- `Read`：继续保持只接受 `fileId`，统一读取 search 临时文本、工具 spill artifact 和会话 artifact；返回行/字符/token 统计和续读定位。
- `read_paper_conversation`：保留旧参数兼容，新增 `messageId` 及前后窗口参数，便于从 `search_history` 命中处读取上下文。
- `search`：查询和 URL 模式都使用统一工具结果治理；URL 渲染文本继续落临时文件，并可在超大时返回 spill metadata。
- `read_page`、`search_paper`、`read_paper_sections`、`analyze_paper_attachments`、`get_figure`、`locate_region`、`request_snapshot`：保留原语义和引用定位，统一返回 token/截断/证据元数据；图片只回 artifact 引用，不回内联 base64。
- 标注 CRUD 工具：保持当前轮显式意图门控，输出保持小结构，不纳入大结果 spill。

保留与不删除：

- 保留全部 19 个现有论文阅读、检索、附件、导航和标注工具，避免破坏已有会话和提示词行为。
- 删除旧工具各自的临时截断实现和重复的大文本处理，统一迁移到 `ToolResultGovernor`；不再删除任何模型可见的论文能力工具。
- 通过 Rig `RequestPatch::active_tools` 做保守的工具分组门控：核心读取工具始终可用；记忆工具仅在记忆开启且相关时暴露；标注工具在用户明确涉及标注时暴露；任何门控不确定时保留完整核心集合。`list_paper_conversations` 与 `search_history` 暂时都保留，若后续 telemetry 证明重复再在下一个版本评估合并。

### 7. IPC、事件与 UI

新增/扩展后端能力：

- `get_agent_context_status(conversationId)`：返回模型窗口、输出预留、各层 token、已用比例、是否压缩中、最近 checkpoint 和记忆数量。
- `compact_agent_conversation(conversationId, mode)`：触发手动压缩并返回压缩前后 token 状态；运行中和 pending 用户消息时返回可解释的拒绝结果。
- `search_agent_memories` / `list_agent_memories` / `delete_agent_memory` / `reset_agent_memories`：记忆管理，按 paper/conversation/user 作用域隔离。
- 运行流增加轻量的 `context-status` 事件，用于更新上下文占用和压缩状态；不把完整系统 prompt 推给前端。
- assistant 消息 metadata 增加 `context`（估算/实际 token、memory IDs 摘要、checkpoint ID），与现有 usage/duration 去重展示，不重复堆叠同一信息。

前端：

- Agent 头部加入 context meter/占用指示，点击打开 `AgentContextPanel`，展示各层 token、压缩状态、最近 checkpoint 和“立即压缩”。
- 对话流中加入可折叠的 compaction checkpoint 卡片（摘要、覆盖消息数、压缩前后 token、模型和创建时间），明确指出原始消息仍可回看。
- 增加记忆使用摘要/面板，可查看本轮使用的 memory、按论文搜索/删除记忆；记忆开启但暂时没有命中时不显示噪声。
- 设置页增加 `Agent 记忆` 与 `自动压缩` 开关；关闭记忆后不自动召回、不自动提取，也不暴露记忆工具。样式遵循 DailyPaper 主题 token、light/dark、键盘可访问和 reduced-motion。

### 8. 数据模型与迁移

JSONL（兼容扩展）：

- 保留 `Meta`、`Message`、`Compaction` 事件；`AgentCompaction` 仅新增可选字段，旧会话可继续读取。
- 新增 `ContextEvent` 行类型：`compaction/start`、`compaction/end`、`tool-result/pruned`、`tool-result/spilled`、`context/overflow`、`pinned-state`、`memory/recalled`。未知行当前读取器会跳过，因此旧版本不会因新事件损坏历史；新版本对缺失字段使用默认值。
- 原始消息、工具调用、工具结果、完整 spill artifact 均保留可回读标识；投影重建可重复执行且结果确定。

SQLite migration `0016_agent_memory.sql`：

- `agent_memories`：记忆主表（scope、scope_id、kind、text、normalized_text、fingerprint、importance、confidence、status、conflict、source_count、时间戳、metadata_json）。
- `agent_memory_sources`：记忆到消息/论文/附件/页面/引文/图表的来源关系，带 `conversation_id` 便于删除和隔离。
- `agent_memory_entities`：规范化实体与 memory_id 映射。
- `agent_memory_fts_word`：FTS5 `unicode61 remove_diacritics 2`。
- `agent_memory_fts_trigram`：FTS5 `trigram`，用于中文和子串检索；启动时探测 SQLite 支持，失败时退回 `unicode61` + LIKE。
- 索引按 paper/scope/kind/updated_at/status 建索引；memory 写入、合并、来源更新、FTS 同步和删除放在同一个 SQLite transaction 中。
- 迁移测试覆盖新库初始化、旧库升级、原会话/标注数据不丢失、FTS 重建与失败恢复。

### 9. 模块重构计划

新增 `src-tauri/crates/dailypaper-agent/src/context/`：

- `mod.rs`：`ContextManager` 编排入口和对外状态结构。
- `budget.rs`：`BudgetPolicy`、`UsageAnchor`、CJK/ASCII 估算器和 token census。
- `projection.rs`：分层 `ContextView` 构造、历史组配对、prompt cache 稳定前缀。
- `tool_result.rs`：`ToolResultPolicy`、统一 envelope、spill/prune。
- `compaction.rs`：引擎、cutoff、summary、fallback、checkpoint、锁与恢复。
- `overflow.rs`：provider 错误分类、RunLedger 恢复和重试上限。
- `memory.rs`：记忆候选校验、去重、召回、预算注入和 `MemoryRetriever` 抽象。

配套改动：

- `conversation.rs` 增加事件类型、compaction 扩展和安全的旧格式回放。
- `runner.rs` 用 `ContextControllerHook` 替换 `ContextBudgetHook`，在 `on_completion_call` 调用投影/必要时压缩，并把 RunLedger 交给溢出恢复。
- `service.rs` 负责会话锁、手动压缩、后台 post-turn maintenance、记忆服务和上下文状态查询。
- `prompt.rs` 拆出稳定前缀与当前轮上下文，历史预算逻辑迁入 `context/projection.rs`。
- `tools.rs` 增加统一工具策略表和新工具；逻辑稳定后再按职责拆成 `tools/` 子模块，避免机械搬移和功能改动混在一起。
- `dailypaper-storage` 新增 `agent_memory.rs`、迁移 `0016_agent_memory.sql` 和对应测试。
- `dailypaper-api`、前端 types/service/store/组件、i18n、设置页和文档按变更矩阵同步。

## 实施阶段

建议在同一任务分支内按可独立合并的四个 slice 推进，每一步都保持可编译、可测试、旧数据可读：

### M1：Context foundation

- 增加 `context/budget.rs`、`context/projection.rs` 和上下文状态结构。
- 接入 `UsageAnchor`、CJK 估算、动态工具 token 统计、`ContextView` 分层。
- 保留现有 compact 行为作为 fallback，先通过投影状态和测试锁定不变量。

### M2：工具治理、Compaction 与溢出恢复

- 增加 `ToolResultPolicy`、统一 spill envelope、`Read` 回读和确定性 prune。
- 重构 `CompactionEngine`：自动/手动/溢出共用契约、checkpoint 扩展、compaction 锁和 orphan 处理。
- 接入 `ContextControllerHook` 与 RunLedger 溢出恢复；补 mock provider 的 length error 恢复测试。

### M3：记忆系统

- 迁移 `0016_agent_memory.sql`，完成存储、FTS word/trigram、实体索引和来源校验。
- 实现 `PostTurnMaintenance`（与延伸问题生成共享隐藏调用或独立降级）、记忆去重/冲突、混合召回。
- 新增 `search_memory`、`read_memory`、`remember`、`search_history`；扩展 `read_paper_conversation`；接入自动上下文注入。
- 增加中英文召回基准和论文隔离/删除清理测试。

### M4：UI、设置与文档

- 增加 context meter、上下文面板、手动压缩、compaction checkpoint 卡片、记忆管理和设置开关。
- 完善 assistant 消息 context metadata 与工具 spill 展示；补齐 i18n、主题 token、reduced-motion 和可访问性测试。
- 更新 `README.md`、`docs/features/reading-agent.md`、`docs/architecture/backend/agent.md`、`docs/architecture/frontend/reading-agent.md`、`docs/architecture/data/sqlite.md`、`docs/ui/design.md` 和二级索引。

## 验收标准

- 8K、32K、128K、1M 和未配置窗口的预算计算都有单元测试；阈值、输出预留、安全余量、尾部保留和历史预算在极端值下不出现负数、零 `max_tokens` 或无限压缩。
- 大工具结果超过内联预算时必定 spill，模型上下文只看到有界 envelope；通过 `Read(fileId)` 能精确读回完整结果；工具调用/结果配对不被破坏。
- provider 返回上下文溢出或 max-token 错误时，最多执行一次恢复重试，不重复执行已完成工具调用，不无限循环；无法恢复时给出可操作错误。
- 自动、手动和溢出 compaction 共用引擎；并发 run 不产生重复 checkpoint；取消不留半成品；崩溃遗留 orphan lock 不影响下次加载；摘要保留目标、证据、未解决问题和来源范围。
- 记忆只写入带可验证来源的记录；同一论文跨会话可召回，跨论文不可读取；删除会话会清理 conversation memory 并正确处理 paper memory 来源；关闭记忆后零召回、零提取、无记忆工具。
- 中文和英文查询都能命中 FTS5 trigram/word 索引；短查询和 FTS 不可用时有 LIKE 回退；离线评测的 Recall@5、MRR、nDCG@5 不低于基线。
- 前端可看到上下文占用、压缩状态和 checkpoint；可手动压缩并查看压缩前后 token；记忆管理满足 DailyPaper 主题、light/dark、键盘操作和 reduced-motion 规范。
- 旧 JSONL/旧 SQLite 数据可继续加载；迁移不破坏原数据；所有新增/修改接口有 Rust 单元/集成测试和前端 store/组件测试。

## 风险与实现决策

- **Rig hook 异步能力**：已确认当前 `rig-agent 0.47.2` 的 `AgentHook::on_completion_call` 是 async，可以在钩子中进行预算计算和按需摘要；但摘要会引入额外延迟，因此必须先做确定性 prune，只有仍超阈值时才调用摘要。
- **FTS5 trigram 兼容性**：不同构建的 SQLite 可能不提供 trigram tokenizer；实现时启动探测并在不可用时降级到 `unicode61` + LIKE，不能阻止应用启动。
- **记忆的额外模型调用**：优先与现有延伸问题生成合并为一次 `PostTurnMaintenance`；两者都关闭时零请求。记忆提取和召回失败不能影响主回答。
- **记忆幻觉与 prompt injection**：记忆写入必须经过来源校验；召回内容标记为不可信参考数据，不能覆盖系统规则；网页来源不能充当论文证据。
- **大文件重构**：`tools.rs` 的职责拆分放到工具治理逻辑稳定后单独提交，避免在一个提交中混合行为改动和机械搬移。
- **兼容与回滚**：新 JSONL 事件行可被旧读取器跳过；旧 compaction 字段保持；SQLite 新表只增不改，代码在记忆关闭或索引缺失时仍可运行。

## 验证

- `cargo fmt --all --manifest-path src-tauri/Cargo.toml -- --check`
- `cargo clippy --manifest-path src-tauri/Cargo.toml -p dailypaper-agent -p dailypaper-storage -p dailypaper-api --all-targets -- -D warnings`
- `cargo test --manifest-path src-tauri/Cargo.toml -p dailypaper-agent -p dailypaper-storage -p dailypaper-api`
- `npm run typecheck`
- `npx vitest run tests/agent-ui tests/agent tests/unit/stores tests/pages/settings.test.ts`
- `npm run test:css`
- `npm run build`
- `git diff --check`

### 2027-01-01：后台延伸问题

- `AgentService::run_with_post_turn` 在主回复 `finishReason=stop` 且存在会话/消息 ID 后通过 `tokio::spawn` 执行 post-turn maintenance，不阻塞主回复；功能开关重新校验后复用 `generate_follow_up_questions`，先持久化 metadata/JSONL，再经 `AgentPostTurnListener` 发送 Tauri 全局事件 `agent-follow-up-questions-ready`。
- 前端移除 `generateAgentFollowUpQuestions` 主流程调用、`followUpLoading` 状态、加载文案与骨架；改为挂载时订阅全局事件，按 `(conversationId, messageId)` 缓冲乱序事件，仅在就绪后自动展示最多 3 个问题。
- 验证通过：`cargo fmt`、相关 Rust 测试（`dailypaper-agent` 单元/集成、`dailypaper-storage`、`dailypaper-api`）、相关 `clippy -D warnings`、`npm run typecheck`、Vitest 30 文件 591 项、`npm run build`、`git diff --check`。

### 2027-01-01：延伸问题内联到 assistant 对话流

- 调研 Codex：Codex 将 follow-up 建议/问题建模为 assistant 回合自身的内联结构化内容（如隐藏 prompt 的 `:codex-followup` 指令与 `question_for_user` 指令），随消息渲染并绑定消息上下文，而不是独立底部面板。
- 真实应用问题定位：运行中的应用二进制早于 post-turn 代码构建，导致后台事件未调度；本轮修改后需重建并重启 Tauri 应用验证真实链路。
- `agent-ui-core` 新增统一的 `normalizeAgentFollowUpQuestions`（去重、去空、最多 3 条）；`AgentMessage` 读取自身 `metadata.followUpQuestions` 并在正文下方内联渲染轻量问题列表，非 assistant/运行中/关闭开关时不显示；点击发出 `select-follow-up` 由上层透传填入 composer。
- `AgentConversation` 移除 `followUpQuestions` 全局数组、底部 `agent-conversation__follow-ups` 面板与相关加载动画逻辑，仅透传 `followUpsEnabled` 和选择事件；`AgentPanel` 保留 `(conversationId, messageId)` 事件缓冲与 metadata 写回，并按目标消息 ID 绑定到对应 assistant 消息，支持多轮会话逐条展示。
- 测试补充消息内联渲染、功能关闭隐藏、独立消息绑定、多轮历史事件按 `messageId` 定位与样式契约；同步功能、前端架构和 UI 规范文档。

### 2027-01-01：延伸问题与主回答同轮生成

- 性能问题：延伸问题原先依赖主回答结束后的第二次 post-turn 模型请求，导致问题出现明显滞后；改为在同一主 run 的最终回答末尾附加隐藏元数据块，由流式过滤器和 `FinalResponse` 剥离并解析，`finish.followUpQuestions` 即时带给前端。
- 协议与后端：`prompt.rs` 仅在 `agentFollowUps` 开启时追加 1–3 题、同语言、基于当前论文、仅在最终回答输出且无合适问题可省略的 `<dailypaper_followups>` JSON 协议；`followups.rs` 新增跨 chunk 的 `FollowUpBlockFilter`/`extract_follow_up_block`，畸形或未闭合块不泄漏；`runner.rs` 校验剥离后的可见回答非空并返回问题；`protocol.rs` 的 `finish` 新增可选 `followUpQuestions`；`service.rs` 将问题写入 assistant metadata、标记 `questionsDone=true`，正常内联成功时不再触发第二次问题请求，关闭功能时不提示/不持久化/不下发，记忆维护仍可独立执行，缺失/畸形时保留后台回退。
- 前端：`AgentMessage` 读取消息自身 metadata 内联展示问题；`AgentFinishChunk` 新增 `followUpQuestions`，reducer 在 `finish` 到达时立即规范化并写入 metadata，历史加载同样规范化；移除主流程对生成 IPC 的依赖，保留后台 ready 事件作为缺失/畸形回退与记忆刷新通道。
- 验证通过：`cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check`、`cargo check --offline --manifest-path src-tauri/Cargo.toml --workspace --all-targets`、`cargo clippy --offline --manifest-path src-tauri/Cargo.toml -p dailypaper-agent --all-targets -- -D warnings`、`cargo test --offline --manifest-path src-tauri/Cargo.toml -p dailypaper-agent`（231 单元 + 30 集成测试）、`npm run typecheck`、`npx vitest run --testTimeout=15000`（88 文件 1365 项）、`npm run test:css -- --testTimeout=15000`（8 文件 143 项）、`npm run build`、`git diff --check`。

### 2027-01-01：修复“思考中但对话自动停止”

- 根因：真实会话最后一条 assistant 消息为 `finishReason=stop`、`stepCount=13`、`toolCallCount=21`，但最后一个模型轮次只输出 reasoning（约 5k 字符）而没有 text；Rig 0.47.2 将该轮接受为最终回答，后端发送 `finish(stop)`，前端收不到正文因而表现为思考后静默停止。
- 修复：`runner.rs` 新增 `FinalAnswerRecoveryHook`（Rig `on_model_turn_finished`）；无工具调用的轮次若 `AssistantContent::is_answer()` 全为 false，则在 run scratchpad 计入重试次数并通过 `retry_with_feedback` 要求模型补出最终回答或按需调用工具，最多 `MAX_FINAL_ANSWER_RETRIES = 2` 次；最终 `FinalResponse` 仍无回答时返回 `AiErrorCategory::Empty` 明确错误，不再静默停止。工具轮次（`is_answer()` 为 true）的无限循环语义保持不变。
- 测试：`execute_agent_run_recovers_from_reasoning_only_final_turn` 与 `execute_agent_run_surfaces_error_when_final_answer_stays_empty` 覆盖恢复与超限报错；验证通过定向 Rust 测试。

### 2027-01-01：修复 Cell/大体积 PDF 预览卡死

- 根因：Tauri 2.13.1 + WebKitGTK 下 `ipc://` 自定义协议返回大体积 Raw 响应时会回退 `postMessage`，`library_read_attachment` / `read_local_pdf` 的 ArrayBuffer 分块又返回 Raw 响应，形成递归循环，前端 Promise 永不返回；PDF 文件本身可正常解析渲染。
- 修复：新增 `dailypaper-api/src/pdf_source.rs` 本地回环端点，仅绑定 `127.0.0.1:0`，以随机 256-bit 短时令牌映射已校验的本地论文/附件 PDF；新增 `resolve_pdf_source_url` 命令及 `getDesktopPdfSourceUrl` 前端封装，阅读器改为 `fetch` 回环 URL 获取字节后创建 Blob URL，不再让 PDF 内容经过 Tauri 二进制 IPC。
- 安全：URL 不包含论文/附件 ID，令牌映射上限 128 项 FIFO 淘汰；签发与 GET 均校验记录、安全文件名、文件存在与 `%PDF-` 头；响应提供 CORS/私有网络预检头并禁止缓存，GET 成功后触发现有 PDF 预解析索引。
- 验证：`dailypaper-api/tests/pdf_source.rs` 覆盖论文与附件字节、CORS/OPTIONS、错误方法/令牌、缺失文件、非法 ID、路径穿越与无效 PDF 头；前端 `tests/unit/services/pdf.test.ts` 覆盖回环 URL 解析、附件/论文回退、HTTP 错误与取消信号；桌面端重启后验收 Cell 论文 PDF 正常加载渲染。

## 待确认项

- 记忆管理入口放在 Agent 上下文面板，还是同时提供设置页的全局“记忆管理”入口；建议上下文面板负责当前论文，设置页负责全局开关和清理。
- 记忆提取与延伸问题生成是否共用同一次隐藏补全；本方案建议共用一次 `PostTurnMaintenance`，在字段级失败时互不影响。
