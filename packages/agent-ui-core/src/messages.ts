import {
  normalizeAgentCount,
  normalizeAgentDurationMs,
  normalizeAgentFollowUpQuestions,
  normalizeAgentModel,
  normalizeAgentTokenUsage,
} from "./reducer";
import { AGENT_TOOL_STATE_LABEL_KEYS } from "./types";
import type {
  AgentDynamicToolPart,
  AgentFilePart,
  AgentMessagePart,
  AgentMessageRole,
  AgentReasoningPart,
  AgentSourceDocumentPart,
  AgentSnapshotRect,
  AgentTextPart,
  AgentToolApproval,
  AgentToolPartState,
  AgentUIMessage,
} from "./types";

export type AgentFileInput = Omit<AgentFilePart, "type">;

export interface AgentMessageOptions {
  id?: string;
  metadata?: Record<string, unknown>;
  createdAt?: string;
}

export interface ExtractConversationTextOptions {
  includeReasoning?: boolean;
  includeSources?: boolean;
  includeTools?: boolean;
}

let fallbackIdCounter = 0;

export function createAgentMessageId(prefix = "message"): string {
  const cryptoApi = globalThis.crypto;
  if (cryptoApi && typeof cryptoApi.randomUUID === "function") {
    return `${prefix}-${cryptoApi.randomUUID()}`;
  }
  fallbackIdCounter += 1;
  return `${prefix}-${Date.now().toString(36)}-${fallbackIdCounter}`;
}

function toFilePart(file: AgentFileInput | AgentFilePart): AgentFilePart {
  const part: AgentFilePart = { type: "file", mediaType: file.mediaType };
  if (file.filename !== undefined) part.filename = file.filename;
  if (file.artifactId !== undefined) part.artifactId = file.artifactId;
  if (file.url !== undefined) part.url = file.url;
  if (file.previewUrl !== undefined) part.previewUrl = file.previewUrl;
  return part;
}

function applyMessageOptions(message: AgentUIMessage, options?: AgentMessageOptions): AgentUIMessage {
  if (options?.id) message.id = options.id;
  if (options?.metadata) message.metadata = { ...options.metadata };
  if (options?.createdAt) message.createdAt = options.createdAt;
  return message;
}

export function createUserMessage(
  text: string,
  files: readonly (AgentFileInput | AgentFilePart)[] = [],
  options?: AgentMessageOptions,
): AgentUIMessage {
  const parts: AgentMessagePart[] = files.map(toFilePart);
  if (text.length > 0) parts.push({ type: "text", text });
  return applyMessageOptions({
    id: createAgentMessageId("user"),
    role: "user",
    parts,
  }, options);
}

export function createAssistantMessage(options?: AgentMessageOptions): AgentUIMessage {
  return applyMessageOptions({
    id: createAgentMessageId("assistant"),
    role: "assistant",
    parts: [],
  }, options);
}

export function createSystemMessage(text: string, options?: AgentMessageOptions): AgentUIMessage {
  return applyMessageOptions({
    id: createAgentMessageId("system"),
    role: "system",
    parts: text.length > 0 ? [{ type: "text", text }] : [],
  }, options);
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function stripTransientData(value: unknown, seen = new WeakSet<object>()): unknown {
  if (typeof value === "string") {
    return /^(data|blob):/i.test(value) ? undefined : value;
  }
  if (value === null || typeof value !== "object") return value;
  if (seen.has(value)) return undefined;
  seen.add(value);
  if (Array.isArray(value)) {
    const items: unknown[] = [];
    for (const item of value) {
      const sanitized = stripTransientData(item, seen);
      if (sanitized !== undefined) items.push(sanitized);
    }
    return items;
  }
  const result: Record<string, unknown> = {};
  for (const [key, item] of Object.entries(value)) {
    if (key === "previewUrl") continue;
    const sanitized = stripTransientData(item, seen);
    if (sanitized !== undefined) result[key] = sanitized;
  }
  return result;
}

function serializePart(part: AgentMessagePart): AgentMessagePart {
  switch (part.type) {
    case "text": {
      const next: AgentTextPart = { type: "text", text: part.text };
      if (part.id !== undefined) next.id = part.id;
      if (part.state !== undefined) next.state = part.state;
      return next;
    }
    case "reasoning": {
      const next: AgentReasoningPart = { type: "reasoning", text: part.text };
      if (part.id !== undefined) next.id = part.id;
      if (part.state !== undefined) next.state = part.state;
      return next;
    }
    case "file": {
      const next: AgentFilePart = { type: "file", mediaType: part.mediaType };
      if (part.filename !== undefined) next.filename = part.filename;
      if (part.artifactId !== undefined) next.artifactId = part.artifactId;
      if (part.url !== undefined && !/^(data|blob):/i.test(part.url)) next.url = part.url;
      return next;
    }
    case "source-document": {
      const next: AgentSourceDocumentPart = { type: "source-document", sourceId: part.sourceId };
      if (part.mediaType !== undefined) next.mediaType = part.mediaType;
      if (part.title !== undefined) next.title = part.title;
      if (part.pageIndex !== undefined) next.pageIndex = part.pageIndex;
      if (part.url !== undefined) next.url = part.url;
      const rect = normalizeRect(part.rect);
      if (rect !== undefined) next.rect = rect;
      if (part.quote !== undefined) next.quote = part.quote;
      if (part.kind !== undefined) next.kind = part.kind;
      return next;
    }
    case "dynamic-tool": {
      const next: AgentDynamicToolPart = {
        type: "dynamic-tool",
        toolName: part.toolName,
        toolCallId: part.toolCallId,
        state: part.state,
      };
      if (part.input !== undefined) next.input = stripTransientData(part.input);
      if (part.output !== undefined) next.output = stripTransientData(part.output);
      if (part.errorText !== undefined) next.errorText = part.errorText;
      if (part.approval !== undefined) next.approval = { ...part.approval };
      return next;
    }
    case "step-start":
      return { type: "step-start" };
  }
}

export function serializeConversationForStorage(messages: readonly AgentUIMessage[]): AgentUIMessage[] {
  return messages.map((message) => {
    const stored: AgentUIMessage = {
      id: message.id,
      role: message.role,
      parts: message.parts.map(serializePart),
    };
    if (message.metadata !== undefined) {
      const metadata = stripTransientData(message.metadata);
      if (isRecord(metadata)) stored.metadata = metadata;
    }
    if (message.createdAt !== undefined) stored.createdAt = message.createdAt;
    return stored;
  });
}

export function extractConversationText(
  messages: readonly AgentUIMessage[],
  options: ExtractConversationTextOptions = {},
): string {
  const includeReasoning = options.includeReasoning ?? true;
  const includeSources = options.includeSources ?? false;
  const includeTools = options.includeTools ?? false;
  const chunks: string[] = [];
  for (const message of messages) {
    for (const part of message.parts) {
      if (part.type === "text") {
        const text = part.text.trim();
        if (text) chunks.push(text);
      } else if (part.type === "reasoning" && includeReasoning) {
        const text = part.text.trim();
        if (text) chunks.push(text);
      } else if (part.type === "source-document" && includeSources) {
        const text = part.title?.trim();
        if (text) chunks.push(text);
      } else if (part.type === "dynamic-tool" && includeTools) {
        chunks.push(part.toolName);
      }
    }
  }
  return chunks.join("\n\n");
}

export function isToolPart(part: AgentMessagePart): part is AgentDynamicToolPart {
  return part.type === "dynamic-tool";
}

export function toolPartStateLabelKey(state: AgentToolPartState): string {
  return AGENT_TOOL_STATE_LABEL_KEYS[state] ?? "agentUi.toolState.unknown";
}

export function formatAgentToolName(name: string): string {
  const normalized = name.replace(/[_-]+/g, " ").replace(/\s+/g, " ").trim();
  if (!normalized) return name;
  return `${normalized.charAt(0).toUpperCase()}${normalized.slice(1)}`;
}

function normalizeOptionalString(value: unknown): string | undefined {
  return typeof value === "string" ? value : undefined;
}

function normalizeOptionalNumber(value: unknown): number | undefined {
  return typeof value === "number" && Number.isFinite(value) ? value : undefined;
}

function normalizeRect(value: unknown): AgentSnapshotRect | undefined {
  if (!isRecord(value)) return undefined;
  const x = normalizeOptionalNumber(value.x);
  const y = normalizeOptionalNumber(value.y);
  const width = normalizeOptionalNumber(value.width);
  const height = normalizeOptionalNumber(value.height);
  if (x === undefined || y === undefined || width === undefined || height === undefined) return undefined;
  if (width < 0 || height < 0) return undefined;
  return { x, y, width, height };
}

function normalizeApproval(value: unknown): AgentToolApproval | undefined {
  if (!isRecord(value) || typeof value.id !== "string" || !value.id) return undefined;
  return {
    id: value.id,
    ...(typeof value.approved === "boolean" ? { approved: value.approved } : {}),
  };
}

function normalizePart(raw: unknown): AgentMessagePart | undefined {
  if (!isRecord(raw) || typeof raw.type !== "string") return undefined;
  switch (raw.type) {
    case "text": {
      if (typeof raw.text !== "string") return undefined;
      const part: AgentTextPart = { type: "text", text: raw.text };
      const id = normalizeOptionalString(raw.id);
      if (id !== undefined) part.id = id;
      if (raw.state === "streaming" || raw.state === "done") part.state = raw.state;
      return part;
    }
    case "reasoning": {
      if (typeof raw.text !== "string") return undefined;
      const part: AgentReasoningPart = { type: "reasoning", text: raw.text };
      const id = normalizeOptionalString(raw.id);
      if (id !== undefined) part.id = id;
      if (raw.state === "streaming" || raw.state === "done") part.state = raw.state;
      return part;
    }
    case "file": {
      if (typeof raw.mediaType !== "string" || !raw.mediaType) return undefined;
      const part: AgentFilePart = { type: "file", mediaType: raw.mediaType };
      const filename = normalizeOptionalString(raw.filename);
      const artifactId = normalizeOptionalString(raw.artifactId);
      const url = normalizeOptionalString(raw.url);
      const previewUrl = normalizeOptionalString(raw.previewUrl);
      if (filename !== undefined) part.filename = filename;
      if (artifactId !== undefined) part.artifactId = artifactId;
      if (url !== undefined) part.url = url;
      if (previewUrl !== undefined) part.previewUrl = previewUrl;
      return part;
    }
    case "source-document": {
      if (typeof raw.sourceId !== "string" || !raw.sourceId) return undefined;
      const part: AgentSourceDocumentPart = { type: "source-document", sourceId: raw.sourceId };
      const mediaType = normalizeOptionalString(raw.mediaType);
      const title = normalizeOptionalString(raw.title);
      const pageIndex = normalizeOptionalNumber(raw.pageIndex);
      const url = normalizeOptionalString(raw.url);
      const rect = normalizeRect(raw.rect);
      const quote = normalizeOptionalString(raw.quote);
      const kind = normalizeOptionalString(raw.kind);
      if (mediaType !== undefined) part.mediaType = mediaType;
      if (title !== undefined) part.title = title;
      if (pageIndex !== undefined) part.pageIndex = pageIndex;
      if (url !== undefined) part.url = url;
      if (rect !== undefined) part.rect = rect;
      if (quote !== undefined) part.quote = quote;
      if (kind !== undefined) part.kind = kind;
      return part;
    }
    case "dynamic-tool": {
      if (typeof raw.toolName !== "string" || typeof raw.toolCallId !== "string") return undefined;
      const validStates: readonly string[] = [
        "input-streaming",
        "input-available",
        "output-available",
        "output-error",
        "approval-requested",
        "approval-responded",
      ];
      if (typeof raw.state !== "string" || !validStates.includes(raw.state)) return undefined;
      const part: AgentDynamicToolPart = {
        type: "dynamic-tool",
        toolName: raw.toolName,
        toolCallId: raw.toolCallId,
        state: raw.state as AgentToolPartState,
      };
      if (raw.input !== undefined) part.input = raw.input;
      if (raw.output !== undefined) part.output = raw.output;
      const errorText = normalizeOptionalString(raw.errorText);
      if (errorText !== undefined) part.errorText = errorText;
      const approval = normalizeApproval(raw.approval);
      if (approval) part.approval = approval;
      return part;
    }
    case "step-start":
      return { type: "step-start" };
    default:
      return undefined;
  }
}

const VALID_ROLES: readonly AgentMessageRole[] = ["user", "assistant", "system"];

export function normalizeAgentMessages(messages: readonly unknown[]): AgentUIMessage[] {
  const normalized: AgentUIMessage[] = [];
  for (let index = 0; index < messages.length; index += 1) {
    const raw = messages[index];
    if (!isRecord(raw)) continue;
    if (typeof raw.role !== "string" || !VALID_ROLES.includes(raw.role as AgentMessageRole)) continue;
    if (!Array.isArray(raw.parts)) continue;
    const id = normalizeOptionalString(raw.id) || `message-${normalized.length + 1}`;
    const parts: AgentMessagePart[] = [];
    for (const rawPart of raw.parts) {
      const part = normalizePart(rawPart);
      if (part) parts.push(part);
    }
    const message: AgentUIMessage = {
      id,
      role: raw.role as AgentMessageRole,
      parts,
    };
    if (isRecord(raw.metadata)) {
      const metadata = { ...raw.metadata };
      if (metadata.usage !== undefined) {
        const usage = normalizeAgentTokenUsage(metadata.usage);
        if (usage) metadata.usage = usage;
      }
      const durationMs = normalizeAgentDurationMs(metadata.durationMs)
        ?? normalizeAgentDurationMs(metadata.duration_ms);
      if (durationMs !== undefined) metadata.durationMs = durationMs;
      const model = normalizeAgentModel(metadata.model);
      if (model !== undefined) metadata.model = model;
      const stepCount = normalizeAgentCount(metadata.stepCount)
        ?? normalizeAgentCount(metadata.step_count);
      if (stepCount !== undefined) metadata.stepCount = stepCount;
      const toolCallCount = normalizeAgentCount(metadata.toolCallCount)
        ?? normalizeAgentCount(metadata.tool_call_count);
      if (toolCallCount !== undefined) metadata.toolCallCount = toolCallCount;
      if (metadata.followUpQuestions !== undefined) {
        const followUpQuestions = normalizeAgentFollowUpQuestions(metadata.followUpQuestions);
        if (followUpQuestions.length > 0) metadata.followUpQuestions = followUpQuestions;
        else delete metadata.followUpQuestions;
      }
      message.metadata = metadata;
    }
    const createdAt = normalizeOptionalString(raw.createdAt);
    if (createdAt !== undefined) message.createdAt = createdAt;
    normalized.push(message);
  }
  return normalized;
}
