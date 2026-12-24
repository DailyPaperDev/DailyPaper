import "./setup-mocks";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { enableAutoUnmount } from "@vue/test-utils";
import PdfWindowPage from "../../src/pages/PdfWindowPage.vue";
import { translate as t } from "../../src/i18n";
import { useContentStore } from "../../src/stores/content";
import { useUiStore } from "../../src/stores/ui";
import { bootstrapFixture } from "./fixtures";
import {
  mountPage,
  resetPageTestState,
  settle,
} from "./helpers";
import {
  invocationsOf,
  setInvokeHandler,
  setInvokeHandlers,
} from "./mocks";

enableAutoUnmount(afterEach);

vi.mock("../../src/components/paper/PdfViewer.vue", async () => {
  const { defineComponent, h } = await import("vue");
  return {
    __esModule: true,
    default: defineComponent({
      name: "PdfViewerStub",
      props: {
        paperId: { type: String, default: "" },
        active: { type: Boolean, default: true },
        standalone: { type: Boolean, default: false },
      },
      setup(props) {
        return () => h("div", {
          class: ["pdf-viewer-stub", { "is-standalone": props.standalone, "is-active": props.active }],
          "data-paper-id": props.paperId,
          "data-standalone": String(props.standalone),
        });
      },
    }),
  };
});

beforeEach(() => {
  resetPageTestState();
  setInvokeHandlers({
    get_bootstrap: () => bootstrapFixture(),
    resume_favorite_pdf_downloads: () => ({ ok: true, started: 0 }),
  });
});

describe("PdfWindowPage", () => {
  it("initializes the standalone viewer and titlebar from route parameters", async () => {
    const { wrapper, pinia } = await mountPage(PdfWindowPage, {
      route: {
        name: "pdf-window",
        query: { pdf: "paper-1", pdfTitle: "Hello Paper", pdfAttachment: "att-2" },
      },
      settleRounds: 8,
    });

    const ui = useUiStore(pinia);
    expect(ui.pdfViewerId).toBe("paper-1");
    expect(ui.pdfViewerVisible).toBe(true);
    expect(ui.pdfAttachmentFor("paper-1")).toBe("att-2");
    expect(useContentStore(pinia).paperTitle("paper-1")).toBe("Hello Paper");
    expect(wrapper.find("header#desktop-titlebar.desktop-titlebar").exists()).toBe(true);
    expect(wrapper.find(".desktop-titlebar-document-name").text()).toBe("Hello Paper");
    expect(wrapper.find("#desktop-titlebar-pdf-tools").exists()).toBe(true);
    expect(wrapper.find("nav.desktop-pdf-tabs").exists()).toBe(false);

    const viewer = wrapper.find(".pdf-viewer-stub[data-paper-id='paper-1']");
    expect(viewer.exists()).toBe(true);
    expect(viewer.classes()).toContain("is-standalone");
    expect(viewer.attributes("data-standalone")).toBe("true");
    expect(wrapper.find("#toast").exists()).toBe(true);
    expect(wrapper.find("#pdf-window-state").exists()).toBe(false);
    expect(invocationsOf("get_bootstrap").length).toBeGreaterThanOrEqual(1);
  });

  it("reacts to route query changes for pdf, title and attachment", async () => {
    const { wrapper, pinia, router } = await mountPage(PdfWindowPage, {
      route: {
        name: "pdf-window",
        query: { pdf: "paper-1", pdfTitle: "First Paper" },
      },
      settleRounds: 8,
    });
    expect(wrapper.find(".desktop-titlebar-document-name").text()).toBe("First Paper");
    expect(useUiStore(pinia).pdfAttachmentFor("paper-1")).toBeNull();

    await router.push({
      name: "pdf-window",
      query: { pdf: "paper-2", pdfTitle: "Second Paper", pdfAttachment: "att-9" },
    });
    await settle(6);

    const ui = useUiStore(pinia);
    expect(ui.pdfViewerId).toBe("paper-2");
    expect(ui.pdfAttachmentFor("paper-2")).toBe("att-9");
    expect(useContentStore(pinia).paperTitle("paper-2")).toBe("Second Paper");
    expect(wrapper.find(".desktop-titlebar-document-name").text()).toBe("Second Paper");
    const viewer = wrapper.find(".pdf-viewer-stub[data-paper-id='paper-2']");
    expect(viewer.exists()).toBe(true);
    expect(viewer.classes()).toContain("is-standalone");
  });

  it("shows the missing paper state for invalid or absent pdf ids", async () => {
    const { wrapper } = await mountPage(PdfWindowPage, {
      route: { name: "pdf-window" },
      settleRounds: 8,
    });

    const state = wrapper.find("#pdf-window-state[role='alert']");
    expect(state.exists()).toBe(true);
    expect(state.classes()).toContain("is-standalone");
    expect(state.find(".pdf-overlay-hint").classes()).toContain("is-error");
    expect(state.find(".pdf-overlay-hint").text()).toBe(t("pdfViewer.missingPaper"));
    expect(wrapper.find(".pdf-viewer-stub").exists()).toBe(false);
    expect(wrapper.find("header#desktop-titlebar").exists()).toBe(true);
  });

  it("uses the fatal backend error in the window state when startup fails", async () => {
    setInvokeHandler("get_bootstrap", () => {
      throw new Error("backend unavailable");
    });
    const { wrapper, pinia } = await mountPage(PdfWindowPage, {
      route: { name: "pdf-window" },
      settleRounds: 8,
    });

    expect(useUiStore(pinia).pdfViewerId).toBeNull();
    const hint = wrapper.find("#pdf-window-state .pdf-overlay-hint");
    expect(hint.exists()).toBe(true);
    expect(hint.classes()).toContain("is-error");
    expect(hint.text()).toBe("backend unavailable");
  });

  it("falls back to the generic reader title when no title is provided", async () => {
    const { wrapper, pinia } = await mountPage(PdfWindowPage, {
      route: { name: "pdf-window", query: { pdf: "paper-3" } },
      settleRounds: 8,
    });
    expect(useUiStore(pinia).pdfViewerId).toBe("paper-3");
    expect(wrapper.find(".desktop-titlebar-document-name").text()).toBe(t("titlebar.pdfReader"));
    expect(wrapper.find(".pdf-viewer-stub[data-paper-id='paper-3']").exists()).toBe(true);
  });
});
