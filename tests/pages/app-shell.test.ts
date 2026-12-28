import "./setup-mocks";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { enableAutoUnmount } from "@vue/test-utils";
import App from "../../src/App.vue";
import { translate as t } from "../../src/i18n";
import { router } from "../../src/router";
import { useCollectorStore } from "../../src/stores/collector";
import { useConfigStore } from "../../src/stores/config";
import { useConfirmStore } from "../../src/stores/confirm";
import { useContentStore } from "../../src/stores/content";
import { useUiStore } from "../../src/stores/ui";
import { FAVORITE_PDF_EVENT, PDF_RESTORE_EVENT } from "../../src/services/desktop";
import {
  bootstrapFixture,
  collectorStatusFixture,
  setupStatusFixture,
} from "./fixtures";
import {
  mockConfigPersistence,
  mountPage,
  resetPageTestState,
  settle,
} from "./helpers";
import {
  emitTauriEvent,
  invocationsOf,
  mockState,
  setInvokeHandler,
  setInvokeHandlers,
} from "./mocks";

enableAutoUnmount(afterEach);

const pageStub = vi.hoisted(() => (name: string) => async () => {
  const { defineComponent, h } = await import("vue");
  return {
    default: defineComponent({
      name: `${name}Stub`,
      setup() {
        return () => h("div", {
          class: ["page-stub", `page-stub-${name}`],
          "data-page": name,
        });
      },
    }),
  };
});

vi.mock("../../src/pages/RecommendPage.vue", pageStub("recommend"));
vi.mock("../../src/pages/FavoritesPage.vue", pageStub("favorites"));
vi.mock("../../src/pages/LibraryPage.vue", pageStub("library"));
vi.mock("../../src/pages/SettingsPage.vue", pageStub("settings"));
vi.mock("../../src/pages/OnboardingPage.vue", pageStub("onboarding"));

vi.mock("../../src/components/paper/PdfViewer.vue", async () => {
  const { defineComponent, h } = await import("vue");
  return {
    __esModule: true,
    default: defineComponent({
      name: "PdfViewerStub",
      props: {
        paperId: { type: String, default: "" },
        active: { type: Boolean, default: false },
        standalone: { type: Boolean, default: false },
      },
      setup(props) {
        return () => h("div", {
          class: ["pdf-viewer-stub", { "is-active": props.active, "is-standalone": props.standalone }],
          "data-paper-id": props.paperId,
        });
      },
    }),
  };
});

function setupAppHandlers(options: { firstRun?: boolean } = {}): void {
  setInvokeHandlers({
    get_bootstrap: () => bootstrapFixture(),
    get_setup_status: () => setupStatusFixture({ firstRun: options.firstRun ?? false }),
    resume_favorite_pdf_downloads: () => ({ ok: true, started: 0 }),
  });
}

beforeEach(() => {
  resetPageTestState();
  setupAppHandlers();
  mockConfigPersistence();
});

describe("App shell and routing", () => {
  it("renders the main desktop shell around the routed page", async () => {
    const { wrapper, pinia } = await mountPage(App, {
      route: { name: "recommend" },
      settleRounds: 8,
    });

    expect(wrapper.find("header#desktop-titlebar.desktop-titlebar").exists()).toBe(true);
    expect(wrapper.find("#sticky-bar.sticky-bar").exists()).toBe(true);
    expect(wrapper.find("main.page-width .page-stub-recommend").exists()).toBe(true);
    expect(wrapper.find("#toast[role='status']").exists()).toBe(true);
    expect(useUiStore(pinia).currentPage).toBe("recommend");

    // ConfirmDialog is mounted globally and resolves store requests via Teleport.
    const confirm = useConfirmStore(pinia);
    const pending = confirm.ask({ message: "Delete this item?", danger: true });
    await settle();
    const dialog = document.body.querySelector(".confirm-dialog");
    expect(dialog).not.toBeNull();
    expect(document.body.querySelector("#confirm-dialog-message")?.textContent).toBe("Delete this item?");
    (document.body.querySelector(".confirm-dialog-accept") as HTMLButtonElement).click();
    await expect(pending).resolves.toBe(true);
    await settle();
    expect(document.body.querySelector(".confirm-dialog")).toBeNull();
  });

  it("renders each route page and keeps AppTabs selection in sync", async () => {
    const { wrapper, pinia } = await mountPage(App, {
      route: { name: "recommend" },
      settleRounds: 8,
    });

    await wrapper.find('[data-tab="favorites"]').trigger("click");
    await settle();
    expect(router.currentRoute.value.name).toBe("favorites");
    expect(wrapper.find(".page-stub-favorites").exists()).toBe(true);
    expect(wrapper.find('[data-tab="favorites"]').classes()).toContain("is-active");

    await wrapper.find('[data-tab="library"]').trigger("click");
    await settle();
    expect(router.currentRoute.value.name).toBe("library");
    expect(wrapper.find(".page-stub-library").exists()).toBe(true);

    await wrapper.find("#sidebar-settings-tab").trigger("click");
    await settle();
    expect(router.currentRoute.value.name).toBe("settings");
    expect(wrapper.find(".page-stub-settings").exists()).toBe(true);
    expect(useUiStore(pinia).currentPage).toBe("settings");
  });

  it("opens Settings on the first sidebar click from a PDF preview on Library", async () => {
    const { wrapper, pinia } = await mountPage(App, {
      route: { name: "library" },
      settleRounds: 8,
    });
    const ui = useUiStore(pinia);
    ui.openPdfViewer("paper-1");
    await settle(6);
    expect(router.currentRoute.value.name).toBe("library");
    expect(router.currentRoute.value.query.pdf).toBe("paper-1");

    await wrapper.find("#sidebar-settings-tab").trigger("click");
    await settle(8);

    expect(router.currentRoute.value.name).toBe("settings");
    expect(wrapper.find(".page-stub-settings").exists()).toBe(true);
    expect(ui.pdfViewerVisible).toBe(false);
  });

  it("redirects legacy routes to the expected pages and queries", async () => {
    const mounted = await mountPage(App, {
      route: { name: "recommend" },
      settleRounds: 8,
    });

    await router.push("/preferences");
    await settle();
    expect(router.currentRoute.value.name).toBe("settings");
    expect(router.currentRoute.value.query.section).toBe("recommend");
    expect(mounted.wrapper.find(".page-stub-settings").exists()).toBe(true);

    await router.push("/daily/2026-06-01?q=abc");
    await settle();
    expect(router.currentRoute.value.name).toBe("recommend");
    expect(router.currentRoute.value.query).toMatchObject({
      view: "pool",
      poolDate: "2026-06-01",
      q: "abc",
    });
    expect(mounted.wrapper.find(".page-stub-recommend").exists()).toBe(true);

    await router.push("/pool/2026-06-02");
    await settle();
    expect(router.currentRoute.value.query).toMatchObject({ view: "pool", poolDate: "2026-06-02" });

    await router.push("/2026-06-03");
    await settle();
    expect(router.currentRoute.value.query).toMatchObject({ view: "pool", poolDate: "2026-06-03" });

    await router.push("/does-not-exist");
    await settle();
    expect(router.currentRoute.value.name).toBe("recommend");
    expect(router.currentRoute.value.query.view).toBeUndefined();
  });

  it("opens PDF overlay tabs from restore events and keeps viewer instances mounted", async () => {
    const { wrapper, pinia } = await mountPage(App, {
      route: { name: "recommend" },
      settleRounds: 8,
    });
    const ui = useUiStore(pinia);
    const content = useContentStore(pinia);
    content.rememberPaperTitle("paper-1", "Paper One");

    emitTauriEvent(PDF_RESTORE_EVENT, {
      paperId: "paper-1",
      view: { page: 3, attachmentId: "att-9" },
    });
    await settle(6);

    expect(ui.pdfViewerId).toBe("paper-1");
    expect(ui.pdfViewerVisible).toBe(true);
    expect(ui.pdfAttachmentFor("paper-1")).toBe("att-9");
    expect(document.documentElement.classList.contains("pdf-viewer-open")).toBe(true);
    expect(wrapper.find('.desktop-pdf-tab[data-pdf-tab="paper-1"]').exists()).toBe(true);
    const viewer = wrapper.find('.pdf-viewer-stub[data-paper-id="paper-1"]');
    expect(viewer.exists()).toBe(true);
    expect(viewer.classes()).toContain("is-active");

    // Closing the overlay instance does not unmount the tab viewer.
    ui.closePdfViewer();
    await settle();
    expect(document.documentElement.classList.contains("pdf-viewer-open")).toBe(false);
    expect(wrapper.find('.pdf-viewer-stub[data-paper-id="paper-1"]').exists()).toBe(true);
    expect(wrapper.find('.pdf-viewer-stub.is-active').exists()).toBe(false);
  });

  it("shows collection banner progress and handles favorite PDF progress events", async () => {
    const { wrapper, pinia } = await mountPage(App, {
      route: { name: "recommend" },
      settleRounds: 8,
    });
    const collector = useCollectorStore(pinia);
    collector.status = collectorStatusFixture({
      running: true,
      progress: {
        active: true,
        message: "Collecting papers",
        percent: 55,
        sources: [],
      },
    });
    await settle();

    const banner = wrapper.find(".collection-banner");
    expect(banner.exists()).toBe(true);
    expect(banner.classes()).toContain("page-width");
    expect(banner.text()).toContain("Collecting papers");
    expect(banner.find(".progress-fill").attributes("style")).toContain("width: 55%");

    emitTauriEvent(FAVORITE_PDF_EVENT, {
      paperId: "fav-1",
      phase: "failed",
      maxAttempts: 3,
      message: "download failed",
      response: null,
      state: {
        paperId: "fav-1",
        attempts: 3,
        maxAttempts: 3,
        autoExhausted: true,
        lastError: "HTTP 404",
      },
    });
    await settle();
    expect(wrapper.find("#toast").text()).toContain("HTTP 404");
  });

  it("syncs theme and language attributes through the config store", async () => {
    await mountPage(App, { route: { name: "recommend" }, settleRounds: 8 });
    const config = useConfigStore();

    await config.update({
      general: { ...config.config.general, language: "en-US" },
      appearance: { ...config.config.appearance, theme: "dark", fontFamily: "serif", fontSize: 17 },
    });
    await settle();

    expect(document.documentElement.dataset.theme).toBe("dark");
    expect(document.documentElement.dataset.language).toBe("en-US");
    expect(document.documentElement.lang).toBe("en-US");
    expect(document.documentElement.dataset.font).toBe("serif");
    expect(document.documentElement.style.getPropertyValue("--app-font-size")).toBe("17px");
    expect(document.documentElement.style.getPropertyValue("--app-font-family")).toContain("Noto Serif SC");
    expect(invocationsOf("save_app_config").length).toBeGreaterThan(0);
  });

  it("routes external HTTP links through the desktop opener", async () => {
    await mountPage(App, { route: { name: "recommend" }, settleRounds: 8 });
    const anchor = document.createElement("a");
    anchor.href = "https://example.com/out";
    anchor.target = "_blank";
    document.body.appendChild(anchor);
    const click = new MouseEvent("click", { bubbles: true, cancelable: true, button: 0 });
    anchor.dispatchEvent(click);
    await settle();

    expect(click.defaultPrevented).toBe(true);
    const calls = invocationsOf("open_external_url");
    expect(calls).toHaveLength(1);
    expect(calls[0].args).toMatchObject({ url: "https://example.com/out" });
  });

  it("shows fatal startup errors in the main window", async () => {
    setInvokeHandler("get_bootstrap", () => {
      throw new Error("backend offline");
    });
    const { wrapper } = await mountPage(App, { route: { name: "recommend" }, settleRounds: 8 });

    const alert = wrapper.find("#app-state[role='alert']");
    expect(alert.exists()).toBe(true);
    expect(alert.text()).toContain(t("app.backendStartFailedTitle"));
    expect(alert.text()).toContain("backend offline");
    expect(wrapper.find("#retry-button").exists()).toBe(true);
    expect(wrapper.find("#sticky-bar").exists()).toBe(false);
  });

  it("renders the preparing state while startup is still pending", async () => {
    setInvokeHandler("get_bootstrap", () => new Promise(() => undefined));
    const { wrapper } = await mountPage(App, {
      route: { name: "recommend" },
      settleRounds: 2,
    });
    const loading = wrapper.find(".page-width.app-loading");
    expect(loading.exists()).toBe(true);
    expect(loading.text()).toBe(t("app.startingBackend"));
    expect(wrapper.find("#sticky-bar").exists()).toBe(false);
  });
});

describe("App onboarding window mode", () => {
  it("renders the onboarding window branch without desktop chrome", async () => {
    mockState.windowLabel = "onboarding";
    setInvokeHandlers({
      get_bootstrap: () => bootstrapFixture(),
      get_setup_status: () => setupStatusFixture({ firstRun: true }),
    });

    const { wrapper } = await mountPage(App, {
      route: { name: "recommend" },
      settleRounds: 8,
    });

    expect(document.documentElement.classList.contains("onboarding-window-mode")).toBe(true);
    expect(wrapper.find(".page-stub-onboarding").exists()).toBe(true);
    expect(wrapper.find("header#desktop-titlebar").exists()).toBe(false);
    expect(wrapper.find("#sticky-bar").exists()).toBe(false);
    expect(wrapper.find("#toast").exists()).toBe(false);
  });

  it("shows the onboarding error state, preparing state and skips chrome", async () => {
    mockState.windowLabel = "onboarding";
    setInvokeHandler("get_bootstrap", () => {
      throw new Error("cannot start runtime");
    });
    const { wrapper } = await mountPage(App, {
      route: { name: "recommend" },
      settleRounds: 8,
    });
    const alert = wrapper.find(".onboarding-window-state[role='alert']");
    expect(alert.exists()).toBe(true);
    expect(alert.text()).toContain(t("app.backendStartFailedTitle"));
    expect(alert.text()).toContain("cannot start runtime");
  });

  it("shows the preparing message while onboarding startup is pending", async () => {
    mockState.windowLabel = "onboarding";
    setInvokeHandler("get_bootstrap", () => new Promise(() => undefined));
    const { wrapper } = await mountPage(App, {
      route: { name: "recommend" },
      settleRounds: 2,
    });
    const state = wrapper.find(".onboarding-window-state");
    expect(state.exists()).toBe(true);
    expect(state.text()).toBe(t("app.preparingSetup"));
  });
});
