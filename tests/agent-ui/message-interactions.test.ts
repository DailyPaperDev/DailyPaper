import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, describe, expect, it, vi } from "vitest";
import { nextTick } from "vue";
import { mount, type VueWrapper } from "@vue/test-utils";
import {
  AgentMarkdown,
  AgentMessage,
} from "@dailypaper/agent-ui-vue";
import type {
  AgentDynamicToolPart,
  AgentUIMessage,
} from "@dailypaper/agent-ui-core";

const wrappers: VueWrapper[] = [];
const cleanups: Array<() => void> = [];
const rootDir = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const originalClipboardDescriptor = Object.getOwnPropertyDescriptor(navigator, "clipboard");

function mountTracked(component: Parameters<typeof mount>[0], options: Parameters<typeof mount>[1] = {}): VueWrapper {
  const wrapper = mount(component as never, options as never) as VueWrapper;
  wrappers.push(wrapper);
  return wrapper;
}

function stubClipboard(writeText: (text: string) => Promise<void>): ReturnType<typeof vi.fn> {
  const mock = vi.fn(writeText);
  Object.defineProperty(navigator, "clipboard", {
    configurable: true,
    value: { writeText: mock },
  });
  return mock;
}

function stubLegacyCopyResult(result: boolean): ReturnType<typeof vi.fn> {
  const original = Object.getOwnPropertyDescriptor(document, "execCommand");
  const mock = vi.fn(() => result);
  Object.defineProperty(document, "execCommand", {
    configurable: true,
    value: mock,
  });
  cleanups.push(() => {
    if (original) Object.defineProperty(document, "execCommand", original);
    else delete (document as unknown as Record<string, unknown>).execCommand;
  });
  return mock;
}

async function flushAsync(): Promise<void> {
  await Promise.resolve();
  await Promise.resolve();
  await Promise.resolve();
  await nextTick();
  await nextTick();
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
  while (cleanups.length) {
    try {
      cleanups.pop()?.();
    } catch {
      void 0;
    }
  }
  vi.useRealTimers();
  vi.restoreAllMocks();
  if (originalClipboardDescriptor) {
    Object.defineProperty(navigator, "clipboard", originalClipboardDescriptor);
  } else {
    delete (navigator as unknown as Record<string, unknown>).clipboard;
  }
  document.body.innerHTML = "";
});

function assistantWith(parts: AgentUIMessage["parts"]): AgentUIMessage {
  return { id: "assistant-1", role: "assistant", parts };
}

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

function imageMessage(alt = "figure.png"): AgentUIMessage {
  return assistantWith([{
    type: "file",
    mediaType: "image/png",
    filename: alt,
    artifactId: "art-1",
    previewUrl: "data:image/png;base64,AAA",
  }]);
}

async function openImageLightbox(wrapper: VueWrapper): Promise<HTMLElement> {
  await wrapper.find(".agent-message__preview-button").trigger("click");
  await nextTick();
  const lightbox = document.body.querySelector<HTMLElement>(".agent-image-lightbox");
  expect(lightbox).not.toBeNull();
  return lightbox!;
}

function zoomPercent(lightbox: HTMLElement): string {
  return lightbox.querySelector(".agent-image-lightbox__zoom-value")?.textContent?.trim() ?? "";
}

function componentRule(source: string, selector: string): string {
  const start = source.indexOf(`${selector} {`);
  expect(start).toBeGreaterThanOrEqual(0);
  const end = source.indexOf("}", start);
  expect(end).toBeGreaterThan(start);
  return source.slice(start, end);
}

function lightboxWheel(init: { deltaY: number; ctrlKey?: boolean; metaKey?: boolean }): WheelEvent {
  const event = new WheelEvent("wheel", {
    deltaY: init.deltaY,
    bubbles: true,
    cancelable: true,
  });
  if (init.ctrlKey) Object.defineProperty(event, "ctrlKey", { configurable: true, value: true });
  if (init.metaKey) Object.defineProperty(event, "metaKey", { configurable: true, value: true });
  return event;
}

describe("AgentMessage image lightbox interactions", () => {
  it("zooms with controls and keyboard shortcuts while blocking document handlers", async () => {
    const documentKeydown = vi.fn();
    document.addEventListener("keydown", documentKeydown);
    try {
      const wrapper = mountTracked(AgentMessage, { props: { message: imageMessage() } });
      const lightbox = await openImageLightbox(wrapper);

      expect(zoomPercent(lightbox)).toBe("100%");
      expect(lightbox.querySelector(".agent-image-lightbox__zoom-button[aria-label='Zoom out']")?.getAttribute("title")).toBe("Zoom out");
      expect(lightbox.querySelector(".agent-image-lightbox__zoom-value")?.getAttribute("aria-label")).toBe("Reset zoom");
      expect(lightbox.querySelector(".agent-image-lightbox__zoom-value")?.getAttribute("title")).toBe("Reset zoom");
      expect(lightbox.querySelector(".agent-image-lightbox__zoom-button[aria-label='Zoom in']")?.getAttribute("title")).toBe("Zoom in");

      lightbox.querySelector<HTMLButtonElement>("[aria-label='Zoom in']")!.click();
      await nextTick();
      expect(zoomPercent(lightbox)).toBe("110%");
      lightbox.querySelector<HTMLButtonElement>("[aria-label='Zoom out']")!.click();
      await nextTick();
      expect(zoomPercent(lightbox)).toBe("100%");
      lightbox.querySelector<HTMLButtonElement>("[aria-label='Zoom in']")!.click();
      lightbox.querySelector<HTMLButtonElement>("[aria-label='Zoom in']")!.click();
      await nextTick();
      expect(zoomPercent(lightbox)).toBe("120%");
      lightbox.querySelector<HTMLButtonElement>(".agent-image-lightbox__zoom-value")!.click();
      await nextTick();
      expect(zoomPercent(lightbox)).toBe("100%");

      const dispatchKey = (key: string): KeyboardEvent => {
        const event = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true });
        document.body.dispatchEvent(event);
        return event;
      };

      let event = dispatchKey("+");
      await nextTick();
      expect(zoomPercent(lightbox)).toBe("110%");
      expect(event.defaultPrevented).toBe(true);
      expect(documentKeydown).not.toHaveBeenCalled();

      event = dispatchKey("=");
      await nextTick();
      expect(zoomPercent(lightbox)).toBe("120%");
      expect(event.defaultPrevented).toBe(true);
      expect(documentKeydown).not.toHaveBeenCalled();

      event = dispatchKey("-");
      await nextTick();
      expect(zoomPercent(lightbox)).toBe("110%");
      expect(event.defaultPrevented).toBe(true);

      event = dispatchKey("_");
      await nextTick();
      expect(zoomPercent(lightbox)).toBe("100%");
      expect(event.defaultPrevented).toBe(true);

      event = dispatchKey("+");
      await nextTick();
      expect(zoomPercent(lightbox)).toBe("110%");
      event = dispatchKey("0");
      await nextTick();
      expect(zoomPercent(lightbox)).toBe("100%");
      expect(event.defaultPrevented).toBe(true);

      for (const key of ["PageUp", "PageDown", "ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "F11"]) {
        event = dispatchKey(key);
        expect(event.defaultPrevented).toBe(true);
      }
      expect(documentKeydown).not.toHaveBeenCalled();

      event = dispatchKey("Escape");
      expect(event.defaultPrevented).toBe(true);
      expect(documentKeydown).not.toHaveBeenCalled();
      await nextTick();
      await nextTick();
      expect(document.body.querySelector(".agent-image-lightbox")).toBeNull();

      const afterClose = dispatchKey("=");
      expect(afterClose.defaultPrevented).toBe(false);
      expect(documentKeydown).toHaveBeenCalledTimes(1);

      const reopened = await openImageLightbox(wrapper);
      expect(zoomPercent(reopened)).toBe("100%");
    } finally {
      document.removeEventListener("keydown", documentKeydown);
    }
  });

  it("zooms with Ctrl/Cmd + wheel and leaves plain wheel unscaled", async () => {
    const wrapper = mountTracked(AgentMessage, { props: { message: imageMessage() } });
    const lightbox = await openImageLightbox(wrapper);
    const image = lightbox.querySelector<HTMLImageElement>(".agent-image-lightbox__image")!;
    const bubbleWheel = vi.fn();
    document.body.addEventListener("wheel", bubbleWheel);
    try {
      const plain = lightboxWheel({ deltaY: -100 });
      image.dispatchEvent(plain);
      await nextTick();
      expect(zoomPercent(lightbox)).toBe("100%");
      expect(plain.defaultPrevented).toBe(false);
      expect(bubbleWheel).not.toHaveBeenCalled();

      const ctrl = lightboxWheel({ deltaY: -100, ctrlKey: true });
      image.dispatchEvent(ctrl);
      await nextTick();
      expect(zoomPercent(lightbox)).toBe("110%");
      expect(ctrl.defaultPrevented).toBe(true);
      expect(bubbleWheel).not.toHaveBeenCalled();

      const meta = lightboxWheel({ deltaY: 100, metaKey: true });
      image.dispatchEvent(meta);
      await nextTick();
      expect(zoomPercent(lightbox)).toBe("100%");
      expect(meta.defaultPrevented).toBe(true);
      expect(bubbleWheel).not.toHaveBeenCalled();
    } finally {
      document.body.removeEventListener("wheel", bubbleWheel);
    }
  });

  it("fits the loaded image inside the stage and scales explicit dimensions", async () => {
    const wrapper = mountTracked(AgentMessage, { props: { message: imageMessage() } });
    const lightbox = await openImageLightbox(wrapper);
    const stage = lightbox.querySelector<HTMLElement>(".agent-image-lightbox__stage")!;
    const image = lightbox.querySelector<HTMLImageElement>(".agent-image-lightbox__image")!;
    Object.defineProperty(stage, "clientWidth", { configurable: true, value: 1000 });
    Object.defineProperty(stage, "clientHeight", { configurable: true, value: 600 });
    Object.defineProperties(image, {
      complete: { configurable: true, value: true },
      naturalWidth: { configurable: true, value: 2000 },
      naturalHeight: { configurable: true, value: 1000 },
    });
    window.dispatchEvent(new Event("resize"));
    image.dispatchEvent(new Event("load"));
    await nextTick();
    await nextTick();

    expect(image.style.width).toBe("976px");
    expect(image.style.height).toBe("488px");
    expect(image.style.maxWidth).toBe("none");
    expect(image.style.maxHeight).toBe("none");

    lightbox.querySelector<HTMLButtonElement>("[aria-label='Zoom in']")!.click();
    await nextTick();
    expect(image.style.width).toBe("1074px");
    expect(image.style.height).toBe("537px");
    expect(zoomPercent(lightbox)).toBe("110%");
  });

  it("pans a zoomed image by dragging while keeping the pan within scroll bounds", async () => {
    const wrapper = mountTracked(AgentMessage, { props: { message: imageMessage() } });
    const lightbox = await openImageLightbox(wrapper);
    const stage = lightbox.querySelector<HTMLElement>(".agent-image-lightbox__stage")!;
    const image = lightbox.querySelector<HTMLImageElement>(".agent-image-lightbox__image")!;
    Object.defineProperties(stage, {
      clientWidth: { configurable: true, value: 600 },
      clientHeight: { configurable: true, value: 400 },
      scrollWidth: { configurable: true, value: 1200 },
      scrollHeight: { configurable: true, value: 800 },
    });
    stage.scrollLeft = 100;
    stage.scrollTop = 50;
    window.dispatchEvent(new Event("resize"));
    await nextTick();
    expect(image.getAttribute("data-pan")).toBe("available");

    const dispatchPointer = (
      target: EventTarget,
      type: string,
      clientX: number,
      clientY: number,
    ): MouseEvent => {
      const event = new MouseEvent(type, {
        bubbles: true,
        cancelable: true,
        clientX,
        clientY,
        button: 0,
      });
      Object.defineProperty(event, "pointerId", { configurable: true, value: 7 });
      target.dispatchEvent(event);
      return event;
    };

    const down = dispatchPointer(image, "pointerdown", 500, 300) as PointerEvent;
    expect(down.defaultPrevented).toBe(true);
    await nextTick();
    expect(image.getAttribute("data-pan")).toBe("active");

    dispatchPointer(window, "pointermove", 400, 250);
    await nextTick();
    expect(stage.scrollLeft).toBe(200);
    expect(stage.scrollTop).toBe(100);

    dispatchPointer(window, "pointermove", 5000, 5000);
    expect(stage.scrollLeft).toBe(0);
    expect(stage.scrollTop).toBe(0);

    dispatchPointer(window, "pointermove", -5000, -5000);
    expect(stage.scrollLeft).toBe(600);
    expect(stage.scrollTop).toBe(400);

    dispatchPointer(window, "pointerup", -5000, -5000);
    await nextTick();
    expect(image.getAttribute("data-pan")).toBe("available");
    dispatchPointer(window, "pointermove", 100, 100);
    expect(stage.scrollLeft).toBe(600);
    expect(stage.scrollTop).toBe(400);
  });

  it("does not intercept dragging when the image already fits in the stage", async () => {
    const wrapper = mountTracked(AgentMessage, { props: { message: imageMessage() } });
    const lightbox = await openImageLightbox(wrapper);
    const stage = lightbox.querySelector<HTMLElement>(".agent-image-lightbox__stage")!;
    const image = lightbox.querySelector<HTMLImageElement>(".agent-image-lightbox__image")!;
    Object.defineProperties(stage, {
      clientWidth: { configurable: true, value: 600 },
      clientHeight: { configurable: true, value: 400 },
      scrollWidth: { configurable: true, value: 600 },
      scrollHeight: { configurable: true, value: 400 },
    });
    window.dispatchEvent(new Event("resize"));
    await nextTick();
    expect(image.getAttribute("data-pan")).toBe("none");

    const down = new MouseEvent("pointerdown", {
      bubbles: true,
      cancelable: true,
      clientX: 300,
      clientY: 200,
      button: 0,
    });
    Object.defineProperty(down, "pointerId", { configurable: true, value: 3 });
    image.dispatchEvent(down);
    expect(down.defaultPrevented).toBe(false);
    await nextTick();
    expect(image.getAttribute("data-pan")).toBe("none");
  });
});

describe("AgentMessage Markdown label forwarding", () => {
  it("passes HTML, copy, download and media labels to body and reasoning markdown", () => {
    const labels = {
      svgPreview: "SVG Preview Custom",
      svgSource: "SVG Source Custom",
      htmlPreview: "HTML Preview Custom",
      htmlSource: "HTML Source Custom",
      htmlFullscreen: "HTML Fullscreen Custom",
      htmlFullscreenClose: "HTML Close Custom",
      blockCollapse: "Collapse Custom",
      blockExpand: "Expand Custom",
      copy: "Copy Custom",
      copied: "Copied Custom",
      copyFailed: "Copy Failed Custom",
      downloadSvg: "Download SVG Custom",
      downloadHtml: "Download HTML Custom",
      imageZoom: "Image Zoom Custom",
    };
    const message = assistantWith([
      {
        type: "reasoning",
        state: "done",
        text: "```html\n<div>reasoning content</div>\n```",
      },
      {
        type: "text",
        state: "done",
        text: "```html\n<div>answer content</div>\n```",
      },
    ]);
    const wrapper = mountTracked(AgentMessage, { props: { message, labels } });
    const messageCopy = wrapper.find(".agent-message__copy");
    expect(messageCopy.attributes("aria-label")).toBe(labels.copy);
    expect(messageCopy.attributes("data-tooltip")).toBe(labels.copy);
    const markdowns = wrapper.findAllComponents(AgentMarkdown);

    expect(markdowns).toHaveLength(2);
    for (const markdown of markdowns) {
      expect(markdown.props()).toMatchObject({
        svgPreviewLabel: labels.svgPreview,
        svgSourceLabel: labels.svgSource,
        htmlPreviewLabel: labels.htmlPreview,
        htmlSourceLabel: labels.htmlSource,
        htmlFullscreenLabel: labels.htmlFullscreen,
        htmlFullscreenCloseLabel: labels.htmlFullscreenClose,
        blockCollapseLabel: labels.blockCollapse,
        blockExpandLabel: labels.blockExpand,
        copyLabel: labels.copy,
        copiedLabel: labels.copied,
        copyFailedLabel: labels.copyFailed,
        downloadSvgLabel: labels.downloadSvg,
        downloadHtmlLabel: labels.downloadHtml,
        imageZoomLabel: labels.imageZoom,
      });
    }

    const htmlBlocks = wrapper.findAll(".agent-markdown__html-block");
    expect(htmlBlocks).toHaveLength(2);
    for (const block of htmlBlocks) {
      expect(block.find(".agent-markdown__block-toggle").attributes("aria-label")).toBe(labels.blockCollapse);
      expect(block.find(".agent-markdown__block-copy").attributes("aria-label")).toBe(labels.copy);
      expect(block.find(".agent-markdown__block-download").attributes("aria-label")).toBe(labels.downloadHtml);
      expect(block.find(".agent-markdown__block-fullscreen").attributes("aria-label")).toBe(labels.htmlFullscreen);
      expect(block.findAll(".agent-markdown__html-mode").map((item) => item.text())).toEqual([
        labels.htmlPreview,
        labels.htmlSource,
      ]);
    }
  });
});

describe("AgentMessage copy actions", () => {
  it("copies user input unchanged and resets copied feedback", async () => {
    vi.useFakeTimers();
    const writeText = stubClipboard(() => Promise.resolve());
    const text = "  第一行\n第二行  ";
    const wrapper = mountTracked(AgentMessage, {
      props: {
        message: {
          id: "user-copy",
          role: "user",
          parts: [{ type: "text", text }],
        },
      },
    });
    const button = wrapper.find(".agent-message__copy");

    expect(button.exists()).toBe(true);
    expect(button.attributes("type")).toBe("button");
    expect(button.attributes("aria-label")).toBe("Copy");
    expect(button.attributes("data-tooltip")).toBe("Copy");
    expect(button.attributes("data-copy-status")).toBe("idle");

    await button.trigger("click");
    await flushAsync();

    expect(writeText).toHaveBeenCalledWith(text);
    expect(button.attributes("data-copy-status")).toBe("copied");
    expect(button.attributes("aria-label")).toBe("Copied");
    expect(button.attributes("data-tooltip")).toBe("Copied");
    expect(button.classes()).toContain("is-copied");
    expect(button.find("svg path").attributes("d")).toContain("m3.25 8.5");

    vi.advanceTimersByTime(1500);
    await nextTick();

    expect(button.attributes("data-copy-status")).toBe("idle");
    expect(button.attributes("aria-label")).toBe("Copy");
    expect(button.attributes("data-tooltip")).toBe("Copy");
    expect(button.find("rect").exists()).toBe(true);
  });

  it("copies assistant text parts without reasoning or tool payloads", async () => {
    const writeText = stubClipboard(() => Promise.resolve());
    const wrapper = mountTracked(AgentMessage, {
      props: {
        message: assistantWith([
          { type: "reasoning", state: "done", text: "Private reasoning" },
          { type: "text", state: "done", text: "First answer" },
          toolPart({ output: { text: "Tool payload" } }),
          { type: "text", state: "done", text: "Second answer" },
        ]),
      },
    });

    await wrapper.find(".agent-message__copy").trigger("click");
    await flushAsync();

    expect(writeText).toHaveBeenCalledTimes(1);
    expect(writeText).toHaveBeenCalledWith("First answer\n\nSecond answer");
  });

  it("hides copy actions when no user or assistant text is present", () => {
    const toolOnly = mountTracked(AgentMessage, {
      props: {
        message: assistantWith([
          { type: "reasoning", state: "done", text: "Only reasoning" },
          toolPart(),
        ]),
      },
    });
    expect(toolOnly.find(".agent-message__copy").exists()).toBe(false);
    expect(toolOnly.find(".agent-message__footer").exists()).toBe(false);

    const system = mountTracked(AgentMessage, {
      props: {
        message: {
          id: "system-copy",
          role: "system",
          parts: [{ type: "text", text: "System instructions" }],
        },
      },
    });
    expect(system.find(".agent-message__copy").exists()).toBe(false);

    const blank = mountTracked(AgentMessage, {
      props: {
        message: {
          id: "blank-copy",
          role: "user",
          parts: [{ type: "text", text: " \n\t " }],
        },
      },
    });
    expect(blank.find(".agent-message__copy").exists()).toBe(false);
  });

  it("shows failure feedback when the clipboard and fallback both fail", async () => {
    stubClipboard(() => Promise.reject(new Error("clipboard denied")));
    stubLegacyCopyResult(false);
    const wrapper = mountTracked(AgentMessage, {
      props: {
        message: {
          id: "user-copy-failed",
          role: "user",
          parts: [{ type: "text", text: "Copy me" }],
        },
      },
    });
    const button = wrapper.find(".agent-message__copy");

    await button.trigger("click");
    await flushAsync();

    expect(button.attributes("data-copy-status")).toBe("failed");
    expect(button.attributes("aria-label")).toBe("Copy failed");
    expect(button.attributes("data-tooltip")).toBe("Copy failed");
    expect(button.classes()).toContain("is-failed");
  });

  it("keeps copy actions in a stable hover and focus slot", () => {
    const messageSource = readFileSync(
      resolve(rootDir, "packages/agent-ui-vue/src/components/AgentMessage.vue"),
      "utf8",
    );
    const footerRule = componentRule(messageSource, ".agent-message__footer");
    expect(footerRule).toContain("display: flex;");
    expect(footerRule).toContain("flex-wrap: wrap;");
    expect(footerRule).toContain("width: 100%;");

    const userFooterRule = componentRule(messageSource, ".agent-message.is-user .agent-message__footer");
    expect(userFooterRule).toContain("justify-content: flex-end;");

    const userActionsRule = componentRule(messageSource, ".agent-message.is-user .agent-message__actions");
    expect(userActionsRule).toContain("order: -1;");

    const timeRule = componentRule(messageSource, ".agent-message__time,\n.agent-message__duration");
    expect(timeRule).toContain("height: 28px;");

    const copyRule = componentRule(messageSource, ".agent-message__copy");
    expect(copyRule).toContain("width: 28px;");
    expect(copyRule).toContain("height: 28px;");
    expect(copyRule).toContain("background: transparent;");
    expect(copyRule).toContain("color: var(--agent-muted, #657083);");

    const hoverMedia = messageSource.slice(messageSource.indexOf("@media (hover: hover)"));
    expect(hoverMedia).toContain("opacity: 0;");
    expect(hoverMedia).toContain(".agent-message:hover .agent-message__actions");
    expect(hoverMedia).toContain(".agent-message:focus-within .agent-message__actions");
    expect(hoverMedia).toContain("opacity: 1;");

    const reducedMotion = messageSource.slice(messageSource.indexOf("@media (prefers-reduced-motion: reduce)"));
    expect(reducedMotion).toContain(".agent-message__actions");
    expect(reducedMotion).toContain(".agent-message__copy");
  });
});

describe("sticky collapse headers", () => {
  it("keeps reasoning summary and tool header sticky with theme-matched backgrounds", () => {
    const message = assistantWith([
      {
        type: "reasoning",
        state: "done",
        text: Array.from({ length: 40 }, (_, index) => `reasoning line ${index}`).join("\n"),
      },
      toolPart({
        input: { query: Array.from({ length: 40 }, (_, index) => `line ${index}`).join("\n") },
        output: { text: "long tool output" },
      }),
    ]);
    const wrapper = mountTracked(AgentMessage, { props: { message } });

    expect(wrapper.find("details.agent-reasoning > .agent-reasoning__summary").exists()).toBe(true);
    expect(wrapper.find(".agent-tool > .agent-tool__header").exists()).toBe(true);

    const messageSource = readFileSync(
      resolve(rootDir, "packages/agent-ui-vue/src/components/AgentMessage.vue"),
      "utf8",
    );
    const reasoningRule = componentRule(messageSource, ".agent-reasoning__summary");
    expect(reasoningRule).toContain("position: sticky;");
    expect(reasoningRule).toContain("top: 0;");
    expect(reasoningRule).toContain("z-index: 2;");
    expect(reasoningRule).toContain("background: var(--agent-bg, #ffffff);");

    const toolSource = readFileSync(
      resolve(rootDir, "packages/agent-ui-vue/src/components/AgentToolPart.vue"),
      "utf8",
    );
    const toolRule = componentRule(toolSource, ".agent-tool");
    expect(toolRule).toContain("overflow: visible;");
    expect(toolRule).not.toContain("overflow: hidden;");
    const headerRule = componentRule(toolSource, ".agent-tool__header");
    expect(headerRule).toContain("position: sticky;");
    expect(headerRule).toContain("top: 0;");
    expect(headerRule).toContain("z-index: 2;");
    expect(headerRule).toContain("background: var(--agent-bg, #ffffff);");
  });
});
