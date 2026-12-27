import { afterEach, describe, expect, it, vi } from "vitest";
import { nextTick } from "vue";
import { mount, type VueWrapper } from "@vue/test-utils";
import {
  AgentMarkdown,
  buildHtmlDocument,
  HTML_PDF_PAGE_BRIDGE_SCRIPT,
  HTML_PDF_PAGE_MESSAGE_TYPE,
} from "@dailypaper/agent-ui-vue";

const SVG_SOURCE = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10"/></svg>';
const HTML_SOURCE = [
  "<!DOCTYPE html>",
  '<html lang="en">',
  '<head><meta charset="utf-8"><style>body{color:#123456}</style></head>',
  '<body><h1 id="title">Artifact preview</h1></body>',
  "</html>",
].join("");

const wrappers: VueWrapper[] = [];
const cleanups: Array<() => void> = [];
const originalClipboardDescriptor = Object.getOwnPropertyDescriptor(navigator, "clipboard");

function fenced(language: string, source: string): string {
  return [`\`\`\`${language}`, source, "```"].join("\n");
}

function mountMarkdown(props: Record<string, unknown> = {}): VueWrapper {
  const wrapper = mount(AgentMarkdown as never, { props } as never) as VueWrapper;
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
  it("shows a lightweight placeholder while SVG and HTML artifacts are still streaming", async () => {
    const wrapper = mountMarkdown({ streaming: true, source: "```svg" });
    let placeholder = wrapper.find(".agent-markdown__artifact-placeholder");
    expect(placeholder.exists()).toBe(true);
    expect(placeholder.attributes("data-artifact-kind")).toBe("svg");
    expect(placeholder.attributes("aria-busy")).toBe("true");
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
    expect(block.find(".agent-markdown__html-badge").text()).toBe("HTML");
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
    const fakeDocument = {
      addEventListener: (type: string, handler: (event: Record<string, unknown>) => void) => {
        if (type === "click") clickHandler = handler;
      },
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
    const external = clickWith({ href: "https://example.com/paper" });
    expect(external.preventDefault).not.toHaveBeenCalled();
    expect(posted).toHaveLength(0);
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

  it("downloads SVG and HTML artifacts as blob files", async () => {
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
    expect(clicks.at(-1)).toEqual({ download: "diagram.svg", href: "blob:artifact" });
    const svgBlob = createObjectURL.mock.calls[0]?.[0] as Blob;
    expect(svgBlob).toBeInstanceOf(Blob);
    expect(svgBlob.type).toBe("image/svg+xml;charset=utf-8");
    expect(await svgBlob.text()).toBe(SVG_SOURCE);
    expect(revokeObjectURL).toHaveBeenCalledWith("blob:artifact");

    await wrapper.find(".agent-markdown__html-block .agent-markdown__block-download").trigger("click");
    expect(clickSpy).toHaveBeenCalledTimes(2);
    expect(clicks.at(-1)).toEqual({ download: "preview.html", href: "blob:artifact" });
    const htmlBlob = createObjectURL.mock.calls[1]?.[0] as Blob;
    expect(htmlBlob).toBeInstanceOf(Blob);
    expect(htmlBlob.type).toBe("text/html;charset=utf-8");
    expect(await htmlBlob.text()).toBe(HTML_SOURCE);
    expect(revokeObjectURL).toHaveBeenCalledWith("blob:artifact");

    await wrapper.find(".agent-markdown__html-block .agent-markdown__block-fullscreen").trigger("click");
    await nextTick();
    document.body.querySelector<HTMLButtonElement>(".agent-html-fullscreen__download")!.click();
    expect(clickSpy).toHaveBeenCalledTimes(3);
    expect(clicks.at(-1)?.download).toBe("preview.html");
    expect(revokeObjectURL).toHaveBeenCalledTimes(3);
  });

  it("renders tables with a scrollable wrapper and bounded table cells", () => {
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
});
