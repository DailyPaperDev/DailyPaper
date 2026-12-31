import type {
  AgentReasoningEffort,
  AgentTokenUsage,
  AgentToolPartState,
} from "@dailypaper/agent-ui-core";

export interface AgentUiLabels {
  conversationLabel: string;
  emptyTitle: string;
  emptyDescription: string;
  streaming: string;
  running: string;
  runningWithDuration: string;
  roleUser: string;
  roleAssistant: string;
  roleSystem: string;
  clockMonthDay: string;
  clockYearMonthDay: string;
  durationLabel: string;
  durationSeconds: string;
  durationMinutes: string;
  durationHours: string;
  usageLabel: string;
  tokenCount: string;
  usageInput: string;
  usageOutput: string;
  usageReasoning: string;
  usageCacheRead: string;
  usageCacheWrite: string;
  usageModel: string;
  usageDialogTitle: string;
  usageModelLabel: string;
  usageCacheHitLabel: string;
  usageCacheHitRate: string;
  usageUncachedInputLabel: string;
  usageCachedInputLabel: string;
  usageCacheWriteLabel: string;
  usageOutputLabel: string;
  usageReasoningInline: string;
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
  sectionReading: string;
  sectionRead: string;
  sectionPages: string;
  sectionReadMeta: string;
  sectionShowDetails: string;
  sectionHideDetails: string;
  sectionUntitled: string;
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
  followUpTitle: string;
  followUpLoading: string;
  followUpHint: string;
  scrollToBottom: string;
  loadOlder: string;
  loadingOlder: string;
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
  outlineLabel: string;
  outlineTitle: string;
  outlineEmpty: string;
  outlineLoading: string;
  outlineError: string;
  outlineJump: string;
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
  running: "Deep diving",
  runningWithDuration: "Deep diving for {duration} ···",
  roleUser: "You",
  roleAssistant: "Agent",
  roleSystem: "System",
  clockMonthDay: "{month}/{day}",
  clockYearMonthDay: "{year}-{month}-{day}",
  durationLabel: "Duration {duration}",
  durationSeconds: "{seconds}s",
  durationMinutes: "{minutes}m {seconds}s",
  durationHours: "{hours}h {minutes}m {seconds}s",
  usageLabel: "Usage {tokens}",
  tokenCount: "{count} tok",
  usageInput: "Input {tokens}",
  usageOutput: "Output {tokens}",
  usageReasoning: "Reasoning {tokens}",
  usageCacheRead: "Cached input {tokens}",
  usageCacheWrite: "Cache write {tokens}",
  usageModel: "Model {model}",
  usageDialogTitle: "Turn usage",
  usageModelLabel: "Model",
  usageCacheHitLabel: "Cache hit",
  usageCacheHitRate: "Cache hit {percent}%",
  usageUncachedInputLabel: "Uncached input",
  usageCachedInputLabel: "Cached input",
  usageCacheWriteLabel: "Cache write",
  usageOutputLabel: "Output",
  usageReasoningInline: "({tokens} reasoning)",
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
  sectionReading: "Reading {section}",
  sectionRead: "Read {section}",
  sectionPages: "{pages} pages",
  sectionReadMeta: "{pages} pages · {count} reads",
  sectionShowDetails: "Show read details",
  sectionHideDetails: "Hide read details",
  sectionUntitled: "Paper sections",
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
  followUpTitle: "Explore further",
  followUpLoading: "Preparing follow-up questions…",
  followUpHint: "Click to use",
  scrollToBottom: "Scroll to bottom",
  loadOlder: "Load earlier",
  loadingOlder: "Loading earlier…",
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
  outlineLabel: "Outline",
  outlineTitle: "Outline",
  outlineEmpty: "No messages yet",
  outlineLoading: "Loading outline…",
  outlineError: "Failed to load outline: {error}",
  outlineJump: "Jump to message",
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

function nonNegativeNumber(value: unknown): number | undefined {
  return typeof value === "number" && Number.isFinite(value) && value >= 0 ? value : undefined;
}

function pad2(value: number): string {
  return String(value).padStart(2, "0");
}

export function formatAgentTokenCount(value: number): string {
  const normalized = Number.isFinite(value) ? Math.max(0, value) : 0;
  const scaled = (candidate: number): string => (
    candidate >= 100
      ? String(Math.round(candidate))
      : String(Math.round(candidate * 10) / 10)
  );
  if (normalized < 1_000) return String(Math.round(normalized));
  if (normalized < 1_000_000) return `${scaled(normalized / 1_000)}K`;
  return `${scaled(normalized / 1_000_000)}M`;
}

export function formatAgentExactTokenCount(value: number): string {
  const normalized = Number.isFinite(value) ? Math.max(0, Math.floor(value)) : 0;
  return String(normalized).replace(/\B(?=(\d{3})+(?!\d))/g, ",");
}

export function agentUsageTotal(usage: AgentTokenUsage): number | undefined {
  const total = nonNegativeNumber(usage.totalTokens);
  if (total !== undefined) return total;
  const input = nonNegativeNumber(usage.inputTokens);
  const output = nonNegativeNumber(usage.outputTokens);
  if (input === undefined && output === undefined) return undefined;
  return (input ?? 0) + (output ?? 0);
}

export function formatAgentElapsedDuration(
  durationMs: number,
  labels: AgentUiLabels,
): string | undefined {
  if (!Number.isFinite(durationMs)) return undefined;
  const totalSeconds = Math.max(0, Math.floor(durationMs / 1000));
  const hours = Math.floor(totalSeconds / 3600);
  const minutes = Math.floor(totalSeconds / 60) % 60;
  const seconds = totalSeconds % 60;
  if (hours > 0) {
    return formatAgentUiLabel(labels.durationHours, { hours, minutes, seconds });
  }
  if (totalSeconds >= 60) {
    return formatAgentUiLabel(labels.durationMinutes, { minutes, seconds });
  }
  return formatAgentUiLabel(labels.durationSeconds, { seconds });
}

export function formatAgentDuration(durationMs: number, labels: AgentUiLabels): string | undefined {
  const duration = formatAgentElapsedDuration(Math.max(1_000, durationMs), labels);
  return duration === undefined
    ? undefined
    : formatAgentUiLabel(labels.durationLabel, { duration });
}

export function formatAgentMessageClock(
  value: string | number | Date,
  labels: AgentUiLabels,
  now: string | number | Date = Date.now(),
): string | undefined {
  const timestamp = value instanceof Date
    ? value.getTime()
    : typeof value === "number"
      ? value
      : Date.parse(value);
  if (!Number.isFinite(timestamp)) return undefined;
  const referenceTimestamp = now instanceof Date
    ? now.getTime()
    : typeof now === "number"
      ? now
      : Date.parse(now);
  if (!Number.isFinite(referenceTimestamp)) return undefined;
  const date = new Date(timestamp);
  const reference = new Date(referenceTimestamp);
  const clock = `${pad2(date.getHours())}:${pad2(date.getMinutes())}`;
  if (
    date.getFullYear() === reference.getFullYear()
    && date.getMonth() === reference.getMonth()
    && date.getDate() === reference.getDate()
  ) {
    return clock;
  }
  const values = {
    year: date.getFullYear(),
    month: date.getMonth() + 1,
    day: date.getDate(),
  };
  const day = date.getFullYear() === reference.getFullYear()
    ? formatAgentUiLabel(labels.clockMonthDay, values)
    : formatAgentUiLabel(labels.clockYearMonthDay, values);
  return `${day} ${clock}`;
}

function formatAgentUsageValue(labels: AgentUiLabels, value: number): string {
  return formatAgentUiLabel(labels.tokenCount, {
    count: formatAgentExactTokenCount(value),
  });
}

export function formatAgentUsageSummary(
  usage: AgentTokenUsage,
  labels: AgentUiLabels,
): string | undefined {
  const total = agentUsageTotal(usage);
  if (total === undefined) return undefined;
  return formatAgentUiLabel(labels.usageLabel, {
    tokens: formatAgentUiLabel(labels.tokenCount, { count: formatAgentTokenCount(total) }),
  });
}

export function formatAgentUsageTitle(
  usage: AgentTokenUsage,
  labels: AgentUiLabels,
  model?: string,
): string | undefined {
  const total = agentUsageTotal(usage);
  if (total === undefined) return undefined;
  const lines = [
    formatAgentUiLabel(labels.usageLabel, {
      tokens: formatAgentUiLabel(labels.tokenCount, { count: formatAgentExactTokenCount(total) }),
    }),
  ];
  const input = nonNegativeNumber(usage.inputTokens);
  if (input !== undefined) {
    lines.push(formatAgentUiLabel(labels.usageInput, { tokens: formatAgentUsageValue(labels, input) }));
  }
  const output = nonNegativeNumber(usage.outputTokens);
  if (output !== undefined) {
    lines.push(formatAgentUiLabel(labels.usageOutput, { tokens: formatAgentUsageValue(labels, output) }));
  }
  const reasoning = nonNegativeNumber(usage.reasoningTokens);
  if (reasoning !== undefined) {
    lines.push(formatAgentUiLabel(labels.usageReasoning, { tokens: formatAgentUsageValue(labels, reasoning) }));
  }
  const cachedInput = nonNegativeNumber(usage.cachedInputTokens);
  if (cachedInput !== undefined) {
    lines.push(formatAgentUiLabel(labels.usageCacheRead, { tokens: formatAgentUsageValue(labels, cachedInput) }));
  }
  const cacheWrite = nonNegativeNumber(usage.cacheCreationInputTokens);
  if (cacheWrite !== undefined) {
    lines.push(formatAgentUiLabel(labels.usageCacheWrite, { tokens: formatAgentUsageValue(labels, cacheWrite) }));
  }
  const trimmedModel = model?.trim();
  if (trimmedModel) {
    lines.push(formatAgentUiLabel(labels.usageModel, { model: trimmedModel }));
  }
  return lines.join("\n");
}

export function formatAgentCacheHitRate(
  usage: AgentTokenUsage,
  labels: AgentUiLabels,
): string | undefined {
  const percent = agentUsageCacheHitPercent(usage);
  if (percent === undefined) return undefined;
  return formatAgentUiLabel(labels.usageCacheHitRate, { percent });
}

export function agentUsageCacheHitPercent(usage: AgentTokenUsage): number | undefined {
  const input = nonNegativeNumber(usage.inputTokens);
  const cachedInput = nonNegativeNumber(usage.cachedInputTokens);
  if (input === undefined || cachedInput === undefined || input <= 0) return undefined;
  return Math.min(100, Math.max(0, Math.round((cachedInput / input) * 100)));
}
