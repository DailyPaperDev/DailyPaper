import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { flushPromises, mount, type VueWrapper } from "@vue/test-utils";
import { createPinia, setActivePinia } from "pinia";
import { nextTick } from "vue";
import type { AgentSnapshotRect, AgentStreamChunk } from "@dailypaper/agent-ui-core";
import type {
  AgentTauriSnapshotCapture,
  AgentTauriSnapshotRequestChunk,
} from "@dailypaper/agent-ui-tauri";

const hoisted = vi.hoisted(() => ({
  invoke: vi.fn(),
  FakeChannel: class FakeChannel {
    onmessage: (message: unknown) => void;
    messages: unknown[] = [];

    constructor(onmessage?: (message: unknown) => void) {
      this.onmessage = onmessage ?? (() => undefined);
    }

    emit(message: unknown): void {
      this.messages.push(message);
      this.onmessage(message);
    }
  },
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: hoisted.invoke,
  Channel: hoisted.FakeChannel,
}));

import AgentPanel from "../../src/components/agent/AgentPanel.vue";
import { i18n } from "../../src/i18n";

interface TestPanelProps {
  paperId: string;
  attachmentId?: string | null;
  pageIndex: number;
  pageSize?: { width: number; height: number } | null;
  rotation?: number;
  viewport?: AgentSnapshotRect | null;
  selection?: { quote?: string; pageIndex?: number; rect?: AgentSnapshotRect } | null;
  focus?: unknown;
  captureSnapshot?: (
    request: AgentTauriSnapshotRequestChunk,
  ) => Promise<AgentTauriSnapshotCapture | null | undefined>;
}

interface Invocation {
  command: string;
  args: Record<string, any> | undefined;
}

interface EmittableChannel {
  onmessage: (message: AgentStreamChunk) => void;
  emit: (message: AgentStreamChunk) => void;
}

type InvokeHandler = (args: Record<string, any>) => unknown;

const wrappers: VueWrapper[] = [];
let invocations: Invocation[] = [];
let handlers = new Map<string, InvokeHandler>();

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function setHandler(command: string, handler: InvokeHandler): void {
  handlers.set(command, handler);
}

function callsOf(command: string): Invocation[] {
  return invocations.filter((invocation) => invocation.command === command);
}

function panelProps(overrides: Partial<TestPanelProps> = {}): TestPanelProps {
  return { paperId: "paper-1", pageIndex: 2, ...overrides };
}

function mountPanel(overrides: Partial<TestPanelProps> = {}): VueWrapper {
  const pinia = createPinia();
  setActivePinia(pinia);
  const wrapper = mount(AgentPanel, {
    props: panelProps(overrides),
    global: { plugins: [pinia, i18n] },
  }) as VueWrapper;
  wrappers.push(wrapper);
  return wrapper;
}

async function settle(rounds = 3): Promise<void> {
  for (let index = 0; index < rounds; index += 1) {
    await flushPromises();
    await nextTick();
  }
}

async function submitComposer(
  wrapper: VueWrapper,
  text: string,
  reasoning?: string,
): Promise<void> {
  await wrapper.find(".agent-composer__textarea").setValue(text);
  if (reasoning) {
    await wrapper.find(".agent-composer__reasoning-select").setValue(reasoning);
  }
  await wrapper.find(".agent-composer__action").trigger("click");
}

function channelOf(args: Record<string, any> | undefined): EmittableChannel {
  return args?.onEvent as EmittableChannel;
}

beforeEach(() => {
  i18n.global.locale.value = "zh-CN";
  invocations = [];
  handlers = new Map();
  setHandler("list_agent_conversations", () => ({ ok: true, conversations: [] }));
  setHandler("get_agent_conversation", () => ({
    ok: true,
    conversation: { meta: {}, messages: [] },
  }));
  setHandler("search_agent_conversations", () => ({ ok: true, hits: [] }));
  setHandler("resolve_agent_annotations", () => ({ ok: true, annotations: [] }));
  setHandler("start_agent_run", () => undefined);
  setHandler("cancel_agent_run", () => undefined);
  setHandler("submit_agent_snapshot", () => undefined);
  hoisted.invoke.mockReset();
  hoisted.invoke.mockImplementation(async (command: string, args?: Record<string, any>) => {
    invocations.push({ command, args });
    const handler = handlers.get(command);
    return handler ? handler(args ?? {}) : { ok: true };
  });
});

afterEach(() => {
  vi.useRealTimers();
  while (wrappers.length) {
    wrappers.pop()?.unmount();
  }
  i18n.global.locale.value = "zh-CN";
});

describe("AgentPanel", () => {
  it("renders the localized shell, context chips, history drawer and close action", async () => {
    setHandler("list_agent_conversations", () => ({
      ok: true,
      conversations: [
        {
          id: "conv-1",
          title: "Paper notes",
          preview: "Figure 1 summary",
          createdAt: "2026-01-01T00:00:00Z",
          updatedAt: "2026-01-02T00:00:00Z",
          messageCount: 3,
        },
      ],
    }));
    const wrapper = mountPanel({
      attachmentId: "att-1",
      selection: {
        quote: "Important result",
        pageIndex: 2,
        rect: { x: 10, y: 20, width: 100, height: 30 },
      },
    });
    await settle();

    expect(wrapper.find(".agent-panel__title").text()).toBe("阅读 Agent");
    expect(wrapper.find(".agent-panel__subtitle").text()).toBe("第 3 页");
    expect(wrapper.findAll(".agent-composer__chip-label").map((chip) => chip.text())).toEqual([
      "第 3 页",
      "选中：Important result",
    ]);
    expect(wrapper.findAll(".agent-composer__chip-remove").map((button) => button.attributes("aria-label"))).toEqual([
      "移除上下文：第 3 页",
      "移除上下文：选中：Important result",
    ]);
    expect(callsOf("list_agent_conversations")).toHaveLength(1);

    await wrapper.find(".agent-panel__history-toggle").trigger("click");
    await settle();
    expect(wrapper.find(".agent-history").exists()).toBe(true);
    const items = wrapper.findAll(".agent-history__item");
    expect(items).toHaveLength(1);
    expect(items[0].text()).toContain("Paper notes");
    expect(items[0].text()).toContain("3 条消息");
    expect(callsOf("list_agent_conversations")).toHaveLength(2);

    await wrapper.find(".agent-panel__history-backdrop").trigger("click");
    await settle();
    expect(wrapper.find(".agent-panel__history-layer").exists()).toBe(false);

    await wrapper.find(".agent-panel__close").trigger("click");
    expect(wrapper.emitted("close")).toHaveLength(1);
  });

  it("uses English labels from vue-i18n", async () => {
    i18n.global.locale.value = "en-US";
    const wrapper = mountPanel({ pageIndex: 0, attachmentId: null, selection: null });
    await settle();

    expect(wrapper.find(".agent-panel__title").text()).toBe("Reading agent");
    expect(wrapper.find(".agent-panel__subtitle").text()).toBe("Page 1");
    expect(wrapper.find(".agent-composer__chip-label").text()).toBe("Page 1");
    expect(wrapper.find(".agent-composer__textarea").attributes("placeholder"))
      .toBe("Ask about this page, figure, or paper…");
  });

  it("sends page and selection context with the serialized conversation and renders streamed output", async () => {
    let startedArgs: Record<string, any> | undefined;
    setHandler("start_agent_run", (args) => {
      startedArgs = args;
      const channel = channelOf(args);
      channel.emit({ type: "run-start", runId: "run-1", conversationId: "conv-new" });
      channel.emit({ type: "reasoning-start", id: "reason-1" });
      channel.emit({ type: "reasoning-delta", id: "reason-1", delta: "checking the page" });
      channel.emit({ type: "reasoning-end", id: "reason-1" });
      channel.emit({ type: "text-start", id: "text-1" });
      channel.emit({ type: "text-delta", id: "text-1", delta: "The figure shows " });
      channel.emit({ type: "text-delta", id: "text-1", delta: "a pipeline." });
      channel.emit({ type: "text-end", id: "text-1" });
      channel.emit({
        type: "source-document",
        sourceId: "src-1",
        title: "Figure 1",
        pageIndex: 2,
        mediaType: "image/png",
      });
      channel.emit({ type: "finish", finishReason: "stop" });
      return undefined;
    });
    const wrapper = mountPanel({
      attachmentId: "att-1",
      pageSize: { width: 612, height: 792 },
      rotation: 90,
      viewport: { x: 10, y: 20, width: 300, height: 400 },
      selection: {
        quote: "Figure 1 shows the pipeline",
        pageIndex: 2,
        rect: { x: 1, y: 2, width: 30, height: 40 },
      },
      focus: { elementId: "fig-1" },
    });
    await settle();

    await submitComposer(wrapper, "Explain this figure", "high");
    await settle();

    const request = startedArgs?.request;
    expect(request).toBeDefined();
    expect(request.conversationId).toBeUndefined();
    expect(request.reasoning).toBe("high");
    expect(request.message).toMatchObject({
      role: "user",
      parts: [{ type: "text", text: "Explain this figure" }],
    });
    expect(request.messages).toHaveLength(1);
    expect(request.messages[0]).toEqual(request.message);
    expect(request.context).toEqual({
      paperId: "paper-1",
      attachmentId: "att-1",
      pageIndex: 2,
      pageSize: { width: 612, height: 792 },
      rotation: 90,
      viewport: { x: 10, y: 20, width: 300, height: 400 },
      selection: {
        quote: "Figure 1 shows the pipeline",
        pageIndex: 2,
        rect: { x: 1, y: 2, width: 30, height: 40 },
      },
      focus: { elementId: "fig-1" },
    });

    expect(wrapper.findAll(".agent-message")).toHaveLength(2);
    expect(wrapper.findAll(".agent-message__text").map((node) => node.text())).toEqual([
      "Explain this figure",
      "The figure shows a pipeline.",
    ]);
    const reasoning = wrapper.find("details.agent-reasoning");
    expect(reasoning.exists()).toBe(true);
    expect(reasoning.attributes("open")).toBeUndefined();
    expect(reasoning.text()).toContain("checking the page");
    expect(wrapper.find(".agent-message__source").text()).toContain("Figure 1");
    expect(wrapper.find(".agent-message__source").text()).toContain("第 3 页");
    expect(wrapper.find(".agent-conversation__busy").exists()).toBe(false);
    expect(wrapper.find(".agent-panel__alert").exists()).toBe(false);
    expect(callsOf("list_agent_conversations").length).toBeGreaterThanOrEqual(2);
  });

  it("dismisses context chips and restores them when page or selection changes", async () => {
    let startedArgs: Record<string, any> | undefined;
    setHandler("start_agent_run", (args) => {
      startedArgs = args;
      const channel = channelOf(args);
      channel.emit({ type: "run-start", runId: "run-ctx", conversationId: "conv-ctx" });
      channel.emit({ type: "finish" });
      return undefined;
    });
    const wrapper = mountPanel({
      attachmentId: "att-1",
      pageSize: { width: 612, height: 792 },
      rotation: 0,
      viewport: { x: 0, y: 0, width: 100, height: 100 },
      selection: { quote: "Old selection", pageIndex: 2 },
      focus: { elementId: "fig-1" },
    });
    await settle();

    await wrapper.findAll(".agent-composer__chip-remove")[1].trigger("click");
    await nextTick();
    await wrapper.findAll(".agent-composer__chip-remove")[0].trigger("click");
    await nextTick();
    expect(wrapper.findAll(".agent-composer__chip")).toHaveLength(0);

    await submitComposer(wrapper, "No context");
    await settle();

    expect(startedArgs?.request.context).toEqual({
      paperId: "paper-1",
      attachmentId: "att-1",
      focus: { elementId: "fig-1" },
    });

    await wrapper.setProps({ pageIndex: 5 });
    await nextTick();
    expect(wrapper.findAll(".agent-composer__chip-label").map((chip) => chip.text())).toEqual([
      "第 6 页",
    ]);

    await wrapper.setProps({
      selection: { quote: "New selection", pageIndex: 5 },
    });
    await nextTick();
    expect(wrapper.findAll(".agent-composer__chip-label").map((chip) => chip.text())).toEqual([
      "第 6 页",
      "选中：New selection",
    ]);
  });

  it("applies tool output side effects and resolves pending highlights", async () => {
    const pendingKeep = deferred<unknown>();
    const resolveCalls: Record<string, any>[] = [];
    setHandler("list_agent_conversations", () => ({
      ok: true,
      conversations: [{ id: "conv-tools", title: "Tools", messageCount: 2 }],
    }));
    setHandler("resolve_agent_annotations", (args) => {
      resolveCalls.push(args);
      return args.action === "keep" ? pendingKeep.promise : { ok: true, annotations: [] };
    });
    setHandler("start_agent_run", (args) => {
      const channel = channelOf(args);
      channel.emit({ type: "run-start", runId: "run-tools", conversationId: "conv-tools" });
      channel.emit({ type: "tool-input-available", toolCallId: "tc-focus", toolName: "focus_pdf", input: { pageIndex: 3 } });
      const focusOutput = {
        type: "tool-output-available" as const,
        toolCallId: "tc-focus",
        toolName: "focus_pdf",
        output: { page: 4, rect: { x: 1, y: 2, width: 30, height: 40 }, zoom: 1.25 },
      };
      channel.emit(focusOutput);
      channel.emit(focusOutput);
      channel.emit({ type: "tool-input-available", toolCallId: "tc-h1", toolName: "highlight_passage", input: { pageIndex: 2 } });
      channel.emit({
        type: "tool-output-available",
        toolCallId: "tc-h1",
        toolName: "highlight_passage",
        output: { annotationId: "ann-1", status: "pending", annotation: { id: "ann-1", status: "pending" } },
      });
      channel.emit({ type: "tool-input-available", toolCallId: "tc-h2", toolName: "highlight_passage", input: { pageIndex: 2 } });
      channel.emit({
        type: "tool-output-available",
        toolCallId: "tc-h2",
        toolName: "highlight_passage",
        output: { annotationId: "ann-2", status: "pending" },
      });
      channel.emit({ type: "finish" });
      return undefined;
    });
    const wrapper = mountPanel();
    await settle();

    await submitComposer(wrapper, "Focus and highlight");
    await settle();

    expect(wrapper.emitted("focus-pdf")).toHaveLength(1);
    expect(wrapper.emitted("focus-pdf")?.[0]?.[0]).toEqual({
      pageIndex: 3,
      rect: { x: 1, y: 2, width: 30, height: 40 },
      zoom: 1.25,
    });
    expect(wrapper.emitted("annotations-changed")).toHaveLength(2);

    const focusTool = wrapper.find(".agent-tool[data-tool-name='focus_pdf']");
    expect(focusTool.find(".agent-tool__body").exists()).toBe(false);
    await focusTool.find(".agent-tool__toggle").trigger("click");
    expect(focusTool.find(".agent-tool__body").text()).toContain("\"page\": 4");

    let highlights = wrapper.findAll(".agent-tool[data-tool-name='highlight_passage']");
    expect(highlights).toHaveLength(2);
    const keepButton = highlights[0].findAll(".agent-tool__action")[0];
    await keepButton.trigger("click");
    await nextTick();
    await keepButton.trigger("click");
    await settle();
    expect(resolveCalls).toHaveLength(1);

    pendingKeep.resolve({ ok: true, annotations: [] });
    await settle();
    expect(resolveCalls[0]).toEqual({
      paperId: "paper-1",
      action: "keep",
      annotationIds: ["ann-1"],
      conversationId: "conv-tools",
    });
    expect(wrapper.emitted("annotations-changed")).toHaveLength(3);
    highlights = wrapper.findAll(".agent-tool[data-tool-name='highlight_passage']");
    expect(highlights[0].find(".agent-tool__actions").exists()).toBe(false);

    await highlights[1].findAll(".agent-tool__action")[1].trigger("click");
    await settle();
    expect(resolveCalls).toHaveLength(2);
    expect(resolveCalls[1]).toEqual({
      paperId: "paper-1",
      action: "discard",
      annotationIds: ["ann-2"],
      conversationId: "conv-tools",
    });
    expect(wrapper.emitted("annotations-changed")).toHaveLength(4);
    highlights = wrapper.findAll(".agent-tool[data-tool-name='highlight_passage']");
    expect(highlights[1].find(".agent-tool__actions").exists()).toBe(false);
  });

  it("captures snapshot requests and submits the captured image", async () => {
    const captureSnapshot = vi.fn(async () => ({
      data: "YWJj",
      mediaType: "image/jpeg",
      width: 320,
      height: 180,
      rect: { x: 10, y: 20, width: 30, height: 40 },
      reason: "figure",
    }));
    setHandler("start_agent_run", (args) => {
      const channel = channelOf(args);
      channel.emit({
        type: "snapshot-request",
        requestId: "snap-1",
        pageIndex: 2,
        rect: { x: 1, y: 2, width: 3, height: 4 },
        reason: "chunk reason",
      });
      channel.emit({ type: "finish" });
      return undefined;
    });
    const wrapper = mountPanel({ captureSnapshot });
    await settle();

    await submitComposer(wrapper, "Look at the figure");
    await vi.waitFor(() => {
      expect(callsOf("submit_agent_snapshot")).toHaveLength(1);
    });

    expect(captureSnapshot).toHaveBeenCalledWith({
      type: "snapshot-request",
      requestId: "snap-1",
      pageIndex: 2,
      rect: { x: 1, y: 2, width: 3, height: 4 },
      reason: "chunk reason",
    });
    expect(callsOf("submit_agent_snapshot")[0].args?.snapshot).toEqual({
      requestId: "snap-1",
      pageIndex: 2,
      mediaType: "image/jpeg",
      data: "YWJj",
      width: 320,
      height: 180,
      rect: { x: 10, y: 20, width: 30, height: 40 },
      reason: "figure",
    });
  });

  it("shows snapshot failures without submitting partial data", async () => {
    const captureSnapshot = vi.fn(async () => {
      throw new Error("render failed");
    });
    setHandler("start_agent_run", (args) => {
      const channel = channelOf(args);
      channel.emit({ type: "snapshot-request", requestId: "snap-2", pageIndex: 1 });
      channel.emit({ type: "finish" });
      return undefined;
    });
    const wrapper = mountPanel({ captureSnapshot });
    await settle();

    await submitComposer(wrapper, "Capture the chart");
    await vi.waitFor(() => {
      expect(wrapper.find(".agent-panel__alert").exists()).toBe(true);
    });

    expect(wrapper.find(".agent-panel__alert").text()).toContain("获取页面快照失败：render failed");
    expect(callsOf("submit_agent_snapshot")).toHaveLength(0);
  });

  it("loads a history conversation and continues it with prior messages", async () => {
    setHandler("list_agent_conversations", () => ({
      ok: true,
      conversations: [
        { id: "conv-1", title: "First", preview: "First preview", messageCount: 2 },
        { id: "conv-2", title: "Second", preview: "Second preview", messageCount: 2 },
      ],
    }));
    setHandler("get_agent_conversation", (args) => ({
      ok: true,
      conversation: {
        meta: { conversationId: args.conversationId, title: args.conversationId === "conv-2" ? "Second" : "First" },
        messages: [
          { id: "u-1", role: "user", parts: [{ type: "text", text: "Explain protein folding" }] },
          { id: "a-1", role: "assistant", parts: [{ type: "text", text: "Second answer" }] },
        ],
      },
    }));
    let startedArgs: Record<string, any> | undefined;
    setHandler("start_agent_run", (args) => {
      startedArgs = args;
      const channel = channelOf(args);
      channel.emit({ type: "run-start", runId: "run-follow", conversationId: "conv-2" });
      channel.emit({ type: "text-start", id: "t-follow" });
      channel.emit({ type: "text-delta", id: "t-follow", delta: "Follow-up answer" });
      channel.emit({ type: "text-end", id: "t-follow" });
      channel.emit({ type: "finish" });
      return undefined;
    });
    const wrapper = mountPanel();
    await settle();

    await wrapper.find(".agent-panel__history-toggle").trigger("click");
    await settle();
    await wrapper.findAll(".agent-history__item")[1].trigger("click");
    await settle();

    expect(callsOf("get_agent_conversation")[0].args).toEqual({ conversationId: "conv-2" });
    expect(wrapper.findAll(".agent-message")).toHaveLength(2);
    expect(wrapper.text()).toContain("Explain protein folding");
    expect(wrapper.text()).toContain("Second answer");

    await submitComposer(wrapper, "Follow up");
    await settle();

    const request = startedArgs?.request;
    expect(request.conversationId).toBe("conv-2");
    expect(request.messages).toHaveLength(3);
    expect(request.messages[0].parts[0].text).toBe("Explain protein folding");
    expect(request.messages[2].parts[0].text).toBe("Follow up");
    expect(wrapper.text()).toContain("Follow-up answer");
  });

  it("keeps a conversation from another paper read-only until a new conversation starts", async () => {
    setHandler("list_agent_conversations", () => ({
      ok: true,
      conversations: [
        { id: "conv-other", paperId: "paper-2", title: "Other paper", messageCount: 2 },
      ],
    }));
    setHandler("get_agent_conversation", () => ({
      ok: true,
      conversation: {
        meta: { conversationId: "conv-other", paperId: "paper-2", title: "Other paper" },
        messages: [
          { id: "u-other", role: "user", parts: [{ type: "text", text: "Other paper question" }] },
          { id: "a-other", role: "assistant", parts: [{ type: "text", text: "Other paper answer" }] },
        ],
      },
    }));
    const wrapper = mountPanel({ paperId: "paper-1" });
    await settle();

    await wrapper.find(".agent-panel__history-toggle").trigger("click");
    await settle();
    await wrapper.find(".agent-history__item").trigger("click");
    await settle();

    expect(wrapper.text()).toContain("Other paper answer");
    expect(wrapper.find(".agent-panel__foreign-note").text()).toContain(
      "该对话属于另一篇论文，请新建对话后继续提问。",
    );
    expect(wrapper.find(".agent-composer__textarea").attributes("disabled")).toBeDefined();
    expect(wrapper.find(".agent-composer__reasoning-select").attributes("disabled")).toBeDefined();
    expect(wrapper.find(".agent-composer__action").attributes("disabled")).toBeDefined();
    expect(callsOf("start_agent_run")).toHaveLength(0);

    await wrapper.find(".agent-panel__foreign-note-action").trigger("click");
    await settle();

    expect(wrapper.find(".agent-panel__foreign-note").exists()).toBe(false);
    expect(wrapper.findAll(".agent-message")).toHaveLength(0);
    expect(wrapper.find(".agent-composer__textarea").attributes("disabled")).toBeUndefined();
    expect(wrapper.find(".agent-composer__action").attributes("disabled")).toBeDefined();
  });

  it("keeps a conversation from another attachment of the same paper read-only", async () => {
    setHandler("list_agent_conversations", () => ({
      ok: true,
      conversations: [
        {
          id: "conv-att-1",
          paperId: "paper-1",
          attachmentId: "att-1",
          title: "First attachment",
          messageCount: 2,
        },
      ],
    }));
    setHandler("get_agent_conversation", () => ({
      ok: true,
      conversation: {
        meta: {
          conversationId: "conv-att-1",
          paperId: "paper-1",
          attachmentId: "att-1",
          title: "First attachment",
        },
        messages: [
          { id: "u-att", role: "user", parts: [{ type: "text", text: "First attachment question" }] },
          { id: "a-att", role: "assistant", parts: [{ type: "text", text: "First attachment answer" }] },
        ],
      },
    }));
    const wrapper = mountPanel({ paperId: "paper-1", attachmentId: "att-2" });
    await settle();

    await wrapper.find(".agent-panel__history-toggle").trigger("click");
    await settle();
    await wrapper.find(".agent-history__item").trigger("click");
    await settle();

    expect(wrapper.text()).toContain("First attachment answer");
    expect(wrapper.find(".agent-panel__foreign-note").text()).toContain(
      "该对话属于当前论文的另一份 PDF，请新建对话后继续提问。",
    );
    expect(wrapper.find(".agent-composer__textarea").attributes("disabled")).toBeDefined();
    expect(wrapper.find(".agent-composer__action").attributes("disabled")).toBeDefined();

    await wrapper.find(".agent-panel__foreign-note-action").trigger("click");
    await settle();

    expect(wrapper.find(".agent-panel__foreign-note").exists()).toBe(false);
    expect(wrapper.find(".agent-composer__textarea").attributes("disabled")).toBeUndefined();
  });

  it("searches conversations through the backend and highlights the matching message", async () => {
    setHandler("list_agent_conversations", () => ({
      ok: true,
      conversations: [
        { id: "conv-1", title: "First", preview: "Unrelated" },
        { id: "conv-2", title: "Second", preview: "Second preview" },
      ],
    }));
    setHandler("search_agent_conversations", () => ({
      ok: true,
      hits: [
        {
          conversationId: "conv-2",
          messageId: "m-2",
          role: "assistant",
          textSnippet: "Protein folding is cooperative.",
          createdAt: "2026-01-02T00:00:00Z",
          rank: 0.4,
        },
      ],
    }));
    setHandler("get_agent_conversation", () => ({
      ok: true,
      conversation: {
        meta: { conversationId: "conv-2", title: "Second" },
        messages: [
          { id: "m-1", role: "user", parts: [{ type: "text", text: "What is folding?" }] },
          { id: "m-2", role: "assistant", parts: [{ type: "text", text: "Protein folding is cooperative." }] },
        ],
      },
    }));
    const wrapper = mountPanel();
    await settle();
    await wrapper.find(".agent-panel__history-toggle").trigger("click");
    await settle();

    vi.useFakeTimers();
    await wrapper.find(".agent-history__search input").setValue("protein");
    expect(callsOf("search_agent_conversations")).toHaveLength(0);

    await vi.advanceTimersByTimeAsync(230);
    await settle();

    expect(callsOf("search_agent_conversations")).toHaveLength(1);
    expect(callsOf("search_agent_conversations")[0].args).toEqual({ query: "protein", limit: 30 });
    const items = wrapper.findAll(".agent-history__item");
    expect(items).toHaveLength(1);
    expect(items[0].text()).toContain("Second");
    expect(items[0].text()).toContain("Protein folding is cooperative.");

    await items[0].trigger("click");
    await settle(4);
    const highlighted = wrapper.find(".agent-message.is-search-highlight");
    expect(highlighted.exists()).toBe(true);
    expect(highlighted.attributes("data-message-id")).toBe("m-2");

    await vi.advanceTimersByTimeAsync(2900);
    expect(wrapper.find(".agent-message.is-search-highlight").exists()).toBe(false);
  });

  it("cancels the active run on stop and ignores late chunks", async () => {
    const startDeferred = deferred<void>();
    let startedChannel: EmittableChannel | undefined;
    setHandler("start_agent_run", (args) => {
      startedChannel = channelOf(args);
      startedChannel.emit({ type: "run-start", runId: "run-stop", conversationId: "conv-stop" });
      startedChannel.emit({ type: "text-start", id: "t-stop" });
      startedChannel.emit({ type: "text-delta", id: "t-stop", delta: "partial answer" });
      return startDeferred.promise;
    });
    const wrapper = mountPanel();
    await settle();

    await submitComposer(wrapper, "Stop this run");
    await settle(1);
    expect(wrapper.find(".agent-composer__action.is-stop").exists()).toBe(true);

    await wrapper.find(".agent-composer__action.is-stop").trigger("click");
    await vi.waitFor(() => {
      expect(callsOf("cancel_agent_run")).toHaveLength(1);
    });
    expect(callsOf("cancel_agent_run")[0].args).toEqual({ runId: "run-stop" });

    startedChannel?.emit({ type: "text-delta", id: "t-stop", delta: " late chunk" });
    expect(wrapper.find(".agent-message.is-assistant .agent-message__text").text()).toBe("partial answer");

    startDeferred.resolve();
    await settle();
    expect(wrapper.find(".agent-composer__action.is-stop").exists()).toBe(false);
    expect(wrapper.find(".agent-message.is-assistant .agent-message__text").text()).toBe("partial answer");
  });

  it("starts a new conversation without reusing the previous conversation id", async () => {
    const startRequests: Record<string, any>[] = [];
    setHandler("start_agent_run", (args) => {
      startRequests.push(args.request);
      const channel = channelOf(args);
      const runId = `run-${startRequests.length}`;
      const conversationId = `conv-${startRequests.length}`;
      channel.emit({ type: "run-start", runId, conversationId });
      channel.emit({ type: "text-start", id: `text-${runId}` });
      channel.emit({ type: "text-delta", id: `text-${runId}`, delta: "Done" });
      channel.emit({ type: "text-end", id: `text-${runId}` });
      channel.emit({ type: "finish" });
      return undefined;
    });
    const wrapper = mountPanel();
    await settle();

    await submitComposer(wrapper, "First question");
    await settle();
    expect(startRequests).toHaveLength(1);
    expect(startRequests[0].conversationId).toBeUndefined();
    expect(wrapper.findAll(".agent-message")).toHaveLength(2);

    await wrapper.find(".agent-panel__new").trigger("click");
    await settle();
    expect(wrapper.find(".agent-conversation__empty").exists()).toBe(true);
    expect(wrapper.findAll(".agent-message")).toHaveLength(0);

    await submitComposer(wrapper, "Second question");
    await settle();
    expect(startRequests).toHaveLength(2);
    expect(startRequests[1].conversationId).toBeUndefined();
    expect(startRequests[1].messages).toHaveLength(1);
    expect(startRequests[1].messages[0].parts[0].text).toBe("Second question");
  });

  it("clears an unpersisted conversation id after an early backend error", async () => {
    const startRequests: Record<string, any>[] = [];
    setHandler("start_agent_run", (args) => {
      startRequests.push(args.request);
      const channel = channelOf(args);
      if (startRequests.length === 1) {
        channel.emit({ type: "run-start", runId: "run-missing", conversationId: "conv-missing" });
        channel.emit({ type: "error", errorText: "No indexed PDF is available", category: "context" });
      } else {
        channel.emit({ type: "run-start", runId: "run-next", conversationId: "conv-next" });
        channel.emit({ type: "finish" });
      }
      return undefined;
    });
    const wrapper = mountPanel();
    await settle();

    await submitComposer(wrapper, "First question");
    await settle(5);
    expect(startRequests[0].conversationId).toBeUndefined();
    expect(callsOf("list_agent_conversations").length).toBeGreaterThanOrEqual(2);

    await submitComposer(wrapper, "Second question");
    await settle(5);
    expect(startRequests[1].conversationId).toBeUndefined();
  });

  it("renders backend error chunks on the assistant message", async () => {
    setHandler("start_agent_run", (args) => {
      const channel = channelOf(args);
      channel.emit({ type: "error", errorText: "PDF index missing", category: "context" });
      return undefined;
    });
    const wrapper = mountPanel();
    await settle();

    await submitComposer(wrapper, "What does this page say?");
    await settle();

    expect(wrapper.find(".agent-message.is-assistant .agent-message__error").text())
      .toBe("PDF index missing");
    expect(wrapper.find(".agent-panel__alert").exists()).toBe(false);
  });

  it("shows and dismisses run failures and conversation load failures", async () => {
    setHandler("start_agent_run", () => {
      throw new Error("backend unavailable");
    });
    setHandler("list_agent_conversations", () => ({
      ok: true,
      conversations: [{ id: "conv-bad", title: "Broken" }],
    }));
    setHandler("get_agent_conversation", () => {
      throw new Error("missing file");
    });
    const wrapper = mountPanel();
    await settle();

    await submitComposer(wrapper, "Hello");
    await settle();
    expect(wrapper.find(".agent-panel__alert").text()).toContain("Agent 运行失败：backend unavailable");

    await wrapper.find(".agent-panel__alert-close").trigger("click");
    expect(wrapper.find(".agent-panel__alert").exists()).toBe(false);

    await wrapper.find(".agent-panel__history-toggle").trigger("click");
    await settle();
    await wrapper.find(".agent-history__item").trigger("click");
    await settle();
    expect(wrapper.find(".agent-panel__alert").text()).toContain("读取历史对话失败：missing file");
  });

  it("disables the composer when paper context is missing", async () => {
    const wrapper = mountPanel({ paperId: "" });
    await settle();

    expect(wrapper.find(".agent-composer__textarea").attributes("disabled")).toBeDefined();
    expect(wrapper.find(".agent-composer__reasoning-select").attributes("disabled")).toBeDefined();
    expect(wrapper.find(".agent-composer__action").attributes("disabled")).toBeDefined();
  });
});
