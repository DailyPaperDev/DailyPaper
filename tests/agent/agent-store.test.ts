import { beforeEach, describe, expect, it, vi } from "vitest";
import { createPinia, setActivePinia } from "pinia";

const hoisted = vi.hoisted(() => ({
  deleteConversation: null as any,
  generateFollowUps: null as any,
  getConversation: null as any,
  listConversations: null as any,
  renameConversation: null as any,
  resolveAnnotations: null as any,
  searchConversations: null as any,
}));

vi.mock("../../src/services/agent", () => ({
  deleteAgentConversationApi: (...args: unknown[]) => hoisted.deleteConversation(...args),
  generateAgentFollowUpQuestionsApi: (...args: unknown[]) => hoisted.generateFollowUps(...args),
  getAgentConversationApi: (...args: unknown[]) => hoisted.getConversation(...args),
  listAgentConversationsApi: (...args: unknown[]) => hoisted.listConversations(...args),
  renameAgentConversationApi: (...args: unknown[]) => hoisted.renameConversation(...args),
  resolveAgentAnnotationsApi: (...args: unknown[]) => hoisted.resolveAnnotations(...args),
  searchAgentConversationsApi: (...args: unknown[]) => hoisted.searchConversations(...args),
}));

import { useAgentStore } from "../../src/stores/agent";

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
  hoisted.deleteConversation = vi.fn().mockResolvedValue({ ok: true });
  hoisted.generateFollowUps = vi.fn().mockResolvedValue({ ok: true, questions: [] });
  hoisted.getConversation = vi.fn();
  hoisted.listConversations = vi.fn().mockResolvedValue({ ok: true, conversations: [] });
  hoisted.renameConversation = vi.fn();
  hoisted.resolveAnnotations = vi.fn().mockResolvedValue({ ok: true, annotations: [] });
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
});
