import type { Component } from "vue";
import type {
  AgentDynamicToolPart,
  AgentMessagePart,
  AgentReasoningEffort,
  AgentUIMessage,
} from "@dailypaper/agent-ui-core";
import type { AgentUiLabels } from "./labels";

export interface AgentToolRendererProps {
  part: AgentDynamicToolPart;
  message?: AgentUIMessage;
  labels: AgentUiLabels;
  toolTitle?: string;
  approve?: (payload?: unknown) => void;
  reject?: (payload?: unknown) => void;
  keep?: (payload?: unknown) => void;
  discard?: (payload?: unknown) => void;
}

export type AgentToolRendererRegistry = Record<string, Component>;

export interface AgentToolActionPayload {
  part: AgentDynamicToolPart;
  toolCallId: string;
  approvalId?: string;
}

export interface AgentHighlightActionPayload extends AgentToolActionPayload {
  annotationId: string;
}

export interface AgentComposerContext {
  id: string;
  label: string;
  kind?: "page" | "selection" | "figure" | "text";
  removable?: boolean;
}

export interface AgentComposerSubmitPayload {
  text: string;
  reasoning: AgentReasoningEffort;
  contexts: AgentComposerContext[];
}

export interface AgentConversationSummary {
  id: string;
  title?: string;
  preview?: string;
  createdAt?: string;
  updatedAt?: string;
  messageCount?: number;
}

export type AgentMessagePartSlotProps = {
  part: AgentMessagePart;
  message: AgentUIMessage;
  labels: AgentUiLabels;
};
