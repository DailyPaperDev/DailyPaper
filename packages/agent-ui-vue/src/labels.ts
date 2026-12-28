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
  sourceKindPage: string;
  sourceKindPassage: string;
  sourceKindFigure: string;
  sourceKindSnapshot: string;
  sourceKindCitation: string;
  sourcePage: string;
  sourceJump: string;
  sourceJumpFigure: string;
  sourceJumpPassage: string;
  sourceOpenExternal: string;
  citationJump: string;
  citationJumpFigure: string;
  citationJumpFigureNoPage: string;
  citationJumpPassage: string;
  citationJumpMultiple: string;
  svgPreview: string;
  svgSource: string;
  svgGenerating: string;
  svgFullscreen: string;
  htmlPreview: string;
  htmlSource: string;
  htmlGenerating: string;
  htmlFullscreen: string;
  htmlFullscreenClose: string;
  artifactFitHeight: string;
  artifactRestoreHeight: string;
  artifactResizeHeight: string;
  blockCollapse: string;
  blockExpand: string;
  processCompleted: string;
  processStepCount: string;
  processShow: string;
  processHide: string;
  imageZoom: string;
  imageZoomClose: string;
  imageZoomIn: string;
  imageZoomOut: string;
  imageZoomReset: string;
  copy: string;
  copied: string;
  copyFailed: string;
  downloadSvg: string;
  downloadHtml: string;
  conversationResize: string;
  scrollToBottom: string;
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
  toolPendingHighlightJump: string;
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
  modelLabel: string;
  modelSelect: string;
  modelSearchPlaceholder: string;
  modelSearchClear: string;
  modelSearchNoResults: string;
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
  renameConversation: string;
  renamePlaceholder: string;
  renameSave: string;
  renameCancel: string;
  deleteConversation: string;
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
  sourceKindPage: "Page",
  sourceKindPassage: "Quote",
  sourceKindFigure: "Figure",
  sourceKindSnapshot: "Snapshot",
  sourceKindCitation: "Citation",
  sourcePage: "Page {page}",
  sourceJump: "Jump to {page} in PDF",
  sourceJumpFigure: "Jump to figure on page {page} in PDF",
  sourceJumpPassage: "Jump to quoted passage on page {page} in PDF",
  sourceOpenExternal: "Open source link",
  citationJump: "Jump to page {page} in PDF",
  citationJumpFigure: "Jump to figure {figure} on page {page} in PDF",
  citationJumpFigureNoPage: "Jump to figure {figure} in PDF",
  citationJumpPassage: "Jump to quoted passage on page {page} in PDF",
  citationJumpMultiple: "Jump to {count} locations in PDF",
  svgPreview: "Image",
  svgSource: "Source",
  svgGenerating: "Generating SVG…",
  svgFullscreen: "Fullscreen SVG",
  htmlPreview: "Preview",
  htmlSource: "Source",
  htmlGenerating: "Generating HTML…",
  htmlFullscreen: "Fullscreen HTML preview",
  htmlFullscreenClose: "Exit fullscreen",
  artifactFitHeight: "Fill available height",
  artifactRestoreHeight: "Restore default height",
  artifactResizeHeight: "Drag to resize height",
  blockCollapse: "Collapse",
  blockExpand: "Expand",
  processCompleted: "Completed",
  processStepCount: "{count} steps",
  processShow: "Show thinking and tools",
  processHide: "Hide thinking and tools",
  imageZoom: "Zoom image",
  imageZoomClose: "Close image preview",
  imageZoomIn: "Zoom in",
  imageZoomOut: "Zoom out",
  imageZoomReset: "Reset zoom",
  copy: "Copy",
  copied: "Copied",
  copyFailed: "Copy failed",
  downloadSvg: "Download SVG",
  downloadHtml: "Download HTML",
  conversationResize: "Resize conversation width",
  scrollToBottom: "Scroll to bottom",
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
  toolPendingHighlightJump: "View in PDF",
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
  modelLabel: "Model",
  modelSelect: "Switch model: {model}",
  modelSearchPlaceholder: "Search models",
  modelSearchClear: "Clear model search",
  modelSearchNoResults: "No matching models",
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
  renameConversation: "Rename conversation",
  renamePlaceholder: "Conversation title",
  renameSave: "Save title",
  renameCancel: "Cancel rename",
  deleteConversation: "Delete conversation",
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
