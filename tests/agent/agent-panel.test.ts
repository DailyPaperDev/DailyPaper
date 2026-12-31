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
  saveDialog: vi.fn(),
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

vi.mock("@tauri-apps/plugin-dialog", () => ({
  save: hoisted.saveDialog,
}));

import AgentPanel from "../../src/components/agent/AgentPanel.vue";
import { i18n } from "../../src/i18n";
import { useConfirmStore } from "../../src/stores/confirm";
import { useContentStore } from "../../src/stores/content";
import { useSettingsStore } from "../../src/stores/settings";
import { useUiStore } from "../../src/stores/ui";
import type { AiProvider } from "../../src/types/api";

interface TestPanelProps {
  paperId: string;
  attachmentId?: string | null;
  pageIndex: number;
  pageSize?: { width: number; height: number } | null;
  rotation?: number;
  viewport?: AgentSnapshotRect | null;
  selection?: { quote?: string; pageIndex?: number; rect?: AgentSnapshotRect } | null;
  focus?: unknown;
  fullscreen?: boolean;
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

function configureProvider(
  models: string[] = ["gpt-4o", "gpt-4o-mini"],
  model: string = models[0],
): void {
  configureProviders([{ id: "provider-1", name: "OpenAI", model, models }], "provider-1");
}

type ProviderOverrides = Partial<AiProvider> & Pick<AiProvider, "id" | "name" | "model">;

function providerFixture(provider: ProviderOverrides): AiProvider {
  return {
    providerType: "openai-compatible",
    baseUrl: "https://api.openai.com/v1",
    models: [provider.model],
    apiKeyHint: "sk-...",
    configured: true,
    isDefault: false,
    ...provider,
  };
}

function providersResponse(
  providers: ProviderOverrides[],
  defaultId: string | null = providers[0]?.id ?? null,
): { ok: true; providers: AiProvider[]; defaultId: string | null; configured: boolean } {
  const fixtures = providers.map((provider) => providerFixture({
    ...provider,
    isDefault: provider.id === defaultId,
  }));
  return {
    ok: true,
    providers: fixtures,
    defaultId,
    configured: fixtures.some((provider) => provider.configured),
  };
}

function configureProviders(
  providers: ProviderOverrides[],
  defaultId: string | null = providers[0]?.id ?? null,
): AiProvider[] {
  const response = providersResponse(providers, defaultId);
  setHandler("get_ai_providers", () => response);
  setHandler("get_ai_features", () => ({
    ok: true,
    features: { translation: true, insights: true, recommendation: true, agentFollowUps: true },
  }));
  return response.providers;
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
    const efforts = ["off", "low", "medium", "high"];
    const index = efforts.indexOf(reasoning);
    if (index < 0) throw new Error(`Unknown reasoning effort: ${reasoning}`);
    await wrapper.find(".agent-composer__model-trigger").trigger("click");
    await wrapper.find('[data-model-root-pane="effort"]').trigger("click");
    await wrapper.findAll(".agent-composer__reasoning-option")[index].trigger("click");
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
  setHandler("list_agent_conversation_user_messages", () => ({ ok: true, messages: [] }));
  setHandler("get_agent_conversation", () => ({
    ok: true,
    conversation: { meta: {}, messages: [] },
  }));
  setHandler("search_agent_conversations", () => ({ ok: true, hits: [] }));
  setHandler("rename_agent_conversation", (args) => ({
    ok: true,
    conversation: {
      meta: { conversationId: args.conversationId, title: args.title },
      messages: [],
    },
  }));
  setHandler("delete_agent_conversation", () => ({ ok: true }));
  setHandler("resolve_agent_annotations", () => ({ ok: true, annotations: [] }));
  setHandler("generate_agent_follow_up_questions", () => ({ ok: true, questions: [] }));
  setHandler("start_agent_run", () => undefined);
  setHandler("cancel_agent_run", () => undefined);
  setHandler("submit_agent_snapshot", () => undefined);
  hoisted.invoke.mockReset();
  hoisted.saveDialog.mockReset();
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
  window.localStorage.removeItem("dailypaper.agentModel");
  window.localStorage.removeItem("dailypaper.agentProviderId");
  i18n.global.locale.value = "zh-CN";
});

describe("AgentPanel", () => {
  it("renders the localized shell, context chips, history drawer and close action", async () => {
    configureProvider();
    setHandler("list_agent_conversations", () => ({
      ok: true,
      conversations: [
        {
          id: "conv-1",
          paperId: "paper-1",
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

    expect(wrapper.find(".agent-panel__title").text()).toBe("新对话");
    expect(wrapper.find(".agent-panel__mark").exists()).toBe(false);
    expect(wrapper.find(".agent-panel__subtitle").exists()).toBe(false);
    expect(wrapper.find(".agent-composer").classes()).toContain("is-hero");
    expect(wrapper.find(".agent-composer__model-trigger").exists()).toBe(true);
    expect(wrapper.findAll(".agent-composer__chip-label").map((chip) => chip.text())).toEqual([
      "第 3 页",
      "选中：Important result",
    ]);
    expect(wrapper.findAll(".agent-composer__chip-remove").map((button) => button.attributes("aria-label"))).toEqual([
      "移除上下文：第 3 页",
      "移除上下文：选中：Important result",
    ]);
    expect(callsOf("list_agent_conversations")).toHaveLength(1);
    expect(callsOf("list_agent_conversations")[0]?.args).toEqual({ paperId: "paper-1" });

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

  it("emits toggle-fullscreen from the header action and reflects fullscreen state", async () => {
    const wrapper = mountPanel();
    await settle();

    const button = wrapper.find(".agent-panel__fullscreen");
    expect(button.attributes("aria-label")).toBe("全屏显示 Agent");
    expect(button.attributes("aria-pressed")).toBe("false");
    await button.trigger("click");
    expect(wrapper.emitted("toggle-fullscreen")).toHaveLength(1);

    await wrapper.setProps({ fullscreen: true });
    expect(wrapper.find(".agent-panel__fullscreen").attributes("aria-label")).toBe("退出全屏");
    expect(wrapper.find(".agent-panel__fullscreen").attributes("aria-pressed")).toBe("true");
  });

  it("uses English labels from vue-i18n", async () => {
    i18n.global.locale.value = "en-US";
    const wrapper = mountPanel({ pageIndex: 0, attachmentId: null, selection: null });
    await settle();

    expect(wrapper.find(".agent-panel__title").text()).toBe("New conversation");
    expect(wrapper.find(".agent-panel__mark").exists()).toBe(false);
    expect(wrapper.find(".agent-panel__subtitle").exists()).toBe(false);
    expect(wrapper.find(".agent-composer__chip-label").text()).toBe("Page 1");
    expect(wrapper.find(".agent-composer__textarea").attributes("placeholder"))
      .toBe("Ask about this page, figure, or paper…");
  });

  it("sends the configured UI language with each agent run", async () => {
    configureProvider(["gpt-4o"]);
    let startedArgs: Record<string, any> | undefined;
    setHandler("start_agent_run", (args) => {
      startedArgs = args;
      const channel = channelOf(args);
      channel.emit({ type: "run-start", runId: "run-lang", conversationId: "conv-lang" });
      channel.emit({ type: "finish" });
      return undefined;
    });
    i18n.global.locale.value = "en-US";
    const wrapper = mountPanel();
    await settle();

    await submitComposer(wrapper, "Summarize the method");
    await settle();

    expect(startedArgs?.request.context).toMatchObject({
      paperId: "paper-1",
      language: "en-US",
    });
  });

  it("sends page and selection context with the serialized conversation and renders streamed output", async () => {
    configureProvider(["gpt-4o"]);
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
    expect(request.model).toBe("gpt-4o");
    expect(request.message).toMatchObject({
      role: "user",
      parts: [{ type: "text", text: "Explain this figure" }],
    });
    expect(request.messages).toHaveLength(1);
    expect(request.messages[0]).toEqual(request.message);
    expect(request.context).toEqual({
      paperId: "paper-1",
      language: "zh-CN",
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
    expect(wrapper.find(".agent-composer").classes()).not.toContain("is-hero");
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
      language: "zh-CN",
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

  it("turns markdown citations and local source cards into PDF focus requests", async () => {
    setHandler("start_agent_run", (args) => {
      const channel = channelOf(args);
      channel.emit({ type: "run-start", runId: "run-cite", conversationId: "conv-cite" });
      channel.emit({ type: "text-start", id: "text-cite" });
      channel.emit({ type: "text-delta", id: "text-cite", delta: "The **key claim** is in [p. 3]." });
      channel.emit({ type: "text-end", id: "text-cite" });
      channel.emit({
        type: "source-document",
        sourceId: "attachment:att-1#p2",
        title: "Figure and passage",
        pageIndex: 2,
        mediaType: "application/pdf",
        rect: { x: 12, y: 24, width: 180, height: 60 },
        quote: "Exact quoted passage",
        kind: "passage",
      });
      channel.emit({
        type: "source-document",
        sourceId: "citation:other#p2",
        title: "Cited paper",
        pageIndex: 2,
        url: "https://example.com/cited.pdf",
        kind: "citation",
      });
      channel.emit({ type: "finish" });
      return undefined;
    });
    const wrapper = mountPanel({ attachmentId: "att-1" });
    await settle();

    await submitComposer(wrapper, "Where is the key claim?");
    await settle();

    await wrapper.find(".agent-markdown__citation").trigger("click");
    expect(wrapper.emitted("focus-pdf")?.at(-1)?.[0]).toEqual({
      pageIndex: 2,
      rect: { x: 12, y: 24, width: 180, height: 60 },
      quote: "Exact quoted passage",
      kind: "passage",
    });

    expect(wrapper.findAll("button.agent-message__source-main")).toHaveLength(1);
    await wrapper.find("button.agent-message__source-main").trigger("click");
    expect(wrapper.emitted("focus-pdf")?.at(-1)?.[0]).toEqual({
      pageIndex: 2,
      rect: { x: 12, y: 24, width: 180, height: 60 },
      quote: "Exact quoted passage",
      kind: "passage",
    });
    expect(wrapper.find(".agent-message__source.is-citation a").attributes("href"))
      .toBe("https://example.com/cited.pdf");
  });

  it("forwards fine-grained figure and passage citation targets to the PDF viewer", async () => {
    setHandler("start_agent_run", (args) => {
      const channel = channelOf(args);
      channel.emit({ type: "run-start", runId: "run-fine", conversationId: "conv-fine" });
      channel.emit({ type: "text-start", id: "text-fine" });
      channel.emit({
        type: "text-delta",
        id: "text-fine",
        delta: 'See [fig. 2, p. 4] and [p. 4: "Exact quote"].',
      });
      channel.emit({ type: "text-end", id: "text-fine" });
      channel.emit({
        type: "source-document",
        sourceId: "attachment:att-1#p3#fig-2",
        title: "Figure 2",
        pageIndex: 3,
        mediaType: "image/png",
        rect: { x: 20, y: 30, width: 200, height: 150 },
        quote: "Figure 2: Overview",
        kind: "figure",
      });
      channel.emit({ type: "finish" });
      return undefined;
    });
    const wrapper = mountPanel({ attachmentId: "att-1" });
    await settle();

    await submitComposer(wrapper, "Where is figure 2?");
    await settle();

    const citations = wrapper.findAll(".agent-markdown__citation");
    expect(citations).toHaveLength(2);

    await citations[0].trigger("click");
    expect(wrapper.emitted("focus-pdf")?.at(-1)?.[0]).toEqual({
      pageIndex: 3,
      rect: { x: 20, y: 30, width: 200, height: 150 },
      quote: "Figure 2: Overview",
      kind: "figure",
      figure: "2",
    });

    await citations[1].trigger("click");
    expect(wrapper.emitted("focus-pdf")?.at(-1)?.[0]).toEqual({
      pageIndex: 3,
      quote: "Exact quote",
      kind: "passage",
    });
  });

  it("forwards multi-target citation links as a single PDF focus request with all locations", async () => {
    setHandler("start_agent_run", (args) => {
      const channel = channelOf(args);
      channel.emit({ type: "run-start", runId: "run-multi", conversationId: "conv-multi" });
      channel.emit({ type: "text-start", id: "text-multi" });
      channel.emit({
        type: "text-delta",
        id: "text-multi",
        delta: 'The [combined claim](dailypaper-cite:p.3:"Passage A"|fig.2,p.4) is supported.',
      });
      channel.emit({ type: "text-end", id: "text-multi" });
      channel.emit({
        type: "source-document",
        sourceId: "attachment:att-1#p2#passage-a",
        title: "Passage A",
        pageIndex: 2,
        mediaType: "application/pdf",
        rect: { x: 12, y: 24, width: 180, height: 36 },
        quote: "Passage A",
        kind: "passage",
      });
      channel.emit({
        type: "source-document",
        sourceId: "attachment:att-1#p3#fig-2",
        title: "Figure 2",
        pageIndex: 3,
        mediaType: "image/png",
        rect: { x: 20, y: 300, width: 200, height: 150 },
        quote: "Figure 2: Overview",
        kind: "figure",
      });
      channel.emit({ type: "finish" });
      return undefined;
    });
    const wrapper = mountPanel({ attachmentId: "att-1" });
    await settle();

    await submitComposer(wrapper, "What supports the combined claim?");
    await settle();

    const citation = wrapper.find(".agent-markdown__citation");
    expect(citation.text()).toBe("combined claim");
    await citation.trigger("click");
    expect(wrapper.emitted("focus-pdf")?.at(-1)?.[0]).toEqual({
      pageIndex: 2,
      rect: { x: 12, y: 24, width: 180, height: 36 },
      quote: "Passage A",
      kind: "passage",
      targets: [
        {
          pageIndex: 2,
          rect: { x: 12, y: 24, width: 180, height: 36 },
          quote: "Passage A",
          kind: "passage",
        },
        {
          pageIndex: 3,
          rect: { x: 20, y: 300, width: 200, height: 150 },
          quote: "Figure 2: Overview",
          kind: "figure",
          figure: "2",
        },
      ],
    });
  });

  it("applies tool output side effects and resolves pending highlights", async () => {
    const pendingKeep = deferred<unknown>();
    const resolveCalls: Record<string, any>[] = [];
    setHandler("list_agent_conversations", () => ({
      ok: true,
      conversations: [{ id: "conv-tools", paperId: "paper-1", title: "Tools", messageCount: 2 }],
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
        output: {
          annotationId: "ann-1",
          status: "pending",
          pageIndex: 2,
          bbox: [10, 20, 110, 50],
          annotation: {
            id: "ann-1",
            status: "pending",
            pageIndex: 2,
            quote: "Important result",
          },
        },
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
    const jumpButton = highlights[0].find(".agent-tool__action-note");
    expect(jumpButton.attributes("aria-label")).toBe("跳转到 PDF 第 3 页的引文");
    await jumpButton.trigger("click");
    expect(wrapper.emitted("focus-pdf")).toHaveLength(2);
    expect(wrapper.emitted("focus-pdf")?.at(-1)?.[0]).toEqual({
      pageIndex: 2,
      rect: { x: 10, y: 20, width: 100, height: 30 },
      quote: "Important result",
      kind: "passage",
    });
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

  it("refreshes annotations after annotation update and delete tools", async () => {
    setHandler("list_agent_conversations", () => ({
      ok: true,
      conversations: [{
        id: "conv-ann-mutation",
        paperId: "paper-1",
        title: "Annotation edits",
        messageCount: 2,
      }],
    }));
    setHandler("start_agent_run", (args) => {
      const channel = channelOf(args);
      channel.emit({
        type: "run-start",
        runId: "run-ann-mutation",
        conversationId: "conv-ann-mutation",
      });
      channel.emit({
        type: "tool-output-available",
        toolCallId: "tc-list",
        toolName: "list_annotations",
        output: { annotations: [{ annotationId: "ann-1" }], count: 1, total: 1 },
      });
      channel.emit({
        type: "tool-output-available",
        toolCallId: "tc-update",
        toolName: "update_annotation",
        output: { status: "updated", annotationId: "ann-1" },
      });
      channel.emit({
        type: "tool-output-available",
        toolCallId: "tc-update",
        toolName: "update_annotation",
        output: { status: "updated", annotationId: "ann-1" },
      });
      channel.emit({
        type: "tool-output-available",
        toolCallId: "tc-delete",
        toolName: "delete_annotation",
        output: { status: "deleted", annotationId: "ann-2" },
      });
      channel.emit({ type: "finish" });
      return undefined;
    });
    const wrapper = mountPanel();
    await settle();

    await submitComposer(wrapper, "Update and delete annotations");
    await settle();

    expect(wrapper.emitted("annotations-changed")).toHaveLength(2);
    expect(wrapper.find(".agent-tool[data-tool-name='list_annotations']").exists()).toBe(true);
    expect(wrapper.find(".agent-tool[data-tool-name='update_annotation']").exists()).toBe(true);
    expect(wrapper.find(".agent-tool[data-tool-name='delete_annotation']").exists()).toBe(true);
  });

  it("forwards focus_pdf quote and figure selectors without geometry", async () => {
    setHandler("start_agent_run", (args) => {
      const channel = channelOf(args);
      channel.emit({ type: "run-start", runId: "run-focus", conversationId: "conv-focus" });
      channel.emit({
        type: "tool-output-available",
        toolCallId: "tc-focus-quote",
        toolName: "focus_pdf",
        output: {
          status: "focused",
          pageIndex: 2,
          pageNumber: 3,
          quote: "Key claim",
          figureNumber: null,
          figureLabel: null,
          zoom: 1.25,
        },
      });
      channel.emit({
        type: "tool-output-available",
        toolCallId: "tc-focus-figure",
        toolName: "focus_pdf",
        output: {
          status: "focused",
          pageIndex: 3,
          pageNumber: 4,
          quote: null,
          figureNumber: "2",
          figureLabel: "Figure 2",
        },
      });
      channel.emit({
        type: "tool-output-available",
        toolCallId: "tc-focus-label",
        toolName: "focus_pdf",
        output: {
          pageIndex: 4,
          figureLabel: "Figure 3A",
        },
      });
      channel.emit({ type: "finish" });
      return undefined;
    });
    const wrapper = mountPanel();
    await settle();

    await submitComposer(wrapper, "Focus the result");
    await settle();

    const focusEvents = wrapper.emitted("focus-pdf") ?? [];
    expect(focusEvents).toHaveLength(3);
    expect(focusEvents[0]?.[0]).toEqual({
      pageIndex: 2,
      quote: "Key claim",
      kind: "passage",
      zoom: 1.25,
    });
    expect(focusEvents[1]?.[0]).toEqual({
      pageIndex: 3,
      figure: "2",
      kind: "figure",
    });
    expect(focusEvents[2]?.[0]).toEqual({
      pageIndex: 4,
      figure: "3A",
      kind: "figure",
    });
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
        { id: "conv-1", paperId: "paper-1", title: "First", preview: "First preview", messageCount: 2 },
        { id: "conv-2", paperId: "paper-1", title: "Second", preview: "Second preview", messageCount: 2 },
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

    expect(callsOf("get_agent_conversation")[0].args).toEqual({
      conversationId: "conv-2",
      limit: 40,
    });
    expect(wrapper.findAll(".agent-message")).toHaveLength(2);
    expect(wrapper.text()).toContain("Explain protein folding");
    expect(wrapper.text()).toContain("Second answer");
    expect(wrapper.find(".agent-panel__title").text()).toBe("Second");

    await submitComposer(wrapper, "Follow up");
    await settle();

    const request = startedArgs?.request;
    expect(request.conversationId).toBe("conv-2");
    expect(request.messages).toHaveLength(3);
    expect(request.messages[0].parts[0].text).toBe("Explain protein folding");
    expect(request.messages[2].parts[0].text).toBe("Follow up");
    expect(wrapper.text()).toContain("Follow-up answer");
  });

  it("loads the latest conversation page first and prepends older pages on demand", async () => {
    setHandler("list_agent_conversations", () => ({
      ok: true,
      conversations: [
        { id: "conv-long", paperId: "paper-1", title: "Long conversation", messageCount: 4 },
      ],
    }));
    setHandler("get_agent_conversation", (args) => {
      if (args.beforeMessageId === "m-3") {
        return {
          ok: true,
          hasMore: false,
          conversation: {
            meta: { conversationId: "conv-long", title: "Long conversation", messageCount: 4 },
            messages: [
              { id: "m-1", role: "user", parts: [{ type: "text", text: "First question" }] },
              { id: "m-2", role: "assistant", parts: [{ type: "text", text: "First answer" }] },
            ],
          },
        };
      }
      return {
        ok: true,
        hasMore: true,
        conversation: {
          meta: { conversationId: "conv-long", title: "Long conversation", messageCount: 4 },
          messages: [
            { id: "m-3", role: "user", parts: [{ type: "text", text: "Latest question" }] },
            { id: "m-4", role: "assistant", parts: [{ type: "text", text: "Latest answer" }] },
          ],
        },
      };
    });
    const wrapper = mountPanel();
    await settle();

    await wrapper.find(".agent-panel__history-toggle").trigger("click");
    await settle();
    await wrapper.find(".agent-history__item").trigger("click");
    await settle();

    expect(callsOf("get_agent_conversation")[0]?.args).toEqual({
      conversationId: "conv-long",
      limit: 40,
    });
    expect(wrapper.findAll(".agent-message__text").map((node) => node.text())).toEqual([
      "Latest question",
      "Latest answer",
    ]);
    const loadOlder = wrapper.find(".agent-conversation__load-older");
    expect(loadOlder.exists()).toBe(true);

    await loadOlder.trigger("click");
    await settle();

    expect(callsOf("get_agent_conversation")[1]?.args).toEqual({
      conversationId: "conv-long",
      beforeMessageId: "m-3",
      limit: 40,
    });
    expect(wrapper.findAll(".agent-message__text").map((node) => node.text())).toEqual([
      "First question",
      "First answer",
      "Latest question",
      "Latest answer",
    ]);
    expect(wrapper.find(".agent-conversation__load-older").exists()).toBe(false);
  });

  it("shows a conversation outline and jumps to an earlier user message across pages", async () => {
    setHandler("list_agent_conversations", () => ({
      ok: true,
      conversations: [
        { id: "conv-long", paperId: "paper-1", title: "Long conversation", messageCount: 4 },
      ],
    }));
    setHandler("get_agent_conversation", (args) => {
      if (args.beforeMessageId === "m-3") {
        return {
          ok: true,
          hasMore: false,
          conversation: {
            meta: { conversationId: "conv-long", title: "Long conversation", messageCount: 4 },
            messages: [
              { id: "m-1", role: "user", parts: [{ type: "text", text: "First question" }] },
              { id: "m-2", role: "assistant", parts: [{ type: "text", text: "First answer" }] },
            ],
          },
        };
      }
      return {
        ok: true,
        hasMore: true,
        conversation: {
          meta: { conversationId: "conv-long", title: "Long conversation", messageCount: 4 },
          messages: [
            { id: "m-3", role: "user", parts: [{ type: "text", text: "Latest question" }] },
            { id: "m-4", role: "assistant", parts: [{ type: "text", text: "Latest answer" }] },
          ],
        },
      };
    });
    setHandler("list_agent_conversation_user_messages", () => ({
      ok: true,
      messages: [
        { id: "m-1", text: "First question" },
        { id: "m-3", text: "Latest question" },
      ],
    }));
    const wrapper = mountPanel();
    await settle();

    await wrapper.find(".agent-panel__history-toggle").trigger("click");
    await settle();
    await wrapper.find(".agent-history__item").trigger("click");
    await settle();
    expect(callsOf("list_agent_conversation_user_messages")).toHaveLength(0);

    await wrapper.find(".agent-panel__outline-toggle").trigger("click");
    await settle();
    expect(callsOf("list_agent_conversation_user_messages")[0]?.args).toEqual({
      conversationId: "conv-long",
    });
    const items = wrapper.findAll(".agent-panel__outline-item");
    expect(items).toHaveLength(2);
    expect(items[0]!.text()).toContain("First question");
    expect(items[1]!.text()).toContain("Latest question");

    await items[0]!.trigger("click");
    await settle(5);

    expect(callsOf("get_agent_conversation")[1]?.args).toEqual({
      conversationId: "conv-long",
      beforeMessageId: "m-3",
      limit: 40,
    });
    expect(wrapper.findAll(".agent-message__text").map((node) => node.text())).toEqual([
      "First question",
      "First answer",
      "Latest question",
      "Latest answer",
    ]);
    expect(wrapper.find(".agent-panel__outline").exists()).toBe(false);
    await vi.waitFor(() => {
      expect(wrapper.find('[data-message-id="m-1"]').classes()).toContain("is-search-highlight");
    });
  });

  it("keeps paging older messages until a searched message is loaded and highlighted", async () => {
    setHandler("list_agent_conversations", () => ({
      ok: true,
      conversations: [
        { id: "conv-search", paperId: "paper-1", title: "Searchable", messageCount: 4 },
      ],
    }));
    setHandler("search_agent_conversations", () => ({
      ok: true,
      hits: [
        {
          conversationId: "conv-search",
          messageId: "m-1",
          role: "user",
          textSnippet: "Oldest matching question",
          createdAt: "2026-01-01T00:00:01Z",
          rank: 0.5,
        },
      ],
    }));
    setHandler("get_agent_conversation", (args) => {
      if (args.beforeMessageId === "m-3") {
        return {
          ok: true,
          hasMore: false,
          conversation: {
            meta: { conversationId: "conv-search", title: "Searchable", messageCount: 4 },
            messages: [
              { id: "m-1", role: "user", parts: [{ type: "text", text: "Oldest matching question" }] },
              { id: "m-2", role: "assistant", parts: [{ type: "text", text: "Oldest answer" }] },
            ],
          },
        };
      }
      return {
        ok: true,
        hasMore: true,
        conversation: {
          meta: { conversationId: "conv-search", title: "Searchable", messageCount: 4 },
          messages: [
            { id: "m-3", role: "user", parts: [{ type: "text", text: "Latest question" }] },
            { id: "m-4", role: "assistant", parts: [{ type: "text", text: "Latest answer" }] },
          ],
        },
      };
    });
    const wrapper = mountPanel();
    await settle();
    await wrapper.find(".agent-panel__history-toggle").trigger("click");
    await settle();

    vi.useFakeTimers();
    await wrapper.find(".agent-history__search input").setValue("oldest");
    await vi.advanceTimersByTimeAsync(230);
    await settle();

    const item = wrapper.find(".agent-history__item");
    expect(item.exists()).toBe(true);
    await item.trigger("click");
    await settle(5);

    expect(callsOf("get_agent_conversation").map((call) => call.args)).toEqual([
      { conversationId: "conv-search", limit: 40 },
      { conversationId: "conv-search", beforeMessageId: "m-3", limit: 40 },
    ]);
    expect(wrapper.findAll(".agent-message__text").map((node) => node.text())).toEqual([
      "Oldest matching question",
      "Oldest answer",
      "Latest question",
      "Latest answer",
    ]);
    expect(wrapper.find(".agent-message.is-search-highlight").attributes("data-message-id"))
      .toBe("m-1");
  });

  it("renames the active conversation from the header and the history panel", async () => {
    setHandler("list_agent_conversations", () => ({
      ok: true,
      conversations: [{ id: "conv-1", paperId: "paper-1", title: "Initial title", messageCount: 2 }],
    }));
    setHandler("get_agent_conversation", () => ({
      ok: true,
      conversation: {
        meta: { conversationId: "conv-1", title: "Initial title", messageCount: 2 },
        messages: [
          { id: "u-1", role: "user", parts: [{ type: "text", text: "Question" }] },
        ],
      },
    }));
    const wrapper = mountPanel();
    await settle();

    await wrapper.find(".agent-panel__history-toggle").trigger("click");
    await settle();
    await wrapper.find(".agent-history__item").trigger("click");
    await settle();
    expect(wrapper.find(".agent-panel__title").text()).toBe("Initial title");

    await wrapper.find(".agent-panel__title-rename").trigger("click");
    const titleInput = wrapper.find(".agent-panel__title-input");
    await titleInput.setValue("Renamed from header");
    await titleInput.trigger("keydown", { key: "Enter" });
    await settle();
    expect(callsOf("rename_agent_conversation")[0].args).toEqual({
      conversationId: "conv-1",
      title: "Renamed from header",
    });
    expect(wrapper.find(".agent-panel__title").text()).toBe("Renamed from header");

    await wrapper.find(".agent-panel__history-toggle").trigger("click");
    await settle();
    const row = wrapper.find(".agent-history__row");
    await row.find(".agent-history__rename-trigger").trigger("click");
    const historyInput = wrapper.find(".agent-history__rename-input");
    await historyInput.setValue("Renamed from history");
    await historyInput.trigger("keydown.enter");
    await settle();
    expect(callsOf("rename_agent_conversation")[1].args).toEqual({
      conversationId: "conv-1",
      title: "Renamed from history",
    });
    expect(wrapper.find(".agent-panel__title").text()).toBe("Renamed from history");
  });

  it("confirms and deletes conversations, resetting the active one", async () => {
    let serverConversations = [
      { id: "conv-1", paperId: "paper-1", title: "First", messageCount: 2 },
      { id: "conv-2", paperId: "paper-1", title: "Second", messageCount: 2 },
    ];
    setHandler("list_agent_conversations", () => ({
      ok: true,
      conversations: serverConversations,
    }));
    setHandler("get_agent_conversation", (args) => ({
      ok: true,
      conversation: {
        meta: {
          conversationId: args.conversationId,
          title: args.conversationId === "conv-1" ? "First" : "Second",
        },
        messages: [
          { id: "u-1", role: "user", parts: [{ type: "text", text: "Question" }] },
        ],
      },
    }));
    setHandler("delete_agent_conversation", (args) => {
      serverConversations = serverConversations.filter(
        (item) => item.id !== args.conversationId,
      );
      return { ok: true };
    });
    const wrapper = mountPanel();
    await settle();
    const confirm = useConfirmStore();

    await wrapper.find(".agent-panel__history-toggle").trigger("click");
    await settle();
    await wrapper.findAll(".agent-history__item")[0].trigger("click");
    await settle();
    expect(wrapper.find(".agent-panel__title").text()).toBe("First");

    await wrapper.find(".agent-panel__history-toggle").trigger("click");
    await settle();
    await wrapper.findAll(".agent-history__delete-trigger")[0].trigger("click");
    expect(confirm.current?.message).toContain("First");
    confirm.cancel();
    await settle();
    expect(callsOf("delete_agent_conversation")).toHaveLength(0);

    await wrapper.findAll(".agent-history__delete-trigger")[0].trigger("click");
    confirm.accept();
    await settle();
    expect(callsOf("delete_agent_conversation")[0]?.args).toEqual({ conversationId: "conv-1" });
    expect(wrapper.find(".agent-panel__title").text()).toBe("新对话");
    expect(wrapper.findAll(".agent-message")).toHaveLength(0);
    expect(wrapper.emitted("annotations-changed")).toHaveLength(1);

    await wrapper.find(".agent-panel__history-toggle").trigger("click");
    await settle();
    const rows = wrapper.findAll(".agent-history__row");
    expect(rows).toHaveLength(1);
    expect(rows[0].text()).toContain("Second");
    await rows[0].find(".agent-history__delete-trigger").trigger("click");
    confirm.accept();
    await settle();
    expect(callsOf("delete_agent_conversation")[1]?.args).toEqual({ conversationId: "conv-2" });
    expect(wrapper.findAll(".agent-history__item")).toHaveLength(0);
  });

  it("shows only the current paper's conversations in the history panel", async () => {
    setHandler("list_agent_conversations", () => ({
      ok: true,
      conversations: [
        { id: "conv-p1", paperId: "paper-1", title: "Paper one notes", messageCount: 2 },
        { id: "conv-p2", paperId: "paper-2", title: "Other paper", messageCount: 2 },
        { id: "conv-legacy", title: "Legacy without paper", messageCount: 1 },
      ],
    }));
    const wrapper = mountPanel({ paperId: "paper-1" });
    await settle();

    await wrapper.find(".agent-panel__history-toggle").trigger("click");
    await settle();

    expect(callsOf("list_agent_conversations")[0]?.args).toEqual({ paperId: "paper-1" });
    const items = wrapper.findAll(".agent-history__item");
    expect(items).toHaveLength(1);
    expect(items[0].text()).toContain("Paper one notes");
    expect(wrapper.find(".agent-history").text()).not.toContain("Other paper");
    expect(wrapper.find(".agent-history").text()).not.toContain("Legacy without paper");
  });

  it("keeps a mismatched-paper conversation read-only if opened", async () => {
    configureProvider();
    setHandler("list_agent_conversations", () => ({
      ok: true,
      conversations: [
        { id: "conv-other", paperId: "paper-1", title: "Other paper", messageCount: 2 },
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
    expect(wrapper.find(".agent-composer__model-trigger").attributes("disabled")).toBeDefined();
    expect(wrapper.find(".agent-composer__action").attributes("disabled")).toBeDefined();
    expect(callsOf("start_agent_run")).toHaveLength(0);

    await wrapper.find(".agent-panel__foreign-note-action").trigger("click");
    await settle();

    expect(wrapper.find(".agent-panel__foreign-note").exists()).toBe(false);
    expect(wrapper.findAll(".agent-message")).toHaveLength(0);
    expect(wrapper.find(".agent-composer__textarea").attributes("disabled")).toBeUndefined();
    expect(wrapper.find(".agent-composer__model-trigger").attributes("disabled")).toBeUndefined();
    expect(wrapper.find(".agent-composer__action").attributes("disabled")).toBeDefined();
  });

  it("continues a conversation from another PDF attachment of the same paper", async () => {
    configureProvider();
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
    let startedArgs: Record<string, any> | undefined;
    setHandler("start_agent_run", (args) => {
      startedArgs = args;
      const channel = channelOf(args);
      channel.emit({ type: "run-start", runId: "run-att", conversationId: "conv-att-1" });
      channel.emit({ type: "text-start", id: "t-att" });
      channel.emit({ type: "text-delta", id: "t-att", delta: "Still the same paper." });
      channel.emit({ type: "text-end", id: "t-att" });
      channel.emit({ type: "finish" });
      return undefined;
    });
    const wrapper = mountPanel({ paperId: "paper-1", attachmentId: "att-2" });
    await settle();

    await wrapper.find(".agent-panel__history-toggle").trigger("click");
    await settle();
    await wrapper.find(".agent-history__item").trigger("click");
    await settle();

    expect(wrapper.text()).toContain("First attachment answer");
    expect(wrapper.find(".agent-panel__foreign-note").exists()).toBe(false);
    expect(wrapper.find(".agent-composer__textarea").attributes("disabled")).toBeUndefined();
    expect(wrapper.find(".agent-composer__model-trigger").attributes("disabled")).toBeUndefined();

    await submitComposer(wrapper, "Follow up on the second PDF");
    await settle();

    expect(startedArgs?.request.conversationId).toBe("conv-att-1");
    expect(startedArgs?.request.context).toMatchObject({
      paperId: "paper-1",
      attachmentId: "att-2",
    });
    expect(wrapper.text()).toContain("Still the same paper.");
  });

  it("searches conversations through the backend and highlights the matching message", async () => {
    setHandler("list_agent_conversations", () => ({
      ok: true,
      conversations: [
        { id: "conv-1", paperId: "paper-1", title: "First", preview: "Unrelated" },
        { id: "conv-2", paperId: "paper-1", title: "Second", preview: "Second preview" },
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
    expect(callsOf("search_agent_conversations")[0].args).toEqual({
      query: "protein",
      paperId: "paper-1",
      limit: 30,
    });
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

  it("coalesces streamed text deltas before updating the rendered message", async () => {
    configureProvider();
    const startDeferred = deferred<void>();
    let runChannel: EmittableChannel | undefined;
    setHandler("start_agent_run", (args) => {
      runChannel = channelOf(args);
      runChannel.emit({ type: "run-start", runId: "run-batch", conversationId: "conv-batch" });
      runChannel.emit({ type: "text-start", id: "t-batch" });
      return startDeferred.promise;
    });
    const wrapper = mountPanel();
    await settle();
    await submitComposer(wrapper, "Stream in batches");
    await settle(1);

    vi.useFakeTimers();
    runChannel?.emit({ type: "text-delta", id: "t-batch", delta: "Hel" });
    runChannel?.emit({ type: "text-delta", id: "t-batch", delta: "lo " });
    runChannel?.emit({ type: "text-delta", id: "t-batch", delta: "world" });
    await nextTick();
    expect(wrapper.find(".agent-message.is-assistant .agent-message__text").text()).toBe("");

    await vi.advanceTimersByTimeAsync(40);
    await nextTick();
    expect(wrapper.find(".agent-message.is-assistant .agent-message__text").text()).toBe("Hello world");

    runChannel?.emit({ type: "text-end", id: "t-batch" });
    runChannel?.emit({ type: "finish", finishReason: "stop" });
    await nextTick();
    expect(wrapper.find(".agent-message.is-assistant .agent-message__text").text()).toBe("Hello world");
    startDeferred.resolve();
    await settle();
  });

  it("streams message deltas without re-rendering the panel shell", async () => {
    configureProvider();
    const startDeferred = deferred<void>();
    let runChannel: EmittableChannel | undefined;
    setHandler("start_agent_run", (args) => {
      runChannel = channelOf(args);
      return startDeferred.promise;
    });
    const wrapper = mountPanel();
    await settle();
    await submitComposer(wrapper, "Stream quietly");
    await settle(1);

    const instance = (wrapper.vm as unknown as {
      $: { render: (...args: unknown[]) => unknown };
    }).$;
    const originalRender = instance.render;
    let panelRenders = 0;
    instance.render = function (this: unknown, ...args: unknown[]) {
      panelRenders += 1;
      return originalRender.apply(this, args);
    };
    try {
      vi.useFakeTimers();
      runChannel?.emit({ type: "run-start", runId: "run-quiet", conversationId: "conv-quiet" });
      runChannel?.emit({ type: "text-start", id: "t-quiet" });
      await nextTick();
      panelRenders = 0;

      runChannel?.emit({ type: "text-delta", id: "t-quiet", delta: "Quiet " });
      runChannel?.emit({ type: "text-delta", id: "t-quiet", delta: "update" });
      await vi.advanceTimersByTimeAsync(40);
      await nextTick();
      await nextTick();

      expect(wrapper.find(".agent-message.is-assistant .agent-message__text").text()).toBe("Quiet update");
      expect(panelRenders).toBe(0);

      await wrapper.setProps({ pageIndex: 3 });
      await nextTick();
      expect(panelRenders).toBeGreaterThan(0);

      runChannel?.emit({ type: "text-end", id: "t-quiet" });
      runChannel?.emit({ type: "finish", finishReason: "stop" });
      await nextTick();
      startDeferred.resolve();
      await settle();
    } finally {
      instance.render = originalRender;
      vi.useRealTimers();
    }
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
      conversations: [{ id: "conv-bad", paperId: "paper-1", title: "Broken" }],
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
    configureProvider();
    const wrapper = mountPanel({ paperId: "" });
    await settle();

    expect(wrapper.find(".agent-composer__textarea").attributes("disabled")).toBeDefined();
    expect(wrapper.find(".agent-composer__model-trigger").attributes("disabled")).toBeDefined();
    expect(wrapper.find(".agent-composer__action").attributes("disabled")).toBeDefined();
  });

  it("switches the active provider model and sends the selected model to the backend", async () => {
    configureProvider();
    let request: Record<string, any> | undefined;
    setHandler("start_agent_run", (args) => {
      request = args.request;
      channelOf(args)?.emit({ type: "finish", finishReason: "stop" });
    });
    const wrapper = mountPanel();
    await settle();

    const trigger = wrapper.find(".agent-composer__model-trigger");
    expect(trigger.exists()).toBe(true);
    await trigger.trigger("click");
    expect(wrapper.find('[data-model-root-pane="model"]').exists()).toBe(true);
    expect(wrapper.find('[data-model-root-pane="effort"]').exists()).toBe(true);
    await wrapper.find('[data-model-root-pane="model"]').trigger("click");
    const options = wrapper.findAll(".agent-composer__model-option");
    expect(options.map((option) => option.text())).toEqual(["gpt-4o", "gpt-4o-mini"]);
    await options[1].trigger("click");
    expect(window.localStorage.getItem("dailypaper.agentModel")).toBe("gpt-4o-mini");
    expect(window.localStorage.getItem("dailypaper.agentProviderId")).toBe("provider-1");

    await submitComposer(wrapper, "Explain the method");
    await settle();
    expect(request?.providerId).toBe("provider-1");
    expect(request?.model).toBe("gpt-4o-mini");
  });

  it("switches across configured providers, persists the choice and sends providerId with the model", async () => {
    configureProviders([
      {
        id: "provider-1",
        name: "OpenAI",
        providerType: "openai-compatible",
        model: "gpt-4o",
        models: ["gpt-4o", "gpt-4o-mini"],
      },
      {
        id: "provider-2",
        name: "Anthropic",
        providerType: "anthropic",
        model: "claude-sonnet",
        models: ["claude-sonnet", "claude-haiku"],
      },
    ], "provider-1");
    const requests: Array<Record<string, any>> = [];
    setHandler("start_agent_run", (args) => {
      requests.push(args.request);
      channelOf(args)?.emit({ type: "finish", finishReason: "stop" });
    });
    const wrapper = mountPanel();
    await settle();
    const providerRequestCount = callsOf("get_ai_providers").length;

    expect(wrapper.find(".agent-composer__model-provider").text()).toBe("OpenAI");
    await wrapper.find(".agent-composer__model-trigger").trigger("click");
    await wrapper.find('[data-model-root-pane="model"]').trigger("click");
    expect(wrapper.findAll(".agent-composer__model-group-label").map((label) => label.text())).toEqual([
      "OpenAI",
      "Anthropic",
    ]);
    const options = wrapper.findAll(".agent-composer__model-option");
    expect(options.map((option) => option.text())).toEqual([
      "gpt-4o",
      "gpt-4o-mini",
      "claude-sonnet",
      "claude-haiku",
    ]);

    await options[2].trigger("click");
    expect(window.localStorage.getItem("dailypaper.agentProviderId")).toBe("provider-2");
    expect(window.localStorage.getItem("dailypaper.agentModel")).toBe("claude-sonnet");
    expect(wrapper.find(".agent-composer__model-provider").text()).toBe("Anthropic");
    expect(wrapper.find(".agent-composer__model-name").text()).toBe("claude-sonnet");
    expect(callsOf("get_ai_providers")).toHaveLength(providerRequestCount);

    await submitComposer(wrapper, "Compare methods");
    await settle();
    expect(requests[0]?.providerId).toBe("provider-2");
    expect(requests[0]?.model).toBe("claude-sonnet");

    await wrapper.find(".agent-composer__model-trigger").trigger("click");
    await wrapper.find('[data-model-root-pane="model"]').trigger("click");
    await wrapper.findAll(".agent-composer__model-option")[1].trigger("click");
    expect(window.localStorage.getItem("dailypaper.agentProviderId")).toBe("provider-1");
    expect(window.localStorage.getItem("dailypaper.agentModel")).toBe("gpt-4o-mini");
    await submitComposer(wrapper, "Second question");
    await settle();

    expect(requests).toHaveLength(2);
    expect(requests[0]?.providerId).toBe("provider-2");
    expect(requests[0]?.model).toBe("claude-sonnet");
    expect(requests[1]?.providerId).toBe("provider-1");
    expect(requests[1]?.model).toBe("gpt-4o-mini");
  });

  it("restores the persisted provider and model selection", async () => {
    configureProviders([
      { id: "provider-1", name: "OpenAI", model: "gpt-4o", models: ["gpt-4o"] },
      { id: "provider-2", name: "Anthropic", model: "claude-sonnet", models: ["claude-sonnet", "claude-haiku"] },
    ], "provider-1");
    window.localStorage.setItem("dailypaper.agentProviderId", "provider-2");
    window.localStorage.setItem("dailypaper.agentModel", "claude-haiku");
    let request: Record<string, any> | undefined;
    setHandler("start_agent_run", (args) => {
      request = args.request;
      channelOf(args)?.emit({ type: "finish", finishReason: "stop" });
    });
    const wrapper = mountPanel();
    await settle();

    expect(wrapper.find(".agent-composer__model-provider").text()).toBe("Anthropic");
    expect(wrapper.find(".agent-composer__model-name").text()).toBe("claude-haiku");
    await submitComposer(wrapper, "Resume this thread");
    await settle();
    expect(request?.providerId).toBe("provider-2");
    expect(request?.model).toBe("claude-haiku");
  });

  it("keeps a legacy persisted model that belongs to another configured provider", async () => {
    configureProviders([
      { id: "provider-1", name: "OpenAI", model: "gpt-4o", models: ["gpt-4o"] },
      { id: "provider-2", name: "Anthropic", model: "claude-sonnet", models: ["claude-sonnet"] },
    ], "provider-1");
    window.localStorage.setItem("dailypaper.agentModel", "claude-sonnet");
    const wrapper = mountPanel();
    await settle();

    expect(wrapper.find(".agent-composer__model-provider").text()).toBe("Anthropic");
    expect(wrapper.find(".agent-composer__model-name").text()).toBe("claude-sonnet");
    expect(window.localStorage.getItem("dailypaper.agentProviderId")).toBe("provider-2");
  });

  it("falls back to the default provider model when the saved provider/model pair is invalid", async () => {
    configureProviders([
      { id: "provider-1", name: "OpenAI", model: "gpt-4o", models: ["gpt-4o", "gpt-4o-mini"] },
      { id: "provider-2", name: "Anthropic", model: "claude-sonnet", models: ["claude-sonnet"] },
    ], "provider-1");
    window.localStorage.setItem("dailypaper.agentProviderId", "provider-2");
    window.localStorage.setItem("dailypaper.agentModel", "gpt-4o-mini");
    let request: Record<string, any> | undefined;
    setHandler("start_agent_run", (args) => {
      request = args.request;
      channelOf(args)?.emit({ type: "finish", finishReason: "stop" });
    });
    const wrapper = mountPanel();
    await settle();

    expect(wrapper.find(".agent-composer__model-provider").text()).toBe("OpenAI");
    expect(wrapper.find(".agent-composer__model-name").text()).toBe("gpt-4o");
    expect(window.localStorage.getItem("dailypaper.agentProviderId")).toBe("provider-1");
    expect(window.localStorage.getItem("dailypaper.agentModel")).toBe("gpt-4o");
    await submitComposer(wrapper, "Continue");
    await settle();
    expect(request?.providerId).toBe("provider-1");
    expect(request?.model).toBe("gpt-4o");
  });

  it("prefers configured providers with models and falls back to the active provider when none are configured", async () => {
    configureProviders([
      { id: "provider-1", name: "OpenAI", model: "gpt-4o", models: ["gpt-4o"], configured: false },
      { id: "provider-2", name: "Anthropic", model: "claude-sonnet", models: ["claude-sonnet"], configured: true },
    ], "provider-1");
    const configuredWrapper = mountPanel();
    await settle();

    expect(configuredWrapper.find(".agent-composer__model-provider").text()).toBe("Anthropic");
    expect(configuredWrapper.find(".agent-composer__model-name").text()).toBe("claude-sonnet");
    await configuredWrapper.find(".agent-composer__model-trigger").trigger("click");
    await configuredWrapper.find('[data-model-root-pane="model"]').trigger("click");
    expect(configuredWrapper.findAll(".agent-composer__model-group-label").map((label) => label.text())).toEqual([
      "Anthropic",
    ]);
    expect(configuredWrapper.findAll(".agent-composer__model-option").map((option) => option.text())).toEqual([
      "claude-sonnet",
    ]);
    configuredWrapper.unmount();
    const configuredIndex = wrappers.indexOf(configuredWrapper);
    if (configuredIndex >= 0) wrappers.splice(configuredIndex, 1);

    configureProviders([
      { id: "provider-1", name: "OpenAI", model: "gpt-4o", models: ["gpt-4o"], configured: false },
    ], "provider-1");
    const fallbackWrapper = mountPanel();
    await settle();
    expect(fallbackWrapper.find(".agent-composer__model-provider").text()).toBe("OpenAI");
    expect(fallbackWrapper.find(".agent-composer__model-name").text()).toBe("gpt-4o");
  });

  it("reflects live settings provider changes and only replaces an invalid selection", async () => {
    const initial = configureProviders([
      { id: "provider-1", name: "OpenAI", model: "gpt-4o", models: ["gpt-4o", "gpt-4o-mini"] },
      { id: "provider-2", name: "Anthropic", model: "claude-sonnet", models: ["claude-sonnet"] },
    ], "provider-1");
    const wrapper = mountPanel();
    await settle();
    const settingsStore = useSettingsStore();

    await wrapper.find(".agent-composer__model-trigger").trigger("click");
    await wrapper.find('[data-model-root-pane="model"]').trigger("click");
    await wrapper.findAll(".agent-composer__model-option")[2].trigger("click");
    expect(wrapper.find(".agent-composer__model-provider").text()).toBe("Anthropic");
    const providerRequestCount = callsOf("get_ai_providers").length;

    settingsStore.providers = [
      { ...initial[0], model: "gpt-4.1", models: ["gpt-4.1"] },
      { ...initial[1], models: ["claude-sonnet", "claude-opus"] },
    ];
    await nextTick();
    await nextTick();
    expect(wrapper.find(".agent-composer__model-provider").text()).toBe("Anthropic");
    expect(wrapper.find(".agent-composer__model-name").text()).toBe("claude-sonnet");
    expect(callsOf("get_ai_providers")).toHaveLength(providerRequestCount);

    settingsStore.providers = [
      { ...initial[0], model: "gpt-4.1", models: ["gpt-4.1"] },
    ];
    await nextTick();
    await nextTick();
    expect(wrapper.find(".agent-composer__model-provider").text()).toBe("OpenAI");
    expect(wrapper.find(".agent-composer__model-name").text()).toBe("gpt-4.1");
    expect(window.localStorage.getItem("dailypaper.agentProviderId")).toBe("provider-1");
    expect(window.localStorage.getItem("dailypaper.agentModel")).toBe("gpt-4.1");
  });

  it("refreshes providers on mount and window focus without duplicate or post-unmount requests", async () => {
    configureProviders([
      { id: "provider-1", name: "OpenAI", model: "gpt-4o", models: ["gpt-4o"] },
    ], "provider-1");
    const response = providersResponse([
      { id: "provider-1", name: "OpenAI", model: "gpt-4o", models: ["gpt-4o"] },
    ], "provider-1");
    const firstResponse = deferred<typeof response>();
    let providerRequestCount = 0;
    setHandler("get_ai_providers", () => {
      providerRequestCount += 1;
      return providerRequestCount === 1 ? firstResponse.promise : response;
    });
    const wrapper = mountPanel();
    await nextTick();
    expect(callsOf("get_ai_providers")).toHaveLength(1);

    window.dispatchEvent(new Event("focus"));
    window.dispatchEvent(new Event("focus"));
    await nextTick();
    expect(callsOf("get_ai_providers")).toHaveLength(1);

    firstResponse.resolve(response);
    await settle();
    window.dispatchEvent(new Event("focus"));
    await settle();
    expect(callsOf("get_ai_providers")).toHaveLength(2);

    wrapper.unmount();
    const wrapperIndex = wrappers.indexOf(wrapper);
    if (wrapperIndex >= 0) wrappers.splice(wrapperIndex, 1);
    window.dispatchEvent(new Event("focus"));
    await settle();
    expect(callsOf("get_ai_providers")).toHaveLength(2);
  });

  it("asks for a save path before writing downloaded SVG and HTML artifacts", async () => {
    configureProvider();
    const svgSource = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><title>Square diagram</title><rect width="10" height="10"/></svg>';
    const htmlSource = '<!DOCTYPE html><html><head><title>Artifact preview</title></head><body><h1>Artifact preview</h1></body></html>';
    setHandler("start_agent_run", (args) => {
      const channel = channelOf(args);
      channel.emit({ type: "run-start", runId: "run-artifact", conversationId: "conv-artifact" });
      channel.emit({ type: "text-start", id: "text-artifact" });
      channel.emit({
        type: "text-delta",
        id: "text-artifact",
        delta: [
          "```svg",
          svgSource,
          "```",
          "",
          "```html",
          htmlSource,
          "```",
        ].join("\n"),
      });
      channel.emit({ type: "text-end", id: "text-artifact" });
      channel.emit({ type: "finish", finishReason: "stop" });
      return undefined;
    });
    hoisted.saveDialog
      .mockResolvedValueOnce("/tmp/Square diagram.svg")
      .mockResolvedValueOnce("/tmp/Artifact preview.html");
    const wrapper = mountPanel();
    await settle();

    await submitComposer(wrapper, "Draw a diagram");
    await settle();

    const ui = useUiStore();
    await wrapper.find(".agent-markdown__svg-block .agent-markdown__block-download").trigger("click");
    await settle();
    expect(hoisted.saveDialog).toHaveBeenNthCalledWith(1, {
      title: "保存 SVG 文件",
      defaultPath: "Square diagram.svg",
      filters: [{ name: "SVG", extensions: ["svg"] }],
    });
    expect(callsOf("save_agent_artifact")[0]?.args).toEqual({
      path: "/tmp/Square diagram.svg",
      content: svgSource,
    });
    expect(ui.toast).toMatchObject({ message: "文件已保存", isError: false, visible: true });

    await wrapper.find(".agent-markdown__html-block .agent-markdown__block-download").trigger("click");
    await settle();
    expect(hoisted.saveDialog).toHaveBeenNthCalledWith(2, {
      title: "保存 HTML 文件",
      defaultPath: "Artifact preview.html",
      filters: [{ name: "HTML", extensions: ["html"] }],
    });
    expect(callsOf("save_agent_artifact")[1]?.args).toEqual({
      path: "/tmp/Artifact preview.html",
      content: htmlSource,
    });
  });

  it("does not write or show success feedback when artifact saving is cancelled", async () => {
    configureProvider();
    const svgSource = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><title>Square diagram</title><rect width="10" height="10"/></svg>';
    setHandler("start_agent_run", (args) => {
      const channel = channelOf(args);
      channel.emit({ type: "run-start", runId: "run-cancel-save", conversationId: "conv-cancel-save" });
      channel.emit({ type: "text-start", id: "text-cancel-save" });
      channel.emit({
        type: "text-delta",
        id: "text-cancel-save",
        delta: ["```svg", svgSource, "```"].join("\n"),
      });
      channel.emit({ type: "text-end", id: "text-cancel-save" });
      channel.emit({ type: "finish", finishReason: "stop" });
      return undefined;
    });
    hoisted.saveDialog.mockResolvedValueOnce(null);
    const wrapper = mountPanel();
    await settle();

    await submitComposer(wrapper, "Draw a diagram");
    await settle();
    const ui = useUiStore();
    await wrapper.find(".agent-markdown__svg-block .agent-markdown__block-download").trigger("click");
    await settle();

    expect(hoisted.saveDialog).toHaveBeenCalledTimes(1);
    expect(callsOf("save_agent_artifact")).toHaveLength(0);
    expect(ui.toast.visible).toBe(false);
  });

  it("renders completed timing and usage telemetry in the message footer", async () => {
    configureProvider();
    setHandler("start_agent_run", (args) => {
      const channel = channelOf(args);
      channel.emit({ type: "run-start", runId: "run-summary", conversationId: "conv-summary" });
      channel.emit({ type: "text-start", id: "text-summary" });
      channel.emit({ type: "text-delta", id: "text-summary", delta: "Done." });
      channel.emit({ type: "text-end", id: "text-summary" });
      channel.emit({
        type: "finish",
        finishReason: "stop",
        model: "gpt-4o",
        stepCount: 3,
        toolCallCount: 2,
        durationMs: 65_000,
        usage: {
          inputTokens: 2000,
          outputTokens: 400,
          reasoningTokens: 80,
          cachedInputTokens: 1500,
          cacheCreationInputTokens: 100,
        },
      });
      return undefined;
    });
    const wrapper = mountPanel();
    await settle();

    await submitComposer(wrapper, "Summarize this run");
    await settle();

    expect(wrapper.find(".agent-message.is-assistant .agent-message__summary").exists()).toBe(false);
    const footer = wrapper.find(".agent-message.is-assistant .agent-message__footer");
    expect(footer.exists()).toBe(true);
    expect(footer.find(".agent-message__duration").text()).toBe("用时 1分5秒");
    const usage = footer.find(".agent-message__usage-trigger");
    expect(usage.text()).toBe("用量 2.4K tok");

    await usage.trigger("click");
    await settle();
    const panel = document.body.querySelector<HTMLElement>(".agent-message__usage-panel");
    expect(panel).not.toBeNull();
    expect(panel?.querySelector(".agent-message__usage-panel-title")?.textContent?.trim())
      .toBe("本轮用量");
    expect(panel?.querySelector(".agent-message__usage-panel-total")?.textContent?.trim())
      .toBe("2,400 tok");
    const rows = new Map(Array.from(panel?.querySelectorAll("dt") ?? []).map((term) => [
      term.textContent?.trim() ?? "",
      term.nextElementSibling?.textContent?.replace(/\s+/g, " ").trim() ?? "",
    ]));
    expect(rows.get("模型")).toBe("gpt-4o");
    expect(rows.get("缓存命中")).toBe("75%");
    expect(rows.get("未缓存输入")).toBe("500 tok");
    expect(rows.get("缓存读取")).toBe("1,500 tok");
    expect(rows.get("缓存写入")).toBe("100 tok");
    expect(rows.get("输出")).toContain("400 tok");
    expect(rows.get("输出")).toContain("其中推理 80 tok");
  });

  it("generates at most three follow-up questions after a successful run and fills the composer on click", async () => {
    configureProvider(["gpt-4o"]);
    setHandler("list_agent_conversations", () => ({
      ok: true,
      conversations: [{
        id: "conv-follow",
        paperId: "paper-1",
        title: "Follow-up",
        messageCount: 2,
      }],
    }));
    setHandler("generate_agent_follow_up_questions", () => ({
      ok: true,
      questions: ["Question one?", "Question two?", "Question three?", "Question four?"],
    }));
    setHandler("start_agent_run", (args) => {
      const channel = channelOf(args);
      channel.emit({ type: "run-start", runId: "run-follow", conversationId: "conv-follow" });
      channel.emit({ type: "text-start", id: "text-follow" });
      channel.emit({ type: "text-delta", id: "text-follow", delta: "Grounded response." });
      channel.emit({ type: "text-end", id: "text-follow" });
      channel.emit({
        type: "finish",
        messageId: "assistant-message-1",
        finishReason: "stop",
      });
      return undefined;
    });
    const wrapper = mountPanel();
    await settle();

    await submitComposer(wrapper, "Explain the result");
    await settle(5);

    expect(callsOf("generate_agent_follow_up_questions")).toHaveLength(1);
    expect(callsOf("generate_agent_follow_up_questions")[0]?.args).toEqual({
      conversationId: "conv-follow",
      messageId: "assistant-message-1",
      providerId: "provider-1",
      model: "gpt-4o",
      language: "zh-CN",
    });
    const questions = wrapper.findAll(".agent-conversation__follow-up");
    expect(questions.map((question) => question.find(".agent-conversation__follow-up-text").text()))
      .toEqual(["Question one?", "Question two?", "Question three?"]);

    const textarea = wrapper.find<HTMLTextAreaElement>(".agent-composer__textarea");
    const focusSpy = vi.spyOn(textarea.element, "focus");
    await questions[0]!.trigger("click");
    await settle(2);

    expect(textarea.element.value).toBe("Question one?");
    expect(focusSpy).toHaveBeenCalledTimes(1);
  });

  it("does not request follow-up questions when the feature is disabled", async () => {
    configureProvider(["gpt-4o"]);
    setHandler("get_ai_features", () => ({
      ok: true,
      features: { translation: true, insights: true, recommendation: true, agentFollowUps: false },
    }));
    setHandler("start_agent_run", (args) => {
      const channel = channelOf(args);
      channel.emit({ type: "run-start", runId: "run-off", conversationId: "conv-off" });
      channel.emit({ type: "text-start", id: "text-off" });
      channel.emit({ type: "text-delta", id: "text-off", delta: "Answer." });
      channel.emit({ type: "text-end", id: "text-off" });
      channel.emit({ type: "finish", messageId: "assistant-off", finishReason: "stop" });
      return undefined;
    });
    const wrapper = mountPanel();
    await settle();
    useContentStore().applyBootstrap({
      aiConfigured: true,
      aiFeatures: { translation: true, insights: true, recommendation: true, agentFollowUps: false },
      summary: { paperCount: 1, favoriteCount: 0, latestRun: null },
      signature: "sig-follow-off",
    });

    await submitComposer(wrapper, "Explain");
    await settle();

    expect(callsOf("generate_agent_follow_up_questions")).toHaveLength(0);
    expect(wrapper.find(".agent-conversation__follow-ups").exists()).toBe(false);
  });

  it("does not request follow-up questions for cancelled or failed runs", async () => {
    configureProvider(["gpt-4o"]);
    setHandler("start_agent_run", (args) => {
      const channel = channelOf(args);
      channel.emit({ type: "run-start", runId: "run-cancelled", conversationId: "conv-cancelled" });
      channel.emit({ type: "finish", messageId: "assistant-cancelled", finishReason: "cancelled" });
      return undefined;
    });
    const cancelled = mountPanel();
    await settle();
    await submitComposer(cancelled, "Cancel this");
    await settle();
    expect(callsOf("generate_agent_follow_up_questions")).toHaveLength(0);

    setHandler("start_agent_run", (args) => {
      const channel = channelOf(args);
      channel.emit({ type: "run-start", runId: "run-failed", conversationId: "conv-failed" });
      channel.emit({ type: "error", errorText: "provider down" });
      return undefined;
    });
    const failed = mountPanel();
    await settle();
    await submitComposer(failed, "Fail this");
    await settle();
    expect(callsOf("generate_agent_follow_up_questions")).toHaveLength(0);
  });

  it("does not regenerate follow-up questions for the same persisted message", async () => {
    configureProvider(["gpt-4o"]);
    let runIndex = 0;
    setHandler("start_agent_run", (args) => {
      const channel = channelOf(args);
      runIndex += 1;
      channel.emit({ type: "run-start", runId: `run-dedupe-${runIndex}`, conversationId: "conv-dedupe" });
      channel.emit({ type: "text-start", id: `text-dedupe-${runIndex}` });
      channel.emit({ type: "text-delta", id: `text-dedupe-${runIndex}`, delta: "Answer." });
      channel.emit({ type: "text-end", id: `text-dedupe-${runIndex}` });
      channel.emit({ type: "finish", messageId: "assistant-duplicate", finishReason: "stop" });
      return undefined;
    });
    const wrapper = mountPanel();
    await settle();

    await submitComposer(wrapper, "First");
    await settle();
    await submitComposer(wrapper, "Second");
    await settle();

    expect(callsOf("generate_agent_follow_up_questions")).toHaveLength(1);
  });

  it("shows persisted follow-up questions when reopening history without regenerating", async () => {
    configureProvider();
    setHandler("list_agent_conversations", () => ({
      ok: true,
      conversations: [{
        id: "conv-history-follow",
        paperId: "paper-1",
        title: "Saved follow-ups",
        messageCount: 2,
      }],
    }));
    setHandler("get_agent_conversation", () => ({
      ok: true,
      conversation: {
        meta: {
          conversationId: "conv-history-follow",
          paperId: "paper-1",
          title: "Saved follow-ups",
          messageCount: 2,
        },
        messages: [
          { id: "u1", role: "user", parts: [{ type: "text", text: "Question" }] },
          {
            id: "a1",
            role: "assistant",
            parts: [{ type: "text", text: "Answer" }],
            metadata: { followUpQuestions: ["Persisted one?", "Persisted two?"] },
          },
        ],
      },
    }));
    const wrapper = mountPanel();
    await settle();

    await wrapper.find(".agent-panel__history-toggle").trigger("click");
    await settle();
    await wrapper.find(".agent-history__item").trigger("click");
    await settle(4);

    expect(wrapper.findAll(".agent-conversation__follow-up-text").map((item) => item.text()))
      .toEqual(["Persisted one?", "Persisted two?"]);
    expect(callsOf("generate_agent_follow_up_questions")).toHaveLength(0);
  });
});
