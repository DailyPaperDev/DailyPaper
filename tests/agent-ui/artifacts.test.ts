import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, describe, expect, it, vi } from "vitest";
import { nextTick } from "vue";
import { mount, type VueWrapper } from "@vue/test-utils";
import {
  AgentMarkdown,
  buildHtmlDocument,
  buildSafeSvgDataUrl,
  extractHtmlTitle,
  extractSvgTitle,
  HTML_PDF_PAGE_BRIDGE_SCRIPT,
  HTML_PDF_PAGE_MESSAGE_TYPE,
} from "@dailypaper/agent-ui-vue";

const SVG_SOURCE = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><title>Square diagram</title><rect width="10" height="10"/></svg>';
const UNTITLED_SVG_SOURCE = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 320 180"><rect width="320" height="180"/></svg>';
const HTML_SOURCE = [
  "<!DOCTYPE html>",
  '<html lang="en">',
  '<head><meta charset="utf-8"><title>Artifact preview</title><style>body{color:#123456}</style></head>',
  '<body><h1 id="title">Artifact preview</h1></body>',
  "</html>",
].join("");

const wrappers: VueWrapper[] = [];
const cleanups: Array<() => void> = [];
const rootDir = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const originalClipboardDescriptor = Object.getOwnPropertyDescriptor(navigator, "clipboard");

function fenced(language: string, source: string): string {
  return [`\`\`\`${language}`, source, "```"].join("\n");
}

function mountMarkdown(props: Record<string, unknown> = {}): VueWrapper {
  const wrapper = mount(AgentMarkdown as never, { props } as never) as VueWrapper;
  wrappers.push(wrapper);
  return wrapper;
}

function styleRule(source: string, selector: string): string {
  const start = source.indexOf(`${selector} {`);
  expect(start).toBeGreaterThanOrEqual(0);
  const end = source.indexOf("}", start);
  expect(end).toBeGreaterThan(start);
  return source.slice(start, end);
}

function stubClipboard(writeText: (text: string) => Promise<void>): ReturnType<typeof vi.fn> {
  const mock = vi.fn(writeText);
  Object.defineProperty(navigator, "clipboard", {
    configurable: true,
    value: { writeText: mock },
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
    try {
      wrappers.pop()?.unmount();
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
});

describe("AgentMarkdown artifacts", () => {
  it("extracts artifact titles and normalizes SVG intrinsic dimensions", () => {
    expect(extractSvgTitle(SVG_SOURCE)).toBe("Square diagram");
    expect(extractSvgTitle([
      '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10">',
      '<g><title>Nested title</title></g>',
      "<title>Root title</title>",
      "</svg>",
    ].join(""))).toBe("Root title");
    expect(extractHtmlTitle(HTML_SOURCE)).toBe("Artifact preview");
    expect(extractHtmlTitle("<section><h2>Fallback heading</h2></section>")).toBe("Fallback heading");

    const sized = buildSafeSvgDataUrl([
      '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 320 180" width="100%" height="100%" style="width:100%;height:100%">',
      '<defs><linearGradient id="g"><stop offset="0" stop-color="#2563eb"/></linearGradient></defs>',
      '<rect width="320" height="180" fill="url(#g)"/>',
      "</svg>",
    ].join(""))!;
    const decoded = decodeURIComponent(sized.slice(sized.indexOf(",") + 1));
    expect(decoded).toContain('width="320"');
    expect(decoded).toContain('height="180"');
    expect(decoded).toContain("width:320px; height:180px");
    expect(decoded).toContain('fill="url(#g)"');

    const unsized = buildSafeSvgDataUrl('<svg xmlns="http://www.w3.org/2000/svg"><rect width="10" height="10"/></svg>')!;
    const decodedUnsized = decodeURIComponent(unsized.slice(unsized.indexOf(",") + 1));
    expect(decodedUnsized).toContain('width="300"');
    expect(decodedUnsized).toContain('height="150"');
    const lowercaseViewBox = buildSafeSvgDataUrl(
      '<svg xmlns="http://www.w3.org/2000/svg" viewbox="0 0 120 60"><rect width="120" height="60"/></svg>',
    )!;
    const decodedLowercase = decodeURIComponent(lowercaseViewBox.slice(lowercaseViewBox.indexOf(",") + 1));
    expect(decodedLowercase).toContain('viewBox="0 0 120 60"');
    expect(decodedLowercase).not.toContain('viewbox=');
    expect(decodedLowercase).toContain('width="120"');
    expect(decodedLowercase).toContain('height="60"');
    expect(buildSafeSvgDataUrl('<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>')).toBeUndefined();
  });

  it("shows a lightweight placeholder while SVG and HTML artifacts are still streaming", async () => {
    const wrapper = mountMarkdown({ streaming: true, source: "```svg" });
    let placeholder = wrapper.find(".agent-markdown__artifact-placeholder");
    expect(placeholder.exists()).toBe(true);
    expect(placeholder.attributes("data-artifact-kind")).toBe("svg");
    expect(placeholder.attributes("aria-busy")).toBe("true");
    expect(placeholder.find(".agent-markdown__svg-badge").exists()).toBe(false);
    expect(placeholder.find(".agent-markdown__artifact-placeholder-label").text()).toBe("Generating SVG…");
    expect(wrapper.find(".agent-markdown__svg-block").exists()).toBe(false);

    await wrapper.setProps({ streaming: true, source: "```svg\n<svg viewBox=\"0 0 10 10\"" });
    expect(wrapper.find(".agent-markdown__artifact-placeholder").exists()).toBe(true);
    expect(wrapper.find(".agent-markdown__svg-block").exists()).toBe(false);

    await wrapper.setProps({ streaming: true, source: fenced("svg", SVG_SOURCE) });
    expect(wrapper.find(".agent-markdown__artifact-placeholder").exists()).toBe(false);
    expect(wrapper.find(".agent-markdown__svg-image").exists()).toBe(true);

    await wrapper.setProps({ streaming: true, source: "```html" });
    placeholder = wrapper.find(".agent-markdown__artifact-placeholder");
    expect(placeholder.exists()).toBe(true);
    expect(placeholder.attributes("data-artifact-kind")).toBe("html");
    expect(placeholder.find(".agent-markdown__artifact-placeholder-label").text()).toBe("Generating HTML…");
    expect(wrapper.find(".agent-markdown__html-frame").exists()).toBe(false);

    await wrapper.setProps({ streaming: true, source: fenced("html", HTML_SOURCE) });
    expect(wrapper.find(".agent-markdown__artifact-placeholder").exists()).toBe(false);
    expect(wrapper.find(".agent-markdown__html-frame").exists()).toBe(true);

    await wrapper.setProps({ streaming: true, source: "```ts\nconst answer = 42;" });
    expect(wrapper.find(".agent-markdown__artifact-placeholder").exists()).toBe(false);
    expect(wrapper.find(".agent-markdown__code-block").exists()).toBe(true);
  });

  it("renders a sandboxed HTML preview, toggles source, and manages fullscreen", async () => {
    const wrapper = mountMarkdown({ source: fenced("html", HTML_SOURCE) });
    const block = wrapper.find(".agent-markdown__html-block");
    const expectedDocument = buildHtmlDocument(HTML_SOURCE);
    expect(expectedDocument).toContain(`<script>${HTML_PDF_PAGE_BRIDGE_SCRIPT}</script>`);
    expect(expectedDocument).toContain('<h1 id="title">Artifact preview</h1>');

    expect(block.exists()).toBe(true);
    expect(block.find(".agent-markdown__artifact-title").text()).toBe("Artifact preview");
    expect(block.find(".agent-markdown__html-badge").exists()).toBe(false);
    expect(block.find(".agent-markdown__html-preview").exists()).toBe(true);
    expect(block.find(".agent-markdown__html-source").exists()).toBe(false);

    const iframe = block.find(".agent-markdown__html-frame");
    expect(iframe.exists()).toBe(true);
    expect(iframe.attributes("srcdoc")).toBe(expectedDocument);
    expect(iframe.attributes("sandbox")).toBe("allow-scripts allow-forms allow-modals");
    expect(iframe.attributes("sandbox")).not.toContain("allow-same-origin");

    const modes = () => block.findAll(".agent-markdown__html-mode");
    expect(modes().map((mode) => mode.text())).toEqual(["Preview", "Source"]);
    await modes()[1]!.trigger("click");
    expect(block.find(".agent-markdown__html-source").exists()).toBe(true);
    expect(block.find(".agent-markdown__html-source").text()).toContain("Artifact preview");
    expect(block.find(".agent-markdown__html-frame").exists()).toBe(false);

    await modes()[0]!.trigger("click");
    expect(block.find(".agent-markdown__html-frame").exists()).toBe(true);

    await wrapper.find(".agent-markdown__html-block .agent-markdown__block-fullscreen").trigger("click");
    await nextTick();
    await nextTick();
    const overlay = document.body.querySelector<HTMLElement>(".agent-html-fullscreen");
    expect(overlay).not.toBeNull();
    expect(overlay?.getAttribute("role")).toBe("dialog");
    expect(overlay?.getAttribute("aria-modal")).toBe("true");
    expect(overlay?.getAttribute("aria-label")).toBe("Artifact preview");
    expect(overlay?.querySelector(".agent-html-fullscreen__title")?.textContent).toBe("Artifact preview");
    expect(document.body.querySelector(".agent-html-fullscreen__close")).toBe(document.activeElement);
    const overlayFrame = overlay?.querySelector<HTMLIFrameElement>(".agent-html-fullscreen__frame");
    expect(overlayFrame?.getAttribute("srcdoc")).toBe(expectedDocument);
    expect(overlayFrame?.getAttribute("sandbox")).not.toContain("allow-same-origin");

    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    await nextTick();
    await nextTick();
    expect(document.body.querySelector(".agent-html-fullscreen")).toBeNull();

    await wrapper.find(".agent-markdown__html-block .agent-markdown__block-fullscreen").trigger("click");
    await nextTick();
    expect(document.body.querySelector(".agent-html-fullscreen")).not.toBeNull();
    document.body.querySelector<HTMLButtonElement>(".agent-html-fullscreen__close")!.click();
    await nextTick();
    await nextTick();
    expect(document.body.querySelector(".agent-html-fullscreen")).toBeNull();
  });

  it("injects a PDF page bridge that handles supported links and ignores other links", () => {
    const documentSource = buildHtmlDocument(HTML_SOURCE) ?? "";
    expect(documentSource).toContain("dailypaper:pdf-page");
    expect(documentSource.indexOf("<script>")).toBeGreaterThan(documentSource.indexOf("Artifact preview"));
    expect(documentSource.indexOf("</script>")).toBeLessThan(documentSource.indexOf("</body>"));

    let clickHandler: ((event: Record<string, unknown>) => void) | undefined;
    const scrolledTargets: string[] = [];
    const hashTarget = {
      scrollIntoView: vi.fn(() => {
        scrolledTargets.push("section-2");
      }),
    };
    const fakeDocument = {
      addEventListener: (type: string, handler: (event: Record<string, unknown>) => void) => {
        if (type === "click") clickHandler = handler;
      },
      getElementById: (id: string) => (id === "section-2" ? hashTarget : null),
      getElementsByName: () => [],
    };
    const posted: Array<{ data: unknown; targetOrigin: string }> = [];
    const fakeWindow = {
      parent: {
        postMessage: (data: unknown, targetOrigin: string) => {
          posted.push({ data, targetOrigin });
        },
      },
    };
    new Function("document", "window", HTML_PDF_PAGE_BRIDGE_SCRIPT)(fakeDocument, fakeWindow);
    expect(clickHandler).toBeTypeOf("function");

    const clickWith = (attributes: Record<string, string>) => {
      const anchor = { getAttribute: (name: string) => attributes[name] ?? null };
      const target = { nodeType: 1, parentElement: null, closest: () => anchor };
      const event = { target, preventDefault: vi.fn() };
      clickHandler?.(event);
      return event;
    };

    for (const [attributes, page] of [
      [{ "data-pdf-page": "2" }, 2],
      [{ "data-dailypaper-page": "3" }, 3],
      [{ "data-page": "4" }, 4],
      [{ href: "pdf-page:5" }, 5],
      [{ href: "pdf://page/6" }, 6],
      [{ href: "#page=7" }, 7],
      [{ href: "#page-8" }, 8],
      [{ href: "#p9" }, 9],
    ] as const) {
      posted.length = 0;
      const event = clickWith(attributes);
      expect(event.preventDefault).toHaveBeenCalled();
      expect(posted).toEqual([{
        data: { type: HTML_PDF_PAGE_MESSAGE_TYPE, page },
        targetOrigin: "*",
      }]);
    }

    posted.length = 0;
    const hashLink = clickWith({ href: "#section-2" });
    expect(hashLink.preventDefault).toHaveBeenCalled();
    expect(posted).toHaveLength(0);
    expect(hashTarget.scrollIntoView).toHaveBeenCalledWith({ behavior: "smooth", block: "start" });

    const emptyHash = clickWith({ href: "#" });
    expect(emptyHash.preventDefault).toHaveBeenCalled();
    expect(posted).toHaveLength(0);
    expect(hashTarget.scrollIntoView).toHaveBeenCalledTimes(1);

    const external = clickWith({ href: "https://example.com/paper" });
    expect(external.preventDefault).not.toHaveBeenCalled();
    expect(posted).toHaveLength(0);
  });

  it("shows artifact titles instead of generic labels and exposes SVG fullscreen", async () => {
    const wrapper = mountMarkdown({
      source: [fenced("svg", SVG_SOURCE), "", fenced("html", HTML_SOURCE)].join("\n"),
    });
    expect(wrapper.find(".agent-markdown__svg-block .agent-markdown__artifact-title").text())
      .toBe("Square diagram");
    expect(wrapper.find(".agent-markdown__svg-block .agent-markdown__svg-badge").exists()).toBe(false);
    expect(wrapper.find(".agent-markdown__html-block .agent-markdown__artifact-title").text())
      .toBe("Artifact preview");
    expect(wrapper.find(".agent-markdown__svg-caption").exists()).toBe(false);
    expect(wrapper.find(".agent-markdown__html-caption").exists()).toBe(false);

    await wrapper.find(".agent-markdown__svg-block .agent-markdown__block-fullscreen").trigger("click");
    expect(wrapper.emitted("zoom-image")?.at(-1)?.[0]).toMatchObject({ alt: "Square diagram" });
  });

  it("resizes HTML card height by dragging and toggles conversation-height fit mode", async () => {
    const wrapper = mountMarkdown({ source: fenced("html", HTML_SOURCE) });
    const root = wrapper.find(".agent-markdown").element as HTMLElement;
    Object.defineProperty(root, "getBoundingClientRect", {
      configurable: true,
      value: () => ({ width: 360, height: 0, top: 0, left: 0, right: 360, bottom: 0, x: 0, y: 0, toJSON: () => ({}) }),
    });
    const iframe = wrapper.find(".agent-markdown__html-frame");
    const resizer = wrapper.find(".agent-markdown__html-resizer");
    expect(resizer.exists()).toBe(true);
    expect(resizer.attributes("role")).toBe("separator");

    await resizer.trigger("pointerdown", { button: 0, clientY: 100, pointerId: 1 });
    expect(document.documentElement.classList.contains("agent-html-height-resizing")).toBe(true);
    window.dispatchEvent(new MouseEvent("pointermove", { clientY: 220 }));
    await nextTick();
    window.dispatchEvent(new MouseEvent("pointerup", { clientY: 220 }));
    await nextTick();
    expect(document.documentElement.classList.contains("agent-html-height-resizing")).toBe(false);
    expect(iframe.attributes("style")).toContain("height: 440px");

    await resizer.trigger("dblclick");
    await nextTick();
    expect(iframe.attributes("style") ?? "").not.toContain("height");

    await resizer.trigger("pointerdown", { button: 0, clientY: 100, pointerId: 2 });
    window.dispatchEvent(new MouseEvent("pointermove", { clientY: 220 }));
    await nextTick();
    window.dispatchEvent(new MouseEvent("pointerup", { clientY: 220 }));
    await nextTick();
    expect(iframe.attributes("style")).toContain("height: 440px");

    const fitButton = wrapper.find(".agent-markdown__html-block .agent-markdown__block-fit-height");
    expect(fitButton.exists()).toBe(true);
    expect(fitButton.attributes("aria-pressed")).toBe("false");
    await fitButton.trigger("click");
    await nextTick();
    await nextTick();
    expect(wrapper.find(".agent-markdown__html-block").classes()).toContain("is-fit-height");
    expect(fitButton.attributes("aria-pressed")).toBe("true");
    expect(fitButton.attributes("aria-label")).toBe("Restore default height");
    const expectedWidth = Math.max(160, Math.round(window.innerWidth - 32));
    const expectedHeight = Math.max(180, Math.round(window.innerHeight - 35 - 16));
    const expectedExpansion = Math.max(0, expectedWidth - 360);
    expect(iframe.attributes("style")).toContain(`height: ${expectedHeight}px`);
    const blockStyle = wrapper.find(".agent-markdown__html-block").attributes("style") ?? "";
    expect(blockStyle).toContain(`width: ${expectedWidth}px`);
    expect(blockStyle).toContain(`margin-left: ${-Math.round(expectedExpansion / 2)}px`);
    expect(blockStyle).toContain(`margin-right: ${-Math.round(expectedExpansion / 2)}px`);
    expect(blockStyle).not.toContain("translateX");

    await fitButton.trigger("click");
    await nextTick();
    expect(wrapper.find(".agent-markdown__html-block").classes()).not.toContain("is-fit-height");
    expect(fitButton.attributes("aria-pressed")).toBe("false");
    expect(iframe.attributes("style") ?? "").not.toContain("height");
  });

  it("measures HTML fit width from the conversation scroller instead of the outer viewport", async () => {
    const viewport = document.createElement("div");
    viewport.className = "agent-conversation__viewport";
    const scroller = document.createElement("div");
    scroller.className = "agent-conversation__scroller";
    viewport.appendChild(scroller);
    document.body.appendChild(viewport);
    cleanups.push(() => viewport.remove());
    Object.defineProperty(scroller, "clientWidth", { configurable: true, value: 800 });
    Object.defineProperty(viewport, "getBoundingClientRect", {
      configurable: true,
      value: () => ({ width: 805, height: 600, top: 0, left: 0, right: 805, bottom: 600, x: 0, y: 0, toJSON: () => ({}) }),
    });

    const wrapper = mount(AgentMarkdown as never, {
      props: { source: fenced("html", HTML_SOURCE) },
      attachTo: scroller,
    } as never) as VueWrapper;
    wrappers.push(wrapper);
    const root = wrapper.find(".agent-markdown").element as HTMLElement;
    Object.defineProperty(root, "getBoundingClientRect", {
      configurable: true,
      value: () => ({ width: 360, height: 0, top: 0, left: 0, right: 360, bottom: 0, x: 0, y: 0, toJSON: () => ({}) }),
    });

    await wrapper.find(".agent-markdown__html-block .agent-markdown__block-fit-height").trigger("click");
    await nextTick();
    await nextTick();

    const blockStyle = wrapper.find(".agent-markdown__html-block").attributes("style") ?? "";
    expect(blockStyle).toContain("width: 768px");
    expect(blockStyle).toContain("margin-left: -204px");
    expect(wrapper.find(".agent-markdown__html-frame").attributes("style")).toContain("height: 549px");
  });

  it("keeps hash links inside the sandboxed HTML document", () => {
    const clickHandlers: Array<(event: { target: unknown; preventDefault: () => void }) => void> = [];
    const target = { scrollIntoView: vi.fn() };
    const documentMock = {
      addEventListener: vi.fn((type: string, handler: (event: { target: unknown; preventDefault: () => void }) => void) => {
        if (type === "click") clickHandlers.push(handler);
      }),
      getElementById: vi.fn((id: string) => id === "details" ? target : null),
      getElementsByName: vi.fn(() => []),
    };
    const windowMock = { parent: { postMessage: vi.fn() } };
    new Function("window", "document", HTML_PDF_PAGE_BRIDGE_SCRIPT)(windowMock, documentMock);
    expect(clickHandlers).toHaveLength(1);

    const makeAnchor = (href: string) => {
      const anchor = {
        nodeType: 1,
        getAttribute: (name: string) => name === "href" ? href : null,
        closest: () => anchor,
      };
      return anchor;
    };
    const click = (href: string) => {
      const preventDefault = vi.fn();
      clickHandlers[0]!({ target: makeAnchor(href), preventDefault });
      return preventDefault;
    };

    const hashPrevent = click("#details");
    expect(hashPrevent).toHaveBeenCalledTimes(1);
    expect(target.scrollIntoView).toHaveBeenCalledWith({ behavior: "smooth", block: "start" });
    expect(windowMock.parent.postMessage).not.toHaveBeenCalled();

    const pagePrevent = click("#page=4");
    expect(pagePrevent).toHaveBeenCalledTimes(1);
    expect(windowMock.parent.postMessage).toHaveBeenCalledWith(
      { type: HTML_PDF_PAGE_MESSAGE_TYPE, page: 4 },
      "*",
    );

    const externalPrevent = click("https://example.com/paper");
    expect(externalPrevent).not.toHaveBeenCalled();
  });

  it("forwards trusted PDF page link messages from inline and fullscreen HTML frames", async () => {
    const wrapper = mountMarkdown({ source: fenced("html", HTML_SOURCE) });
    const iframe = wrapper.find(".agent-markdown__html-frame").element as HTMLIFrameElement;
    const inlineWindow = {} as Window;
    Object.defineProperty(iframe, "contentWindow", { configurable: true, value: inlineWindow });

    const send = (data: unknown, source: unknown) => {
      const event = new MessageEvent("message", { data });
      Object.defineProperty(event, "source", { configurable: true, value: source });
      window.dispatchEvent(event);
    };

    send({ type: HTML_PDF_PAGE_MESSAGE_TYPE, page: 4 }, inlineWindow);
    expect(wrapper.emitted("focus-citation")?.at(-1)?.[0]).toEqual({
      type: "citation",
      kind: "page",
      page: 4,
      label: "",
    });

    send({ type: HTML_PDF_PAGE_MESSAGE_TYPE, page: 0 }, inlineWindow);
    send({ type: HTML_PDF_PAGE_MESSAGE_TYPE, page: 2.5 }, inlineWindow);
    send({ type: HTML_PDF_PAGE_MESSAGE_TYPE, page: 3 }, {});
    send({ type: "other", page: 5 }, inlineWindow);
    expect(wrapper.emitted("focus-citation")).toHaveLength(1);

    await wrapper.find(".agent-markdown__html-block .agent-markdown__block-fullscreen").trigger("click");
    await nextTick();
    await nextTick();
    const fullscreenWindow = {} as Window;
    const fullscreenFrame = document.body.querySelector<HTMLIFrameElement>(".agent-html-fullscreen__frame");
    expect(fullscreenFrame).not.toBeNull();
    Object.defineProperty(fullscreenFrame!, "contentWindow", {
      configurable: true,
      value: fullscreenWindow,
    });
    send({ type: HTML_PDF_PAGE_MESSAGE_TYPE, page: 7 }, fullscreenWindow);
    expect(wrapper.emitted("focus-citation")?.at(-1)?.[0]).toEqual({
      type: "citation",
      kind: "page",
      page: 7,
      label: "",
    });

    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    await nextTick();
    await nextTick();
    expect(document.body.querySelector(".agent-html-fullscreen")).toBeNull();
    send({ type: HTML_PDF_PAGE_MESSAGE_TYPE, page: 8 }, fullscreenWindow);
    expect(wrapper.emitted("focus-citation")).toHaveLength(2);
  });

  it("collapses and expands SVG and HTML blocks with aria-expanded state", async () => {
    const wrapper = mountMarkdown({
      source: [fenced("svg", SVG_SOURCE), "", fenced("html", HTML_SOURCE)].join("\n"),
    });

    const svgToggle = () => wrapper.find(".agent-markdown__svg-block .agent-markdown__block-toggle");
    expect(svgToggle().attributes("aria-expanded")).toBe("true");
    expect(svgToggle().attributes("aria-label")).toBe("Collapse");
    expect(wrapper.find(".agent-markdown__svg-preview").exists()).toBe(true);

    await svgToggle().trigger("click");
    expect(wrapper.find(".agent-markdown__svg-block").classes()).toContain("is-collapsed");
    expect(svgToggle().attributes("aria-expanded")).toBe("false");
    expect(svgToggle().attributes("aria-label")).toBe("Expand");
    expect(wrapper.find(".agent-markdown__svg-preview").exists()).toBe(false);

    await svgToggle().trigger("click");
    expect(svgToggle().attributes("aria-expanded")).toBe("true");
    expect(wrapper.find(".agent-markdown__svg-preview").exists()).toBe(true);

    const htmlToggle = () => wrapper.find(".agent-markdown__html-block .agent-markdown__block-toggle");
    expect(htmlToggle().attributes("aria-expanded")).toBe("true");
    expect(wrapper.find(".agent-markdown__html-frame").exists()).toBe(true);

    await htmlToggle().trigger("click");
    expect(wrapper.find(".agent-markdown__html-block").classes()).toContain("is-collapsed");
    expect(htmlToggle().attributes("aria-expanded")).toBe("false");
    expect(wrapper.find(".agent-markdown__html-frame").exists()).toBe(false);
    expect(wrapper.find(".agent-markdown__html-source").exists()).toBe(false);
  });

  it("copies SVG and fullscreen HTML source through the clipboard and resets feedback", async () => {
    vi.useFakeTimers();
    const writeText = stubClipboard(() => Promise.resolve());
    const wrapper = mountMarkdown({
      source: [fenced("svg", SVG_SOURCE), "", fenced("html", HTML_SOURCE)].join("\n"),
    });

    const svgCopy = () => wrapper.find(".agent-markdown__svg-block .agent-markdown__block-copy");
    expect(svgCopy().attributes("data-copy-status")).toBe("idle");
    expect(svgCopy().attributes("aria-label")).toBe("Copy");
    await svgCopy().trigger("click");
    await flushAsync();

    expect(writeText).toHaveBeenCalledWith(SVG_SOURCE);
    expect(svgCopy().attributes("data-copy-status")).toBe("copied");
    expect(svgCopy().attributes("aria-label")).toBe("Copied");
    expect(svgCopy().classes()).toContain("is-copied");
    expect(svgCopy().find("svg path").attributes("d")).toContain("m3.25 8.5");

    vi.advanceTimersByTime(1500);
    await nextTick();
    expect(svgCopy().attributes("data-copy-status")).toBe("idle");
    expect(svgCopy().attributes("aria-label")).toBe("Copy");

    await wrapper.find(".agent-markdown__html-block .agent-markdown__block-fullscreen").trigger("click");
    await nextTick();
    await nextTick();
    const overlayCopy = document.body.querySelector<HTMLButtonElement>(".agent-html-fullscreen__copy")!;
    overlayCopy.click();
    await flushAsync();
    expect(writeText).toHaveBeenLastCalledWith(HTML_SOURCE);
    expect(overlayCopy.getAttribute("aria-label")).toBe("Copied");
    expect(overlayCopy.getAttribute("data-copy-status")).toBe("copied");
    expect(overlayCopy.classList.contains("is-copied")).toBe(true);
  });

  it("shows copy failure feedback when the clipboard and fallback both fail", async () => {
    stubClipboard(() => Promise.reject(new Error("clipboard denied")));
    const hadExecCommand = "execCommand" in document;
    const originalExecCommand = (document as unknown as { execCommand?: unknown }).execCommand;
    Object.defineProperty(document, "execCommand", {
      configurable: true,
      value: vi.fn(() => false),
    });
    cleanups.push(() => {
      if (hadExecCommand) {
        Object.defineProperty(document, "execCommand", {
          configurable: true,
          value: originalExecCommand,
        });
      } else {
        delete (document as unknown as Record<string, unknown>).execCommand;
      }
    });

    const wrapper = mountMarkdown({ source: fenced("svg", SVG_SOURCE) });
    const copy = wrapper.find(".agent-markdown__svg-block .agent-markdown__block-copy");
    await copy.trigger("click");
    await flushAsync();

    expect(copy.attributes("data-copy-status")).toBe("failed");
    expect(copy.attributes("aria-label")).toBe("Copy failed");
    expect(copy.classes()).toContain("is-failed");
    expect(wrapper.find(".agent-markdown__svg-block .agent-markdown__copy-status").text()).toBe("Copy failed");
  });

  it("downloads SVG and HTML artifacts as blob files via the fallback path", async () => {
    const createObjectURL = vi.spyOn(URL, "createObjectURL").mockReturnValue("blob:artifact");
    const revokeObjectURL = vi.spyOn(URL, "revokeObjectURL").mockImplementation(() => {});
    const clicks: Array<{ download: string; href: string }> = [];
    const clickSpy = vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (this: HTMLAnchorElement) {
      clicks.push({ download: this.download, href: this.href });
    });

    const wrapper = mountMarkdown({
      source: [fenced("svg", SVG_SOURCE), "", fenced("html", HTML_SOURCE)].join("\n"),
    });

    await wrapper.find(".agent-markdown__svg-block .agent-markdown__block-download").trigger("click");
    expect(clickSpy).toHaveBeenCalledTimes(1);
    expect(clicks.at(-1)).toEqual({ download: "Square diagram.svg", href: "blob:artifact" });
    const svgBlob = createObjectURL.mock.calls[0]?.[0] as Blob;
    expect(svgBlob).toBeInstanceOf(Blob);
    expect(svgBlob.type).toBe("image/svg+xml;charset=utf-8");
    expect(await svgBlob.text()).toBe(SVG_SOURCE);
    expect(revokeObjectURL).toHaveBeenCalledWith("blob:artifact");

    await wrapper.find(".agent-markdown__html-block .agent-markdown__block-download").trigger("click");
    expect(clickSpy).toHaveBeenCalledTimes(2);
    expect(clicks.at(-1)).toEqual({ download: "Artifact preview.html", href: "blob:artifact" });
    const htmlBlob = createObjectURL.mock.calls[1]?.[0] as Blob;
    expect(htmlBlob).toBeInstanceOf(Blob);
    expect(htmlBlob.type).toBe("text/html;charset=utf-8");
    expect(await htmlBlob.text()).toBe(HTML_SOURCE);
    expect(revokeObjectURL).toHaveBeenCalledWith("blob:artifact");

    await wrapper.find(".agent-markdown__html-block .agent-markdown__block-fullscreen").trigger("click");
    await nextTick();
    document.body.querySelector<HTMLButtonElement>(".agent-html-fullscreen__download")!.click();
    expect(clickSpy).toHaveBeenCalledTimes(3);
    expect(clicks.at(-1)?.download).toBe("Artifact preview.html");
    expect(revokeObjectURL).toHaveBeenCalledTimes(3);
  });

  it("delegates SVG and HTML downloads to the native save handler", async () => {
    const createObjectURL = vi.spyOn(URL, "createObjectURL").mockReturnValue("blob:artifact");
    const saveArtifact = vi.fn().mockResolvedValue(true);
    const wrapper = mountMarkdown({
      source: [fenced("svg", SVG_SOURCE), "", fenced("html", HTML_SOURCE)].join("\n"),
      saveArtifact,
    });

    await wrapper.find(".agent-markdown__svg-block .agent-markdown__block-download").trigger("click");
    await flushAsync();
    expect(saveArtifact).toHaveBeenLastCalledWith({
      filename: "Square diagram.svg",
      content: SVG_SOURCE,
      mediaType: "image/svg+xml;charset=utf-8",
    });

    await wrapper.find(".agent-markdown__html-block .agent-markdown__block-download").trigger("click");
    await flushAsync();
    expect(saveArtifact).toHaveBeenLastCalledWith({
      filename: "Artifact preview.html",
      content: HTML_SOURCE,
      mediaType: "text/html;charset=utf-8",
    });
    expect(createObjectURL).not.toHaveBeenCalled();
  });

  it("renders tables with a scrollable wrapper and structured cells", () => {
    const wrapper = mountMarkdown({
      source: [
        "| Name | Description |",
        "| :--- | ---: |",
        "| Alpha | A fairly long description cell |",
      ].join("\n"),
    });

    const wrap = wrapper.find(".agent-markdown__table-wrap");
    expect(wrap.exists()).toBe(true);
    const table = wrap.find(".agent-markdown__table");
    expect(table.exists()).toBe(true);
    const headerCells = table.findAll("thead th");
    expect(headerCells).toHaveLength(2);
    expect(headerCells[0]!.find(".agent-markdown__table-cell").text()).toBe("Name");
    expect(headerCells[1]!.find(".agent-markdown__table-cell").text()).toBe("Description");
    expect(headerCells[1]!.attributes("style")).toContain("text-align: right");
    const bodyCells = table.findAll("tbody td");
    expect(bodyCells).toHaveLength(2);
    expect(bodyCells[0]!.find(".agent-markdown__table-cell").text()).toBe("Alpha");
    expect(bodyCells[1]!.find(".agent-markdown__table-cell").text()).toBe("A fairly long description cell");
    expect(table.findAll(".agent-markdown__table-cell")).toHaveLength(4);
  });

  it("stretches tables to the available width without capping columns", () => {
    const source = readFileSync(
      resolve(rootDir, "packages/agent-ui-vue/src/components/AgentMarkdown.vue"),
      "utf8",
    );
    const wrapRule = styleRule(source, ".agent-markdown__table-wrap");
    const tableRule = styleRule(source, ".agent-markdown__table");
    const cellRule = styleRule(source, ".agent-markdown__table-cell");
    const compactCellRule = styleRule(source, ".agent-markdown.is-compact .agent-markdown__table-cell");

    expect(wrapRule).toContain("width: 100%;");
    expect(wrapRule).toContain("overflow-x: auto;");
    expect(wrapRule).not.toMatch(/max-width\s*:/);
    expect(tableRule).toContain("width: 100%;");
    expect(tableRule).toContain("min-width: 100%;");
    expect(tableRule).not.toMatch(/max-width\s*:/);
    expect(cellRule).toContain("min-width: 96px;");
    expect(cellRule).not.toMatch(/max-width\s*:/);
    expect(compactCellRule).toContain("min-width: 72px;");
    expect(compactCellRule).not.toMatch(/max-width\s*:/);
  });
});
