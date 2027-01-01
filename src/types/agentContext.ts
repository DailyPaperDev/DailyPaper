/**
 * DP-073 Agent context, compaction and long-term memory frontend contract.
 *
 * Canonical fields are camelCase to match Tauri IPC serialization. Optional
 * compatibility aliases keep the UI tolerant of older snapshots and raw JSONL
 * records while the backend migration is rolled out.
 */

export type AgentContextLayerKind =
  | "system"
  | "paper"
  | "pinned"
  | "memory"
  | "checkpoint"
  | "history"
  | "current"
  | (string & {});

export interface AgentContextLayer {
  id?: string;
  key?: string;
  kind?: string;
  layer?: string;
  label?: string;
  name?: string;
  tokens?: number;
  tokenCount?: number;
  estimatedTokens?: number;
  rawTokens?: number;
  itemCount?: number;
  usage?: {
    tokens?: number;
    rawTokens?: number;
    itemCount?: number;
  };
  percent?: number;
  ratio?: number;
  budget?: number;
  truncated?: boolean;
  note?: string;
}

export type AgentCompactionStatus =
  | "idle"
  | "running"
  | "compacting"
  | "completed"
  | "complete"
  | "failed"
  | (string & {});

export type AgentCompactionTrigger = "auto" | "manual" | "overflow" | (string & {});

export interface AgentCompactionUsage {
  inputTokens?: number;
  outputTokens?: number;
  totalTokens?: number;
  cachedInputTokens?: number;
  reasoningTokens?: number;
  input_tokens?: number;
  output_tokens?: number;
  total_tokens?: number;
}

export interface AgentCompactionCheckpoint {
  id: string;
  summary: string;
  upToIndex?: number;
  coveredMessageIds?: string[];
  sourceMessageIds?: string[];
  coveredMessageCount?: number;
  messageCount?: number;
  tokenBefore?: number;
  tokenAfter?: number;
  tokensBefore?: number;
  tokensAfter?: number;
  model?: string | null;
  createdAt?: string;
  status?: AgentCompactionStatus;
  trigger?: AgentCompactionTrigger;
  policyVersion?: string | number;
  toolResultLimits?: Record<string, unknown> | unknown;
  usage?: AgentCompactionUsage | Record<string, unknown> | null;
  /** Compatibility aliases for raw JSONL or snake_case payloads. */
  up_to_index?: number;
  covered_message_ids?: string[];
  source_message_ids?: string[];
  token_before?: number;
  token_after?: number;
  created_at?: string;
}

export type AgentMemoryScope = "conversation" | "paper" | "user";
export type AgentMemoryScopeFilter = AgentMemoryScope | "all";

export type AgentMemoryKind =
  | "fact"
  | "decision"
  | "preference"
  | "question"
  | "summary"
  | "entity";

export type AgentMemoryStatus =
  | "active"
  | "archived"
  | "superseded"
  | "conflict"
  | "deleted";

export type AgentMemorySourceType =
  | "paper_page"
  | "paper_section"
  | "figure"
  | "attachment_page"
  | "annotation"
  | "message"
  | "compaction"
  | "web";

export interface AgentMemorySource {
  id?: string | number;
  memoryId?: string;
  kind?: AgentMemorySourceType | string;
  sourceType?: AgentMemorySourceType | string;
  type?: AgentMemorySourceType | string;
  sourceId?: string;
  conversationId?: string;
  paperId?: string | null;
  runId?: string | null;
  attachmentId?: string | null;
  messageId?: string | null;
  pageIndex?: number;
  pageNumber?: number;
  section?: string | null;
  locator?: string | null;
  quote?: string | null;
  excerpt?: string | null;
  figure?: string | null;
  url?: string | null;
  label?: string | null;
  createdAt?: string;
  /** Compatibility aliases for snake_case payloads. */
  source_type?: AgentMemorySourceType | string;
  source_id?: string;
  conversation_id?: string;
  paper_id?: string | null;
  run_id?: string | null;
  attachment_id?: string | null;
  message_id?: string | null;
  page_index?: number;
  page_number?: number;
  created_at?: string;
}

export interface AgentMemoryRecord {
  id: string;
  scope: AgentMemoryScope;
  scopeId?: string | null;
  paperId?: string | null;
  conversationId?: string | null;
  kind: AgentMemoryKind | (string & {});
  text: string;
  normalizedText?: string;
  fingerprint?: string;
  importance?: number;
  confidence?: number;
  status?: AgentMemoryStatus | (string & {});
  conflict?: boolean;
  sources?: AgentMemorySource[];
  entities?: string[];
  sourceCount?: number;
  createdAt?: string;
  updatedAt?: string;
  lastRecalledAt?: string | null;
  supersededBy?: string | null;
  metadata?: unknown;
  score?: number;
  lexicalScore?: number;
  scopeScore?: number;
  recencyScore?: number;
  importanceScore?: number;
  confidenceScore?: number;
  entityScore?: number;
  /** Compatibility aliases for snake_case payloads. */
  scope_id?: string | null;
  paper_id?: string | null;
  conversation_id?: string | null;
  normalized_text?: string;
  source_count?: number;
  created_at?: string;
  updated_at?: string;
  last_recalled_at?: string | null;
  superseded_by?: string | null;
}

export interface AgentMemorySearchHit {
  memory: AgentMemoryRecord;
  score?: number;
  snippet?: string;
  scoreComponents?: unknown;
  lexicalSources?: string[];
  score_components?: unknown;
  lexical_sources?: string[];
}

export interface AgentMemorySearchQuery {
  query?: string;
  scopes?: AgentMemoryScope[];
  scopeId?: string | null;
  paperId?: string | null;
  conversationId?: string | null;
  kind?: AgentMemoryKind | (string & {}) | null;
  status?: AgentMemoryStatus | (string & {}) | null;
  includeInactive?: boolean;
  limit?: number;
  /** Compatibility filters for callers built against early UI drafts. */
  scope?: AgentMemoryScopeFilter | null;
  kinds?: Array<AgentMemoryKind | (string & {})>;
  minScore?: number;
  includeArchived?: boolean;
  scope_id?: string | null;
  paper_id?: string | null;
  conversation_id?: string | null;
  include_inactive?: boolean;
}

export interface AgentContextStatus {
  conversationId?: string;
  paperId?: string | null;
  model?: string | null;
  contextWindow?: number | null;
  outputReserveTokens?: number | null;
  thresholdTokens?: number | null;
  inputBudgetTokens?: number | null;
  historyBudgetTokens?: number | null;
  safetyMarginTokens?: number | null;
  retainTailTokens?: number | null;
  estimatedInputTokens?: number | null;
  toolSchemaTokens?: number | null;
  actualPromptTokens?: number | null;
  usageRatio?: number | null;
  thresholdRatio?: number | null;
  compacting?: boolean;
  layers?: AgentContextLayer[];
  latestCheckpoint?: AgentCompactionCheckpoint | null;
  latestCheckpointId?: string | null;
  memoryCount?: number;
  /** UI/API extensions layered on top of ContextStatus. */
  memoryEnabled?: boolean;
  usedMemoryIds?: string[];
  usedMemories?: AgentMemoryRecord[];
  compactionStatus?: AgentCompactionStatus;
  autoCompactionEnabled?: boolean;
  updatedAt?: string;
  error?: string | null;
  /** Compatibility aliases from early UI drafts. */
  maxOutputTokens?: number | null;
  outputReservation?: number | null;
  inputBudget?: number | null;
  threshold?: number | null;
  usedTokens?: number;
  usagePercent?: number;
  historyBudget?: number | null;
  safetyMargin?: number | null;
  compressing?: boolean;
  /** Compatibility aliases from early backend drafts or snake_case payloads. */
  windowTokens?: number | null;
  reservedOutputTokens?: number | null;
  estimatedTokens?: number | null;
  utilizationRatio?: number | null;
  layerTokens?: AgentContextLayer[];
  layerBreakdown?: AgentContextLayer[];
  latestCompaction?: AgentCompactionCheckpoint | null;
  checkpoint?: AgentCompactionCheckpoint | null;
  context_window?: number | null;
  max_output_tokens?: number | null;
  output_reservation?: number | null;
  output_reserve_tokens?: number | null;
  input_budget?: number | null;
  input_budget_tokens?: number | null;
  history_budget_tokens?: number | null;
  safety_margin_tokens?: number | null;
  threshold_tokens?: number | null;
  used_tokens?: number | null;
  estimated_tokens?: number | null;
  estimated_input_tokens?: number | null;
  actual_prompt_tokens?: number | null;
  usage_percent?: number | null;
  usage_ratio?: number | null;
  compaction_status?: AgentCompactionStatus;
  memory_enabled?: boolean;
  memory_count?: number | null;
  latest_compaction?: AgentCompactionCheckpoint | null;
}

export interface AgentContextCopy {
  context: string;
  contextUsage: string;
  contextMeterAria: string;
  contextMeterAriaSingle: string;
  contextMeterAriaNoPercent: string;
  contextMeterAriaCompressing: string;
  loading: string;
  compressing: string;
  panelTitle: string;
  close: string;
  contextWindow: string;
  outputReservation: string;
  inputBudget: string;
  threshold: string;
  currentUsage: string;
  remaining: string;
  notAvailable: string;
  layersTitle: string;
  layersEmpty: string;
  compactionTitle: string;
  compactionIdle: string;
  compactionRunning: string;
  compactionComplete: string;
  compactionFailed: string;
  latestCheckpoint: string;
  noCheckpoint: string;
  checkpointCovered: string;
  checkpointCoveredUnknown: string;
  tokenBefore: string;
  tokenAfter: string;
  tokenSaved: string;
  compactNow: string;
  compactingNow: string;
  loadingStatus: string;
  statusError: string;
  noContextData: string;
  usedMemoriesTitle: string;
  usedMemoriesEmpty: string;
  memoryOffNote: string;
  memoryCount: string;
  layerSystem: string;
  layerPaper: string;
  layerPinned: string;
  layerMemory: string;
  layerCheckpoint: string;
  layerHistory: string;
  layerCurrent: string;
  checkpointTitle: string;
  originalMessagesPreserved: string;
  expandCheckpoint: string;
  collapseCheckpoint: string;
  summaryLabel: string;
  modelLabel: string;
  timeLabel: string;
  memoryTitle: string;
  memorySearchPlaceholder: string;
  memorySearchLabel: string;
  memorySearchButton: string;
  memoryScope: string;
  scopeAll: string;
  scopeConversation: string;
  scopePaper: string;
  scopeUser: string;
  memoryLoading: string;
  memoryEmpty: string;
  memoryNoResults: string;
  memoryError: string;
  retry: string;
  deleteMemory: string;
  deleteMemoryAria: string;
  clearMemory: string;
  clearMemoryAria: string;
  clearingMemory: string;
  sourceCount: string;
  sourcesUnknown: string;
  used: string;
  paperContext: string;
  kindFact: string;
  kindDecision: string;
  kindPreference: string;
  kindQuestion: string;
  kindSummary: string;
  kindEntity: string;
  kindOther: string;
}

const ZH_AGENT_CONTEXT_COPY: AgentContextCopy = {
  context: "上下文",
  contextUsage: "{percent}%",
  contextMeterAria: "上下文占用 {percent}%，{used} / {window} tokens",
  contextMeterAriaSingle: "上下文占用 {percent}%，{used} tokens",
  contextMeterAriaNoPercent: "上下文占用，{used} / {window} tokens",
  contextMeterAriaCompressing: "上下文正在压缩",
  loading: "加载中…",
  compressing: "压缩中",
  panelTitle: "上下文与记忆",
  close: "关闭",
  contextWindow: "上下文窗口",
  outputReservation: "输出预留",
  inputBudget: "输入预算",
  threshold: "压缩阈值",
  currentUsage: "当前占用",
  remaining: "剩余空间",
  notAvailable: "未配置",
  layersTitle: "上下文分层",
  layersEmpty: "暂无分层统计",
  compactionTitle: "压缩状态",
  compactionIdle: "空闲",
  compactionRunning: "压缩中",
  compactionComplete: "已完成",
  compactionFailed: "压缩失败",
  latestCheckpoint: "最近压缩检查点",
  noCheckpoint: "暂无压缩检查点",
  checkpointCovered: "{count} 条消息",
  checkpointCoveredUnknown: "覆盖消息数未知",
  tokenBefore: "压缩前 {tokens}",
  tokenAfter: "压缩后 {tokens}",
  tokenSaved: "节省 {tokens} tokens",
  compactNow: "立即压缩",
  compactingNow: "正在压缩…",
  loadingStatus: "正在加载上下文状态…",
  statusError: "读取上下文状态失败：{error}",
  noContextData: "暂无上下文数据",
  usedMemoriesTitle: "本轮召回记忆",
  usedMemoriesEmpty: "本轮暂未召回记忆",
  memoryOffNote: "记忆功能已关闭；开启后会在这里显示召回与可管理的长期记忆。",
  memoryCount: "{count} 条记忆",
  layerSystem: "系统规则",
  layerPaper: "论文工作区",
  layerPinned: "固定状态",
  layerMemory: "召回记忆",
  layerCheckpoint: "压缩检查点",
  layerHistory: "最近消息",
  layerCurrent: "当前轮上下文",
  checkpointTitle: "历史上下文已压缩",
  originalMessagesPreserved: "原始消息仍完整保留，可随时回看。",
  expandCheckpoint: "展开压缩摘要",
  collapseCheckpoint: "收起压缩摘要",
  summaryLabel: "摘要",
  modelLabel: "模型 {model}",
  timeLabel: "时间 {time}",
  memoryTitle: "长期记忆",
  memorySearchPlaceholder: "搜索当前论文的记忆…",
  memorySearchLabel: "搜索记忆",
  memorySearchButton: "搜索",
  memoryScope: "记忆范围",
  scopeAll: "全部范围",
  scopeConversation: "当前对话",
  scopePaper: "当前论文",
  scopeUser: "用户偏好",
  memoryLoading: "正在加载记忆…",
  memoryEmpty: "还没有长期记忆",
  memoryNoResults: "没有匹配的记忆",
  memoryError: "读取记忆失败：{error}",
  retry: "重试",
  deleteMemory: "删除",
  deleteMemoryAria: "删除记忆：{text}",
  clearMemory: "清空当前范围",
  clearMemoryAria: "清空当前范围内的全部记忆",
  clearingMemory: "正在清空…",
  sourceCount: "{count} 个来源",
  sourcesUnknown: "来源未知",
  used: "本轮已用",
  paperContext: "论文 {paper}",
  kindFact: "事实",
  kindDecision: "决策",
  kindPreference: "偏好",
  kindQuestion: "问题",
  kindSummary: "摘要",
  kindEntity: "实体",
  kindOther: "其他",
};

const EN_AGENT_CONTEXT_COPY: AgentContextCopy = {
  context: "Context",
  contextUsage: "{percent}%",
  contextMeterAria: "Context usage {percent}%, {used} / {window} tokens",
  contextMeterAriaSingle: "Context usage {percent}%, {used} tokens",
  contextMeterAriaNoPercent: "Context usage, {used} / {window} tokens",
  contextMeterAriaCompressing: "Context is compacting",
  loading: "Loading…",
  compressing: "Compacting",
  panelTitle: "Context & memory",
  close: "Close",
  contextWindow: "Context window",
  outputReservation: "Output reservation",
  inputBudget: "Input budget",
  threshold: "Compaction threshold",
  currentUsage: "Current usage",
  remaining: "Remaining",
  notAvailable: "Not configured",
  layersTitle: "Context layers",
  layersEmpty: "No layer breakdown",
  compactionTitle: "Compaction",
  compactionIdle: "Idle",
  compactionRunning: "Compacting",
  compactionComplete: "Complete",
  compactionFailed: "Failed",
  latestCheckpoint: "Latest checkpoint",
  noCheckpoint: "No compaction checkpoint yet",
  checkpointCovered: "{count} messages",
  checkpointCoveredUnknown: "Covered message count unavailable",
  tokenBefore: "Before {tokens}",
  tokenAfter: "After {tokens}",
  tokenSaved: "Saved {tokens} tokens",
  compactNow: "Compact now",
  compactingNow: "Compacting…",
  loadingStatus: "Loading context status…",
  statusError: "Unable to load context status: {error}",
  noContextData: "No context data",
  usedMemoriesTitle: "Recalled memories",
  usedMemoriesEmpty: "No memories recalled for this turn",
  memoryOffNote: "Memory is off. Turn it on in Settings to recall and manage long-term memories.",
  memoryCount: "{count} memories",
  layerSystem: "System rules",
  layerPaper: "Paper workspace",
  layerPinned: "Pinned state",
  layerMemory: "Recalled memory",
  layerCheckpoint: "Compaction checkpoint",
  layerHistory: "Recent messages",
  layerCurrent: "Current turn",
  checkpointTitle: "Earlier context compacted",
  originalMessagesPreserved: "Original messages remain fully preserved and viewable.",
  expandCheckpoint: "Expand compaction summary",
  collapseCheckpoint: "Collapse compaction summary",
  summaryLabel: "Summary",
  modelLabel: "Model {model}",
  timeLabel: "Time {time}",
  memoryTitle: "Memory",
  memorySearchPlaceholder: "Search memories for this paper…",
  memorySearchLabel: "Search memories",
  memorySearchButton: "Search",
  memoryScope: "Memory scope",
  scopeAll: "All scopes",
  scopeConversation: "Current conversation",
  scopePaper: "Current paper",
  scopeUser: "User preferences",
  memoryLoading: "Loading memories…",
  memoryEmpty: "No long-term memories yet",
  memoryNoResults: "No matching memories",
  memoryError: "Unable to load memories: {error}",
  retry: "Retry",
  deleteMemory: "Delete",
  deleteMemoryAria: "Delete memory: {text}",
  clearMemory: "Clear scope",
  clearMemoryAria: "Clear all memories in the current scope",
  clearingMemory: "Clearing…",
  sourceCount: "{count} sources",
  sourcesUnknown: "Source unavailable",
  used: "Used this turn",
  paperContext: "Paper {paper}",
  kindFact: "Fact",
  kindDecision: "Decision",
  kindPreference: "Preference",
  kindQuestion: "Question",
  kindSummary: "Summary",
  kindEntity: "Entity",
  kindOther: "Other",
};

export function defaultAgentContextCopy(locale?: string | null): AgentContextCopy {
  return locale?.toLowerCase().startsWith("zh") ? ZH_AGENT_CONTEXT_COPY : EN_AGENT_CONTEXT_COPY;
}

export function resolveAgentContextCopy(
  locale?: string | null,
  overrides?: Partial<AgentContextCopy> | null,
): AgentContextCopy {
  const base = defaultAgentContextCopy(locale);
  if (!overrides) return base;
  const resolved = { ...base };
  for (const key of Object.keys(base) as Array<keyof AgentContextCopy>) {
    const value = overrides[key];
    if (typeof value === "string" && value.trim()) resolved[key] = value;
  }
  return resolved;
}

export function formatAgentContextCopy(
  template: string,
  values: Record<string, string | number>,
): string {
  return template.replace(/\{(\w+)\}/g, (match, key: string) => (
    Object.prototype.hasOwnProperty.call(values, key) ? String(values[key]) : match
  ));
}

function finiteNumber(value: unknown): number | undefined {
  return typeof value === "number" && Number.isFinite(value) ? value : undefined;
}

function nonNegativeNumber(value: unknown): number | undefined {
  const number = finiteNumber(value);
  return number !== undefined && number >= 0 ? number : undefined;
}

function positiveNumber(value: unknown): number | undefined {
  const number = finiteNumber(value);
  return number !== undefined && number > 0 ? number : undefined;
}

function clampNumber(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

export function formatAgentContextTokenCount(
  value: number | null | undefined,
  locale: string,
): string {
  const number = nonNegativeNumber(value);
  if (number === undefined) return "—";
  if (number < 1_000) {
    return new Intl.NumberFormat(locale, { maximumFractionDigits: 0 }).format(number);
  }
  const units = [
    { threshold: 1_000_000_000, suffix: "B" },
    { threshold: 1_000_000, suffix: "M" },
    { threshold: 1_000, suffix: "K" },
  ] as const;
  for (const unit of units) {
    if (number < unit.threshold) continue;
    const scaled = number / unit.threshold;
    return `${new Intl.NumberFormat(locale, {
      maximumFractionDigits: scaled >= 100 ? 0 : 1,
      minimumFractionDigits: 0,
    }).format(scaled)}${unit.suffix}`;
  }
  return new Intl.NumberFormat(locale, { maximumFractionDigits: 0 }).format(number);
}

export function formatAgentContextExactTokenCount(
  value: number | null | undefined,
  locale: string,
): string {
  const number = nonNegativeNumber(value);
  if (number === undefined) return "—";
  return new Intl.NumberFormat(locale, { maximumFractionDigits: 0 }).format(number);
}

export function formatAgentContextTime(
  value: string | null | undefined,
  locale: string,
): string {
  const raw = value?.trim();
  if (!raw) return "—";
  const date = new Date(raw);
  if (Number.isNaN(date.getTime())) return raw;
  try {
    return new Intl.DateTimeFormat(locale, {
      year: "numeric",
      month: "short",
      day: "numeric",
      hour: "2-digit",
      minute: "2-digit",
    }).format(date);
  } catch {
    return raw;
  }
}

export function agentContextWindowTokens(status?: AgentContextStatus | null): number | undefined {
  return positiveNumber(status?.contextWindow ?? status?.windowTokens ?? status?.context_window);
}

export function agentContextOutputReservation(status?: AgentContextStatus | null): number | undefined {
  const explicit = positiveNumber(
    status?.outputReserveTokens
      ?? status?.outputReservation
      ?? status?.reservedOutputTokens
      ?? status?.output_reservation
      ?? status?.output_reserve_tokens
      ?? status?.maxOutputTokens
      ?? status?.max_output_tokens,
  );
  if (explicit !== undefined) return explicit;
  const windowTokens = agentContextWindowTokens(status);
  return windowTokens === undefined ? undefined : Math.min(Math.max(1, Math.floor(windowTokens / 8)), 8192);
}

export function agentContextThreshold(status?: AgentContextStatus | null): number | undefined {
  const explicit = positiveNumber(
    status?.thresholdTokens
      ?? status?.threshold
      ?? status?.threshold_tokens,
  );
  if (explicit !== undefined) return explicit;
  const windowTokens = agentContextWindowTokens(status);
  if (windowTokens === undefined) return undefined;
  const output = agentContextOutputReservation(status) ?? 0;
  const headroom = clampNumber(Math.floor(windowTokens / 4), 1024, 32_768);
  return Math.max(1, Math.min(Math.floor(windowTokens * 0.9), windowTokens - Math.max(headroom, output)));
}

export function agentContextInputBudget(status?: AgentContextStatus | null): number | undefined {
  const explicit = positiveNumber(
    status?.inputBudgetTokens
      ?? status?.inputBudget
      ?? status?.input_budget
      ?? status?.input_budget_tokens,
  );
  if (explicit !== undefined) return explicit;
  const windowTokens = agentContextWindowTokens(status);
  if (windowTokens === undefined) return undefined;
  const output = agentContextOutputReservation(status) ?? 0;
  const threshold = agentContextThreshold(status) ?? windowTokens;
  return Math.max(1, Math.min(threshold, windowTokens - output));
}

export function agentContextLayers(status?: AgentContextStatus | null): AgentContextLayer[] {
  if (Array.isArray(status?.layers)) return status.layers;
  if (Array.isArray(status?.layerTokens)) return status.layerTokens;
  if (Array.isArray(status?.layerBreakdown)) return status.layerBreakdown;
  return [];
}

export function agentContextLayerId(layer: AgentContextLayer, index: number): string {
  return layer.id ?? layer.key ?? layer.kind ?? layer.layer ?? String(index);
}

export function agentContextLayerKind(layer: AgentContextLayer): string {
  return String(layer.kind ?? layer.layer ?? layer.key ?? layer.id ?? "").trim();
}

export function agentContextLayerTokens(layer: AgentContextLayer): number {
  return nonNegativeNumber(
    layer.tokens
      ?? layer.usage?.tokens
      ?? layer.tokenCount
      ?? layer.estimatedTokens,
  ) ?? 0;
}

export function agentContextLayerPercent(
  layer: AgentContextLayer,
  windowTokens?: number,
  totalLayerTokens?: number,
): number {
  const explicit = finiteNumber(layer.percent);
  if (explicit !== undefined) return clampNumber(explicit, 0, 100);
  const ratio = finiteNumber(layer.ratio);
  if (ratio !== undefined) return clampNumber(ratio <= 1 ? ratio * 100 : ratio, 0, 100);
  const tokens = agentContextLayerTokens(layer);
  if (windowTokens && windowTokens > 0) return clampNumber((tokens / windowTokens) * 100, 0, 100);
  if (totalLayerTokens && totalLayerTokens > 0) return clampNumber((tokens / totalLayerTokens) * 100, 0, 100);
  return 0;
}

export function agentContextUsedTokens(status?: AgentContextStatus | null): number | undefined {
  const explicit = nonNegativeNumber(
    status?.actualPromptTokens
      ?? status?.usedTokens
      ?? status?.estimatedInputTokens
      ?? status?.estimatedTokens
      ?? status?.used_tokens
      ?? status?.estimated_input_tokens
      ?? status?.estimated_tokens,
  );
  if (explicit !== undefined) return explicit;
  const layers = agentContextLayers(status);
  if (!layers.length) return undefined;
  return layers.reduce((sum, layer) => sum + agentContextLayerTokens(layer), 0);
}

export function agentContextUsagePercent(status?: AgentContextStatus | null): number | undefined {
  const explicit = finiteNumber(status?.usagePercent ?? status?.usage_percent);
  if (explicit !== undefined) return clampNumber(explicit, 0, 100);
  const backendRatio = finiteNumber(status?.usageRatio ?? status?.usage_ratio);
  if (backendRatio !== undefined) return clampNumber(backendRatio * 100, 0, 100);
  const ratio = finiteNumber(status?.utilizationRatio);
  if (ratio !== undefined) return clampNumber(ratio <= 1 ? ratio * 100 : ratio, 0, 100);
  const windowTokens = agentContextWindowTokens(status);
  const used = agentContextUsedTokens(status);
  if (windowTokens && used !== undefined) return clampNumber((used / windowTokens) * 100, 0, 100);
  return undefined;
}

export function agentContextIsCompressing(status?: AgentContextStatus | null): boolean {
  if (status?.compacting === true || status?.compressing === true) return true;
  const value = String(status?.compactionStatus ?? status?.compaction_status ?? "")
    .trim()
    .toLowerCase();
  return value === "running"
    || value === "compacting"
    || value === "compressing"
    || value === "in_progress";
}

export function agentContextLatestCheckpoint(
  status?: AgentContextStatus | null,
): AgentCompactionCheckpoint | null {
  return status?.latestCheckpoint
    ?? status?.latestCompaction
    ?? status?.checkpoint
    ?? status?.latest_compaction
    ?? null;
}

export function agentContextMemoryEnabled(status?: AgentContextStatus | null): boolean | undefined {
  if (typeof status?.memoryEnabled === "boolean") return status.memoryEnabled;
  if (typeof status?.memory_enabled === "boolean") return status.memory_enabled;
  return undefined;
}

export function agentContextMemoryCount(status?: AgentContextStatus | null): number | undefined {
  const count = nonNegativeNumber(status?.memoryCount ?? status?.memory_count);
  return count === undefined ? undefined : Math.floor(count);
}

export function agentCompactionCoveredCount(checkpoint: AgentCompactionCheckpoint): number | undefined {
  const explicit = nonNegativeNumber(checkpoint.coveredMessageCount ?? checkpoint.messageCount);
  if (explicit !== undefined) return Math.floor(explicit);
  const ids = checkpoint.coveredMessageIds
    ?? checkpoint.covered_message_ids
    ?? checkpoint.sourceMessageIds
    ?? checkpoint.source_message_ids;
  if (Array.isArray(ids)) return ids.length;
  const upTo = nonNegativeNumber(checkpoint.upToIndex ?? checkpoint.up_to_index);
  if (upTo !== undefined) return Math.floor(upTo) + 1;
  return undefined;
}

export function agentCompactionTokenBefore(checkpoint: AgentCompactionCheckpoint): number | undefined {
  return nonNegativeNumber(checkpoint.tokenBefore ?? checkpoint.tokensBefore ?? checkpoint.token_before);
}

export function agentCompactionTokenAfter(checkpoint: AgentCompactionCheckpoint): number | undefined {
  return nonNegativeNumber(checkpoint.tokenAfter ?? checkpoint.tokensAfter ?? checkpoint.token_after);
}

export function agentCompactionModel(checkpoint: AgentCompactionCheckpoint): string | undefined {
  const model = checkpoint.model?.trim();
  return model ? model : undefined;
}

export function agentCompactionCreatedAt(checkpoint: AgentCompactionCheckpoint): string | undefined {
  const createdAt = checkpoint.createdAt ?? checkpoint.created_at;
  return createdAt?.trim() || undefined;
}

export function agentCompactionSavedTokens(checkpoint: AgentCompactionCheckpoint): number | undefined {
  const before = agentCompactionTokenBefore(checkpoint);
  const after = agentCompactionTokenAfter(checkpoint);
  if (before === undefined || after === undefined) return undefined;
  return Math.max(0, before - after);
}

export function agentMemorySourceCount(memory: AgentMemoryRecord): number {
  const explicit = nonNegativeNumber(memory.sourceCount ?? memory.source_count);
  if (explicit !== undefined) return Math.floor(explicit);
  return Array.isArray(memory.sources) ? memory.sources.length : 0;
}

export function agentMemorySourceType(source: AgentMemorySource): string | undefined {
  const type = source.sourceType ?? source.source_type ?? source.kind ?? source.type;
  return typeof type === "string" && type.trim() ? type.trim() : undefined;
}

export function formatAgentMemoryScope(scope: string | null | undefined, copy: AgentContextCopy): string {
  switch (scope) {
    case "conversation":
      return copy.scopeConversation;
    case "paper":
      return copy.scopePaper;
    case "user":
      return copy.scopeUser;
    case "all":
    case undefined:
    case null:
      return copy.scopeAll;
    default:
      return scope;
  }
}

export function formatAgentMemoryKind(kind: string | null | undefined, copy: AgentContextCopy): string {
  switch (kind) {
    case "fact":
      return copy.kindFact;
    case "decision":
      return copy.kindDecision;
    case "preference":
      return copy.kindPreference;
    case "question":
      return copy.kindQuestion;
    case "summary":
      return copy.kindSummary;
    case "entity":
      return copy.kindEntity;
    default:
      return kind?.trim() ? kind : copy.kindOther;
  }
}

function asRecord(value: unknown): Record<string, unknown> | undefined {
  return typeof value === "object" && value !== null && !Array.isArray(value)
    ? value as Record<string, unknown>
    : undefined;
}

function nonEmptyString(value: unknown): string | undefined {
  return typeof value === "string" && value.trim() ? value.trim() : undefined;
}

function nullableString(value: unknown): string | null | undefined {
  if (value === null) return null;
  return nonEmptyString(value);
}

function stringList(value: unknown): string[] | undefined {
  if (!Array.isArray(value)) return undefined;
  const items = value
    .map((item) => nonEmptyString(item))
    .filter((item): item is string => item !== undefined);
  return items;
}

function nonNegativeOrNull(value: unknown): number | undefined {
  return nonNegativeNumber(value);
}

function normalizeAgentMemorySource(raw: unknown): AgentMemorySource | null {
  const record = asRecord(raw);
  if (!record) return null;
  const source: AgentMemorySource = { ...(record as AgentMemorySource) };
  const kind = nonEmptyString(record.kind)
    ?? nonEmptyString(record.sourceType)
    ?? nonEmptyString(record.source_type)
    ?? nonEmptyString(record.type);
  if (kind) source.kind = kind;
  const sourceId = nonEmptyString(record.sourceId ?? record.source_id);
  if (sourceId) source.sourceId = sourceId;
  const conversationId = nonEmptyString(record.conversationId ?? record.conversation_id);
  if (conversationId) source.conversationId = conversationId;
  const paperId = nullableString(record.paperId ?? record.paper_id);
  if (paperId !== undefined) source.paperId = paperId;
  const runId = nullableString(record.runId ?? record.run_id);
  if (runId !== undefined) source.runId = runId;
  const attachmentId = nullableString(record.attachmentId ?? record.attachment_id);
  if (attachmentId !== undefined) source.attachmentId = attachmentId;
  const messageId = nullableString(record.messageId ?? record.message_id);
  if (messageId !== undefined) source.messageId = messageId;
  const pageIndex = nonNegativeNumber(record.pageIndex ?? record.page_index ?? record.pageNumber ?? record.page_number);
  if (pageIndex !== undefined) source.pageIndex = Math.floor(pageIndex);
  const createdAt = nonEmptyString(record.createdAt ?? record.created_at);
  if (createdAt) source.createdAt = createdAt;
  return source;
}

export function normalizeAgentMemoryRecord(raw: unknown): AgentMemoryRecord | null {
  const record = asRecord(raw);
  if (!record) return null;
  const id = nonEmptyString(record.id ?? record.memoryId ?? record.memory_id);
  if (!id) return null;
  const scope = nonEmptyString(record.scope) ?? "paper";
  const kind = nonEmptyString(record.kind) ?? "fact";
  const text = typeof record.text === "string"
    ? record.text
    : typeof record.content === "string"
      ? record.content
      : "";
  const memory: AgentMemoryRecord = {
    ...(record as unknown as AgentMemoryRecord),
    id,
    scope: scope as AgentMemoryScope,
    kind,
    text,
  };
  const scopeId = nullableString(record.scopeId ?? record.scope_id);
  if (scopeId !== undefined) memory.scopeId = scopeId;
  const paperId = nullableString(record.paperId ?? record.paper_id);
  if (paperId !== undefined) memory.paperId = paperId;
  const conversationId = nullableString(record.conversationId ?? record.conversation_id);
  if (conversationId !== undefined) memory.conversationId = conversationId;
  const normalizedText = nonEmptyString(record.normalizedText ?? record.normalized_text);
  if (normalizedText) memory.normalizedText = normalizedText;
  const fingerprint = nonEmptyString(record.fingerprint);
  if (fingerprint) memory.fingerprint = fingerprint;
  const importance = finiteNumber(record.importance ?? record.importanceScore ?? record.importance_score);
  if (importance !== undefined) memory.importance = importance;
  const confidence = finiteNumber(record.confidence ?? record.confidenceScore ?? record.confidence_score);
  if (confidence !== undefined) memory.confidence = confidence;
  const status = nonEmptyString(record.status);
  if (status) memory.status = status;
  if (typeof record.conflict === "boolean") memory.conflict = record.conflict;
  const sources = Array.isArray(record.sources)
    ? record.sources
      .map(normalizeAgentMemorySource)
      .filter((source): source is AgentMemorySource => source !== null)
    : undefined;
  if (sources) memory.sources = sources;
  const entities = stringList(record.entities);
  if (entities) memory.entities = entities;
  const sourceCount = nonNegativeNumber(record.sourceCount ?? record.source_count);
  if (sourceCount !== undefined) memory.sourceCount = Math.floor(sourceCount);
  else if (sources) memory.sourceCount = sources.length;
  const createdAt = nonEmptyString(record.createdAt ?? record.created_at);
  if (createdAt) memory.createdAt = createdAt;
  const updatedAt = nonEmptyString(record.updatedAt ?? record.updated_at);
  if (updatedAt) memory.updatedAt = updatedAt;
  const lastRecalledAt = nullableString(record.lastRecalledAt ?? record.last_recalled_at);
  if (lastRecalledAt !== undefined) memory.lastRecalledAt = lastRecalledAt;
  const supersededBy = nullableString(record.supersededBy ?? record.superseded_by);
  if (supersededBy !== undefined) memory.supersededBy = supersededBy;
  const score = finiteNumber(record.score);
  if (score !== undefined) memory.score = score;
  const lexicalScore = finiteNumber(record.lexicalScore ?? record.lexical_score);
  if (lexicalScore !== undefined) memory.lexicalScore = lexicalScore;
  const scopeScore = finiteNumber(record.scopeScore ?? record.scope_score);
  if (scopeScore !== undefined) memory.scopeScore = scopeScore;
  const recencyScore = finiteNumber(record.recencyScore ?? record.recency_score);
  if (recencyScore !== undefined) memory.recencyScore = recencyScore;
  const importanceScore = finiteNumber(record.importanceScore ?? record.importance_score);
  if (importanceScore !== undefined) memory.importanceScore = importanceScore;
  const confidenceScore = finiteNumber(record.confidenceScore ?? record.confidence_score);
  if (confidenceScore !== undefined) memory.confidenceScore = confidenceScore;
  const entityScore = finiteNumber(record.entityScore ?? record.entity_score);
  if (entityScore !== undefined) memory.entityScore = entityScore;
  return memory;
}

export function normalizeAgentMemoryRecords(raw: unknown): AgentMemoryRecord[] {
  if (!Array.isArray(raw)) return [];
  const seen = new Set<string>();
  const items: AgentMemoryRecord[] = [];
  for (const entry of raw) {
    const memory = normalizeAgentMemoryRecord(entry);
    if (!memory || seen.has(memory.id)) continue;
    seen.add(memory.id);
    items.push(memory);
  }
  return items;
}

export function normalizeAgentCompaction(raw: unknown): AgentCompactionCheckpoint | null {
  const record = asRecord(raw);
  if (!record) return null;
  const id = nonEmptyString(record.id ?? record.compactionId ?? record.compaction_id);
  if (!id) return null;
  const checkpoint: AgentCompactionCheckpoint = {
    ...(record as unknown as AgentCompactionCheckpoint),
    id,
    summary: typeof record.summary === "string" ? record.summary : "",
    upToIndex: nonNegativeNumber(record.upToIndex ?? record.up_to_index) ?? 0,
    createdAt: nonEmptyString(record.createdAt ?? record.created_at) ?? "",
  };
  const coveredMessageIds = stringList(record.coveredMessageIds ?? record.covered_message_ids);
  if (coveredMessageIds) checkpoint.coveredMessageIds = coveredMessageIds;
  const sourceMessageIds = stringList(record.sourceMessageIds ?? record.source_message_ids);
  if (sourceMessageIds) checkpoint.sourceMessageIds = sourceMessageIds;
  const coveredMessageCount = nonNegativeNumber(
    record.coveredMessageCount ?? record.covered_message_count ?? record.messageCount ?? record.message_count,
  );
  if (coveredMessageCount !== undefined) checkpoint.coveredMessageCount = Math.floor(coveredMessageCount);
  const tokenBefore = nonNegativeNumber(record.tokenBefore ?? record.tokensBefore ?? record.token_before);
  if (tokenBefore !== undefined) checkpoint.tokenBefore = Math.floor(tokenBefore);
  const tokenAfter = nonNegativeNumber(record.tokenAfter ?? record.tokensAfter ?? record.token_after);
  if (tokenAfter !== undefined) checkpoint.tokenAfter = Math.floor(tokenAfter);
  const model = nullableString(record.model);
  if (model !== undefined) checkpoint.model = model;
  const status = nonEmptyString(record.status);
  if (status) checkpoint.status = status;
  const trigger = nonEmptyString(record.trigger ?? record.mode);
  if (trigger) checkpoint.trigger = trigger;
  const policyVersion = nonEmptyString(record.policyVersion ?? record.policy_version)
    ?? nonNegativeOrNull(record.policyVersion ?? record.policy_version);
  if (policyVersion !== undefined) checkpoint.policyVersion = policyVersion;
  if (record.toolResultLimits !== undefined || record.tool_result_limits !== undefined) {
    checkpoint.toolResultLimits = record.toolResultLimits ?? record.tool_result_limits;
  }
  if (record.usage !== undefined) checkpoint.usage = record.usage as AgentCompactionCheckpoint["usage"];
  return checkpoint;
}

export function normalizeAgentCompactions(raw: unknown): AgentCompactionCheckpoint[] {
  if (!Array.isArray(raw)) return [];
  const byId = new Map<string, AgentCompactionCheckpoint>();
  for (const entry of raw) {
    const checkpoint = normalizeAgentCompaction(entry);
    if (!checkpoint) continue;
    byId.set(checkpoint.id, checkpoint);
  }
  return [...byId.values()];
}

export function normalizeAgentContextStatus(raw: unknown): AgentContextStatus | null {
  const record = asRecord(raw);
  if (!record) return null;
  const status: AgentContextStatus = { ...(record as AgentContextStatus) };
  const conversationId = nonEmptyString(record.conversationId ?? record.conversation_id);
  if (conversationId) status.conversationId = conversationId;
  const paperId = nullableString(record.paperId ?? record.paper_id);
  if (paperId !== undefined) status.paperId = paperId;
  const model = nullableString(record.model);
  if (model !== undefined) status.model = model;

  const windowTokens = agentContextWindowTokens(status);
  if (windowTokens !== undefined) status.contextWindow = windowTokens;
  const outputReserve = agentContextOutputReservation(status);
  if (outputReserve !== undefined) status.outputReserveTokens = outputReserve;
  const threshold = agentContextThreshold(status);
  if (threshold !== undefined) status.thresholdTokens = threshold;
  const inputBudget = agentContextInputBudget(status);
  if (inputBudget !== undefined) status.inputBudgetTokens = inputBudget;
  const historyBudget = nonNegativeNumber(
    record.historyBudgetTokens ?? record.historyBudget ?? record.history_budget_tokens,
  );
  if (historyBudget !== undefined) status.historyBudgetTokens = historyBudget;
  const retainTail = nonNegativeNumber(record.retainTailTokens ?? record.retain_tail_tokens);
  if (retainTail !== undefined) status.retainTailTokens = retainTail;
  const safetyMargin = nonNegativeNumber(
    record.safetyMarginTokens ?? record.safetyMargin ?? record.safety_margin_tokens,
  );
  if (safetyMargin !== undefined) status.safetyMarginTokens = safetyMargin;
  const estimatedInput = nonNegativeNumber(
    record.estimatedInputTokens ?? record.estimatedTokens ?? record.estimated_input_tokens,
  );
  if (estimatedInput !== undefined) status.estimatedInputTokens = estimatedInput;
  const actualPrompt = nonNegativeNumber(
    record.actualPromptTokens ?? record.actual_prompt_tokens,
  );
  if (actualPrompt !== undefined) status.actualPromptTokens = actualPrompt;
  const toolSchema = nonNegativeNumber(record.toolSchemaTokens ?? record.tool_schema_tokens);
  if (toolSchema !== undefined) status.toolSchemaTokens = toolSchema;
  const usageRatio = finiteNumber(record.usageRatio ?? record.usage_ratio);
  if (usageRatio !== undefined) status.usageRatio = usageRatio;
  const thresholdRatio = finiteNumber(record.thresholdRatio ?? record.threshold_ratio);
  if (thresholdRatio !== undefined) status.thresholdRatio = thresholdRatio;
  status.layers = agentContextLayers(status).map((layer) => ({ ...layer }));
  const latestCheckpoint = normalizeAgentCompaction(agentContextLatestCheckpoint(status));
  if (latestCheckpoint) status.latestCheckpoint = latestCheckpoint;
  else if (record.latestCheckpoint === null || record.latestCompaction === null || record.checkpoint === null) {
    status.latestCheckpoint = null;
  }
  const latestCheckpointId = nullableString(
    record.latestCheckpointId ?? record.latest_checkpoint_id,
  );
  if (latestCheckpointId !== undefined) status.latestCheckpointId = latestCheckpointId;
  const memoryCount = agentContextMemoryCount(status);
  if (memoryCount !== undefined) status.memoryCount = memoryCount;
  const memoryEnabled = agentContextMemoryEnabled(status);
  if (memoryEnabled !== undefined) status.memoryEnabled = memoryEnabled;
  const compactionStatus = nonEmptyString(record.compactionStatus ?? record.compaction_status);
  if (compactionStatus) status.compactionStatus = compactionStatus;
  status.compacting = agentContextIsCompressing(status);
  const usedMemoryIdsRaw = record.usedMemoryIds ?? record.used_memory_ids;
  if (usedMemoryIdsRaw !== undefined) {
    status.usedMemoryIds = stringList(usedMemoryIdsRaw) ?? [];
  }
  const usedMemoriesRaw = record.usedMemories ?? record.used_memories;
  if (usedMemoriesRaw !== undefined) {
    status.usedMemories = normalizeAgentMemoryRecords(usedMemoriesRaw);
  }
  const updatedAt = nonEmptyString(record.updatedAt ?? record.updated_at);
  if (updatedAt) status.updatedAt = updatedAt;
  if (record.error === null || typeof record.error === "string") {
    status.error = record.error as string | null;
  }
  return status;
}

export function normalizeAgentMemorySearchHits(raw: unknown): AgentMemorySearchHit[] {
  if (!Array.isArray(raw)) return [];
  const hits: AgentMemorySearchHit[] = [];
  for (const entry of raw) {
    const record = asRecord(entry);
    if (!record) continue;
    const memory = normalizeAgentMemoryRecord(record.memory ?? record);
    if (!memory) continue;
    const score = finiteNumber(record.score);
    const snippet = nonEmptyString(record.snippet);
    const scoreComponents = record.scoreComponents ?? record.score_components;
    const lexicalSources = stringList(record.lexicalSources ?? record.lexical_sources);
    const hit: AgentMemorySearchHit = { memory };
    if (score !== undefined) hit.score = score;
    if (snippet) hit.snippet = snippet;
    if (scoreComponents !== undefined) hit.scoreComponents = scoreComponents;
    if (lexicalSources) hit.lexicalSources = lexicalSources;
    hits.push(hit);
  }
  return hits;
}
