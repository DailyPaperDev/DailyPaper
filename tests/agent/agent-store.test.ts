import { beforeEach, describe, expect, it, vi } from "vitest";
import { createPinia, setActivePinia } from "pinia";
import { nextTick } from "vue";

const hoisted = vi.hoisted(() => ({
  compactConversation: null as any,
  deleteMemory: null as any,
  deleteConversation: null as any,
  generateFollowUps: null as any,
  getContextStatus: null as any,
  getConversation: null as any,
  listMemories: null as any,
  listConversations: null as any,
  renameConversation: null as any,
  resetMemories: null as any,
  resolveAnnotations: null as any,
  searchMemories: null as any,
  searchConversations: null as any,
}));

vi.mock("../../src/services/agent", () => ({
  compactAgentConversationApi: (...args: unknown[]) => hoisted.compactConversation(...args),
  deleteAgentMemoryApi: (...args: unknown[]) => hoisted.deleteMemory(...args),
  deleteAgentConversationApi: (...args: unknown[]) => hoisted.deleteConversation(...args),
  generateAgentFollowUpQuestionsApi: (...args: unknown[]) => hoisted.generateFollowUps(...args),
  getAgentContextStatusApi: (...args: unknown[]) => hoisted.getContextStatus(...args),
  getAgentConversationApi: (...args: unknown[]) => hoisted.getConversation(...args),
  listAgentMemoriesApi: (...args: unknown[]) => hoisted.listMemories(...args),
  listAgentConversationsApi: (...args: unknown[]) => hoisted.listConversations(...args),
  renameAgentConversationApi: (...args: unknown[]) => hoisted.renameConversation(...args),
  resetAgentMemoriesApi: (...args: unknown[]) => hoisted.resetMemories(...args),
  resolveAgentAnnotationsApi: (...args: unknown[]) => hoisted.resolveAnnotations(...args),
  searchAgentMemoriesApi: (...args: unknown[]) => hoisted.searchMemories(...args),
  searchAgentConversationsApi: (...args: unknown[]) => hoisted.searchConversations(...args),
}));

import { useAgentStore } from "../../src/stores/agent";
import { useContentStore } from "../../src/stores/content";
import { makeBootstrap } from "../unit/helpers";

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

beforeEach(() => {
  setActivePinia(createPinia());
  hoisted.compactConversation = vi.fn().mockResolvedValue({
    ok: true,
    outcome: "compacted",
    status: { conversationId: "conv-1", contextWindow: 128000 },
  });
  hoisted.deleteMemory = vi.fn().mockResolvedValue({ ok: true, deleted: true });
  hoisted.deleteConversation = vi.fn().mockResolvedValue({ ok: true });
  hoisted.generateFollowUps = vi.fn().mockResolvedValue({ ok: true, questions: [] });
  hoisted.getContextStatus = vi.fn().mockImplementation((params: any) => Promise.resolve({
    ok: true,
    status: {
      conversationId: typeof params === "string" ? params.trim() : params?.conversationId,
      contextWindow: 128000,
    },
  }));
  hoisted.getConversation = vi.fn();
  hoisted.listMemories = vi.fn().mockResolvedValue({ ok: true, memories: [] });
  hoisted.listConversations = vi.fn().mockResolvedValue({ ok: true, conversations: [] });
  hoisted.renameConversation = vi.fn();
  hoisted.resetMemories = vi.fn().mockResolvedValue({ ok: true, deleted: 0 });
  hoisted.resolveAnnotations = vi.fn().mockResolvedValue({ ok: true, annotations: [] });
  hoisted.searchMemories = vi.fn().mockResolvedValue({ ok: true, hits: [] });
  hoisted.searchConversations = vi.fn().mockResolvedValue({ ok: true, hits: [] });
});

describe("agent store", () => {
  it("generates follow-up questions and caps the returned list at three", async () => {
    hoisted.generateFollowUps.mockResolvedValueOnce({
      ok: true,
      questions: [" First? ", "", "Second?", "Third?", "Fourth?"],
    });
    const store = useAgentStore();

    await expect(store.generateFollowUpQuestions({
      conversationId: " conv-1 ",
      messageId: " msg-1 ",
      providerId: "provider-1",
      model: "gpt-4o",
      language: "zh-CN",
    })).resolves.toEqual(["First?", "Second?", "Third?"]);
    expect(hoisted.generateFollowUps).toHaveBeenCalledWith({
      conversationId: "conv-1",
      messageId: "msg-1",
      providerId: "provider-1",
      model: "gpt-4o",
      language: "zh-CN",
    });
  });

  it("rejects missing follow-up ids and failed responses", async () => {
    const store = useAgentStore();

    await expect(store.generateFollowUpQuestions({ conversationId: " ", messageId: "msg-1" }))
      .rejects.toThrow("Conversation id and message id are required");
    expect(hoisted.generateFollowUps).not.toHaveBeenCalled();

    hoisted.generateFollowUps.mockResolvedValueOnce({ ok: false, questions: [] });
    await expect(store.generateFollowUpQuestions({ conversationId: "conv-1", messageId: "msg-1" }))
      .rejects.toThrow("Failed to generate follow-up questions");
  });

  it("refreshes conversation summaries and filters entries without ids", async () => {
    hoisted.listConversations.mockResolvedValueOnce({
      ok: true,
      conversations: [
        {
          id: "conv-1",
          paperId: "paper-1",
          title: "First",
          preview: "Preview",
          messageCount: 2,
          createdAt: "2026-01-01T00:00:00Z",
          updatedAt: "2026-01-01T00:01:00Z",
        },
        { title: "Missing id" },
      ],
    });
    const store = useAgentStore();

    const result = await store.refreshConversations("paper-1");

    expect(hoisted.listConversations).toHaveBeenCalledTimes(1);
    expect(hoisted.listConversations).toHaveBeenCalledWith("paper-1");
    expect(result).toHaveLength(1);
    expect(store.conversations).toHaveLength(1);
    expect(store.conversationsPaperId).toBe("paper-1");
    expect(store.conversations[0]).toMatchObject({ id: "conv-1", title: "First" });
    expect(store.conversationsLoaded).toBe(true);
    expect(store.conversationsLoading).toBe(false);
    expect(store.conversationsError).toBe("");
  });

  it("ignores stale refresh responses in either direction", async () => {
    const first = deferred<{ ok: boolean; conversations: unknown[] }>();
    const second = deferred<{ ok: boolean; conversations: unknown[] }>();
    hoisted.listConversations
      .mockImplementationOnce(() => first.promise)
      .mockImplementationOnce(() => second.promise);
    const store = useAgentStore();

    const firstCall = store.refreshConversations("paper-1");
    const secondCall = store.refreshConversations("paper-1");
    second.resolve({ ok: true, conversations: [{ id: "conv-new", paperId: "paper-1" }] });
    await secondCall;
    expect(store.conversations.map((item) => item.id)).toEqual(["conv-new"]);

    first.reject(new Error("stale failure"));
    await firstCall;
    expect(store.conversations.map((item) => item.id)).toEqual(["conv-new"]);
    expect(store.conversationsError).toBe("");
    expect(store.conversationsLoading).toBe(false);
  });

  it("does not duplicate list requests while initially loading or after loaded", async () => {
    const request = deferred<{ ok: boolean; conversations: unknown[] }>();
    hoisted.listConversations.mockImplementationOnce(() => request.promise);
    const store = useAgentStore();

    const first = store.ensureConversations("paper-1");
    const second = store.ensureConversations("paper-1");
    await second;
    expect(hoisted.listConversations).toHaveBeenCalledTimes(1);

    request.resolve({ ok: true, conversations: [] });
    await first;
    await store.ensureConversations("paper-1");
    expect(hoisted.listConversations).toHaveBeenCalledTimes(1);
  });

  it("records list errors without discarding the last successful list", async () => {
    hoisted.listConversations
      .mockResolvedValueOnce({ ok: true, conversations: [{ id: "conv-1", paperId: "paper-1" }] })
      .mockRejectedValueOnce(new Error("disk unavailable"));
    const store = useAgentStore();

    await store.refreshConversations("paper-1");
    await store.refreshConversations("paper-1", true);

    expect(store.conversations.map((item) => item.id)).toEqual(["conv-1"]);
    expect(store.conversationsError).toBe("disk unavailable");
    expect(store.conversationsLoading).toBe(false);
  });

  it("loads a conversation and normalizes partial metadata and invalid messages", async () => {
    hoisted.getConversation.mockResolvedValueOnce({
      ok: true,
      conversation: {
        meta: { id: "conv-9", title: "Partial metadata" },
        messages: [
          {
            id: "m-1",
            role: "user",
            parts: [{ type: "text", text: "Hello" }],
            metadata: { source: "test" },
            createdAt: "2026-01-01T00:00:00Z",
          },
          { id: "m-bad", role: "unknown", parts: [] },
          { id: "m-empty", role: "assistant", parts: [{ type: "unknown" }] },
        ],
      },
    });
    const store = useAgentStore();

    const detail = await store.loadConversation("conv-9");

    expect(hoisted.getConversation).toHaveBeenCalledWith("conv-9");
    expect(detail.meta).toMatchObject({
      conversationId: "conv-9",
      id: "conv-9",
      title: "Partial metadata",
      messageCount: 0,
    });
    expect(detail.compactions).toEqual([]);
    expect(detail.messages).toHaveLength(2);
    expect(detail.messages[0]).toMatchObject({
      id: "m-1",
      role: "user",
      metadata: { source: "test" },
      createdAt: "2026-01-01T00:00:00Z",
    });
    expect(detail.messages[1]).toMatchObject({ id: "m-empty", role: "assistant", parts: [] });
  });

  it("rejects failed conversation loads", async () => {
    hoisted.getConversation.mockResolvedValueOnce({ ok: false, conversation: null });
    const store = useAgentStore();

    await expect(store.loadConversation("missing")).rejects.toThrow("Failed to load conversation");
  });

  it("loads a conversation window with pagination options and normalized telemetry", async () => {
    hoisted.getConversation.mockResolvedValueOnce({
      ok: true,
      hasMore: true,
      conversation: {
        meta: { conversationId: "conv-page", title: "Paged", messageCount: 80 },
        messages: [
          {
            id: "m-40",
            role: "assistant",
            parts: [{ type: "text", text: "Recent" }],
            metadata: {
              usage: { input_tokens: 10, output_tokens: 5 },
              duration_ms: 1500,
            },
            createdAt: "2026-01-01T00:00:00Z",
          },
        ],
      },
    });
    const store = useAgentStore();

    const window = await store.loadConversationWindow("conv-page", {
      beforeMessageId: "m-40",
      limit: 40,
    });

    expect(hoisted.getConversation).toHaveBeenCalledWith("conv-page", {
      beforeMessageId: "m-40",
      limit: 40,
    });
    expect(window.hasMore).toBe(true);
    expect(window.detail.meta).toMatchObject({
      conversationId: "conv-page",
      id: "conv-page",
      title: "Paged",
      messageCount: 80,
    });
    expect(window.detail.messages[0]).toMatchObject({
      id: "m-40",
      createdAt: "2026-01-01T00:00:00Z",
      metadata: {
        durationMs: 1500,
        usage: { inputTokens: 10, outputTokens: 5, totalTokens: 15 },
      },
    });

    hoisted.getConversation.mockResolvedValueOnce({
      ok: true,
      conversation: { meta: { conversationId: "conv-last" }, messages: [] },
    });
    await expect(store.loadConversationWindow("conv-last")).resolves.toMatchObject({
      hasMore: false,
    });

    hoisted.getConversation.mockResolvedValueOnce({ ok: false, conversation: null });
    await expect(store.loadConversationWindow("missing"))
      .rejects.toThrow("Failed to load conversation");
  });

  it("renames a conversation and updates its local summary", async () => {
    hoisted.listConversations.mockResolvedValueOnce({
      ok: true,
      conversations: [{ id: "conv-1", paperId: "paper-1", title: "Old title", messageCount: 2 }],
    });
    hoisted.renameConversation.mockResolvedValueOnce({
      ok: true,
      conversation: {
        meta: {
          conversationId: "conv-1",
          paperId: "paper-1",
          title: "New title",
          messageCount: 2,
        },
        messages: [],
      },
    });
    const store = useAgentStore();
    await store.refreshConversations("paper-1");

    const detail = await store.renameConversation(" conv-1 ", " New title ");

    expect(hoisted.renameConversation).toHaveBeenCalledWith("conv-1", "New title");
    expect(detail.meta).toMatchObject({ conversationId: "conv-1", title: "New title" });
    expect(store.conversations[0]).toMatchObject({
      id: "conv-1",
      title: "New title",
      messageCount: 2,
    });
  });

  it("rejects empty titles and failed renames", async () => {
    const store = useAgentStore();

    await expect(store.renameConversation("conv-1", "   "))
      .rejects.toThrow("Conversation title is required");
    expect(hoisted.renameConversation).not.toHaveBeenCalled();

    hoisted.renameConversation.mockResolvedValueOnce({ ok: false, conversation: null });
    await expect(store.renameConversation("conv-1", "New title"))
      .rejects.toThrow("Failed to rename conversation");
  });

  it("deletes a conversation and removes its local summary", async () => {
    hoisted.listConversations.mockResolvedValueOnce({
      ok: true,
      conversations: [
        { id: "conv-1", paperId: "paper-1", title: "First" },
        { id: "conv-2", paperId: "paper-1", title: "Second" },
      ],
    });
    const store = useAgentStore();
    await store.refreshConversations("paper-1");

    await store.deleteConversation(" conv-1 ");

    expect(hoisted.deleteConversation).toHaveBeenCalledWith("conv-1");
    expect(store.conversations.map((item) => item.id)).toEqual(["conv-2"]);
  });

  it("rejects empty ids and failed deletes", async () => {
    const store = useAgentStore();

    await expect(store.deleteConversation("  "))
      .rejects.toThrow("Conversation id is required");
    expect(hoisted.deleteConversation).not.toHaveBeenCalled();

    hoisted.deleteConversation.mockResolvedValueOnce({ ok: false });
    await expect(store.deleteConversation("conv-1"))
      .rejects.toThrow("Failed to delete conversation");
  });

  it("searches only non-empty queries and forwards the limit", async () => {
    hoisted.searchConversations.mockResolvedValueOnce({
      ok: true,
      hits: [
        {
          conversationId: "conv-1",
          messageId: "m-1",
          role: "assistant",
          textSnippet: "Protein folding",
          createdAt: "2026-01-01T00:00:00Z",
          rank: 0.2,
        },
      ],
    });
    const store = useAgentStore();

    await expect(store.searchConversations("   ")).resolves.toEqual([]);
    expect(hoisted.searchConversations).not.toHaveBeenCalled();

    const hits = await store.searchConversations("  folding  ", "paper-1", 12);
    expect(hoisted.searchConversations).toHaveBeenCalledWith("folding", "paper-1", 12);
    expect(hits[0]).toMatchObject({ conversationId: "conv-1", messageId: "m-1" });
  });

  it("rejects failed searches and annotation resolutions", async () => {
    hoisted.searchConversations.mockResolvedValueOnce({ ok: false, hits: [] });
    hoisted.resolveAnnotations.mockResolvedValueOnce({ ok: false, annotations: [] });
    const store = useAgentStore();

    await expect(store.searchConversations("term", "paper-1"))
      .rejects.toThrow("Failed to search conversations");
    await expect(store.resolveAnnotations({ paperId: "p1", action: "keep" }))
      .rejects.toThrow("Failed to resolve annotations");
  });

  it("returns resolved annotations from the backend", async () => {
    const annotations = [{ id: "ann-1", paperId: "paper-1", pageIndex: 1 }];
    hoisted.resolveAnnotations.mockResolvedValueOnce({ ok: true, annotations });
    const store = useAgentStore();

    await expect(store.resolveAnnotations({
      paperId: "paper-1",
      action: "discard",
      annotationIds: ["ann-1"],
      conversationId: "conv-1",
    })).resolves.toEqual(annotations);
    expect(hoisted.resolveAnnotations).toHaveBeenCalledWith({
      paperId: "paper-1",
      action: "discard",
      annotationIds: ["ann-1"],
      conversationId: "conv-1",
    });
  });

  it("scopes conversation summaries to the requested paper and drops foreign entries", async () => {
    hoisted.listConversations.mockResolvedValueOnce({
      ok: true,
      conversations: [
        { id: "conv-paper-1", paperId: "paper-1", title: "Paper one" },
        { id: "conv-other", paperId: "paper-2", title: "Other paper" },
      ],
    });
    const store = useAgentStore();

    await store.refreshConversations("paper-1");

    expect(store.conversationsPaperId).toBe("paper-1");
    expect(store.conversations.map((item) => item.id)).toEqual(["conv-paper-1"]);
  });

  it("clears previous paper summaries while loading a new paper and ignores stale responses", async () => {
    const first = deferred<{ ok: boolean; conversations: unknown[] }>();
    const second = deferred<{ ok: boolean; conversations: unknown[] }>();
    hoisted.listConversations
      .mockImplementationOnce(() => first.promise)
      .mockImplementationOnce(() => second.promise);
    const store = useAgentStore();

    const firstCall = store.refreshConversations("paper-1");
    const secondCall = store.refreshConversations("paper-2");
    expect(store.conversations).toEqual([]);
    expect(store.conversationsPaperId).toBe("paper-2");
    expect(store.conversationsLoaded).toBe(false);

    second.resolve({
      ok: true,
      conversations: [{ id: "conv-paper-2", paperId: "paper-2" }],
    });
    await secondCall;
    expect(store.conversations.map((item) => item.id)).toEqual(["conv-paper-2"]);

    first.resolve({
      ok: true,
      conversations: [{ id: "conv-paper-1", paperId: "paper-1" }],
    });
    await firstCall;
    expect(store.conversations.map((item) => item.id)).toEqual(["conv-paper-2"]);
    expect(store.conversationsPaperId).toBe("paper-2");
  });

  it("reloads when ensureConversations is called for a different paper", async () => {
    hoisted.listConversations.mockImplementation((paperId: string) => Promise.resolve({
      ok: true,
      conversations: [{ id: `conv-${paperId}`, paperId }],
    }));
    const store = useAgentStore();

    await store.ensureConversations("paper-1");
    await store.ensureConversations("paper-2");

    expect(hoisted.listConversations).toHaveBeenCalledTimes(2);
    expect(store.conversations.map((item) => item.id)).toEqual(["conv-paper-2"]);
  });

  it("skips conversation search when no paper context is available", async () => {
    const store = useAgentStore();

    await expect(store.searchConversations("folding")).resolves.toEqual([]);
    expect(hoisted.searchConversations).not.toHaveBeenCalled();
  });

  it("loads and normalizes context status while ignoring stale responses", async () => {
    const first = deferred<any>();
    const second = deferred<any>();
    hoisted.getContextStatus
      .mockImplementationOnce(() => first.promise)
      .mockImplementationOnce(() => second.promise);
    const store = useAgentStore();

    const firstCall = store.loadContextStatus("conv-1", " provider-1 ", " gpt-5 ");
    expect(hoisted.getContextStatus).toHaveBeenCalledWith({
      conversationId: "conv-1",
      providerId: "provider-1",
      model: "gpt-5",
    });
    expect(store.contextStatusLoading).toBe(true);
    expect(store.contextStatusConversationId).toBe("conv-1");

    const secondCall = store.loadContextStatus("conv-2");
    expect(hoisted.getContextStatus).toHaveBeenLastCalledWith({ conversationId: "conv-2" });
    second.resolve({
      ok: true,
      status: {
        conversation_id: "conv-2",
        context_window: 200000,
        estimated_input_tokens: 5000,
        compacting: false,
        memory_count: 3,
        memory_enabled: true,
        used_memory_ids: ["mem-1", "mem-2", " "],
        layers: [{ kind: "system", tokens: 100 }],
      },
    });

    await expect(secondCall).resolves.toMatchObject({
      conversationId: "conv-2",
      contextWindow: 200000,
      estimatedInputTokens: 5000,
      memoryCount: 3,
      memoryEnabled: true,
      usedMemoryIds: ["mem-1", "mem-2"],
    });

    first.resolve({
      ok: true,
      status: { conversation_id: "conv-1", context_window: 1000 },
    });
    await firstCall;

    expect(store.contextStatus?.conversationId).toBe("conv-2");
    expect(store.contextStatus?.contextWindow).toBe(200000);
    expect(store.usedMemoryIds).toEqual(["mem-1", "mem-2"]);
    expect(store.contextStatusLoading).toBe(false);
    expect(store.contextStatusError).toBe("");
  });

  it("records context status errors without leaving loading stuck", async () => {
    hoisted.getContextStatus.mockRejectedValueOnce(new Error("status unavailable"));
    const store = useAgentStore();

    await expect(store.loadContextStatus("conv-1")).resolves.toBeNull();
    expect(store.contextStatusError).toBe("status unavailable");
    expect(store.contextStatusLoading).toBe(false);
  });

  it("synchronizes context compression state and clears stale compaction state", () => {
    const store = useAgentStore();

    store.applyContextStatus({
      conversationId: "conv-1",
      compacting: true,
      compactionStatus: "running",
    }, "conv-1");
    expect(store.compacting).toBe(true);
    expect(store.contextStatus).toMatchObject({
      compacting: true,
      compactionStatus: "running",
    });

    store.applyContextStatus({
      conversationId: "conv-1",
      compacting: false,
      compactionStatus: "running",
    }, "conv-1");
    expect(store.contextStatus?.compacting).toBe(true);
    expect(store.compacting).toBe(true);

    store.applyContextStatus({
      conversationId: "conv-1",
      compacting: false,
      compactionStatus: "idle",
    }, "conv-1");
    expect(store.compacting).toBe(false);
    expect(store.contextStatus?.compacting).toBe(false);

    store.applyContextStatus({
      conversationId: "conv-1",
      compacting: true,
      compactionStatus: "running",
    }, "conv-1");
    store.clearCompactionState();
    expect(store.compacting).toBe(false);
    expect(store.contextStatus).toMatchObject({
      compacting: false,
      compressing: false,
      compactionStatus: "idle",
      compaction_status: "idle",
    });
  });

  it("ignores context status snapshots from another bound conversation", () => {
    const store = useAgentStore();

    store.applyContextStatus({ conversationId: "conv-1", contextWindow: 1000 });
    const applied = store.applyContextStatus({
      conversationId: "conv-2",
      contextWindow: 2000,
    });

    expect(applied?.conversationId).toBe("conv-1");
    expect(store.contextStatus?.contextWindow).toBe(1000);
    expect(store.contextStatusConversationId).toBe("conv-1");
  });

  it("compacts a conversation, updates status and guards concurrent calls", async () => {
    const pending = deferred<any>();
    hoisted.compactConversation.mockImplementationOnce(() => pending.promise);
    const store = useAgentStore();

    const firstCall = store.compactConversation(" conv-1 ", " provider-1 ", " gpt-5 ");
    expect(store.compacting).toBe(true);
    await expect(store.compactConversation("conv-1")).resolves.toBeNull();
    expect(hoisted.compactConversation).toHaveBeenCalledTimes(1);
    expect(hoisted.compactConversation).toHaveBeenCalledWith({
      conversationId: "conv-1",
      mode: "manual",
      providerId: "provider-1",
      model: "gpt-5",
    });

    pending.resolve({
      ok: true,
      outcome: "compacted",
      status: {
        conversation_id: "conv-1",
        context_window: 128000,
        estimated_input_tokens: 10000,
        used_memory_ids: ["mem-1"],
        latest_checkpoint: {
          id: "cmp-1",
          summary: "Earlier context compacted",
          up_to_index: 9,
          created_at: "2026-12-31T00:00:00Z",
          token_before: 40000,
          token_after: 8000,
          covered_message_ids: ["m1", "m2"],
        },
      },
      compaction: {
        id: "cmp-1",
        summary: "Earlier context compacted",
        up_to_index: 9,
        created_at: "2026-12-31T00:00:00Z",
        token_before: 40000,
        token_after: 8000,
        covered_message_ids: ["m1", "m2"],
      },
    });

    const response = await firstCall;
    expect(response?.outcome).toBe("compacted");
    expect(store.compacting).toBe(false);
    expect(store.contextStatus?.latestCheckpoint).toMatchObject({
      id: "cmp-1",
      upToIndex: 9,
      tokenBefore: 40000,
      tokenAfter: 8000,
      coveredMessageIds: ["m1", "m2"],
    });
  });

  it("reloads context status when a compact response omits it", async () => {
    hoisted.compactConversation.mockResolvedValueOnce({ ok: true, outcome: "skipped" });
    hoisted.getContextStatus.mockResolvedValueOnce({
      ok: true,
      status: { conversationId: "conv-1", contextWindow: 32000 },
    });
    const store = useAgentStore();

    await store.compactConversation("conv-1");

    expect(hoisted.getContextStatus).toHaveBeenCalledWith({ conversationId: "conv-1" });
    expect(store.contextStatus?.contextWindow).toBe(32000);
    expect(store.compacting).toBe(false);
  });

  it("surfaces backend compaction details and clears compaction state after failures", async () => {
    const store = useAgentStore();

    hoisted.compactConversation.mockRejectedValueOnce(new Error("network down"));
    await expect(store.compactConversation("conv-1")).resolves.toBeNull();
    expect(store.contextStatusError).toBe("network down");
    expect(store.compacting).toBe(false);

    hoisted.compactConversation.mockResolvedValueOnce({
      ok: false,
      outcome: "busy",
      reason: "busy",
      message: "已有压缩任务",
      status: { conversationId: "conv-1" },
    });
    const rejected = await store.compactConversation("conv-1");
    expect(rejected?.reason).toBe("busy");
    expect(store.contextStatusError).toBe("已有压缩任务");
    expect(store.compacting).toBe(false);

    hoisted.compactConversation.mockResolvedValueOnce({
      ok: true,
      outcome: "failed",
      reason: "failed",
      status: {
        conversationId: "conv-1",
        compacting: true,
        compactionStatus: "running",
      },
    });
    await store.compactConversation("conv-1");
    expect(store.contextStatusError).toBe("failed");
    expect(store.compacting).toBe(false);
    expect(store.contextStatus?.compacting).toBe(false);
  });

  it("lists, searches, deletes and resets agent memories", async () => {
    hoisted.listMemories.mockResolvedValueOnce({
      ok: true,
      memories: [
        {
          id: "mem-1",
          scope: "paper",
          scope_id: "paper-1",
          paper_id: "paper-1",
          kind: "fact",
          text: "Alpha",
          source_count: 1,
          created_at: "2026-12-31T00:00:00Z",
        },
        { id: "mem-2", scope: "conversation", kind: "decision", content: "Beta" },
      ],
    });
    const store = useAgentStore();

    const list = await store.loadMemories(" paper-1 ", " conv-1 ");
    expect(hoisted.listMemories).toHaveBeenCalledWith({
      includeInactive: false,
      limit: 50,
      paperId: "paper-1",
      conversationId: "conv-1",
    });
    expect(list.map((memory) => memory.id)).toEqual(["mem-1", "mem-2"]);
    expect(store.memoriesTotal).toBe(2);
    expect(store.memoriesLoading).toBe(false);

    store.memoryScope = "paper";
    await store.listMemories("paper-1");
    expect(hoisted.listMemories).toHaveBeenLastCalledWith({
      includeInactive: false,
      limit: 50,
      paperId: "paper-1",
      scope: "paper",
    });

    hoisted.searchMemories.mockResolvedValueOnce({
      ok: true,
      hits: [
        { memory: { id: "mem-3", scope: "paper", kind: "fact", text: "Gamma" }, score: 0.8 },
      ],
    });
    const hits = await store.searchMemories(" attention ", "paper-1", "conv-1");
    expect(hoisted.searchMemories).toHaveBeenLastCalledWith({
      query: "attention",
      includeInactive: false,
      limit: 50,
      scopes: ["paper"],
      paperId: "paper-1",
      conversationId: "conv-1",
    });
    expect(hits).toHaveLength(1);
    expect(hits[0]?.memory.id).toBe("mem-3");
    expect(store.memories.map((memory) => memory.id)).toEqual(["mem-3"]);
    expect(store.memoryQuery).toBe("attention");

    hoisted.deleteMemory.mockResolvedValueOnce({ ok: true, deleted: true });
    await expect(store.deleteMemory(" mem-3 ")).resolves.toBe(true);
    expect(hoisted.deleteMemory).toHaveBeenCalledWith("mem-3");
    expect(store.memories).toEqual([]);
    expect(store.memoriesTotal).toBe(0);

    hoisted.deleteMemory.mockResolvedValueOnce({ ok: true, deleted: false });
    await expect(store.deleteMemory("mem-missing")).resolves.toBe(false);

    hoisted.resetMemories.mockResolvedValueOnce({ ok: true, deleted: 2 });
    await expect(store.resetMemories({ paperId: "paper-1" })).resolves.toBe(2);
    expect(hoisted.resetMemories).toHaveBeenCalledWith({ paperId: "paper-1" });
    expect(store.memories).toEqual([]);
    expect(store.usedMemories).toEqual([]);
    expect(store.usedMemoryIds).toEqual([]);
  });

  it("makes zero memory API calls when memory is disabled", async () => {
    const features = makeBootstrap().aiFeatures;
    useContentStore().applyBootstrap(makeBootstrap({
      aiFeatures: { ...features, agentMemory: false },
    }));
    const store = useAgentStore();

    await expect(store.loadMemories("paper-1", "conv-1")).resolves.toEqual([]);
    await expect(store.searchMemories("query", "paper-1", "conv-1")).resolves.toEqual([]);
    await expect(store.deleteMemory("mem-1")).resolves.toBe(false);
    await expect(store.resetMemories({ paperId: "paper-1" })).resolves.toBe(0);

    expect(hoisted.listMemories).not.toHaveBeenCalled();
    expect(hoisted.searchMemories).not.toHaveBeenCalled();
    expect(hoisted.deleteMemory).not.toHaveBeenCalled();
    expect(hoisted.resetMemories).not.toHaveBeenCalled();
  });

  it("blocks memory APIs and clears memory state when status disables memory", async () => {
    hoisted.listMemories.mockResolvedValueOnce({
      ok: true,
      memories: [{ id: "mem-1", scope: "paper", kind: "fact", text: "Alpha" }],
    });
    const store = useAgentStore();

    await store.loadMemories("paper-1", "conv-1");
    store.applyMemoryUsageMetadata({
      usedMemories: [{ id: "mem-1", scope: "paper", kind: "fact", text: "Alpha" }],
      usedMemoryIds: ["mem-1"],
    });
    expect(store.memories).toHaveLength(1);
    expect(store.usedMemoryIds).toEqual(["mem-1"]);

    store.applyContextStatus({
      conversationId: "conv-1",
      memoryEnabled: false,
      usedMemoryIds: ["mem-2"],
    }, "conv-1");
    expect(store.memories).toEqual([]);
    expect(store.usedMemories).toEqual([]);
    expect(store.usedMemoryIds).toEqual([]);

    const listCalls = hoisted.listMemories.mock.calls.length;
    const searchCalls = hoisted.searchMemories.mock.calls.length;
    const deleteCalls = hoisted.deleteMemory.mock.calls.length;
    const resetCalls = hoisted.resetMemories.mock.calls.length;
    await expect(store.loadMemories("paper-1", "conv-1")).resolves.toEqual([]);
    await expect(store.searchMemories("query", "paper-1", "conv-1")).resolves.toEqual([]);
    await expect(store.deleteMemory("mem-1")).resolves.toBe(false);
    await expect(store.resetMemories({ paperId: "paper-1" })).resolves.toBe(0);
    expect(hoisted.listMemories.mock.calls.length).toBe(listCalls);
    expect(hoisted.searchMemories.mock.calls.length).toBe(searchCalls);
    expect(hoisted.deleteMemory.mock.calls.length).toBe(deleteCalls);
    expect(hoisted.resetMemories.mock.calls.length).toBe(resetCalls);
  });

  it("aligns used memories from metadata and non-empty status snapshots", () => {
    const store = useAgentStore();
    const alpha = { id: "mem-1", scope: "paper", kind: "fact", text: "Alpha" };
    const beta = { id: "mem-2", scope: "paper", kind: "fact", text: "Beta" };

    store.applyContextStatus({
      conversationId: "conv-1",
      memoryEnabled: true,
      usedMemories: [alpha, beta],
    }, "conv-1");
    expect(store.usedMemoryIds).toEqual(["mem-1", "mem-2"]);

    store.applyMemoryUsageMetadata({ usedMemoryIds: ["mem-2"] });
    expect(store.usedMemoryIds).toEqual(["mem-2"]);
    expect(store.usedMemories.map((memory) => memory.id)).toEqual(["mem-2"]);

    store.applyContextStatus({
      conversationId: "conv-1",
      memoryEnabled: true,
      usedMemories: [],
      usedMemoryIds: [],
    }, "conv-1");
    expect(store.usedMemoryIds).toEqual(["mem-2"]);
    expect(store.usedMemories.map((memory) => memory.id)).toEqual(["mem-2"]);

    store.applyContextStatus({
      conversationId: "conv-1",
      memoryEnabled: true,
      usedMemoryIds: ["mem-1"],
    }, "conv-1");
    expect(store.usedMemoryIds).toEqual(["mem-1"]);
    expect(store.usedMemories).toEqual([]);
  });

  it("clears memory state when the memory feature is turned off", async () => {
    const content = useContentStore();
    content.applyBootstrap(makeBootstrap());
    const store = useAgentStore();
    hoisted.listMemories.mockResolvedValueOnce({
      ok: true,
      memories: [{ id: "mem-1", scope: "paper", kind: "fact", text: "Alpha" }],
    });
    await store.loadMemories("paper-1", "conv-1");
    store.applyMemoryUsageMetadata({
      usedMemories: [{ id: "mem-1", scope: "paper", kind: "fact", text: "Alpha" }],
      usedMemoryIds: ["mem-1"],
    });

    content.applyBootstrap(makeBootstrap({
      aiFeatures: {
        ...makeBootstrap().aiFeatures,
        agentMemory: false,
      },
    }));
    await nextTick();

    expect(store.memories).toEqual([]);
    expect(store.usedMemories).toEqual([]);
    expect(store.usedMemoryIds).toEqual([]);
  });

  it("clears per-turn recalled memory before the next run", () => {
    const store = useAgentStore();
    store.applyMemoryUsageMetadata({
      usedMemories: [{ id: "mem-1", scope: "paper", kind: "fact", text: "Alpha" }],
      usedMemoryIds: ["mem-1"],
    });
    expect(store.usedMemories).toHaveLength(1);
    expect(store.usedMemoryIds).toEqual(["mem-1"]);

    store.clearUsedMemories();
    expect(store.usedMemories).toEqual([]);
    expect(store.usedMemoryIds).toEqual([]);
  });

  it("applies assistant context metadata to the live context status", () => {
    const store = useAgentStore();
    store.applyContextStatus({
      conversationId: "conv-ctx",
      contextWindow: 128000,
      estimatedInputTokens: 500,
    }, "conv-ctx");
    store.applyMemoryUsageMetadata({
      context: {
        estimatedInputTokens: 1200,
        actualPromptTokens: 900,
        usedMemoryIds: ["mem-ctx"],
        latestCheckpointId: "cmp-1",
      },
    });

    expect(store.usedMemoryIds).toEqual(["mem-ctx"]);
    expect(store.contextStatus).toMatchObject({
      estimatedInputTokens: 1200,
      actualPromptTokens: 900,
      latestCheckpointId: "cmp-1",
    });
  });

  it("clears context and memory state when switching conversations or papers", async () => {
    const store = useAgentStore();
    hoisted.getContextStatus.mockResolvedValueOnce({
      ok: true,
      status: { conversationId: "conv-1", used_memory_ids: ["mem-1"] },
    });
    hoisted.listMemories.mockResolvedValueOnce({
      ok: true,
      memories: [{ id: "mem-1", scope: "paper", kind: "fact", text: "Alpha" }],
    });
    await store.loadContextStatus("conv-1");
    await store.loadMemories("paper-1", "conv-1");
    expect(store.contextStatus?.conversationId).toBe("conv-1");
    expect(store.usedMemoryIds).toEqual(["mem-1"]);
    expect(store.memories).toHaveLength(1);

    hoisted.getConversation.mockResolvedValueOnce({
      ok: true,
      conversation: { meta: { conversationId: "conv-2" }, messages: [] },
    });
    await store.loadConversation("conv-2");
    expect(store.contextStatus).toBeNull();
    expect(store.contextStatusConversationId).toBeNull();
    expect(store.usedMemoryIds).toEqual([]);
    expect(store.usedMemories).toEqual([]);
    expect(store.memories).toEqual([]);

    await store.loadContextStatus("conv-2");
    await store.loadMemories("paper-1", "conv-2");
    expect(store.contextStatus?.conversationId).toBe("conv-2");
    await store.refreshConversations("paper-2");
    expect(store.contextStatus).toBeNull();
    expect(store.contextStatusConversationId).toBeNull();
    expect(store.memories).toEqual([]);
  });

  it("ignores stale memory responses and keeps loading state consistent after deletes", async () => {
    const pendingList = deferred<any>();
    hoisted.listMemories.mockImplementationOnce(() => pendingList.promise);
    hoisted.searchMemories.mockResolvedValueOnce({
      ok: true,
      hits: [
        { memory: { id: "mem-new", scope: "paper", kind: "fact", text: "New" } },
      ],
    });
    const store = useAgentStore();

    const listCall = store.loadMemories("paper-1", "conv-1");
    expect(store.memoriesLoading).toBe(true);
    await store.searchMemories("new", "paper-1", "conv-1");
    expect(store.memories.map((memory) => memory.id)).toEqual(["mem-new"]);
    pendingList.resolve({
      ok: true,
      memories: [{ id: "mem-old", scope: "paper", kind: "fact", text: "Old" }],
    });
    await listCall;
    expect(store.memories.map((memory) => memory.id)).toEqual(["mem-new"]);
    expect(store.memoriesLoading).toBe(false);

    const pendingSearch = deferred<any>();
    hoisted.searchMemories.mockImplementationOnce(() => pendingSearch.promise);
    hoisted.deleteMemory.mockResolvedValueOnce({ ok: true, deleted: true });
    const searchCall = store.searchMemories("again", "paper-1", "conv-1");
    expect(store.memoriesLoading).toBe(true);
    await store.deleteMemory("mem-new");
    expect(store.memoriesLoading).toBe(false);
    pendingSearch.resolve({
      ok: true,
      hits: [{ memory: { id: "mem-new", scope: "paper", kind: "fact", text: "New" } }],
    });
    await searchCall;
    expect(store.memoriesLoading).toBe(false);
    expect(store.memories).toEqual([]);
  });
});
