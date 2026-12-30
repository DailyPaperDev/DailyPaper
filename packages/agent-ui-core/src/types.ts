export type AgentMessageRole = "user" | "assistant" | "system";

export const AGENT_REASONING_EFFORTS = ["off", "low", "medium", "high"] as const;
export type AgentReasoningEffort = (typeof AGENT_REASONING_EFFORTS)[number];

export type AgentTextPartState = "streaming" | "done";

export interface AgentTextPart {
  type: "text";
  text: string;
  id?: string;
  state?: AgentTextPartState;
}

export type AgentReasoningState = "streaming" | "done";

export interface AgentReasoningPart {
  type: "reasoning";
  text: string;
  id?: string;
  state?: AgentReasoningState;
}

export interface AgentFilePart {
  type: "file";
  mediaType: string;
  filename?: string;
  artifactId?: string;
  url?: string;
  previewUrl?: string;
}

export type AgentSourceKind =
  | "page"
  | "passage"
  | "figure"
  | "snapshot"
  | "citation"
  | (string & {});

export interface AgentSourceDocumentPart {
  type: "source-document";
  sourceId: string;
  mediaType?: string;
  title?: string;
  pageIndex?: number;
  url?: string;
  rect?: AgentSnapshotRect;
  quote?: string;
  kind?: AgentSourceKind;
}

export const AGENT_TOOL_PART_STATES = [
  "input-streaming",
  "input-available",
  "output-available",
  "output-error",
  "approval-requested",
  "approval-responded",
] as const;

export type AgentToolPartState = (typeof AGENT_TOOL_PART_STATES)[number];

export interface AgentToolApproval {
  id: string;
  approved?: boolean;
}

export interface AgentDynamicToolPart {
  type: "dynamic-tool";
  toolName: string;
  toolCallId: string;
  state: AgentToolPartState;
  input?: unknown;
  output?: unknown;
  errorText?: string;
  approval?: AgentToolApproval;
}

export interface AgentStepStartPart {
  type: "step-start";
}

export type AgentMessagePart =
  | AgentTextPart
  | AgentReasoningPart
  | AgentFilePart
  | AgentSourceDocumentPart
  | AgentDynamicToolPart
  | AgentStepStartPart;

export interface AgentUIMessage {
  id: string;
  role: AgentMessageRole;
  parts: AgentMessagePart[];
  metadata?: Record<string, unknown>;
  createdAt?: string;
}

export interface AgentSnapshotRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface AgentTokenUsage {
  inputTokens?: number;
  outputTokens?: number;
  totalTokens?: number;
  cachedInputTokens?: number;
  cacheCreationInputTokens?: number;
  toolUsePromptTokens?: number;
  reasoningTokens?: number;
  cost?: AgentTokenCost;
  [key: string]: unknown;
}

export interface AgentTokenCost {
  input?: number;
  output?: number;
  cacheRead?: number;
  cacheWrite?: number;
  total?: number;
  [key: string]: unknown;
}

export interface AgentRunStartChunk {
  type: "run-start";
  runId: string;
  conversationId: string;
}

export interface AgentTextStartChunk {
  type: "text-start";
  id: string;
  delta?: string;
  text?: string;
}

export interface AgentTextDeltaChunk {
  type: "text-delta";
  id: string;
  delta?: string;
  text?: string;
}

export interface AgentTextEndChunk {
  type: "text-end";
  id: string;
  delta?: string;
  text?: string;
}

export interface AgentReasoningStartChunk {
  type: "reasoning-start";
  id: string;
  delta?: string;
  text?: string;
}

export interface AgentReasoningDeltaChunk {
  type: "reasoning-delta";
  id: string;
  delta?: string;
  text?: string;
}

export interface AgentReasoningEndChunk {
  type: "reasoning-end";
  id: string;
  delta?: string;
  text?: string;
}

export interface AgentToolInputStartChunk {
  type: "tool-input-start";
  toolCallId: string;
  toolName: string;
}

export interface AgentToolInputDeltaChunk {
  type: "tool-input-delta";
  toolCallId: string;
  delta: string;
}

export interface AgentToolInputAvailableChunk {
  type: "tool-input-available";
  toolCallId: string;
  toolName: string;
  input: unknown;
}

export interface AgentToolOutputAvailableChunk {
  type: "tool-output-available";
  toolCallId: string;
  toolName: string;
  output: unknown;
}

export interface AgentToolOutputErrorChunk {
  type: "tool-output-error";
  toolCallId: string;
  toolName: string;
  errorText: string;
}

export interface AgentSourceDocumentChunk {
  type: "source-document";
  sourceId: string;
  mediaType?: string;
  title?: string;
  pageIndex?: number;
  url?: string;
  rect?: AgentSnapshotRect;
  quote?: string;
  kind?: AgentSourceKind;
}

export interface AgentSnapshotRequestChunk {
  type: "snapshot-request";
  requestId: string;
  pageIndex: number;
  rect?: AgentSnapshotRect;
  reason?: string;
}

export interface AgentStepStartChunk {
  type: "step-start";
}

export interface AgentFinishChunk {
  type: "finish";
  messageId?: string;
  finishReason?: string;
  model?: string;
  stepCount?: number;
  toolCallCount?: number;
  usage?: AgentTokenUsage;
  createdAt?: string;
  durationMs?: number;
}

export interface AgentErrorChunk {
  type: "error";
  errorText: string;
  category?: string;
  model?: string;
  stepCount?: number;
  toolCallCount?: number;
  usage?: AgentTokenUsage;
  createdAt?: string;
  durationMs?: number;
}

export type AgentStreamChunk =
  | AgentRunStartChunk
  | AgentTextStartChunk
  | AgentTextDeltaChunk
  | AgentTextEndChunk
  | AgentReasoningStartChunk
  | AgentReasoningDeltaChunk
  | AgentReasoningEndChunk
  | AgentToolInputStartChunk
  | AgentToolInputDeltaChunk
  | AgentToolInputAvailableChunk
  | AgentToolOutputAvailableChunk
  | AgentToolOutputErrorChunk
  | AgentSourceDocumentChunk
  | AgentSnapshotRequestChunk
  | AgentStepStartChunk
  | AgentFinishChunk
  | AgentErrorChunk;

export const AGENT_TOOL_STATE_LABEL_KEYS: Record<AgentToolPartState, string> = {
  "input-streaming": "agentUi.toolState.inputStreaming",
  "input-available": "agentUi.toolState.inputAvailable",
  "output-available": "agentUi.toolState.outputAvailable",
  "output-error": "agentUi.toolState.outputError",
  "approval-requested": "agentUi.toolState.approvalRequested",
  "approval-responded": "agentUi.toolState.approvalResponded",
};
