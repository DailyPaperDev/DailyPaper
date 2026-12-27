import type {
  AgentDynamicToolPart,
  AgentMessagePart,
  AgentReasoningPart,
  AgentSourceDocumentPart,
  AgentStreamChunk,
  AgentTextPart,
  AgentToolApproval,
  AgentUIMessage,
} from "./types";

function findLastIndex<T>(items: readonly T[], predicate: (item: T, index: number) => boolean): number {
  for (let index = items.length - 1; index >= 0; index -= 1) {
    if (predicate(items[index], index)) return index;
  }
  return -1;
}

function replacePart(parts: readonly AgentMessagePart[], index: number, part: AgentMessagePart): AgentMessagePart[] {
  const next = parts.slice();
  next[index] = part;
  return next;
}

function withMetadata(
  message: AgentUIMessage,
  patch: Record<string, unknown>,
): AgentUIMessage {
  return {
    ...message,
    metadata: {
      ...(message.metadata ?? {}),
      ...patch,
    },
  };
}

function startTextPart(parts: readonly AgentMessagePart[], id: string, text?: string): AgentMessagePart[] {
  const index = findLastIndex(parts, (part) => part.type === "text" && part.id === id);
  if (index >= 0) {
    const existing = parts[index] as AgentTextPart;
    return replacePart(parts, index, {
      ...existing,
      text: text ?? existing.text,
      state: "streaming",
    });
  }
  return [...parts, { type: "text", id, text: text ?? "", state: "streaming" }];
}

function appendTextDelta(
  parts: readonly AgentMessagePart[],
  id: string,
  delta: string,
): AgentMessagePart[] {
  const index = findLastIndex(parts, (part) => part.type === "text" && part.id === id);
  if (index < 0) {
    return [...parts, { type: "text", id, text: delta, state: "streaming" }];
  }
  const existing = parts[index] as AgentTextPart;
  return replacePart(parts, index, { ...existing, text: existing.text + delta, state: "streaming" });
}

function endTextPart(parts: readonly AgentMessagePart[], id: string, text?: string): AgentMessagePart[] {
  const index = findLastIndex(parts, (part) => part.type === "text" && part.id === id);
  if (index < 0) {
    if (text === undefined) return parts.slice();
    return [...parts, { type: "text", id, text, state: "done" }];
  }
  const existing = parts[index] as AgentTextPart;
  return replacePart(parts, index, {
    ...existing,
    text: text ?? existing.text,
    state: "done",
  });
}

function startReasoningPart(parts: readonly AgentMessagePart[], id: string, text?: string): AgentMessagePart[] {
  const index = findLastIndex(parts, (part) => part.type === "reasoning" && part.id === id);
  if (index >= 0) {
    const existing = parts[index] as AgentReasoningPart;
    return replacePart(parts, index, {
      ...existing,
      text: text ?? existing.text,
      state: "streaming",
    });
  }
  return [...parts, { type: "reasoning", id, text: text ?? "", state: "streaming" }];
}

function appendReasoningDelta(
  parts: readonly AgentMessagePart[],
  id: string,
  delta: string,
): AgentMessagePart[] {
  const index = findLastIndex(parts, (part) => part.type === "reasoning" && part.id === id);
  if (index < 0) {
    return [...parts, { type: "reasoning", id, text: delta, state: "streaming" }];
  }
  const existing = parts[index] as AgentReasoningPart;
  return replacePart(parts, index, { ...existing, text: existing.text + delta, state: "streaming" });
}

function endReasoningPart(parts: readonly AgentMessagePart[], id: string, text?: string): AgentMessagePart[] {
  const index = findLastIndex(parts, (part) => part.type === "reasoning" && part.id === id);
  if (index < 0) {
    if (text === undefined) return parts.slice();
    return [...parts, { type: "reasoning", id, text, state: "done" }];
  }
  const existing = parts[index] as AgentReasoningPart;
  return replacePart(parts, index, {
    ...existing,
    text: text ?? existing.text,
    state: "done",
  });
}

function startToolInput(
  parts: readonly AgentMessagePart[],
  toolCallId: string,
  toolName: string,
): AgentMessagePart[] {
  const index = findLastIndex(
    parts,
    (part) => part.type === "dynamic-tool" && part.toolCallId === toolCallId,
  );
  const next: AgentDynamicToolPart = {
    type: "dynamic-tool",
    toolName,
    toolCallId,
    state: "input-streaming",
  };
  if (index >= 0) return replacePart(parts, index, next);
  return [...parts, next];
}

function appendToolInputDelta(
  parts: readonly AgentMessagePart[],
  toolCallId: string,
  delta: string,
): AgentMessagePart[] {
  const index = findLastIndex(
    parts,
    (part) => part.type === "dynamic-tool" && part.toolCallId === toolCallId,
  );
  if (index < 0) return parts.slice();
  const existing = parts[index] as AgentDynamicToolPart;
  if (existing.state !== "input-streaming") return parts.slice();
  const input = typeof existing.input === "string"
    ? existing.input + delta
    : existing.input === undefined
      ? delta
      : existing.input;
  return replacePart(parts, index, { ...existing, input });
}

function availableToolInput(
  parts: readonly AgentMessagePart[],
  toolCallId: string,
  toolName: string,
  input: unknown,
): AgentMessagePart[] {
  const index = findLastIndex(
    parts,
    (part) => part.type === "dynamic-tool" && part.toolCallId === toolCallId,
  );
  if (index < 0) {
    return [
      ...parts,
      { type: "dynamic-tool", toolName, toolCallId, state: "input-available", input },
    ];
  }
  const existing = parts[index] as AgentDynamicToolPart;
  const { errorText: _errorText, output: _output, ...rest } = existing;
  return replacePart(parts, index, {
    ...rest,
    toolName,
    state: "input-available",
    input,
  });
}

function availableToolOutput(
  parts: readonly AgentMessagePart[],
  toolCallId: string,
  toolName: string,
  output: unknown,
): AgentMessagePart[] {
  const index = findLastIndex(
    parts,
    (part) => part.type === "dynamic-tool" && part.toolCallId === toolCallId,
  );
  if (index < 0) {
    return [
      ...parts,
      { type: "dynamic-tool", toolName, toolCallId, state: "output-available", output },
    ];
  }
  const existing = parts[index] as AgentDynamicToolPart;
  const { errorText: _errorText, ...rest } = existing;
  return replacePart(parts, index, {
    ...rest,
    toolName,
    state: "output-available",
    output,
  });
}

function errorToolOutput(
  parts: readonly AgentMessagePart[],
  toolCallId: string,
  toolName: string,
  errorText: string,
): AgentMessagePart[] {
  const index = findLastIndex(
    parts,
    (part) => part.type === "dynamic-tool" && part.toolCallId === toolCallId,
  );
  if (index < 0) {
    return [...parts, { type: "dynamic-tool", toolName, toolCallId, state: "output-error", errorText }];
  }
  const existing = parts[index] as AgentDynamicToolPart;
  const { output: _output, ...rest } = existing;
  return replacePart(parts, index, {
    ...rest,
    toolName,
    state: "output-error",
    errorText,
  });
}

function upsertSourceDocument(
  parts: readonly AgentMessagePart[],
  chunk: Extract<AgentStreamChunk, { type: "source-document" }>,
): AgentMessagePart[] {
  const index = findLastIndex(
    parts,
    (part) => part.type === "source-document" && part.sourceId === chunk.sourceId,
  );
  if (index < 0) {
    const part: AgentSourceDocumentPart = {
      type: "source-document",
      sourceId: chunk.sourceId,
    };
    if (chunk.mediaType !== undefined) part.mediaType = chunk.mediaType;
    if (chunk.title !== undefined) part.title = chunk.title;
    if (chunk.pageIndex !== undefined) part.pageIndex = chunk.pageIndex;
    if (chunk.url !== undefined) part.url = chunk.url;
    if (chunk.rect !== undefined) part.rect = { ...chunk.rect };
    if (chunk.quote !== undefined) part.quote = chunk.quote;
    if (chunk.kind !== undefined) part.kind = chunk.kind;
    return [...parts, part];
  }
  const existing = parts[index] as AgentSourceDocumentPart;
  return replacePart(parts, index, {
    ...existing,
    ...(chunk.mediaType !== undefined ? { mediaType: chunk.mediaType } : {}),
    ...(chunk.title !== undefined ? { title: chunk.title } : {}),
    ...(chunk.pageIndex !== undefined ? { pageIndex: chunk.pageIndex } : {}),
    ...(chunk.url !== undefined ? { url: chunk.url } : {}),
    ...(chunk.rect !== undefined ? { rect: { ...chunk.rect } } : {}),
    ...(chunk.quote !== undefined ? { quote: chunk.quote } : {}),
    ...(chunk.kind !== undefined ? { kind: chunk.kind } : {}),
  });
}

function finalizeStreamingParts(parts: readonly AgentMessagePart[]): AgentMessagePart[] {
  let changed = false;
  const next = parts.map((part) => {
    if (part.type === "text" && part.state === "streaming") {
      changed = true;
      return { ...part, state: "done" as const };
    }
    if (part.type === "reasoning" && part.state === "streaming") {
      changed = true;
      return { ...part, state: "done" as const };
    }
    return part;
  });
  return changed ? next : parts.slice();
}

function failOpenToolParts(parts: readonly AgentMessagePart[], errorText: string): AgentMessagePart[] {
  let changed = false;
  const next = parts.map((part) => {
    if (part.type !== "dynamic-tool") return part;
    if (part.state === "output-available" || part.state === "output-error") return part;
    changed = true;
    return {
      ...part,
      state: "output-error" as const,
      errorText: part.errorText ?? errorText,
    };
  });
  return changed ? next : parts.slice();
}

export function applyAgentChunk(message: AgentUIMessage, chunk: AgentStreamChunk): AgentUIMessage {
  switch (chunk.type) {
    case "run-start":
      return withMetadata(message, {
        runId: chunk.runId,
        conversationId: chunk.conversationId,
      });
    case "text-start":
      return { ...message, parts: startTextPart(message.parts, chunk.id, chunk.text) };
    case "text-delta":
      return {
        ...message,
        parts: appendTextDelta(message.parts, chunk.id, chunk.delta ?? chunk.text ?? ""),
      };
    case "text-end":
      return { ...message, parts: endTextPart(message.parts, chunk.id, chunk.text) };
    case "reasoning-start":
      return { ...message, parts: startReasoningPart(message.parts, chunk.id, chunk.text) };
    case "reasoning-delta":
      return {
        ...message,
        parts: appendReasoningDelta(message.parts, chunk.id, chunk.delta ?? chunk.text ?? ""),
      };
    case "reasoning-end":
      return { ...message, parts: endReasoningPart(message.parts, chunk.id, chunk.text) };
    case "tool-input-start":
      return { ...message, parts: startToolInput(message.parts, chunk.toolCallId, chunk.toolName) };
    case "tool-input-delta":
      return { ...message, parts: appendToolInputDelta(message.parts, chunk.toolCallId, chunk.delta) };
    case "tool-input-available":
      return {
        ...message,
        parts: availableToolInput(message.parts, chunk.toolCallId, chunk.toolName, chunk.input),
      };
    case "tool-output-available":
      return {
        ...message,
        parts: availableToolOutput(message.parts, chunk.toolCallId, chunk.toolName, chunk.output),
      };
    case "tool-output-error":
      return {
        ...message,
        parts: errorToolOutput(message.parts, chunk.toolCallId, chunk.toolName, chunk.errorText),
      };
    case "source-document":
      return { ...message, parts: upsertSourceDocument(message.parts, chunk) };
    case "step-start":
      return { ...message, parts: [...message.parts, { type: "step-start" }] };
    case "snapshot-request":
      return message;
    case "finish": {
      const metadataPatch: Record<string, unknown> = {};
      if (chunk.messageId !== undefined) metadataPatch.messageId = chunk.messageId;
      if (chunk.finishReason !== undefined) metadataPatch.finishReason = chunk.finishReason;
      if (chunk.usage !== undefined) metadataPatch.usage = chunk.usage;
      const metadata = { ...(message.metadata ?? {}), ...metadataPatch };
      const finalized = finalizeStreamingParts(message.parts);
      const next: AgentUIMessage = {
        ...message,
        parts: finalized,
      };
      if (Object.keys(metadata).length > 0) next.metadata = metadata;
      return next;
    }
    case "error": {
      const finalized = finalizeStreamingParts(message.parts);
      return {
        ...message,
        parts: failOpenToolParts(finalized, chunk.errorText),
        metadata: {
          ...(message.metadata ?? {}),
          errorText: chunk.errorText,
          ...(chunk.category !== undefined ? { errorCategory: chunk.category } : {}),
        },
      };
    }
    default:
      return message;
  }
}

export function upsertAgentMessage(
  messages: readonly AgentUIMessage[],
  message: AgentUIMessage,
): AgentUIMessage[] {
  const index = messages.findIndex((item) => item.id === message.id);
  if (index < 0) return [...messages, message];
  return messages.map((item, itemIndex) => (itemIndex === index ? message : item));
}

function nextAssistantId(messages: readonly AgentUIMessage[]): string {
  const existing = new Set(messages.map((message) => message.id));
  let index = 1;
  while (existing.has(`assistant-${index}`)) index += 1;
  return `assistant-${index}`;
}

function createRunAssistantMessage(chunk: Extract<AgentStreamChunk, { type: "run-start" }>): AgentUIMessage {
  return {
    id: `assistant-${chunk.runId}`,
    role: "assistant",
    parts: [],
    metadata: { runId: chunk.runId, conversationId: chunk.conversationId },
  };
}

export function reduceAgentStream(
  messages: readonly AgentUIMessage[],
  chunk: AgentStreamChunk,
): AgentUIMessage[] {
  if (chunk.type === "run-start") {
    const existingRunIndex = findLastIndex(
      messages,
      (message) => message.role === "assistant" && message.metadata?.runId === chunk.runId,
    );
    if (existingRunIndex >= 0) {
      return messages.map((message, index) => (
        index === existingRunIndex ? applyAgentChunk(message, chunk) : message
      ));
    }
    const lastIndex = messages.length - 1;
    const last = messages[lastIndex];
    if (last && last.role === "assistant" && last.parts.length === 0) {
      return messages.map((message, index) => (
        index === lastIndex ? applyAgentChunk(message, chunk) : message
      ));
    }
    return [...messages, createRunAssistantMessage(chunk)];
  }

  const assistantIndex = findLastIndex(messages, (message) => message.role === "assistant");
  if (assistantIndex < 0) {
    const assistant: AgentUIMessage = {
      id: nextAssistantId(messages),
      role: "assistant",
      parts: [],
    };
    return [...messages, applyAgentChunk(assistant, chunk)];
  }
  return messages.map((message, index) => (
    index === assistantIndex ? applyAgentChunk(message, chunk) : message
  ));
}

export function updateAgentToolPart(
  message: AgentUIMessage,
  toolCallId: string,
  updater: (part: AgentDynamicToolPart) => AgentDynamicToolPart,
): AgentUIMessage {
  let changed = false;
  const parts = message.parts.map((part) => {
    if (part.type !== "dynamic-tool" || part.toolCallId !== toolCallId) return part;
    changed = true;
    return updater(part);
  });
  return changed ? { ...message, parts } : message;
}

export interface AgentToolApprovalDecision {
  approved: boolean;
  approvalId?: string;
}

export function applyAgentToolApproval(
  message: AgentUIMessage,
  toolCallId: string,
  decision: AgentToolApprovalDecision,
): AgentUIMessage {
  return updateAgentToolPart(message, toolCallId, (part) => {
    const approval: AgentToolApproval = {
      ...(part.approval ?? { id: decision.approvalId ?? toolCallId }),
      approved: decision.approved,
    };
    if (decision.approvalId !== undefined) approval.id = decision.approvalId;
    return {
      ...part,
      state: "approval-responded",
      approval,
    };
  });
}
