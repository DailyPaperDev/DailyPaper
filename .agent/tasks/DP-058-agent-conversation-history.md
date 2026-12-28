---
id: DP-058
title: Agent 对话轮次统计、多行标记、zstd 分段与历史按需加载
status: done
priority: P1
area: ai
created: 2026-12-28
owner: dwpeng
branch: task/DP-058-agent-conversation-history
claimed_at: 2026-12-28
---

# DP-058 Agent 对话记录增强与按需加载

## 目标与基线

1. Agent 每轮回复结束后缺少完成时间、运行耗时、模型与 token 用量记录，历史消息无法回顾成本。
2. `highlight_passage` 自动标记只支持单句或单个 `elementId`，多句、多行和跨 span 引文无法完整标记。
3. Agent 对话 JSONL 始终写入单个活动文件，长期使用后会持续增长且没有自动压缩。
4. 超长会话打开时会一次加载并渲染全部消息，历史较长时启动慢、滚动和定位成本高。

## 范围与验收标准

- assistant 消息元数据记录 `durationMs`、`usage` 与 `model`，流式 `finish`/`error` 事件同步携带 `usage`、`createdAt`、`durationMs`；前端在消息底部展示完成时间、耗时与 token 摘要，hover 展示输入、输出、reasoning、缓存 token 与模型。
- `highlight_passage` 支持完整多句/多行 quote，按几何位置保留换行并生成覆盖全部 span 的 quads；完整 quote 匹配优先于 `elementId`，提示词明确禁止用单个 `elementId` 替代多行引文。
- 活动 JSONL 达到 1 MiB 或每轮运行结束后封存为 `<id>.part-000001.jsonl.zst`，使用临时文件与原子重命名；加载时按编号合并所有分段并兼容旧单文件，删除会话时清理全部文件。
- 会话窗口查询支持 `beforeMessageId` 与 `limit`，默认最近 40 条、最大 200 条并返回 `hasMore`；前端支持顶部“加载更早”、滚到顶部自动分页、prepend 后保持阅读位置，以及搜索命中旧消息时自动向前翻页并定位。
- 更新 README、功能/架构/UI 文档与任务索引，并补充前后端回归测试。

## 实现与验证

- 后端元数据：`runner.rs` 将 provider usage 归一化为 camelCase 并补全 `totalTokens`，`service.rs` 在运行结束后写入 assistant 消息 `metadata` 与 `createdAt`。
- 多行标记：`dailypaper-pdf` 对完整 quote 做跨 span 匹配，按行重建带换行引文并生成合并 quads；`dailypaper-agent` 的 `search_probe` 与 `highlight_passage` 支持多候选回退，系统提示词补充多行引文约束。
- 持久化：`conversation.rs` 增加 1 MiB 分段阈值、zstd level 3 压缩、编号分段加载与混合文件兼容；根 `Cargo.toml` 与 agent crate 增加 `zstd` 依赖。
- 按需加载：`AgentService::get_conversation_window`、Tauri `get_agent_conversation` 与前端 store/service 支持窗口查询；`AgentPanel` 默认加载最近 40 条，`AgentConversation` 支持按钮/滚动加载与 prepend 位置恢复，历史搜索可连续翻页定位旧消息。
- 验证：`cargo fmt --all -- --check`、`cargo check --workspace --all-targets --offline`、清除代理后 `cargo clippy --workspace --all-targets --offline -- -D warnings`、`cargo test --workspace --offline -- --test-threads=1`、`npm run typecheck`、`npm test`（78 文件 / 1134 项）、`npm run build`、`npm run test:css`（8 文件 / 138 项）、`git diff --check` 均通过。
- 未完成项：未执行真实桌面端手工验收；Rust 侧窗口查询当前仍基于完整会话加载后内存分页，后续如需极大规模分段级惰性解压再单独优化。
