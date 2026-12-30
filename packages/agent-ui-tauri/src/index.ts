import { Channel, invoke as tauriInvoke } from "@tauri-apps/api/core";
import type {
  AgentReasoningEffort,
  AgentSnapshotRect,
  AgentStreamChunk,
  AgentUIMessage,
} from "@dailypaper/agent-ui-core";

export type AgentTauriInvoke = <T = unknown>(
  command: string,
  args?: Record<string, unknown>,
) => Promise<T>;

export interface AgentTauriChannel<T = unknown> {
  onmessage: (message: T) => void;
}

export interface AgentTauriChannelConstructor<T = unknown> {
  new (onmessage?: (message: T) => void): AgentTauriChannel<T>;
}

export interface AgentTauriCommandNames {
  startRun: string;
  cancelRun: string;
  submitSnapshot: string;
}

export const DEFAULT_AGENT_TAURI_COMMANDS: Readonly<AgentTauriCommandNames> = Object.freeze({
  startRun: "start_agent_run",
  cancelRun: "cancel_agent_run",
  submitSnapshot: "submit_agent_snapshot",
});

export interface AgentTauriRunContext {
  paperId?: string;
  language?: string;
  attachmentId?: string;
  pageIndex?: number;
  pageSize?: { width: number; height: number };
  rotation?: number;
  viewport?: AgentSnapshotRect;
  selection?: unknown;
  focus?: unknown;
  [key: string]: unknown;
}

export interface AgentTauriRunRequest {
  conversationId?: string;
  message?: AgentUIMessage;
  messages?: AgentUIMessage[];
  reasoning?: AgentReasoningEffort;
  providerId?: string;
  model?: string;
  context?: AgentTauriRunContext;
  [key: string]: unknown;
}

export interface AgentTauriSnapshotCapture {
  data: string;
  mediaType?: string;
  width?: number;
  height?: number;
  rect?: AgentSnapshotRect;
  reason?: string;
  [key: string]: unknown;
}

export interface AgentTauriSnapshotSubmission {
  requestId: string;
  pageIndex: number;
  mediaType: string;
  data: string;
  width?: number;
  height?: number;
  rect?: AgentSnapshotRect;
  reason?: string;
  [key: string]: unknown;
}

export type AgentTauriSnapshotRequestChunk = Extract<AgentStreamChunk, { type: "snapshot-request" }>;

export interface TauriAgentTransportOptions {
  invoke?: AgentTauriInvoke;
  Channel?: AgentTauriChannelConstructor;
  commands?: Partial<AgentTauriCommandNames>;
}

export interface TauriAgentRunOptions {
  signal?: AbortSignal;
  onChunk?: (chunk: AgentStreamChunk) => void;
  onSnapshotRequest?: (
    request: AgentTauriSnapshotRequestChunk,
  ) => AgentTauriSnapshotCapture | null | undefined | Promise<AgentTauriSnapshotCapture | null | undefined>;
  onSnapshotError?: (error: unknown, request: AgentTauriSnapshotRequestChunk) => void;
}

export interface TauriAgentStreamOptions {
  signal?: AbortSignal;
  onSnapshotRequest?: TauriAgentRunOptions["onSnapshotRequest"];
  onSnapshotError?: TauriAgentRunOptions["onSnapshotError"];
}

export interface TauriAgentTransport {
  readonly commands: Readonly<AgentTauriCommandNames>;
  startRun(request: AgentTauriRunRequest, options?: TauriAgentRunOptions): Promise<void>;
  run(request: AgentTauriRunRequest, options?: TauriAgentStreamOptions): AsyncIterableIterator<AgentStreamChunk>;
  cancelRun(runId: string): Promise<void>;
  submitSnapshot(snapshot: AgentTauriSnapshotSubmission): Promise<void>;
}

const DefaultChannel = Channel as unknown as AgentTauriChannelConstructor;
const defaultInvoke = tauriInvoke as unknown as AgentTauriInvoke;

function createAbortError(): Error {
  if (typeof DOMException !== "undefined") {
    return new DOMException("Agent run aborted", "AbortError");
  }
  const error = new Error("Agent run aborted");
  error.name = "AbortError";
  return error;
}

export function createAgentChannel<T = AgentStreamChunk>(
  onmessage: (message: T) => void,
  ChannelImpl: AgentTauriChannelConstructor<T> = DefaultChannel as unknown as AgentTauriChannelConstructor<T>,
): AgentTauriChannel<T> {
  const channel = new ChannelImpl(onmessage);
  channel.onmessage = onmessage;
  return channel;
}

function buildSnapshotSubmission(
  chunk: AgentTauriSnapshotRequestChunk,
  capture: AgentTauriSnapshotCapture,
): AgentTauriSnapshotSubmission {
  const { rect, reason, mediaType, data, ...rest } = capture;
  const submission: AgentTauriSnapshotSubmission = {
    ...rest,
    requestId: chunk.requestId,
    pageIndex: chunk.pageIndex,
    mediaType: mediaType ?? "image/png",
    data,
  };
  const resolvedRect = rect ?? chunk.rect;
  if (resolvedRect) submission.rect = resolvedRect;
  const resolvedReason = reason ?? chunk.reason;
  if (resolvedReason) submission.reason = resolvedReason;
  return submission;
}

export function createTauriAgentTransport(options: TauriAgentTransportOptions = {}): TauriAgentTransport {
  const invokeCommand = options.invoke ?? defaultInvoke;
  const ChannelImpl = options.Channel ?? DefaultChannel;
  const commands: AgentTauriCommandNames = {
    ...DEFAULT_AGENT_TAURI_COMMANDS,
    ...(options.commands ?? {}),
  };

  async function cancelRun(runId: string): Promise<void> {
    await invokeCommand(commands.cancelRun, { runId });
  }

  async function submitSnapshot(snapshot: AgentTauriSnapshotSubmission): Promise<void> {
    await invokeCommand(commands.submitSnapshot, { snapshot });
  }

  async function handleSnapshotRequest(
    chunk: AgentTauriSnapshotRequestChunk,
    runOptions: Pick<TauriAgentRunOptions, "signal" | "onSnapshotRequest" | "onSnapshotError">,
  ): Promise<void> {
    const handler = runOptions.onSnapshotRequest;
    if (!handler || runOptions.signal?.aborted) return;
    try {
      const capture = await handler(chunk);
      if (!capture || runOptions.signal?.aborted) return;
      await submitSnapshot(buildSnapshotSubmission(chunk, capture));
    } catch (error) {
      runOptions.onSnapshotError?.(error, chunk);
    }
  }

  async function startRun(request: AgentTauriRunRequest, runOptions: TauriAgentRunOptions = {}): Promise<void> {
    const signal = runOptions.signal;
    if (signal?.aborted) throw createAbortError();

    let runId: string | undefined;
    let aborted = false;
    let cancelRequested = false;

    const requestCancel = (): void => {
      if (!runId || cancelRequested) return;
      cancelRequested = true;
      void cancelRun(runId).catch(() => {});
    };

    const abortHandler = (): void => {
      aborted = true;
      requestCancel();
    };

    const channel = createAgentChannel<AgentStreamChunk>((chunk) => {
      if (chunk.type === "run-start") {
        runId = chunk.runId;
        if (aborted || signal?.aborted) requestCancel();
      }
      runOptions.onChunk?.(chunk);
      if (chunk.type === "snapshot-request") {
        void handleSnapshotRequest(chunk, runOptions);
      }
    }, ChannelImpl as AgentTauriChannelConstructor<AgentStreamChunk>);

    signal?.addEventListener("abort", abortHandler, { once: true });
    try {
      await invokeCommand(commands.startRun, { request, onEvent: channel });
      if (aborted || signal?.aborted) throw createAbortError();
    } catch (error) {
      if (aborted || signal?.aborted) throw createAbortError();
      throw error;
    } finally {
      signal?.removeEventListener("abort", abortHandler);
      channel.onmessage = () => {};
    }
  }

  async function* run(
    request: AgentTauriRunRequest,
    runOptions: TauriAgentStreamOptions = {},
  ): AsyncIterableIterator<AgentStreamChunk> {
    const signal = runOptions.signal;
    if (signal?.aborted) throw createAbortError();

    const queue: AgentStreamChunk[] = [];
    let runId: string | undefined;
    let cancelRequested = false;
    let terminalReceived = false;
    let invocationFinished = false;
    let failure: unknown;
    let wake: (() => void) | undefined;

    const notify = (): void => {
      const resolve = wake;
      wake = undefined;
      resolve?.();
    };

    const requestCancel = (): void => {
      if (!runId || cancelRequested) return;
      cancelRequested = true;
      void cancelRun(runId).catch(() => {});
    };

    const abortHandler = (): void => {
      if (terminalReceived) return;
      failure = createAbortError();
      terminalReceived = true;
      requestCancel();
      notify();
    };

    const handleSnapshot = (chunk: AgentTauriSnapshotRequestChunk): void => {
      void handleSnapshotRequest(chunk, runOptions);
    };

    const channel = createAgentChannel<AgentStreamChunk>((chunk) => {
      if (chunk.type === "run-start") {
        runId = chunk.runId;
        if (signal?.aborted) requestCancel();
      }
      if (chunk.type === "snapshot-request") handleSnapshot(chunk);
      queue.push(chunk);
      if (chunk.type === "finish" || chunk.type === "error") terminalReceived = true;
      notify();
    }, ChannelImpl as AgentTauriChannelConstructor<AgentStreamChunk>);

    signal?.addEventListener("abort", abortHandler, { once: true });

    const invocation = (async () => {
      try {
        await invokeCommand(commands.startRun, { request, onEvent: channel });
      } catch (error) {
        if (signal?.aborted) {
          failure = failure ?? createAbortError();
        } else {
          failure = error;
        }
        terminalReceived = true;
      } finally {
        invocationFinished = true;
        signal?.removeEventListener("abort", abortHandler);
        channel.onmessage = () => {};
        notify();
      }
    })();

    try {
      while (true) {
        if (signal?.aborted && failure !== undefined) throw failure;
        while (queue.length > 0) {
          const chunk = queue.shift() as AgentStreamChunk;
          yield chunk;
          if (chunk.type === "finish" || chunk.type === "error") return;
        }
        if (failure !== undefined) throw failure;
        if (invocationFinished) return;
        await new Promise<void>((resolve) => {
          wake = resolve;
        });
      }
    } finally {
      signal?.removeEventListener("abort", abortHandler);
      channel.onmessage = () => {};
      if (!terminalReceived) requestCancel();
      void invocation.catch(() => {});
    }
  }

  return {
    commands: Object.freeze({ ...commands }),
    startRun,
    run,
    cancelRun,
    submitSnapshot,
  };
}
