import type { AgentReasoningEffort, AgentToolPartState } from "@dailypaper/agent-ui-core";

export interface AgentUiLabels {
  conversationLabel: string;
  emptyTitle: string;
  emptyDescription: string;
  streaming: string;
  roleUser: string;
  roleAssistant: string;
  roleSystem: string;
  reasoningTitle: string;
  reasoningStreamingTitle: string;
  fileLabel: string;
  sourceLabel: string;
  sourcePage: string;
  toolShowDetails: string;
  toolHideDetails: string;
  toolArguments: string;
  toolOutput: string;
  toolError: string;
  toolNoDetails: string;
  toolApprove: string;
  toolReject: string;
  toolApproved: string;
  toolRejected: string;
  toolKeep: string;
  toolDiscard: string;
  toolPendingHighlight: string;
  toolStateInputStreaming: string;
  toolStateInputAvailable: string;
  toolStateOutputAvailable: string;
  toolStateOutputError: string;
  toolStateApprovalRequested: string;
  toolStateApprovalResponded: string;
  toolStateUnknown: string;
  composerPlaceholder: string;
  composerSend: string;
  composerStop: string;
  composerHint: string;
  reasoningLabel: string;
  reasoningOff: string;
  reasoningLow: string;
  reasoningMedium: string;
  reasoningHigh: string;
  contextLabel: string;
  removeContext: string;
  historyLabel: string;
  newConversation: string;
  historySearchPlaceholder: string;
  historyClearSearch: string;
  historyEmpty: string;
  historyNoResults: string;
  historyLoading: string;
  historyUntitled: string;
  historyMessageCount: string;
  sidebarLabel: string;
  sidebarCollapse: string;
  sidebarExpand: string;
  sidebarResize: string;
}

export const defaultAgentUiLabels: AgentUiLabels = {
  conversationLabel: "Conversation",
  emptyTitle: "Start a conversation",
  emptyDescription: "Ask about the current page, a figure, or a cited method.",
  streaming: "Responding…",
  roleUser: "You",
  roleAssistant: "Agent",
  roleSystem: "System",
  reasoningTitle: "Reasoning",
  reasoningStreamingTitle: "Reasoning…",
  fileLabel: "Attachment",
  sourceLabel: "Source",
  sourcePage: "Page {page}",
  toolShowDetails: "Show details",
  toolHideDetails: "Hide details",
  toolArguments: "Arguments",
  toolOutput: "Output",
  toolError: "Error",
  toolNoDetails: "No details",
  toolApprove: "Approve",
  toolReject: "Reject",
  toolApproved: "Approved",
  toolRejected: "Rejected",
  toolKeep: "Keep",
  toolDiscard: "Discard",
  toolPendingHighlight: "Pending highlight",
  toolStateInputStreaming: "Preparing input",
  toolStateInputAvailable: "Running",
  toolStateOutputAvailable: "Completed",
  toolStateOutputError: "Failed",
  toolStateApprovalRequested: "Needs approval",
  toolStateApprovalResponded: "Approval recorded",
  toolStateUnknown: "Unknown",
  composerPlaceholder: "Ask about this paper…",
  composerSend: "Send",
  composerStop: "Stop",
  composerHint: "Enter to send · Shift+Enter for a new line",
  reasoningLabel: "Reasoning effort",
  reasoningOff: "Off",
  reasoningLow: "Low",
  reasoningMedium: "Medium",
  reasoningHigh: "High",
  contextLabel: "Context",
  removeContext: "Remove context: {label}",
  historyLabel: "Conversations",
  newConversation: "New conversation",
  historySearchPlaceholder: "Search conversations",
  historyClearSearch: "Clear search",
  historyEmpty: "No conversations yet",
  historyNoResults: "No matching conversations",
  historyLoading: "Loading conversations…",
  historyUntitled: "Untitled conversation",
  historyMessageCount: "{count} messages",
  sidebarLabel: "Agent",
  sidebarCollapse: "Collapse agent panel",
  sidebarExpand: "Expand agent panel",
  sidebarResize: "Resize agent panel",
};

export const AGENT_TOOL_STATE_LABEL_FIELDS: Record<AgentToolPartState, keyof AgentUiLabels> = {
  "input-streaming": "toolStateInputStreaming",
  "input-available": "toolStateInputAvailable",
  "output-available": "toolStateOutputAvailable",
  "output-error": "toolStateOutputError",
  "approval-requested": "toolStateApprovalRequested",
  "approval-responded": "toolStateApprovalResponded",
};

export function reasoningEffortLabelKey(effort: AgentReasoningEffort): keyof AgentUiLabels {
  switch (effort) {
    case "off":
      return "reasoningOff";
    case "low":
      return "reasoningLow";
    case "medium":
      return "reasoningMedium";
    case "high":
      return "reasoningHigh";
  }
}

export function resolveAgentUiLabels(override?: Partial<AgentUiLabels>): AgentUiLabels {
  if (!override) return { ...defaultAgentUiLabels };
  const resolved = { ...defaultAgentUiLabels };
  for (const key of Object.keys(defaultAgentUiLabels) as (keyof AgentUiLabels)[]) {
    const value = override[key];
    if (value !== undefined) resolved[key] = value;
  }
  return resolved;
}

export function formatAgentUiLabel(template: string, values: Record<string, string | number>): string {
  return template.replace(/\{(\w+)\}/g, (match, key: string) => (
    Object.prototype.hasOwnProperty.call(values, key) ? String(values[key]) : match
  ));
}
