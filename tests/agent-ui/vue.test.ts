import { afterEach, describe, expect, it, vi } from "vitest";
import { defineComponent, h, nextTick } from "vue";
import { mount, type VueWrapper } from "@vue/test-utils";
import {
  AgentComposer,
  AgentConversation,
  AgentHistoryPanel,
  AgentMessage,
  AgentSidebar,
  AgentToolPart,
  defaultAgentUiLabels,
  formatAgentUiLabel,
  reasoningEffortLabelKey,
  resolveAgentUiLabels,
} from "@dailypaper/agent-ui-vue";
import type { AgentConversationSummary } from "@dailypaper/agent-ui-vue";
import type {
  AgentDynamicToolPart,
  AgentUIMessage,
} from "@dailypaper/agent-ui-core";

const wrappers: VueWrapper[] = [];

function mountTracked(component: Parameters<typeof mount>[0], options: Parameters<typeof mount>[1] = {}): VueWrapper {
  const wrapper = mount(component as never, options as never) as VueWrapper;
  wrappers.push(wrapper);
  return wrapper;
}

afterEach(() => {
  while (wrappers.length) {
    const wrapper = wrappers.pop();
    try {
      wrapper?.unmount();
    } catch {
      void 0;
    }
  }
});

function toolPart(overrides: Partial<AgentDynamicToolPart> = {}): AgentDynamicToolPart {
  return {
    type: "dynamic-tool",
    toolName: "read_page",
    toolCallId: "tc-1",
    state: "output-available",
    input: { pageIndex: 2 },
    output: { text: "page text", elements: [1, 2] },
    ...overrides,
  };
}

function assistantWith(parts: AgentUIMessage["parts"]): AgentUIMessage {
  return { id: "assistant-1", role: "assistant", parts };
}

describe("agent-ui-vue labels", () => {
  it("resolves partial label overrides and preserves defaults", () => {
    const resolved = resolveAgentUiLabels({ emptyTitle: "开始对话", composerSend: "发送" });
    expect(resolved.emptyTitle).toBe("开始对话");
    expect(resolved.composerSend).toBe("发送");
    expect(resolved.emptyDescription).toBe(defaultAgentUiLabels.emptyDescription);
    expect(defaultAgentUiLabels.emptyTitle).toBe("Start a conversation");
  });

  it("formats label templates and maps reasoning effort keys", () => {
    expect(formatAgentUiLabel("Page {page} of {total}", { page: 2, total: 9 })).toBe("Page 2 of 9");
    expect(formatAgentUiLabel("Hello {missing}", {})).toBe("Hello {missing}");
    expect(reasoningEffortLabelKey("off")).toBe("reasoningOff");
    expect(reasoningEffortLabelKey("high")).toBe("reasoningHigh");
  });
});

describe("AgentMessage", () => {
  it("renders text, collapsed reasoning, file previews, sources and tool parts in order", async () => {
    const message = assistantWith([
      { type: "reasoning", text: "Inspect the figure first", state: "done" },
      { type: "text", text: "The figure shows a pipeline." },
      {
        type: "file",
        mediaType: "image/png",
        filename: "figure.png",
        artifactId: "art-1",
        previewUrl: "data:image/png;base64,AAA",
      },
      {
        type: "source-document",
        sourceId: "src-1",
        title: "Source paper",
        mediaType: "application/pdf",
        pageIndex: 1,
        url: "https://example.com/paper.pdf",
      },
      toolPart(),
    ]);

    const wrapper = mountTracked(AgentMessage, {
      props: {
        message,
        labels: { reasoningTitle: "推理过程", sourcePage: "第 {page} 页" },
        toolTitles: { read_page: "读取页面" },
      },
    });

    expect(wrapper.find(".agent-message__role").text()).toBe("Agent");
    expect(wrapper.find(".agent-message__text").text()).toBe("The figure shows a pipeline.");
    const reasoning = wrapper.find("details.agent-reasoning");
    expect(reasoning.exists()).toBe(true);
    expect(reasoning.attributes("open")).toBeUndefined();
    expect(reasoning.find("summary").text()).toBe("推理过程");
    expect(reasoning.find(".agent-reasoning__body").text()).toBe("Inspect the figure first");
    expect(wrapper.find(".agent-message__preview").attributes("src")).toBe("data:image/png;base64,AAA");
    expect(wrapper.find(".agent-message__file").text()).toContain("figure.png");
    expect(wrapper.find(".agent-message__file").text()).toContain("art-1");
    expect(wrapper.find(".agent-message__source a").attributes("href")).toBe("https://example.com/paper.pdf");
    expect(wrapper.find(".agent-message__source").text()).toContain("第 2 页");
    expect(wrapper.find(".agent-tool__title").text()).toBe("读取页面");
    expect(wrapper.find(".agent-tool__status").text()).toBe("Completed");
    expect(wrapper.find(".agent-tool__body").exists()).toBe(false);
  });

  it("renders user messages, streaming reasoning labels and metadata errors", () => {
    const wrapper = mountTracked(AgentMessage, {
      props: {
        message: {
          id: "u1",
          role: "user",
          parts: [{ type: "reasoning", text: "Thinking…", state: "streaming" }],
          metadata: { errorText: "Request failed" },
        },
      },
    });
    expect(wrapper.find(".agent-message").classes()).toContain("is-user");
    expect(wrapper.find(".agent-message__role").text()).toBe("You");
    expect(wrapper.find("summary").text()).toBe("Reasoning…");
    expect(wrapper.find(".agent-message__error").text()).toBe("Request failed");
    expect(wrapper.find(".agent-message__error").attributes("role")).toBe("alert");
  });

  it("forwards approval events from default tool parts", async () => {
    const part = toolPart({ state: "approval-requested", approval: { id: "approval-1" } });
    const wrapper = mountTracked(AgentMessage, { props: { message: assistantWith([part]) } });

    await wrapper.find(".agent-tool__action").trigger("click");
    const emitted = wrapper.emitted("approve");
    expect(emitted).toHaveLength(1);
    expect(emitted?.[0]?.[0]).toMatchObject({
      part,
      toolCallId: "tc-1",
      approvalId: "approval-1",
    });
  });

  it("forwards pending highlight keep and discard events with annotation ids", async () => {
    const part = toolPart({
      toolName: "highlight_passage",
      output: { annotationId: "ann-1", status: "pending" },
    });
    const wrapper = mountTracked(AgentMessage, { props: { message: assistantWith([part]) } });
    const buttons = wrapper.findAll(".agent-tool__action");
    expect(buttons.map((button) => button.text())).toEqual(["Keep", "Discard"]);

    await buttons[0].trigger("click");
    await buttons[1].trigger("click");
    expect(wrapper.emitted("keep")?.[0]?.[0]).toMatchObject({
      toolCallId: "tc-1",
      annotationId: "ann-1",
    });
    expect(wrapper.emitted("discard")?.[0]?.[0]).toMatchObject({
      toolCallId: "tc-1",
      annotationId: "ann-1",
    });
  });

  it("uses a custom renderer registry component and forwards its events", async () => {
    const CustomRenderer = defineComponent({
      props: {
        part: { type: Object, required: true },
        toolTitle: { type: String, default: "" },
      },
      emits: ["approve"],
      setup(props, { emit }) {
        return () => h("button", {
          class: "custom-tool",
          type: "button",
          onClick: () => emit("approve"),
        }, props.toolTitle);
      },
    });
    const wrapper = mountTracked(AgentMessage, {
      props: {
        message: assistantWith([toolPart()]),
        toolRenderers: { read_page: CustomRenderer },
        toolTitles: { read_page: "Custom Read" },
      },
    });

    expect(wrapper.find(".agent-tool").exists()).toBe(false);
    const button = wrapper.find("button.custom-tool");
    expect(button.text()).toBe("Custom Read");
    await button.trigger("click");
    expect(wrapper.emitted("approve")?.[0]?.[0]).toMatchObject({
      toolCallId: "tc-1",
      part: expect.objectContaining({ toolName: "read_page" }),
    });
  });

  it("supports a scoped tool slot", () => {
    const wrapper = mountTracked(AgentMessage, {
      props: { message: assistantWith([toolPart()]) },
      slots: {
        tool: (scope: any) => h(
          "button",
          { class: "slotted-tool", type: "button", onClick: () => scope.approve() },
          scope.part.toolName,
        ),
      },
    });
    expect(wrapper.find(".agent-tool").exists()).toBe(false);
    expect(wrapper.find(".slotted-tool").text()).toBe("read_page");
  });
});

describe("AgentToolPart", () => {
  it("collapses and expands arguments, output and error details", async () => {
    const wrapper = mountTracked(AgentToolPart, { props: { part: toolPart() } });
    expect(wrapper.find(".agent-tool__body").exists()).toBe(false);
    expect(wrapper.find(".agent-tool__toggle").attributes("aria-expanded")).toBe("false");
    expect(wrapper.find(".agent-tool__toggle").attributes("title")).toBe("Show details");

    await wrapper.find(".agent-tool__toggle").trigger("click");
    expect(wrapper.find(".agent-tool__toggle").attributes("aria-expanded")).toBe("true");
    expect(wrapper.find(".agent-tool__toggle").attributes("title")).toBe("Hide details");
    const codeBlocks = wrapper.findAll(".agent-tool__code");
    expect(codeBlocks).toHaveLength(2);
    expect(codeBlocks[0].text()).toContain('"pageIndex": 2');
    expect(codeBlocks[1].text()).toContain('"text": "page text"');

    await wrapper.find(".agent-tool__toggle").trigger("click");
    expect(wrapper.find(".agent-tool__body").exists()).toBe(false);
  });

  it("shows error state details and status labels", async () => {
    const wrapper = mountTracked(AgentToolPart, {
      props: {
        part: toolPart({ state: "output-error", output: undefined, errorText: "Provider failed" }),
      },
    });
    expect(wrapper.find(".agent-tool").classes()).toContain("is-output-error");
    expect(wrapper.find(".agent-tool__status").text()).toBe("Failed");
    await wrapper.find(".agent-tool__toggle").trigger("click");
    expect(wrapper.find(".agent-tool__error").text()).toBe("Provider failed");
    expect(wrapper.find(".agent-tool__error").attributes("role")).toBe("alert");
  });

  it("supports defaultOpen, empty details and custom renderer slots", () => {
    const openWrapper = mountTracked(AgentToolPart, {
      props: { part: toolPart({ input: undefined, output: undefined }), defaultOpen: true },
    });
    expect(openWrapper.find(".agent-tool__body").exists()).toBe(true);
    expect(openWrapper.find(".agent-tool__empty").text()).toBe("No details");
    openWrapper.unmount();

    const slotWrapper = mountTracked(AgentToolPart, {
      props: { part: toolPart() },
      slots: { renderer: '<div class="custom-renderer">Custom</div>' },
    });
    expect(slotWrapper.find(".agent-tool__header").exists()).toBe(false);
    expect(slotWrapper.find(".custom-renderer").text()).toBe("Custom");
  });

  it("emits approval actions and respects disabled", async () => {
    const part = toolPart({ state: "approval-requested", approval: { id: "approval-1" } });
    const wrapper = mountTracked(AgentToolPart, { props: { part, disabled: true } });
    const buttons = wrapper.findAll(".agent-tool__action");
    expect(buttons).toHaveLength(2);
    expect(buttons[0].attributes("disabled")).toBeDefined();
    for (const button of buttons) {
      await button.trigger("click");
    }
    expect(wrapper.emitted("approve")).toBeUndefined();
    expect(wrapper.emitted("reject")).toBeUndefined();

    await wrapper.setProps({ disabled: false });
    const enabled = wrapper.findAll(".agent-tool__action");
    await enabled[0].trigger("click");
    await enabled[1].trigger("click");
    expect(wrapper.emitted("approve")?.[0]?.[0]).toEqual({ part, toolCallId: "tc-1", approvalId: "approval-1" });
    expect(wrapper.emitted("reject")?.[0]?.[0]).toEqual({ part, toolCallId: "tc-1", approvalId: "approval-1" });
  });

  it("shows pending highlight confirmation only while status is pending", async () => {
    const part = toolPart({
      toolName: "highlight_passage",
      output: { annotationId: "ann-1", status: "pending" },
    });
    const wrapper = mountTracked(AgentToolPart, { props: { part } });
    expect(wrapper.find(".agent-tool").classes()).toContain("is-pending-highlight");
    expect(wrapper.find(".agent-tool__action-note").text()).toBe("Pending highlight");
    await wrapper.findAll(".agent-tool__action")[0].trigger("click");
    expect(wrapper.emitted("keep")?.[0]?.[0]).toMatchObject({ annotationId: "ann-1", toolCallId: "tc-1" });

    await wrapper.setProps({ part: { ...part, output: { annotationId: "ann-1", status: "confirmed" } } });
    expect(wrapper.find(".agent-tool__actions").exists()).toBe(false);
  });
});

describe("AgentConversation", () => {
  it("renders empty state, header and composer slots", () => {
    const wrapper = mountTracked(AgentConversation, {
      props: { messages: [], labels: { emptyTitle: "问点什么", emptyDescription: "从当前页开始" } },
      slots: {
        header: '<div class="header-slot">Header</div>',
        composer: '<div class="composer-slot">Composer</div>',
      },
    });
    expect(wrapper.find(".header-slot").text()).toBe("Header");
    expect(wrapper.find(".agent-conversation__empty-title").text()).toBe("问点什么");
    expect(wrapper.find(".agent-conversation__empty-description").text()).toBe("从当前页开始");
    expect(wrapper.find(".composer-slot").text()).toBe("Composer");
  });

  it("renders messages, busy indicator and forwards tool keep events", async () => {
    const highlightPart = toolPart({
      toolName: "highlight_passage",
      output: { annotationId: "ann-9", status: "pending" },
    });
    const messages: AgentUIMessage[] = [
      { id: "u1", role: "user", parts: [{ type: "text", text: "Highlight it" }] },
      assistantWith([{ type: "text", text: "Sure" }, highlightPart]),
    ];
    const onKeep = vi.fn();
    const wrapper = mountTracked(AgentConversation, {
      props: { messages, busy: true, onKeep },
    });

    expect(wrapper.findAll(".agent-message")).toHaveLength(2);
    expect(wrapper.find(".agent-conversation__messages").attributes("aria-busy")).toBe("true");
    expect(wrapper.find(".agent-conversation__busy").text()).toBe("Responding…");
    await wrapper.find(".agent-tool__action").trigger("click");
    expect(onKeep).toHaveBeenCalledWith(expect.objectContaining({ annotationId: "ann-9" }));
  });

  it("auto-scrolls on mount and when messages are appended", async () => {
    const scrollTo = vi.fn();
    const original = HTMLElement.prototype.scrollTo;
    HTMLElement.prototype.scrollTo = scrollTo as unknown as typeof HTMLElement.prototype.scrollTo;
    try {
      const wrapper = mountTracked(AgentConversation, {
        props: {
          messages: [{ id: "u1", role: "user", parts: [{ type: "text", text: "Hello" }] }],
        },
      });
      await nextTick();
      expect(scrollTo).toHaveBeenCalled();
      scrollTo.mockClear();
      await wrapper.setProps({
        messages: [
          { id: "u1", role: "user", parts: [{ type: "text", text: "Hello" }] },
          { id: "a1", role: "assistant", parts: [{ type: "text", text: "Hi" }] },
        ],
      });
      await nextTick();
      await nextTick();
      expect(scrollTo).toHaveBeenCalled();
    } finally {
      HTMLElement.prototype.scrollTo = original;
    }
  });

  it("forwards a custom tool slot when provided", () => {
    const wrapper = mountTracked(AgentConversation, {
      props: { messages: [assistantWith([toolPart()])] },
      slots: {
        tool: (scope: any) => h("div", { class: "conversation-tool-slot" }, scope.part.toolName),
      },
    });
    expect(wrapper.find(".agent-tool").exists()).toBe(false);
    expect(wrapper.find(".conversation-tool-slot").text()).toBe("read_page");
  });
});

describe("AgentComposer", () => {
  it("renders context chips, reasoning selector and send disabled state", () => {
    const wrapper = mountTracked(AgentComposer, {
      props: {
        modelValue: "",
        reasoning: "low",
        contexts: [
          { id: "page", label: "Page 2" },
          { id: "sel", label: "Selection", removable: false },
        ],
        maxRows: 4,
      },
    });
    const select = wrapper.find<HTMLSelectElement>("select.agent-composer__reasoning-select");
    expect(select.element.value).toBe("low");
    expect(select.findAll("option").map((option) => option.text())).toEqual(["Off", "Low", "Medium", "High"]);
    expect(wrapper.find("textarea").attributes("placeholder")).toBe("Ask about this paper…");
    expect(wrapper.find("textarea").attributes("style")).toContain("max-height: 104px");
    expect(wrapper.findAll(".agent-composer__chip-label").map((chip) => chip.text())).toEqual(["Page 2", "Selection"]);
    expect(wrapper.findAll(".agent-composer__chip-remove")).toHaveLength(1);
    expect(wrapper.find(".agent-composer__chip-remove").attributes("aria-label")).toBe("Remove context: Page 2");
    expect(wrapper.find(".agent-composer__action").attributes("disabled")).toBeDefined();
  });

  it("emits input, send, reasoning and context removal events", async () => {
    const wrapper = mountTracked(AgentComposer, {
      props: {
        modelValue: "Hello",
        reasoning: "medium",
        contexts: [{ id: "page", label: "Page 3" }],
      },
    });
    const textarea = wrapper.find("textarea");
    await textarea.setValue("Updated");
    expect(wrapper.emitted("update:modelValue")?.[0]).toEqual(["Updated"]);

    await textarea.trigger("keydown", { key: "Enter" });
    expect(wrapper.emitted("send")?.[0]?.[0]).toEqual({
      text: "Hello",
      reasoning: "medium",
      contexts: [{ id: "page", label: "Page 3" }],
    });

    await wrapper.find("select").setValue("high");
    expect(wrapper.emitted("update:reasoning")?.[0]).toEqual(["high"]);
    await wrapper.find(".agent-composer__chip-remove").trigger("click");
    expect(wrapper.emitted("remove-context")?.[0]).toEqual(["page"]);
  });

  it("handles Shift+Enter, IME composition, empty sends and busy stop", async () => {
    const wrapper = mountTracked(AgentComposer, { props: { modelValue: "Line 1" } });
    const textarea = wrapper.find("textarea");

    await textarea.trigger("keydown", { key: "Enter", shiftKey: true });
    expect(wrapper.emitted("send")).toBeUndefined();

    await textarea.trigger("compositionstart");
    await textarea.trigger("keydown", { key: "Enter" });
    expect(wrapper.emitted("send")).toBeUndefined();
    await textarea.trigger("compositionend");
    await textarea.trigger("keydown", { key: "Enter" });
    expect(wrapper.emitted("send")).toHaveLength(1);

    await wrapper.setProps({ modelValue: "   " });
    await textarea.trigger("keydown", { key: "Enter" });
    expect(wrapper.emitted("send")).toHaveLength(1);

    await wrapper.setProps({ busy: true, modelValue: "Still here" });
    expect(wrapper.find(".agent-composer__action.is-stop").exists()).toBe(true);
    await wrapper.find(".agent-composer__action.is-stop").trigger("click");
    expect(wrapper.emitted("stop")).toHaveLength(1);
  });

  it("respects disabled and custom placeholder overrides", () => {
    const wrapper = mountTracked(AgentComposer, {
      props: { modelValue: "Hi", disabled: true, placeholder: "输入问题", labels: { composerSend: "发出" } },
    });
    expect(wrapper.find("textarea").attributes("disabled")).toBeDefined();
    expect(wrapper.find("textarea").attributes("placeholder")).toBe("输入问题");
    expect(wrapper.find("select").attributes("disabled")).toBeDefined();
    expect(wrapper.find(".agent-composer__action").attributes("aria-label")).toBe("发出");
  });
});

describe("AgentHistoryPanel", () => {
  const conversations: AgentConversationSummary[] = [
    {
      id: "c1",
      title: "Figure 2 discussion",
      preview: "The plot shows an ablation study",
      messageCount: 4,
      updatedAt: "2026-12-26T12:00:00.000Z",
    },
    {
      id: "c2",
      preview: "Cited method overview",
      messageCount: 2,
    },
  ];

  it("lists conversations, marks active and emits selection and new events", async () => {
    const wrapper = mountTracked(AgentHistoryPanel, {
      props: { conversations, activeConversationId: "c1", locale: "en-US" },
    });
    const items = wrapper.findAll(".agent-history__item");
    expect(items).toHaveLength(2);
    expect(items[0].classes()).toContain("is-active");
    expect(items[0].attributes("aria-current")).toBe("page");
    expect(items[0].text()).toContain("Figure 2 discussion");
    expect(items[0].text()).toContain("4 messages");
    expect(items[0].find("time").attributes("datetime")).toBe("2026-12-26T12:00:00.000Z");
    expect(items[1].text()).toContain("Untitled conversation");

    await items[1].trigger("click");
    expect(wrapper.emitted("select")?.[0]).toEqual(["c2"]);
    await wrapper.find(".agent-history__new").trigger("click");
    expect(wrapper.emitted("new")).toHaveLength(1);
  });

  it("search filters locally, emits search events and clears", async () => {
    const wrapper = mountTracked(AgentHistoryPanel, { props: { conversations } });
    const input = wrapper.find("input[type='search']");
    await input.setValue("cited");
    expect(wrapper.emitted("update:searchQuery")?.[0]).toEqual(["cited"]);
    expect(wrapper.emitted("search")?.[0]).toEqual(["cited"]);
    expect(wrapper.findAll(".agent-history__item")).toHaveLength(1);
    expect(wrapper.find(".agent-history__item").text()).toContain("Cited method overview");

    await input.setValue("nothing matches");
    expect(wrapper.find(".agent-history__status").text()).toBe("No matching conversations");

    await wrapper.find(".agent-history__clear").trigger("click");
    expect(wrapper.emitted("search")?.at(-1)).toEqual([""]);
    expect(wrapper.findAll(".agent-history__item")).toHaveLength(2);
    expect(wrapper.find(".agent-history__clear").exists()).toBe(false);
  });

  it("supports external search state, loading and empty states", async () => {
    const wrapper = mountTracked(AgentHistoryPanel, {
      props: { conversations, loading: true, searchQuery: "figure", filterLocally: false },
    });
    expect(wrapper.find<HTMLInputElement>("input[type='search']").element.value).toBe("figure");
    expect(wrapper.find(".agent-history__status").text()).toBe("Loading conversations…");

    await wrapper.setProps({ loading: false });
    expect(wrapper.findAll(".agent-history__item")).toHaveLength(2);

    await wrapper.setProps({ conversations: [], searchQuery: "" });
    expect(wrapper.find(".agent-history__status").text()).toBe("No conversations yet");
    await wrapper.setProps({ searchQuery: "none" });
    expect(wrapper.find(".agent-history__status").text()).toBe("No matching conversations");
  });
});

describe("AgentSidebar", () => {
  it("renders slots, width, resizer ARIA and collapses", async () => {
    const wrapper = mountTracked(AgentSidebar, {
      props: { width: 420, minWidth: 300, maxWidth: 640 },
      slots: {
        header: '<div class="sidebar-header">Header</div>',
        default: '<div class="sidebar-body">Body</div>',
        footer: '<div class="sidebar-footer">Footer</div>',
      },
    });
    expect(wrapper.attributes("style")).toContain("width: 420px");
    expect(wrapper.attributes("aria-label")).toBe("Agent");
    expect(wrapper.find(".sidebar-header").text()).toBe("Header");
    expect(wrapper.find(".sidebar-body").text()).toBe("Body");
    expect(wrapper.find(".sidebar-footer").text()).toBe("Footer");
    const resizer = wrapper.find(".agent-sidebar__resizer");
    expect(resizer.attributes("role")).toBe("separator");
    expect(resizer.attributes("aria-orientation")).toBe("vertical");
    expect(resizer.attributes("aria-valuemin")).toBe("300");
    expect(resizer.attributes("aria-valuemax")).toBe("640");
    expect(resizer.attributes("aria-valuenow")).toBe("420");

    await wrapper.find(".agent-sidebar__collapse").trigger("click");
    expect(wrapper.emitted("update:collapsed")?.[0]).toEqual([true]);
    expect(wrapper.emitted("toggle-collapse")?.[0]).toEqual([true]);
  });

  it("renders a collapsed rail that expands again", async () => {
    const wrapper = mountTracked(AgentSidebar, { props: { collapsed: true } });
    expect(wrapper.classes()).toContain("is-collapsed");
    expect(wrapper.find(".agent-sidebar__resizer").exists()).toBe(false);
    const button = wrapper.find(".agent-sidebar__rail-button");
    expect(button.attributes("aria-label")).toBe("Expand agent panel");
    await button.trigger("click");
    expect(wrapper.emitted("update:collapsed")?.[0]).toEqual([false]);
    expect(wrapper.emitted("toggle-collapse")?.[0]).toEqual([false]);
  });

  it("clamps widths, supports overlay/side classes and hides resizer when disabled", async () => {
    const wrapper = mountTracked(AgentSidebar, {
      props: { width: 900, minWidth: 300, maxWidth: 640, overlay: true, side: "left" },
    });
    expect(wrapper.classes()).toContain("is-overlay");
    expect(wrapper.classes()).toContain("is-left");
    expect(wrapper.attributes("style")).toContain("width: 640px");
    await wrapper.setProps({ width: 100 });
    expect(wrapper.attributes("style")).toContain("width: 300px");
    await wrapper.setProps({ resizable: false });
    expect(wrapper.find(".agent-sidebar__resizer").exists()).toBe(false);
  });

  it("resizes with keyboard and emits width updates", async () => {
    const wrapper = mountTracked(AgentSidebar, {
      props: { width: 380, minWidth: 300, maxWidth: 640, side: "right", step: 16 },
    });
    const resizer = wrapper.find(".agent-sidebar__resizer");
    await resizer.trigger("keydown", { key: "ArrowLeft" });
    expect(wrapper.emitted("update:width")?.[0]).toEqual([396]);
    expect(wrapper.emitted("width-change")?.[0]).toEqual([396]);
    expect(wrapper.attributes("style")).toContain("width: 396px");
    await resizer.trigger("keydown", { key: "Home" });
    expect(wrapper.attributes("style")).toContain("width: 300px");
    await resizer.trigger("keydown", { key: "End" });
    expect(wrapper.attributes("style")).toContain("width: 640px");
  });

  it("resizes by pointer drag and stops listening after pointerup", async () => {
    const wrapper = mountTracked(AgentSidebar, {
      props: { width: 380, minWidth: 300, maxWidth: 640, side: "right" },
    });
    const resizer = wrapper.find(".agent-sidebar__resizer").element;
    resizer.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, cancelable: true, clientX: 500, button: 0 }));
    await nextTick();
    expect(wrapper.classes()).toContain("is-resizing");
    window.dispatchEvent(new MouseEvent("pointermove", { clientX: 450 }));
    await nextTick();
    expect(wrapper.emitted("width-change")?.[0]).toEqual([430]);
    expect(wrapper.attributes("style")).toContain("width: 430px");

    window.dispatchEvent(new MouseEvent("pointerup", { clientX: 450 }));
    await nextTick();
    expect(wrapper.classes()).not.toContain("is-resizing");
    const count = wrapper.emitted("width-change")?.length ?? 0;
    window.dispatchEvent(new MouseEvent("pointermove", { clientX: 100 }));
    await nextTick();
    expect(wrapper.emitted("width-change")?.length ?? 0).toBe(count);
  });
});
