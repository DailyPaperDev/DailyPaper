import type { Component } from "vue";
import type {
  AgentDynamicToolPart,
  AgentMessagePart,
  AgentReasoningEffort,
  AgentSourceKind,
  AgentSnapshotRect,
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

export interface AgentSourceFocusTarget {
  pageIndex: number;
  rect?: AgentSnapshotRect;
  quote?: string;
  kind?: AgentSourceKind;
  figure?: string | number;
}

export interface AgentSourceFocusPayload extends AgentSourceFocusTarget {
  sourceId?: string;
  url?: string;
  targets?: AgentSourceFocusTarget[];
}

export interface AgentComposerContext {
  id: string;
  label: string;
  kind?: "page" | "selection" | "figure" | "text";
  removable?: boolean;
}

export interface AgentComposerModelOption {
  providerId: string;
  providerName: string;
  model: string;
}

export interface AgentComposerSubmitPayload {
  text: string;
  reasoning: AgentReasoningEffort;
  providerId?: string;
  model?: string;
  contexts: AgentComposerContext[];
}

export interface AgentConversationSummary {
  id: string;
  paperId?: string;
  attachmentId?: string;
  title?: string;
  preview?: string;
  createdAt?: string;
  updatedAt?: string;
  messageCount?: number;
  compactedAt?: string;
}

export interface AgentImageZoomPayload {
  src: string;
  alt?: string;
}

export interface AgentArtifactSavePayload {
  filename: string;
  content: string;
  mediaType: string;
}

export type AgentArtifactSaveHandler = (
  payload: AgentArtifactSavePayload,
) => Promise<boolean | void> | boolean | void;

export type AgentMessagePartSlotProps = {
  part: AgentMessagePart;
  message: AgentUIMessage;
  labels: AgentUiLabels;
};
