import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { flushPromises, mount, type VueWrapper } from "@vue/test-utils";
import { createPinia, setActivePinia } from "pinia";
import { nextTick } from "vue";
import type { AgentUIMessage } from "@dailypaper/agent-ui-core";

const hoisted = vi.hoisted(() => ({
  invoke: vi.fn(),
  FakeChannel: class FakeChannel {
    onmessage: (message: unknown) => void;

    constructor(onmessage?: (message: unknown) => void) {
      this.onmessage = onmessage ?? (() => undefined);
    }
  },
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: hoisted.invoke,
  Channel: hoisted.FakeChannel,
}));

import { AgentConversation } from "@dailypaper/agent-ui-vue";
import AgentPanel from "../../src/components/agent/AgentPanel.vue";
import { i18n } from "../../src/i18n";
import { expectDecls } from "../css/helpers";

const FULLSCREEN_COLUMN_KEY = "dailypaper.agentFullscreenColumnWidth";
const PDF_AGENT_WIDTH_KEY = "dailypaper.pdfAgentWidth";
const wrappers: VueWrapper[] = [];
const rootDir = resolve(dirname(fileURLToPath(import.meta.url)), "../..");

function mountConversation(props: {
  messages?: AgentUIMessage[];
  columnWidth?: number | null;
  resizable?: boolean;
} = {}): VueWrapper {
  const wrapper = mount(AgentConversation, {
    props: {
      messages: props.messages ?? [],
      columnWidth: props.columnWidth ?? null,
      resizable: props.resizable ?? false,
      labels: { conversationResize: "Adjust conversation width" },
    },
  }) as VueWrapper;
  wrappers.push(wrapper);
  return wrapper;
}

function mountPanel(fullscreen = true): VueWrapper {
  const pinia = createPinia();
  setActivePinia(pinia);
  const wrapper = mount(AgentPanel, {
    props: { paperId: "paper-1", pageIndex: 2, fullscreen },
    global: { plugins: [pinia, i18n] },
  }) as VueWrapper;
  wrappers.push(wrapper);
  return wrapper;
}

function dispatchPointer(
  target: EventTarget,
  type: string,
  init: { clientX: number; button?: number },
): MouseEvent {
  const event = new MouseEvent(type, {
    bubbles: true,
    cancelable: true,
    clientX: init.clientX,
    button: init.button ?? 0,
  });
  Object.defineProperty(event, "pointerId", { value: 1 });
  target.dispatchEvent(event);
  return event;
}

function flushAnimationFrame(): Promise<void> {
  return new Promise((resolve) => {
    window.requestAnimationFrame(() => resolve());
  });
}

function cssRule(source: string, selector: string): string {
  const start = source.indexOf(`${selector} {`);
  if (start < 0) return "";
  return source.slice(start, source.indexOf("}", start));
}

beforeEach(() => {
  i18n.global.locale.value = "zh-CN";
  window.localStorage.removeItem(FULLSCREEN_COLUMN_KEY);
  window.localStorage.removeItem(PDF_AGENT_WIDTH_KEY);
  window.localStorage.removeItem("dailypaper.agentModel");
  hoisted.invoke.mockReset();
  hoisted.invoke.mockImplementation(async (command: string) => {
    if (command === "list_agent_conversations") return { ok: true, conversations: [] };
    if (command === "search_agent_conversations") return { ok: true, hits: [] };
    return { ok: true };
  });
});

afterEach(() => {
  while (wrappers.length) wrappers.pop()?.unmount();
  window.localStorage.removeItem(FULLSCREEN_COLUMN_KEY);
  window.localStorage.removeItem(PDF_AGENT_WIDTH_KEY);
  window.localStorage.removeItem("dailypaper.agentModel");
  document.documentElement.classList.remove("agent-column-resizing", "pdf-agent-fullscreen");
  i18n.global.locale.value = "zh-CN";
});

describe("AgentConversation fullscreen column resizing", () => {
  it("renders two resizers and commits clamped width changes when a drag ends", async () => {
    const wrapper = mountConversation({ columnWidth: 600, resizable: true });
    const resizers = wrapper.findAll(".agent-conversation__column-resizer");
    expect(resizers).toHaveLength(2);
    expect(resizers.map((item) => item.attributes("data-side"))).toEqual(["left", "right"]);
    for (const resizer of resizers) {
      expect(resizer.attributes("role")).toBe("separator");
      expect(resizer.attributes("aria-orientation")).toBe("vertical");
      expect(resizer.attributes("aria-label")).toBe("Adjust conversation width");
      expect(resizer.attributes("title")).toBe("Adjust conversation width");
      expect(resizer.attributes("aria-valuemin")).toBe("320");
      expect(resizer.attributes("aria-valuemax")).toBe("1200");
      expect(resizer.attributes("aria-valuenow")).toBe("600");
    }
    const rightResizer = resizers[1];
    const leftResizer = resizers[0];

    const scroller = wrapper.find(".agent-conversation__scroller").element as HTMLElement;
    Object.defineProperty(scroller, "clientWidth", { configurable: true, value: 2000 });
    const down = dispatchPointer(rightResizer.element, "pointerdown", { clientX: 500 });
    expect(down.defaultPrevented).toBe(true);
    expect(document.documentElement.classList.contains("agent-column-resizing")).toBe(true);

    dispatchPointer(window, "pointermove", { clientX: 690 });
    expect(wrapper.emitted("column-width-change")).toBeUndefined();
    await flushAnimationFrame();
    expect((wrapper.find(".agent-conversation__column").element as HTMLElement).style.width).toBe("980px");

    dispatchPointer(window, "pointerup", { clientX: 690 });
    expect(wrapper.emitted("column-width-change")?.at(-1)).toEqual([980]);
    expect(document.documentElement.classList.contains("agent-column-resizing")).toBe(false);

    const leftDown = dispatchPointer(leftResizer.element, "pointerdown", { clientX: 500 });
    expect(leftDown.defaultPrevented).toBe(true);
    dispatchPointer(window, "pointermove", { clientX: 400 });
    dispatchPointer(window, "pointermove", { clientX: -5000 });
    dispatchPointer(window, "pointerup", { clientX: -5000 });
    expect(wrapper.emitted("column-width-change")?.at(-1)).toEqual([1200]);

    Object.defineProperty(scroller, "clientWidth", { configurable: true, value: 1000 });
    dispatchPointer(rightResizer.element, "pointerdown", { clientX: 500 });
    dispatchPointer(window, "pointermove", { clientX: 5000 });
    dispatchPointer(window, "pointerup", { clientX: 5000 });
    expect(wrapper.emitted("column-width-change")?.at(-1)).toEqual([824]);

    Object.defineProperty(scroller, "clientWidth", { configurable: true, value: 400 });
    dispatchPointer(leftResizer.element, "pointerdown", { clientX: 500 });
    dispatchPointer(window, "pointermove", { clientX: -5000 });
    dispatchPointer(window, "pointerup", { clientX: -5000 });
    expect(wrapper.emitted("column-width-change")?.at(-1)).toEqual([224]);

    Object.defineProperty(scroller, "clientWidth", { configurable: true, value: 2000 });
    await wrapper.setProps({ columnWidth: 600 });
    const emittedCount = wrapper.emitted("column-width-change")?.length ?? 0;
    dispatchPointer(rightResizer.element, "pointerdown", { clientX: 500 });
    dispatchPointer(window, "pointermove", { clientX: 800 });
    dispatchPointer(window, "pointercancel", { clientX: 800 });
    dispatchPointer(window, "pointermove", { clientX: 900 });
    expect(wrapper.emitted("column-width-change")?.length ?? 0).toBe(emittedCount);
    await nextTick();
    expect((wrapper.find(".agent-conversation__column").element as HTMLElement).style.width).toBe("600px");

    await rightResizer.trigger("dblclick");
    expect(wrapper.emitted("column-width-reset")).toHaveLength(1);
  });

  it("writes drag previews to the DOM without layout reads or reactive width updates", async () => {
    const wrapper = mountConversation({ columnWidth: 600, resizable: true });
    const rightResizer = wrapper.findAll(".agent-conversation__column-resizer")[1];
    const column = wrapper.find(".agent-conversation__column").element as HTMLElement;
    const scroller = wrapper.find(".agent-conversation__scroller").element as HTMLElement;
    Object.defineProperty(scroller, "clientWidth", { configurable: true, value: 2000 });

    const rectSpy = vi.spyOn(HTMLElement.prototype, "getBoundingClientRect");
    const rafSpy = vi.spyOn(window, "requestAnimationFrame");
    dispatchPointer(rightResizer.element, "pointerdown", { clientX: 500 });
    const rectCallsAtStart = rectSpy.mock.calls.length;

    dispatchPointer(window, "pointermove", { clientX: 550 });
    dispatchPointer(window, "pointermove", { clientX: 620 });
    dispatchPointer(window, "pointermove", { clientX: 690 });

    expect(rafSpy).toHaveBeenCalledTimes(1);
    await flushAnimationFrame();
    expect(rectSpy.mock.calls.length).toBe(rectCallsAtStart);
    expect(column.style.width).toBe("980px");
    expect(wrapper.emitted("column-width-change")).toBeUndefined();

    dispatchPointer(window, "pointerup", { clientX: 690 });
    expect(wrapper.emitted("column-width-change")?.at(-1)).toEqual([980]);
    rafSpy.mockRestore();
    rectSpy.mockRestore();
  });

  it("adjusts width with keyboard arrows according to the active handle side", async () => {
    const wrapper = mountConversation({ columnWidth: 600, resizable: true });
    const [leftResizer, rightResizer] = wrapper.findAll(".agent-conversation__column-resizer");

    await leftResizer.trigger("keydown", { key: "ArrowLeft" });
    expect(wrapper.emitted("column-width-change")?.at(-1)).toEqual([640]);
    await leftResizer.trigger("keydown", { key: "ArrowRight" });
    expect(wrapper.emitted("column-width-change")?.at(-1)).toEqual([560]);
    await rightResizer.trigger("keydown", { key: "ArrowRight" });
    expect(wrapper.emitted("column-width-change")?.at(-1)).toEqual([640]);
    await rightResizer.trigger("keydown", { key: "ArrowLeft" });
    expect(wrapper.emitted("column-width-change")?.at(-1)).toEqual([560]);
  });

  it("applies inline fullscreen width only when resizable with a non-null column width", async () => {
    const wrapper = mountConversation({ columnWidth: 920, resizable: true });
    const column = wrapper.find(".agent-conversation__column").element as HTMLElement;
    expect(column.style.width).toBe("920px");
    expect(column.style.maxWidth).toBe("100%");

    await wrapper.setProps({ columnWidth: null });
    expect(column.style.width).toBe("");
    expect(column.style.maxWidth).toBe("");

    await wrapper.setProps({ columnWidth: 920, resizable: false });
    expect(column.style.width).toBe("");
    expect(column.style.maxWidth).toBe("");
  });
});

describe("AgentConversation sticky top spacing", () => {
  it("keeps sticky process headers flush with the agent header", () => {
    const source = readFileSync(
      resolve(rootDir, "packages/agent-ui-vue/src/components/AgentConversation.vue"),
      "utf8",
    );
    const scrollerRule = source.slice(
      source.indexOf(".agent-conversation__scroller {"),
      source.indexOf("}", source.indexOf(".agent-conversation__scroller {")),
    );
    expect(scrollerRule).toContain("padding: 0 16px;");
    expect(scrollerRule).not.toContain("padding: 16px 16px 0;");
    const messagesRule = source.slice(
      source.indexOf(".agent-conversation__messages {"),
      source.indexOf("}", source.indexOf(".agent-conversation__messages {")),
    );
    expect(messagesRule).toContain("padding-top: 16px;");
  });
});

describe("AgentConversation sidebar column width", () => {
  it("fills the non-fullscreen sidebar width and scales user bubbles with the column", () => {
    const conversationSource = readFileSync(
      resolve(rootDir, "packages/agent-ui-vue/src/components/AgentConversation.vue"),
      "utf8",
    );
    const columnRule = cssRule(conversationSource, ".agent-conversation__column");
    expect(columnRule).toContain("width: 100%;");
    expect(columnRule).toContain("max-width: none;");
    expect(columnRule).not.toContain("max-width: 748px;");

    const messageSource = readFileSync(
      resolve(rootDir, "packages/agent-ui-vue/src/components/AgentMessage.vue"),
      "utf8",
    );
    expect(messageSource).toContain(
      "max-width: min(calc(var(--agent-column-width, 100%) * 0.702), 82%);",
    );
  });
});

describe("AgentPanel fullscreen column width persistence", () => {
  it("passes fullscreen width to the conversation and persists updates separately from the sidebar width", async () => {
    const wrapper = mountPanel(true);
    await flushPromises();
    await nextTick();

    const conversation = wrapper.findComponent(AgentConversation);
    expect(conversation.exists()).toBe(true);
    expect(conversation.props("columnWidth")).toBe(748);
    expect(conversation.props("resizable")).toBe(true);

    conversation.vm.$emit("column-width-change", 900);
    await nextTick();
    expect(conversation.props("columnWidth")).toBe(900);
    expect(window.localStorage.getItem(FULLSCREEN_COLUMN_KEY)).toBe("900");
    expect(window.localStorage.getItem(PDF_AGENT_WIDTH_KEY)).toBeNull();

    conversation.vm.$emit("column-width-reset");
    await nextTick();
    expect(conversation.props("columnWidth")).toBe(748);
    expect(window.localStorage.getItem(FULLSCREEN_COLUMN_KEY)).toBe("748");

    conversation.vm.$emit("column-width-change", 640);
    await nextTick();
    await wrapper.setProps({ fullscreen: false });
    await nextTick();
    expect(conversation.props("columnWidth")).toBeNull();
    expect(conversation.props("resizable")).toBe(false);
    expect(window.localStorage.getItem(FULLSCREEN_COLUMN_KEY)).toBe("640");
    expect(window.localStorage.getItem(PDF_AGENT_WIDTH_KEY)).toBeNull();
  });
});

describe("Agent fullscreen PDF toolbar visibility", () => {
  it("hides the main overlay toolbar and standalone PDF titlebar controls", () => {
    expectDecls("html.pdf-agent-fullscreen .pdf-overlay-bar", { display: "none" });
    expectDecls("html.pdf-agent-fullscreen #desktop-titlebar-pdf-tools", { display: "none" });
    expectDecls("html.pdf-agent-fullscreen #desktop-titlebar-pdf-status", { display: "none" });
  });
});
