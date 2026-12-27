import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Channel } from "@tauri-apps/api/core";
import type { AgentStreamChunk, AgentUIMessage } from "@dailypaper/agent-ui-core";
import type { AgentTauriSnapshotSubmission } from "@dailypaper/agent-ui-tauri";

const hoisted = vi.hoisted(() => ({
  invoke: vi.fn(),
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: hoisted.invoke,
  Channel: class FakeChannel {},
}));

import {
  cancelAgentRunApi,
  deleteAgentConversationApi,
  getAgentConversationApi,
  listAgentConversationsApi,
  renameAgentConversationApi,
  resolveAgentAnnotationsApi,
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

  it("loads a conversation by conversationId", async () => {
    await getAgentConversationApi("conv-7");
    expect(hoisted.invoke).toHaveBeenCalledWith("get_agent_conversation", {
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
});
