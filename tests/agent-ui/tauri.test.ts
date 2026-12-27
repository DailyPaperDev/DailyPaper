import { afterEach, describe, expect, it, vi } from "vitest";
import {
  createAgentChannel,
  createTauriAgentTransport,
} from "@dailypaper/agent-ui-tauri";
import type {
  AgentTauriChannelConstructor,
  AgentTauriInvoke,
  AgentTauriSnapshotSubmission,
} from "@dailypaper/agent-ui-tauri";
import { createUserMessage } from "@dailypaper/agent-ui-core";
import type { AgentStreamChunk } from "@dailypaper/agent-ui-core";

class FakeChannel<T = unknown> {
  onmessage: (message: T) => void;

  constructor(onmessage?: (message: T) => void) {
    this.onmessage = onmessage ?? (() => {});
  }

  emit(message: T): void {
    this.onmessage(message);
  }
}

const FakeChannelCtor = FakeChannel as unknown as AgentTauriChannelConstructor;

afterEach(() => {
  vi.restoreAllMocks();
});

describe("agent-ui-tauri channel", () => {
  it("creates a Tauri-compatible channel and wires onmessage", () => {
    const onmessage = vi.fn();
    const channel = createAgentChannel<AgentStreamChunk>(
      onmessage,
      FakeChannel as unknown as AgentTauriChannelConstructor<AgentStreamChunk>,
    );
    const chunk: AgentStreamChunk = { type: "text-start", id: "t1" };
    (channel as unknown as FakeChannel<AgentStreamChunk>).emit(chunk);
    expect(channel.onmessage).toBe(onmessage);
    expect(onmessage).toHaveBeenCalledWith(chunk);
  });
});

describe("agent-ui-tauri transport", () => {
  it("starts a run with a channel, streams chunks and submits requested snapshots", async () => {
    let onEvent: FakeChannel<AgentStreamChunk> | undefined;
    const invokeMock = vi.fn(async (command: string, args?: Record<string, unknown>) => {
      if (command === "start_agent_run") {
        onEvent = args?.onEvent as FakeChannel<AgentStreamChunk>;
        onEvent.emit({ type: "run-start", runId: "run-1", conversationId: "conv-1" });
        onEvent.emit({ type: "text-start", id: "t1" });
        onEvent.emit({ type: "text-delta", id: "t1", delta: "Reading the figure" });
        onEvent.emit({
          type: "snapshot-request",
          requestId: "snap-1",
          pageIndex: 2,
          rect: { x: 10, y: 20, width: 300, height: 180 },
          reason: "Inspect figure 2",
        });
        onEvent.emit({ type: "finish", finishReason: "stop" });
        return;
      }
      if (command === "submit_agent_snapshot") return;
    });
    const transport = createTauriAgentTransport({
      invoke: invokeMock as unknown as AgentTauriInvoke,
      Channel: FakeChannelCtor,
    });

    const chunks: AgentStreamChunk[] = [];
    const onSnapshotRequest = vi.fn(async () => ({
      data: "base64-png",
      width: 800,
      height: 600,
    }));
    const request = {
      conversationId: "conv-1",
      message: createUserMessage("What is this?", [], { id: "u1" }),
      reasoning: "high" as const,
      context: { paperId: "paper-1", pageIndex: 2 },
    };

    await transport.startRun(request, {
      onChunk: (chunk) => chunks.push(chunk),
      onSnapshotRequest,
    });

    expect(chunks.map((chunk) => chunk.type)).toEqual([
      "run-start",
      "text-start",
      "text-delta",
      "snapshot-request",
      "finish",
    ]);
    expect(invokeMock).toHaveBeenCalledWith("start_agent_run", {
      request,
      onEvent: expect.any(Object),
    });
    expect(onEvent).toBeDefined();
    await vi.waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("submit_agent_snapshot", {
        snapshot: {
          requestId: "snap-1",
          pageIndex: 2,
          mediaType: "image/png",
          data: "base64-png",
          width: 800,
          height: 600,
          rect: { x: 10, y: 20, width: 300, height: 180 },
          reason: "Inspect figure 2",
        },
      });
    });
    expect(onSnapshotRequest).toHaveBeenCalledWith(expect.objectContaining({
      type: "snapshot-request",
      requestId: "snap-1",
      pageIndex: 2,
    }));
  });

  it("approves snapshot errors without rejecting the run", async () => {
    const invokeMock = vi.fn(async (command: string, args?: Record<string, unknown>) => {
      if (command === "start_agent_run") {
        const channel = args?.onEvent as FakeChannel<AgentStreamChunk>;
        channel.emit({ type: "snapshot-request", requestId: "snap-2", pageIndex: 0 });
        channel.emit({ type: "finish" });
      }
    });
    const transport = createTauriAgentTransport({
      invoke: invokeMock as unknown as AgentTauriInvoke,
      Channel: FakeChannelCtor,
    });
    const onSnapshotError = vi.fn();
    const onSnapshotRequest = vi.fn(async () => {
      throw new Error("render failed");
    });

    await transport.startRun({}, { onSnapshotRequest, onSnapshotError });
    await vi.waitFor(() => expect(onSnapshotError).toHaveBeenCalled());
    expect(onSnapshotError.mock.calls[0][0]).toBeInstanceOf(Error);
    expect(onSnapshotError.mock.calls[0][1]).toMatchObject({ requestId: "snap-2" });
  });

  it("cancels the active run on abort and rejects with AbortError", async () => {
    let onEvent: FakeChannel<AgentStreamChunk> | undefined;
    let releaseStart!: () => void;
    const invokeMock = vi.fn((command: string, args?: Record<string, unknown>) => {
      if (command === "start_agent_run") {
        onEvent = args?.onEvent as FakeChannel<AgentStreamChunk>;
        onEvent.emit({ type: "run-start", runId: "run-abort", conversationId: "conv-1" });
        return new Promise<void>((resolve) => {
          releaseStart = resolve;
        });
      }
      if (command === "cancel_agent_run") return Promise.resolve();
      return Promise.resolve();
    });
    const transport = createTauriAgentTransport({
      invoke: invokeMock as unknown as AgentTauriInvoke,
      Channel: FakeChannelCtor,
    });
    const controller = new AbortController();
    const runPromise = transport.startRun({}, { signal: controller.signal });

    await vi.waitFor(() => expect(onEvent).toBeDefined());
    controller.abort();
    await vi.waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("cancel_agent_run", { runId: "run-abort" });
    });
    releaseStart();
    await expect(runPromise).rejects.toMatchObject({ name: "AbortError" });
    expect(invokeMock.mock.calls.filter(([command]) => command === "cancel_agent_run")).toHaveLength(1);
  });

  it("does not invoke the backend when already aborted", async () => {
    const invokeMock = vi.fn(async () => undefined);
    const transport = createTauriAgentTransport({
      invoke: invokeMock as unknown as AgentTauriInvoke,
      Channel: FakeChannelCtor,
    });
    const controller = new AbortController();
    controller.abort();
    await expect(transport.startRun({}, { signal: controller.signal })).rejects.toMatchObject({ name: "AbortError" });
    expect(invokeMock).not.toHaveBeenCalled();
  });

  it("exposes run() as an async iterator over streamed chunks", async () => {
    const invokeMock = vi.fn(async (command: string, args?: Record<string, unknown>) => {
      if (command !== "start_agent_run") return;
      const channel = args?.onEvent as FakeChannel<AgentStreamChunk>;
      channel.emit({ type: "run-start", runId: "run-2", conversationId: "conv-2" });
      channel.emit({ type: "step-start" });
      channel.emit({ type: "text-start", id: "t1" });
      channel.emit({ type: "text-delta", id: "t1", delta: "Hello" });
      channel.emit({ type: "finish", finishReason: "stop" });
    });
    const transport = createTauriAgentTransport({
      invoke: invokeMock as unknown as AgentTauriInvoke,
      Channel: FakeChannelCtor,
    });

    const chunks: AgentStreamChunk[] = [];
    for await (const chunk of transport.run({ conversationId: "conv-2" })) {
      chunks.push(chunk);
    }
    expect(chunks.map((chunk) => chunk.type)).toEqual([
      "run-start",
      "step-start",
      "text-start",
      "text-delta",
      "finish",
    ]);
  });

  it("surfaces invocation failures from run()", async () => {
    const invokeMock = vi.fn(async () => {
      throw new Error("backend unavailable");
    });
    const transport = createTauriAgentTransport({
      invoke: invokeMock as unknown as AgentTauriInvoke,
      Channel: FakeChannelCtor,
    });
    const iterator = transport.run({});
    await expect(iterator.next()).rejects.toThrow("backend unavailable");
  });

  it("supports custom command names and direct cancellation/snapshot submission", async () => {
    const invokeMock = vi.fn(async () => undefined);
    const transport = createTauriAgentTransport({
      invoke: invokeMock as unknown as AgentTauriInvoke,
      Channel: FakeChannelCtor,
      commands: {
        startRun: "custom_start_agent",
        cancelRun: "custom_cancel_agent",
        submitSnapshot: "custom_submit_snapshot",
      },
    });
    expect(transport.commands).toEqual({
      startRun: "custom_start_agent",
      cancelRun: "custom_cancel_agent",
      submitSnapshot: "custom_submit_snapshot",
    });

    await transport.cancelRun("run-9");
    expect(invokeMock).toHaveBeenCalledWith("custom_cancel_agent", { runId: "run-9" });

    const snapshot: AgentTauriSnapshotSubmission = {
      requestId: "snap-9",
      pageIndex: 3,
      mediaType: "image/png",
      data: "base64",
    };
    await transport.submitSnapshot(snapshot);
    expect(invokeMock).toHaveBeenCalledWith("custom_submit_snapshot", { snapshot });
  });
});
