import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Channel } from "@tauri-apps/api/core";
import type { AgentStreamChunk, AgentUIMessage } from "@dailypaper/agent-ui-core";
import type { AgentTauriSnapshotSubmission } from "@dailypaper/agent-ui-tauri";

const hoisted = vi.hoisted(() => ({
  invoke: vi.fn(),
  saveDialog: vi.fn(),
  listen: vi.fn(),
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: hoisted.invoke,
  Channel: class FakeChannel {},
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: hoisted.listen,
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({
  save: hoisted.saveDialog,
}));

import {
  cancelAgentRunApi,
  compactAgentConversationApi,
  deleteAgentMemoryApi,
  deleteAgentConversationApi,
  generateAgentFollowUpQuestionsApi,
  getAgentContextStatusApi,
  getAgentConversationApi,
  listAgentMemoriesApi,
  listAgentConversationUserMessagesApi,
  listAgentConversationsApi,
  onAgentFollowUpQuestionsReady,
  renameAgentConversationApi,
  resolveAgentAnnotationsApi,
  resetAgentMemoriesApi,
  saveAgentArtifactApi,
  saveAgentArtifactWithDialog,
  searchAgentMemoriesApi,
  searchAgentConversationsApi,
  startAgentRunApi,
  submitAgentSnapshotApi,
} from "../../src/services/agent";

const message: AgentUIMessage = {
  id: "user-1",
  role: "user",
  parts: [{ type: "text", text: "Explain this figure" }],
};

beforeEach(() => {
  hoisted.invoke.mockReset();
  hoisted.invoke.mockResolvedValue({ ok: true });
  hoisted.saveDialog.mockReset();
  hoisted.listen.mockReset();
});

describe("agent service IPC wrappers", () => {
  it("starts a run with the request and an event channel", async () => {
    const onEvent = { onmessage: vi.fn() } as unknown as Channel<AgentStreamChunk>;
    const request = {
      conversationId: "conv-1",
      message,
      messages: [message],
      reasoning: "high" as const,
      context: { paperId: "paper-1", pageIndex: 2 },
    };

    await startAgentRunApi(request, onEvent);

    expect(hoisted.invoke).toHaveBeenCalledTimes(1);
    expect(hoisted.invoke).toHaveBeenCalledWith("start_agent_run", { request, onEvent });
  });

  it("cancels a run by runId", async () => {
    await cancelAgentRunApi("run-42");
    expect(hoisted.invoke).toHaveBeenCalledWith("cancel_agent_run", { runId: "run-42" });
  });

  it("submits a snapshot request response", async () => {
    const snapshot: AgentTauriSnapshotSubmission = {
      requestId: "snap-1",
      pageIndex: 1,
      mediaType: "image/png",
      data: "YWJj",
      width: 640,
      height: 480,
    };

    await submitAgentSnapshotApi(snapshot);
    expect(hoisted.invoke).toHaveBeenCalledWith("submit_agent_snapshot", { snapshot });
  });

  it("lists conversations without arguments and returns the response", async () => {
    const response = { ok: true, conversations: [] };
    hoisted.invoke.mockResolvedValueOnce(response);

    await expect(listAgentConversationsApi()).resolves.toEqual(response);
    expect(hoisted.invoke).toHaveBeenCalledWith("list_agent_conversations");

    await listAgentConversationsApi("  paper-1  ");
    expect(hoisted.invoke).toHaveBeenLastCalledWith("list_agent_conversations", {
      paperId: "paper-1",
    });
  });

  it("loads a conversation by conversationId with optional pagination", async () => {
    await getAgentConversationApi("conv-7");
    expect(hoisted.invoke).toHaveBeenCalledWith("get_agent_conversation", {
      conversationId: "conv-7",
    });

    await getAgentConversationApi("conv-7", { beforeMessageId: " m-20 ", limit: 40 });
    expect(hoisted.invoke).toHaveBeenLastCalledWith("get_agent_conversation", {
      conversationId: "conv-7",
      beforeMessageId: "m-20",
      limit: 40,
    });

    await getAgentConversationApi("conv-7", { beforeMessageId: "   " });
    expect(hoisted.invoke).toHaveBeenLastCalledWith("get_agent_conversation", {
      conversationId: "conv-7",
    });
  });

  it("renames a conversation by conversationId and title", async () => {
    await renameAgentConversationApi("conv-7", "Renamed conversation");
    expect(hoisted.invoke).toHaveBeenCalledWith("rename_agent_conversation", {
      conversationId: "conv-7",
      title: "Renamed conversation",
    });
  });

  it("lists conversation user messages for the outline", async () => {
    const response = {
      ok: true,
      messages: [{ id: "u-1", text: "First question", createdAt: "2026-01-01T00:00:00Z" }],
    };
    hoisted.invoke.mockResolvedValueOnce(response);
    await expect(listAgentConversationUserMessagesApi("conv-7")).resolves.toEqual(response);
    expect(hoisted.invoke).toHaveBeenCalledWith("list_agent_conversation_user_messages", {
      conversationId: "conv-7",
    });
  });

  it("requests follow-up questions with trimmed optional context", async () => {
    hoisted.invoke.mockResolvedValueOnce({ ok: true, questions: ["First?", "Second?"] });

    await expect(generateAgentFollowUpQuestionsApi({
      conversationId: " conv-7 ",
      messageId: " msg-1 ",
      providerId: " provider-1 ",
      model: " model-a ",
      language: " zh-CN ",
    })).resolves.toEqual({ ok: true, questions: ["First?", "Second?"] });
    expect(hoisted.invoke).toHaveBeenCalledWith("generate_agent_follow_up_questions", {
      conversationId: "conv-7",
      messageId: "msg-1",
      providerId: "provider-1",
      model: "model-a",
      language: "zh-CN",
    });

    await generateAgentFollowUpQuestionsApi({
      conversationId: "conv-7",
      messageId: "msg-1",
      providerId: "  ",
      model: "",
      language: " ",
    });
    expect(hoisted.invoke).toHaveBeenLastCalledWith("generate_agent_follow_up_questions", {
      conversationId: "conv-7",
      messageId: "msg-1",
    });
  });

  it("subscribes to background follow-up ready events", async () => {
    const unlisten = vi.fn();
    let handler: ((event: { payload: unknown }) => void) | undefined;
    hoisted.listen.mockImplementationOnce(async (
      eventName: string,
      callback: (event: { payload: unknown }) => void,
    ) => {
      expect(eventName).toBe("agent-follow-up-questions-ready");
      handler = callback;
      return unlisten;
    });
    const onReady = vi.fn();

    await expect(onAgentFollowUpQuestionsReady(onReady)).resolves.toBe(unlisten);
    handler?.({
      payload: {
        conversationId: "conv-1",
        messageId: "msg-1",
        questions: ["Next?"],
      },
    });
    expect(onReady).toHaveBeenCalledWith({
      conversationId: "conv-1",
      messageId: "msg-1",
      questions: ["Next?"],
    });
  });

  it("deletes a conversation by conversationId", async () => {
    await deleteAgentConversationApi("conv-7");
    expect(hoisted.invoke).toHaveBeenCalledWith("delete_agent_conversation", {
      conversationId: "conv-7",
    });
  });

  it("searches conversations with an optional paper filter and limit", async () => {
    await searchAgentConversationsApi("protein folding");
    expect(hoisted.invoke).toHaveBeenLastCalledWith("search_agent_conversations", {
      query: "protein folding",
    });

    await searchAgentConversationsApi("protein folding", " paper-1 ", 15);
    expect(hoisted.invoke).toHaveBeenLastCalledWith("search_agent_conversations", {
      query: "protein folding",
      paperId: "paper-1",
      limit: 15,
    });
  });

  it("resolves annotations with camelCase arguments and optional filters", async () => {
    await resolveAgentAnnotationsApi({
      paperId: "paper-1",
      action: "keep",
      annotationIds: ["ann-1", "ann-2"],
      conversationId: "conv-1",
    });
    expect(hoisted.invoke).toHaveBeenLastCalledWith("resolve_agent_annotations", {
      paperId: "paper-1",
      action: "keep",
      annotationIds: ["ann-1", "ann-2"],
      conversationId: "conv-1",
    });

    await resolveAgentAnnotationsApi({ paperId: "paper-2", action: "discard" });
    expect(hoisted.invoke).toHaveBeenLastCalledWith("resolve_agent_annotations", {
      paperId: "paper-2",
      action: "discard",
    });
  });

  it("writes SVG artifacts through the native save dialog and IPC", async () => {
    hoisted.saveDialog.mockResolvedValueOnce("/home/user/Chart square.svg");

    await expect(saveAgentArtifactWithDialog({
      filename: "Chart square.svg",
      content: "<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
      mediaType: "image/svg+xml;charset=utf-8",
    }, {
      title: "保存 SVG 文件",
      filterName: "SVG",
    })).resolves.toBe(true);

    expect(hoisted.saveDialog).toHaveBeenCalledWith({
      title: "保存 SVG 文件",
      defaultPath: "Chart square.svg",
      filters: [{ name: "SVG", extensions: ["svg"] }],
    });
    expect(hoisted.invoke).toHaveBeenCalledWith("save_agent_artifact", {
      path: "/home/user/Chart square.svg",
      content: "<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
    });
  });

  it("skips IPC when the native save dialog is cancelled", async () => {
    hoisted.saveDialog.mockResolvedValueOnce(null);

    await expect(saveAgentArtifactWithDialog({
      filename: "Preview.html",
      content: "<html><body>Preview</body></html>",
      mediaType: "text/html;charset=utf-8",
    })).resolves.toBe(false);

    expect(hoisted.invoke).not.toHaveBeenCalled();
  });

  it("appends the artifact extension when the selected path omits it", async () => {
    hoisted.saveDialog.mockResolvedValueOnce("/home/user/Chart square");

    await expect(saveAgentArtifactWithDialog({
      filename: "Chart square.svg",
      content: "<svg/>",
      mediaType: "image/svg+xml;charset=utf-8",
    })).resolves.toBe(true);

    expect(hoisted.invoke).toHaveBeenCalledWith("save_agent_artifact", {
      path: "/home/user/Chart square.svg",
      content: "<svg/>",
    });
  });

  it("rejects empty filenames and failed artifact save responses", async () => {
    await expect(saveAgentArtifactWithDialog({
      filename: "   ",
      content: "content",
      mediaType: "text/plain",
    })).rejects.toThrow("Missing artifact filename");

    hoisted.saveDialog.mockResolvedValueOnce("/home/user/Preview.html");
    hoisted.invoke.mockResolvedValueOnce({ ok: false });
    await expect(saveAgentArtifactWithDialog({
      filename: "Preview.html",
      content: "content",
      mediaType: "text/html",
    })).rejects.toThrow("Failed to save artifact");
  });

  it("exposes the direct artifact write IPC wrapper", async () => {
    await saveAgentArtifactApi("/home/user/Preview.html", "<p>Hello</p>");
    expect(hoisted.invoke).toHaveBeenCalledWith("save_agent_artifact", {
      path: "/home/user/Preview.html",
      content: "<p>Hello</p>",
    });
  });

  it("loads agent context status with trimmed optional provider and model", async () => {
    const response = { ok: true, status: { conversationId: "conv-1", contextWindow: 128000 } };
    hoisted.invoke.mockResolvedValueOnce(response);

    await expect(getAgentContextStatusApi({
      conversationId: " conv-1 ",
      providerId: " provider-1 ",
      model: " gpt-5 ",
    })).resolves.toEqual(response);
    expect(hoisted.invoke).toHaveBeenLastCalledWith("get_agent_context_status", {
      conversationId: "conv-1",
      providerId: "provider-1",
      model: "gpt-5",
    });

    await getAgentContextStatusApi(" conv-2 ");
    expect(hoisted.invoke).toHaveBeenLastCalledWith("get_agent_context_status", {
      conversationId: "conv-2",
    });
  });

  it("compacts a conversation with a default manual mode and camelCase arguments", async () => {
    const response = {
      ok: true,
      outcome: "compacted",
      status: { conversationId: "conv-1" },
      compaction: { id: "cmp-1", summary: "Summary", upToIndex: 4, createdAt: "2026-12-31T00:00:00Z" },
    };
    hoisted.invoke.mockResolvedValueOnce(response);

    await expect(compactAgentConversationApi({
      conversationId: " conv-1 ",
      providerId: " provider-1 ",
      model: " gpt-5 ",
    })).resolves.toEqual(response);
    expect(hoisted.invoke).toHaveBeenLastCalledWith("compact_agent_conversation", {
      conversationId: "conv-1",
      mode: "manual",
      providerId: "provider-1",
      model: "gpt-5",
    });

    await compactAgentConversationApi({ conversationId: "conv-1", mode: "auto", providerId: " ", model: "" });
    expect(hoisted.invoke).toHaveBeenLastCalledWith("compact_agent_conversation", {
      conversationId: "conv-1",
      mode: "auto",
    });
  });

  it("searches agent memories with a cleaned query object", async () => {
    const response = { ok: true, hits: [] };
    hoisted.invoke.mockResolvedValueOnce(response);

    await expect(searchAgentMemoriesApi("  attention mechanism ")).resolves.toEqual(response);
    expect(hoisted.invoke).toHaveBeenLastCalledWith("search_agent_memories", {
      query: { query: "attention mechanism" },
    });

    await searchAgentMemoriesApi({
      query: "  attention  ",
      scope: "paper",
      scope_id: " paper-1 ",
      paper_id: " paper-1 ",
      conversation_id: " conv-1 ",
      kind: "fact",
      status: "active",
      include_inactive: true,
      limit: 24.9,
    });
    expect(hoisted.invoke).toHaveBeenLastCalledWith("search_agent_memories", {
      query: {
        query: "attention",
        scopes: ["paper"],
        scopeId: "paper-1",
        paperId: "paper-1",
        conversationId: "conv-1",
        kind: "fact",
        status: "active",
        includeInactive: true,
        limit: 24,
      },
    });

    await searchAgentMemoriesApi({
      query: "memory",
      scopes: ["paper", "conversation"],
      includeInactive: false,
    });
    expect(hoisted.invoke).toHaveBeenLastCalledWith("search_agent_memories", {
      query: {
        query: "memory",
        scopes: ["paper", "conversation"],
        includeInactive: false,
      },
    });
  });

  it("lists, deletes and resets agent memories with camelCase arguments", async () => {
    hoisted.invoke.mockResolvedValueOnce({ ok: true, memories: [] });
    await expect(listAgentMemoriesApi()).resolves.toEqual({ ok: true, memories: [] });
    expect(hoisted.invoke).toHaveBeenLastCalledWith("list_agent_memories", {});

    await listAgentMemoriesApi({
      paperId: " paper-1 ",
      conversationId: " conv-1 ",
      scope: "paper",
      scopeId: " paper-1 ",
      kind: "fact",
      includeInactive: false,
      limit: 12.8,
    });
    expect(hoisted.invoke).toHaveBeenLastCalledWith("list_agent_memories", {
      paperId: "paper-1",
      conversationId: "conv-1",
      scope: "paper",
      scopeId: "paper-1",
      kind: "fact",
      includeInactive: false,
      limit: 12,
    });

    await listAgentMemoriesApi({ scope: "all", paperId: "  " });
    expect(hoisted.invoke).toHaveBeenLastCalledWith("list_agent_memories", {});

    hoisted.invoke.mockResolvedValueOnce({ ok: true, deleted: true });
    await expect(deleteAgentMemoryApi({ memoryId: " mem-1 " }))
      .resolves.toEqual({ ok: true, deleted: true });
    expect(hoisted.invoke).toHaveBeenLastCalledWith("delete_agent_memory", { memoryId: "mem-1" });

    await deleteAgentMemoryApi(" mem-2 ");
    expect(hoisted.invoke).toHaveBeenLastCalledWith("delete_agent_memory", { memoryId: "mem-2" });

    hoisted.invoke.mockResolvedValueOnce({ ok: true, deleted: 3 });
    await expect(resetAgentMemoriesApi({
      scope: "all",
      scopeId: " ",
      paperId: " paper-1 ",
      conversationId: " conv-1 ",
    })).resolves.toEqual({ ok: true, deleted: 3 });
    expect(hoisted.invoke).toHaveBeenLastCalledWith("reset_agent_memories", {
      paperId: "paper-1",
      conversationId: "conv-1",
    });
  });
});
