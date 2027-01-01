import { describe, expect, it } from "vitest";
import {
  applyAgentChunk,
  applyAgentToolApproval,
  createAssistantMessage,
  createSystemMessage,
  createUserMessage,
  extractConversationText,
  formatAgentToolName,
  isAgentCompactionEndChunk,
  isAgentCompactionStartChunk,
  isAgentContextStatusChunk,
  isAgentNonMessageStreamChunk,
  isToolPart,
  normalizeAgentFollowUpQuestions,
  normalizeAgentCount,
  normalizeAgentDurationMs,
  normalizeAgentModel,
  normalizeAgentMessages,
  normalizeAgentTokenUsage,
  reduceAgentStream,
  serializeConversationForStorage,
  toolPartStateLabelKey,
  updateAgentToolPart,
  upsertAgentMessage,
} from "@dailypaper/agent-ui-core";
import type {
  AgentDynamicToolPart,
  AgentFilePart,
  AgentMessagePart,
  AgentStreamChunk,
  AgentUIMessage,
} from "@dailypaper/agent-ui-core";

function deepFreeze<T>(value: T): T {
  if (value && typeof value === "object" && !Object.isFrozen(value)) {
    Object.freeze(value);
    for (const child of Object.values(value as Record<string, unknown>)) deepFreeze(child);
  }
  return value;
}

describe("agent-ui-core messages", () => {
  it("normalizes follow-up questions to three unique non-empty items", () => {
    expect(normalizeAgentFollowUpQuestions([
      " First? ",
      "",
      "first?",
      "Second?",
      "Third?",
      "Fourth?",
      42,
    ])).toEqual(["First?", "Second?", "Third?"]);
    expect(normalizeAgentFollowUpQuestions(undefined)).toEqual([]);
  });

  it("creates user messages with files, text and optional metadata", () => {
    const message = createUserMessage(
      "What is this figure?",
      [
        { mediaType: "image/png", filename: "page.png", artifactId: "art-1", previewUrl: "data:image/png;base64,AAA" },
        { type: "file", mediaType: "application/pdf", url: "https://example.com/paper.pdf" },
      ],
      {
        id: "user-1",
        createdAt: "2026-12-26T00:00:00.000Z",
        metadata: { pageIndex: 2 },
      },
    );

    expect(message.id).toBe("user-1");
    expect(message.role).toBe("user");
    expect(message.createdAt).toBe("2026-12-26T00:00:00.000Z");
    expect(message.metadata).toEqual({ pageIndex: 2 });
    expect(message.parts.map((part) => part.type)).toEqual(["file", "file", "text"]);
    expect(message.parts[0]).toEqual({
      type: "file",
      mediaType: "image/png",
      filename: "page.png",
      artifactId: "art-1",
      previewUrl: "data:image/png;base64,AAA",
    });
    expect(message.parts[2]).toEqual({ type: "text", text: "What is this figure?" });
  });

  it("omits empty text parts and creates assistant/system messages", () => {
    expect(createUserMessage("").parts).toEqual([]);
    const assistant = createAssistantMessage({ id: "assistant-1" });
    expect(assistant).toMatchObject({ id: "assistant-1", role: "assistant", parts: [] });
    const system = createSystemMessage("Stay grounded", { id: "system-1" });
    expect(system.parts).toEqual([{ type: "text", text: "Stay grounded" }]);
  });

  it("serializes for storage without preview data, base64 or blob URLs and without mutating input", () => {
    const message = createUserMessage(
      "Describe it",
      [
        { mediaType: "image/png", filename: "shot.png", artifactId: "art-1", previewUrl: "data:image/png;base64,AAAA" },
        { mediaType: "application/pdf", url: "blob:http://localhost/paper" },
        { mediaType: "application/pdf", url: "https://example.com/paper.pdf" },
      ],
      {
        id: "u-1",
        metadata: {
          keep: "yes",
          previewUrl: "data:image/png;base64,BBBB",
          nested: { image: "data:image/png;base64,CCCC", label: "figure" },
        },
      },
    );
    const before = structuredClone(message);
    const stored = serializeConversationForStorage([message]);

    expect(message).toEqual(before);
    expect(stored).not.toBe(message);
    const fileParts = stored[0].parts.filter((part): part is AgentFilePart => part.type === "file");
    expect(fileParts[0]).toEqual({ type: "file", mediaType: "image/png", filename: "shot.png", artifactId: "art-1" });
    expect(fileParts[1]).toEqual({ type: "file", mediaType: "application/pdf" });
    expect(fileParts[2]).toEqual({ type: "file", mediaType: "application/pdf", url: "https://example.com/paper.pdf" });
    expect(stored[0].metadata).toEqual({ keep: "yes", nested: { label: "figure" } });
  });

  it("extracts conversation text with configurable source and tool inclusion", () => {
    const messages: AgentUIMessage[] = [
      createUserMessage("Question", [], { id: "u1" }),
      {
        id: "a1",
        role: "assistant",
        parts: [
          { type: "reasoning", text: "Working through it", state: "done" },
          { type: "text", text: "Answer" },
          { type: "source-document", sourceId: "src-1", title: "Figure 2" },
          { type: "dynamic-tool", toolName: "read_page", toolCallId: "tc1", state: "output-available" },
        ],
      },
    ];

    expect(extractConversationText(messages)).toBe("Question\n\nWorking through it\n\nAnswer");
    expect(extractConversationText(messages, { includeReasoning: false, includeSources: true, includeTools: true }))
      .toBe("Question\n\nAnswer\n\nFigure 2\n\nread_page");
  });

  it("normalizes stored messages and drops malformed entries and parts", () => {
    const normalized = normalizeAgentMessages([
      {
        id: "m1",
        role: "user",
        parts: [
          { type: "text", text: "Hello", id: "t1", state: "done" },
          { type: "file", mediaType: "image/png", previewUrl: "data:image/png;base64,AAA" },
          { type: "unknown-part" },
          { type: "dynamic-tool", toolName: "read_page", toolCallId: "c1", state: "bad-state" },
        ],
      },
      { role: "bogus", parts: [] },
      { role: "assistant", parts: "not-an-array" },
      {
        role: "assistant",
        parts: [
          { type: "step-start" },
          { type: "dynamic-tool", toolName: "search_paper", toolCallId: "c2", state: "output-available", output: { matches: [] } },
        ],
        metadata: { runId: "r1" },
        createdAt: "2026-12-26T00:00:00.000Z",
      },
    ]);

    expect(normalized).toHaveLength(2);
    expect(normalized[0].id).toBe("m1");
    expect(normalized[0].parts).toEqual([
      { type: "text", text: "Hello", id: "t1", state: "done" },
      { type: "file", mediaType: "image/png", previewUrl: "data:image/png;base64,AAA" },
    ]);
    expect(normalized[1]).toEqual({
      id: "message-2",
      role: "assistant",
      parts: [
        { type: "step-start" },
        { type: "dynamic-tool", toolName: "search_paper", toolCallId: "c2", state: "output-available", output: { matches: [] } },
      ],
      metadata: { runId: "r1" },
      createdAt: "2026-12-26T00:00:00.000Z",
    });
  });

  it("normalizes follow-up question metadata when loading stored messages", () => {
    const normalized = normalizeAgentMessages([
      {
        id: "a1",
        role: "assistant",
        parts: [{ type: "text", text: "Answer" }],
        metadata: {
          followUpQuestions: [" Same? ", "same?", "", "Second?", "Third?", "Fourth?"],
        },
      },
    ]);
    expect(normalized[0].metadata?.followUpQuestions).toEqual(["Same?", "Second?", "Third?"]);
  });

  it("normalizes telemetry usage and duration metadata on stored messages", () => {
    const normalized = normalizeAgentMessages([
      {
        id: "m-telemetry",
        role: "assistant",
        parts: [{ type: "text", text: "Done" }],
        metadata: {
          runId: "r1",
          duration_ms: 4321.9,
          model: "  gpt-4o  ",
          step_count: 3.9,
          tool_call_count: 2,
          usage: {
            input_tokens: 1200,
            output_tokens: 300,
            cached_input_tokens: 200,
            cache_creation_input_tokens: 50,
            reasoning_tokens: 80,
            cost: { cache_read: 0.002, cache_write: 0.003 },
            provider: "custom",
          },
        },
        createdAt: "2026-12-26T01:02:03.000Z",
      },
    ]);

    expect(normalized).toHaveLength(1);
    expect(normalized[0].createdAt).toBe("2026-12-26T01:02:03.000Z");
    expect(normalized[0].metadata).toMatchObject({
      runId: "r1",
      durationMs: 4321,
      model: "gpt-4o",
      stepCount: 3,
      toolCallCount: 2,
      usage: {
        inputTokens: 1200,
        outputTokens: 300,
        totalTokens: 1500,
        cachedInputTokens: 200,
        cacheCreationInputTokens: 50,
        reasoningTokens: 80,
        cost: { cacheRead: 0.002, cacheWrite: 0.003 },
        provider: "custom",
      },
    });
  });

  it("preserves source document geometry, excerpts and kinds when storing and normalizing", () => {
    const message: AgentUIMessage = {
      id: "a-source",
      role: "assistant",
      parts: [
        {
          type: "source-document",
          sourceId: "paper-1#p2",
          title: "Figure 1",
          pageIndex: 2,
          rect: { x: 10, y: 20, width: 120, height: 80 },
          quote: "Figure 1 shows the pipeline.",
          kind: "figure",
        },
        {
          type: "source-document",
          sourceId: "broken-rect",
          rect: { x: 1, y: 2, width: -3, height: 4 },
        },
      ],
    };

    const stored = serializeConversationForStorage([message]);
    expect(stored[0].parts[0]).toEqual(message.parts[0]);

    const normalized = normalizeAgentMessages(stored);
    expect(normalized[0].parts[0]).toEqual(message.parts[0]);
    expect(normalized[0].parts[1]).toEqual({
      type: "source-document",
      sourceId: "broken-rect",
    });
  });

  it("exposes small part and label helpers", () => {
    const toolPart: AgentMessagePart = {
      type: "dynamic-tool",
      toolName: "read_page",
      toolCallId: "c1",
      state: "input-available",
    };
    expect(isToolPart(toolPart)).toBe(true);
    expect(isToolPart({ type: "text", text: "x" })).toBe(false);
    expect(toolPartStateLabelKey("output-error")).toBe("agentUi.toolState.outputError");
    expect(formatAgentToolName("get_references")).toBe("Get references");
    expect(formatAgentToolName("focus-pdf")).toBe("Focus pdf");
  });
});

describe("agent-ui-core reducer", () => {
  it("normalizes snake_case token usage and rejects invalid telemetry values", () => {
    expect(normalizeAgentTokenUsage({
      input_tokens: 100,
      output_tokens: 25,
      cached_input_tokens: 10,
      cache_read_tokens: 40,
      cost: { cache_read: 0.1, cache_write: 0.2, total: 0.3 },
      extra: "keep",
    })).toEqual({
      inputTokens: 100,
      outputTokens: 25,
      totalTokens: 125,
      cachedInputTokens: 10,
      cost: { cacheRead: 0.1, cacheWrite: 0.2, total: 0.3 },
      extra: "keep",
    });
    expect(normalizeAgentTokenUsage({ inputTokens: -5, outputTokens: Number.NaN })).toBeUndefined();
    expect(normalizeAgentTokenUsage("bad")).toBeUndefined();
    expect(normalizeAgentDurationMs(12.9)).toBe(12);
    expect(normalizeAgentDurationMs(-1)).toBeUndefined();
    expect(normalizeAgentDurationMs("12")).toBeUndefined();
    expect(normalizeAgentCount(4.8)).toBe(4);
    expect(normalizeAgentCount(-1)).toBeUndefined();
    expect(normalizeAgentCount(Number.NaN)).toBeUndefined();
    expect(normalizeAgentModel("  gpt-4o  ")).toBe("gpt-4o");
    expect(normalizeAgentModel("   ")).toBeUndefined();
  });

  it("streams text, reasoning, tools, sources and steps in order and finalizes on finish", () => {
    const user = createUserMessage("Explain the figure", [], { id: "u1" });
    let messages: AgentUIMessage[] = [user];
    const chunks: AgentStreamChunk[] = [
      { type: "run-start", runId: "r1", conversationId: "c1" },
      { type: "step-start" },
      { type: "reasoning-start", id: "rs1" },
      { type: "reasoning-delta", id: "rs1", delta: "Think" },
      { type: "reasoning-delta", id: "rs1", delta: "ing" },
      { type: "reasoning-end", id: "rs1" },
      { type: "text-start", id: "t1" },
      { type: "text-delta", id: "t1", delta: "Hello" },
      { type: "text-delta", id: "t1", delta: " world" },
      { type: "tool-input-start", toolCallId: "tc1", toolName: "read_page" },
      { type: "tool-input-delta", toolCallId: "tc1", delta: "{\"pageIndex\":" },
      { type: "tool-input-delta", toolCallId: "tc1", delta: "2}" },
      { type: "tool-input-available", toolCallId: "tc1", toolName: "read_page", input: { pageIndex: 2 } },
      { type: "tool-output-available", toolCallId: "tc1", toolName: "read_page", output: { text: "page text" } },
      { type: "source-document", sourceId: "src-1", title: "Paper", pageIndex: 2 },
      { type: "step-start" },
      { type: "text-start", id: "t2" },
      { type: "text-delta", id: "t2", delta: "Second" },
      { type: "text-end", id: "t2", text: "Second!" },
      { type: "finish", messageId: "server-message-1", finishReason: "stop", usage: { totalTokens: 42 } },
    ];
    for (const chunk of chunks) messages = reduceAgentStream(messages, chunk);

    expect(messages).toHaveLength(2);
    const assistant = messages[1];
    expect(assistant.id).toBe("assistant-r1");
    expect(assistant.metadata).toEqual({
      runId: "r1",
      conversationId: "c1",
      messageId: "server-message-1",
      finishReason: "stop",
      usage: { totalTokens: 42 },
    });
    expect(assistant.parts.map((part) => part.type)).toEqual([
      "step-start",
      "reasoning",
      "text",
      "dynamic-tool",
      "source-document",
      "step-start",
      "text",
    ]);
    expect(assistant.parts[1]).toMatchObject({ type: "reasoning", text: "Thinking", state: "done" });
    expect(assistant.parts[2]).toMatchObject({ type: "text", id: "t1", text: "Hello world", state: "done" });
    expect(assistant.parts[3]).toMatchObject({
      type: "dynamic-tool",
      toolName: "read_page",
      toolCallId: "tc1",
      state: "output-available",
      input: { pageIndex: 2 },
      output: { text: "page text" },
    });
    expect(assistant.parts[4]).toMatchObject({
      type: "source-document",
      sourceId: "src-1",
      title: "Paper",
      pageIndex: 2,
    });
    expect(assistant.parts[6]).toMatchObject({ type: "text", id: "t2", text: "Second!", state: "done" });
  });

  it("attaches finish and error telemetry to the assistant message", () => {
    const user = createUserMessage("Hi", [], { id: "u1" });
    const withRun = reduceAgentStream([user], {
      type: "run-start",
      runId: "r-telemetry",
      conversationId: "c1",
    });

    const finished = reduceAgentStream(withRun, {
      type: "finish",
      messageId: "assistant-server",
      finishReason: "stop",
      usage: {
        input_tokens: 1000,
        output_tokens: 200,
        cost: { cache_read: 0.01 },
      },
      createdAt: "2026-12-26T01:02:03.000Z",
      durationMs: 2500,
      model: "  gpt-4o  ",
      stepCount: 4.7,
      toolCallCount: 2.2,
    });
    expect(finished[1].createdAt).toBe("2026-12-26T01:02:03.000Z");
    expect(finished[1].metadata).toEqual({
      runId: "r-telemetry",
      conversationId: "c1",
      messageId: "assistant-server",
      finishReason: "stop",
      usage: {
        inputTokens: 1000,
        outputTokens: 200,
        totalTokens: 1200,
        cost: { cacheRead: 0.01 },
      },
      durationMs: 2500,
      model: "gpt-4o",
      stepCount: 4,
      toolCallCount: 2,
    });

    const errored = reduceAgentStream(withRun, {
      type: "error",
      errorText: "provider unavailable",
      category: "provider",
      usage: { outputTokens: 40 },
      createdAt: "2026-12-26T01:02:04.000Z",
      durationMs: 900,
      model: "gpt-4o-mini",
      stepCount: 2,
      toolCallCount: 1,
    });
    expect(errored[1].createdAt).toBe("2026-12-26T01:02:04.000Z");
    expect(errored[1].metadata).toMatchObject({
      runId: "r-telemetry",
      conversationId: "c1",
      errorText: "provider unavailable",
      errorCategory: "provider",
      usage: { outputTokens: 40, totalTokens: 40 },
      durationMs: 900,
      model: "gpt-4o-mini",
      stepCount: 2,
      toolCallCount: 1,
    });
  });

  it("applies inline follow-up questions from finish immediately", () => {
    const user = createUserMessage("Hi", [], { id: "u1" });
    const withRun = reduceAgentStream([user], {
      type: "run-start",
      runId: "r-followups",
      conversationId: "c1",
    });
    const finished = reduceAgentStream(withRun, {
      type: "finish",
      messageId: "assistant-server",
      finishReason: "stop",
      followUpQuestions: [" First? ", "first?", "Second?", "Third?", "Fourth?"],
    });
    expect(finished[1].metadata?.followUpQuestions).toEqual([
      "First?",
      "Second?",
      "Third?",
    ]);
  });

  it("is immutable for every chunk type", () => {
    const message = deepFreeze<AgentUIMessage>({
      id: "a1",
      role: "assistant",
      metadata: { runId: "r1" },
      parts: [
        { type: "text", id: "t1", text: "Hello", state: "streaming" },
        { type: "reasoning", id: "r1", text: "hmm", state: "streaming" },
        { type: "dynamic-tool", toolName: "read_page", toolCallId: "tc1", state: "input-streaming", input: "{\"page" },
      ],
    });
    const before = structuredClone(message);

    const textUpdated = applyAgentChunk(message, { type: "text-delta", id: "t1", delta: "!" });
    expect(textUpdated).not.toBe(message);
    expect(textUpdated.parts[0]).toMatchObject({ text: "Hello!" });
    expect(message).toEqual(before);

    const toolUpdated = applyAgentChunk(message, { type: "tool-input-delta", toolCallId: "tc1", delta: "Index\":1}" });
    expect(toolUpdated.parts[2]).toMatchObject({ input: "{\"pageIndex\":1}" });
    expect(message).toEqual(before);

    const errored = applyAgentChunk(message, { type: "error", errorText: "boom", category: "provider" });
    expect(errored).not.toBe(message);
    expect(errored.parts[0]).toMatchObject({ state: "done" });
    expect(errored.parts[1]).toMatchObject({ state: "done" });
    expect(errored.parts[2]).toMatchObject({ state: "output-error", errorText: "boom" });
    expect(errored.metadata).toEqual({ runId: "r1", errorText: "boom", errorCategory: "provider" });
    expect(message).toEqual(before);

    const snapshot = applyAgentChunk(message, { type: "snapshot-request", requestId: "req1", pageIndex: 1 });
    expect(snapshot).toEqual(before);
  });

  it("handles tool state transitions, deduplicates sources and does not downgrade finished tools", () => {
    let assistant: AgentUIMessage = { id: "a1", role: "assistant", parts: [] };
    assistant = applyAgentChunk(assistant, { type: "tool-input-start", toolCallId: "c1", toolName: "search_paper" });
    assistant = applyAgentChunk(assistant, { type: "tool-input-delta", toolCallId: "missing", delta: "ignored" });
    expect(assistant.parts).toHaveLength(1);
    assistant = applyAgentChunk(assistant, { type: "tool-input-available", toolCallId: "c1", toolName: "search_paper", input: { query: "x" } });
    assistant = applyAgentChunk(assistant, { type: "tool-output-error", toolCallId: "c1", toolName: "search_paper", errorText: "no results" });
    expect(assistant.parts[0]).toEqual({
      type: "dynamic-tool",
      toolName: "search_paper",
      toolCallId: "c1",
      state: "output-error",
      input: { query: "x" },
      errorText: "no results",
    });

    assistant = applyAgentChunk(assistant, { type: "tool-input-available", toolCallId: "c1", toolName: "search_paper", input: { query: "y" } });
    expect(assistant.parts[0]).not.toHaveProperty("errorText");
    expect(assistant.parts[0]).toMatchObject({ state: "input-available", input: { query: "y" } });

    assistant = applyAgentChunk(assistant, { type: "tool-output-available", toolCallId: "c1", toolName: "search_paper", output: { matches: 2 } });
    assistant = applyAgentChunk(assistant, {
      type: "source-document",
      sourceId: "s1",
      title: "First",
      rect: { x: 1, y: 2, width: 30, height: 40 },
      quote: "Original quote",
      kind: "passage",
    });
    assistant = applyAgentChunk(assistant, { type: "source-document", sourceId: "s2", title: "Second" });
    assistant = applyAgentChunk(assistant, { type: "source-document", sourceId: "s1", title: "First updated", pageIndex: 4 });

    expect(assistant.parts).toHaveLength(3);
    expect(assistant.parts[1]).toEqual({
      type: "source-document",
      sourceId: "s1",
      title: "First updated",
      pageIndex: 4,
      rect: { x: 1, y: 2, width: 30, height: 40 },
      quote: "Original quote",
      kind: "passage",
    });
    expect(assistant.parts[2]).toMatchObject({ sourceId: "s2", title: "Second" });

    const errored = applyAgentChunk(assistant, { type: "error", errorText: "provider down" });
    expect(errored.parts[0]).toMatchObject({ state: "output-available", output: { matches: 2 } });
  });

  it("creates an assistant message when streaming chunks arrive without a run start", () => {
    const messages = reduceAgentStream([createUserMessage("Hi", [], { id: "u1" })], {
      type: "text-delta",
      id: "t1",
      delta: "Hello",
    });
    expect(messages).toHaveLength(2);
    expect(messages[1]).toMatchObject({
      id: "assistant-1",
      role: "assistant",
      parts: [{ type: "text", id: "t1", text: "Hello", state: "streaming" }],
    });
  });

  it("reuses an empty pre-created assistant message on run-start", () => {
    const precreated = createAssistantMessage({ id: "pending-assistant" });
    const messages = reduceAgentStream([createUserMessage("Hi", [], { id: "u1" }), precreated], {
      type: "run-start",
      runId: "r7",
      conversationId: "c7",
    });
    expect(messages).toHaveLength(2);
    expect(messages[1].id).toBe("pending-assistant");
    expect(messages[1].metadata).toEqual({ runId: "r7", conversationId: "c7" });
  });

  it("appends or replaces messages by id", () => {
    const a: AgentUIMessage = { id: "a", role: "assistant", parts: [] };
    const b: AgentUIMessage = { id: "b", role: "assistant", parts: [] };
    const withA = upsertAgentMessage([a], b);
    expect(withA).toEqual([a, b]);
    const replaced = upsertAgentMessage(withA, { ...b, parts: [{ type: "text", text: "updated" }] });
    expect(replaced[1].parts).toEqual([{ type: "text", text: "updated" }]);
    expect(withA[1].parts).toEqual([]);
  });

  it("updates tool parts and records tool approval decisions", () => {
    const message: AgentUIMessage = {
      id: "a1",
      role: "assistant",
      parts: [
        {
          type: "dynamic-tool",
          toolName: "highlight_passage",
          toolCallId: "tc1",
          state: "approval-requested",
          approval: { id: "approval-1" },
        } satisfies AgentDynamicToolPart,
      ],
    };
    const untouched = updateAgentToolPart(message, "missing", (part) => part);
    expect(untouched).toBe(message);

    const approved = applyAgentToolApproval(message, "tc1", { approved: true });
    expect(approved).not.toBe(message);
    expect(approved.parts[0]).toMatchObject({
      state: "approval-responded",
      approval: { id: "approval-1", approved: true },
    });
    expect(message.parts[0]).toMatchObject({ state: "approval-requested" });
  });

  it("ignores context-status and compaction stream chunks in the message reducer", () => {
    const messages: AgentUIMessage[] = [
      createUserMessage("Summarize", [], { id: "u1" }),
      createAssistantMessage({ id: "a1" }),
    ];
    const chunks: AgentStreamChunk[] = [
      {
        type: "context-status",
        status: { conversationId: "conv-1", estimatedInputTokens: 1200 },
      },
      {
        type: "compaction-start",
        conversationId: "conv-1",
        mode: "auto",
        upToIndex: 8,
        tokenBefore: 42000,
      },
      {
        type: "compaction-end",
        conversationId: "conv-1",
        compaction: {
          id: "cmp-1",
          summary: "Earlier messages compacted",
          upToIndex: 8,
          tokenBefore: 42000,
          tokenAfter: 8000,
        },
      },
      {
        type: "compaction-end",
        conversationId: "conv-1",
      },
    ];

    for (const chunk of chunks) {
      const next = reduceAgentStream(messages, chunk);
      expect(next).toEqual(messages);
      expect(next).not.toBe(messages);
    }
    expect(reduceAgentStream([], chunks[0]!)).toEqual([]);
  });

  it("identifies non-message stream chunks with type guards", () => {
    const status: AgentStreamChunk = {
      type: "context-status",
      status: { conversationId: "conv-1" },
    };
    const start: AgentStreamChunk = {
      type: "compaction-start",
      conversationId: "conv-1",
      mode: "manual",
    };
    const end: AgentStreamChunk = {
      type: "compaction-end",
      conversationId: "conv-1",
      compaction: { id: "cmp-1", summary: "Summary" },
    };
    const endWithoutCheckpoint: AgentStreamChunk = {
      type: "compaction-end",
      conversationId: "conv-1",
    };
    const text: AgentStreamChunk = { type: "text-delta", id: "t1", delta: "Hi" };

    expect(isAgentContextStatusChunk(status)).toBe(true);
    expect(isAgentCompactionStartChunk(start)).toBe(true);
    expect(isAgentCompactionEndChunk(end)).toBe(true);
    expect(isAgentCompactionEndChunk(endWithoutCheckpoint)).toBe(true);
    expect(isAgentNonMessageStreamChunk(status)).toBe(true);
    expect(isAgentNonMessageStreamChunk(start)).toBe(true);
    expect(isAgentNonMessageStreamChunk(end)).toBe(true);
    expect(isAgentContextStatusChunk(text)).toBe(false);
    expect(isAgentCompactionStartChunk(text)).toBe(false);
    expect(isAgentCompactionEndChunk(text)).toBe(false);
    expect(isAgentNonMessageStreamChunk(text)).toBe(false);
  });
});
