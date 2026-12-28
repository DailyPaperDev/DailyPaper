import "./setup-mocks";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { enableAutoUnmount, flushPromises } from "@vue/test-utils";
import AppTabs from "../../src/components/layout/AppTabs.vue";
import DesktopTitleBar from "../../src/components/layout/DesktopTitleBar.vue";
import { translate as t } from "../../src/i18n";
import { useAppStore } from "../../src/stores/app";
import { useCollectorStore } from "../../src/stores/collector";
import { useConfigStore } from "../../src/stores/config";
import { useConfirmStore } from "../../src/stores/confirm";
import { useContentStore } from "../../src/stores/content";
import { useThemeStore } from "../../src/stores/theme";
import { useUiStore } from "../../src/stores/ui";
import {
  collectorStatusFixture,
  samplePaper,
} from "./fixtures";
import {
  mockConfigPersistence,
  mountWithMemoryRouter,
  resetPageTestState,
  settle,
} from "./helpers";
import { mockState } from "./mocks";

enableAutoUnmount(afterEach);

afterEach(() => {
  Reflect.deleteProperty(window.navigator, "platform");
  Reflect.deleteProperty(window.navigator, "userAgent");
});

beforeEach(() => {
  resetPageTestState();
  mockConfigPersistence();
});

describe("AppTabs sidebar navigation", () => {
  it("renders the sidebar structure, navigation tabs, counts and settings entry", async () => {
    const { wrapper, pinia } = await mountWithMemoryRouter(AppTabs, {
      route: { name: "recommend" },
      beforeMount: () => {
        useContentStore().favoriteCount = 4;
      },
    });

    expect(wrapper.find("#sticky-bar.sticky-bar").exists()).toBe(true);
    expect(wrapper.find(".sticky-bar-inner").exists()).toBe(true);
    const nav = wrapper.find("nav.view-tabs");
    expect(nav.exists()).toBe(true);
    expect(nav.attributes("aria-label")).toBe(t("tabs.navLabel"));
    expect(wrapper.findAll("nav.view-tabs .view-tab").map((node) => node.attributes("data-tab"))).toEqual([
      "recommend",
      "favorites",
      "library",
    ]);
    expect(wrapper.find('[data-tab="recommend"]').classes()).toContain("is-active");
    expect(wrapper.find('[data-tab="recommend"]').attributes("aria-current")).toBe("page");
    expect(wrapper.find('[data-tab="favorites"]').attributes("aria-current")).toBe("false");
    expect(wrapper.find('[data-tab="favorites"] .tab-icon').exists()).toBe(true);
    expect(wrapper.find('[data-tab="favorites"] .tab-label').text()).toBe(t("tabs.favorites"));
    expect(wrapper.find("#favorites-count").element.textContent).toBe(" 4");
    expect(wrapper.find("#sidebar-settings-tab").exists()).toBe(true);
    expect(wrapper.find("#sidebar-settings-tab").attributes("data-tab")).toBe("settings");
    expect(wrapper.find("#sidebar-collapse-toggle").exists()).toBe(true);
    expect(document.documentElement.dataset.sidebar).toBe("expanded");
    // The mounted store instance stays accessible for assertions.
    expect(useContentStore(pinia).favoriteCount).toBe(4);
  });

  it("navigates tabs through the router and closes an active PDF overlay", async () => {
    const { wrapper, router, pinia } = await mountWithMemoryRouter(AppTabs, {
      route: { name: "recommend" },
    });
    const ui = useUiStore(pinia);
    ui.openPdfViewer("paper-1");

    await wrapper.find('[data-tab="favorites"]').trigger("click");
    await settle();

    expect(router.currentRoute.value.name).toBe("favorites");
    expect(ui.pdfViewerVisible).toBe(false);
    expect(wrapper.find('[data-tab="favorites"]').classes()).toContain("is-active");
    expect(wrapper.find('[data-tab="favorites"]').attributes("aria-current")).toBe("page");
    expect(wrapper.find('[data-tab="recommend"]').classes()).not.toContain("is-active");

    await wrapper.find("#sidebar-settings-tab").trigger("click");
    await settle();
    expect(router.currentRoute.value.name).toBe("settings");
    expect(wrapper.find("#sidebar-settings-tab").classes()).toContain("is-active");
    expect(wrapper.find("#sidebar-settings-tab").attributes("aria-current")).toBe("page");
  });

  it("returns from the pool sub-view to recommendations when clicking the active recommend tab", async () => {
    const { wrapper, router } = await mountWithMemoryRouter(AppTabs, {
      route: { name: "recommend", query: { view: "pool", page: "2", q: "keep-me" } },
    });

    await wrapper.find('[data-tab="recommend"]').trigger("click");
    await settle();

    expect(router.currentRoute.value.name).toBe("recommend");
    expect(router.currentRoute.value.query.view).toBeUndefined();
    expect(router.currentRoute.value.query.page).toBeUndefined();
    expect(router.currentRoute.value.query.q).toBe("keep-me");
  });

  it("toggles sidebar collapse state, persistence, aria attributes and collapsed tooltips", async () => {
    const { wrapper, pinia } = await mountWithMemoryRouter(AppTabs, {
      route: { name: "recommend" },
      beforeMount: () => {
        useContentStore().favoriteCount = 2;
      },
    });
    const toggle = wrapper.find("#sidebar-collapse-toggle");
    expect(toggle.attributes("aria-expanded")).toBe("true");
    expect(toggle.attributes("aria-label")).toBe(t("tabs.collapseSidebar"));
    expect(wrapper.find('[data-tab="favorites"]').attributes("aria-label")).toBeUndefined();
    expect(wrapper.find('[data-tab="favorites"]').attributes("data-tooltip")).toBeUndefined();

    await toggle.trigger("click");
    await settle();

    expect(document.documentElement.dataset.sidebar).toBe("collapsed");
    expect(window.localStorage.getItem("dailypaper.desktopSidebarCollapsed")).toBe("1");
    expect(toggle.attributes("aria-expanded")).toBe("false");
    expect(toggle.attributes("aria-label")).toBe(t("tabs.expandSidebar"));
    expect(wrapper.find('[data-tab="recommend"]').attributes("aria-label")).toBe(t("tabs.recommend"));
    expect(wrapper.find('[data-tab="favorites"]').attributes("aria-label")).toBe(`${t("tabs.favorites")} 2`);
    expect(wrapper.find("#sidebar-settings-tab").attributes("aria-label")).toBe(t("tabs.settings"));
    expect(wrapper.find("#sidebar-settings-tab").attributes("data-tooltip")).toBe(t("tabs.settings"));

    await toggle.trigger("click");
    await settle();

    expect(document.documentElement.dataset.sidebar).toBe("expanded");
    expect(window.localStorage.getItem("dailypaper.desktopSidebarCollapsed")).toBe("0");
    expect(toggle.attributes("aria-expanded")).toBe("true");
    expect(useUiStore(pinia).currentPage).toBe("recommend");
  });

  it("uses persisted storage before the config default for the initial sidebar state", async () => {
    window.localStorage.setItem("dailypaper.desktopSidebarCollapsed", "1");
    const { wrapper: collapsed } = await mountWithMemoryRouter(AppTabs, {
      beforeMount: () => {
        useConfigStore().config.appearance.sidebarCollapsedByDefault = false;
      },
    });
    expect(document.documentElement.dataset.sidebar).toBe("collapsed");
    expect(collapsed.find("#sidebar-collapse-toggle").attributes("aria-expanded")).toBe("false");
    collapsed.unmount();

    resetPageTestState();
    mockConfigPersistence();
    const { wrapper: fromConfig } = await mountWithMemoryRouter(AppTabs, {
      beforeMount: () => {
        useConfigStore().config.appearance.sidebarCollapsedByDefault = true;
      },
    });
    expect(document.documentElement.dataset.sidebar).toBe("collapsed");
    expect(fromConfig.find("#sidebar-collapse-toggle").attributes("aria-expanded")).toBe("false");
  });

  it("renders app update cards in expanded and collapsed sidebars", async () => {
    const { wrapper, pinia } = await mountWithMemoryRouter(AppTabs, {
      route: { name: "recommend" },
      beforeMount: () => {
        const app = useAppStore();
        app.appUpdateStatus = "downloading";
        app.appUpdateVersion = "0.5.0";
        app.appUpdateProgress = 42;
      },
    });
    const app = useAppStore(pinia);
    const installSpy = vi.spyOn(app, "installAppUpdate").mockResolvedValue();
    const retrySpy = vi.spyOn(app, "retryAppUpdate").mockResolvedValue();

    const card = wrapper.find("#sidebar-app-update.sidebar-update-card");
    expect(card.exists()).toBe(true);
    expect(card.attributes("data-status")).toBe("downloading");
    expect(card.find(".sidebar-update-title").text()).toContain("0.5.0");
    expect(card.find(".sidebar-update-text").text()).toContain("42");
    const progress = card.find(".sidebar-update-progress");
    expect(progress.attributes("role")).toBe("progressbar");
    expect(progress.attributes("aria-valuenow")).toBe("42");
    expect(progress.find("span").attributes("style")).toContain("width: 42%");

    app.appUpdateStatus = "ready";
    await settle();
    expect(wrapper.find("#sidebar-app-update-restart").exists()).toBe(true);
    await wrapper.find("#sidebar-app-update-restart").trigger("click");
    expect(installSpy).toHaveBeenCalledTimes(1);

    app.appUpdateStatus = "error";
    app.appUpdateError = "network boom";
    await settle();
    expect(wrapper.find("#sidebar-app-update-retry").exists()).toBe(true);
    expect(wrapper.find(".sidebar-update-text").text()).toContain("network boom");
    await wrapper.find("#sidebar-app-update-retry").trigger("click");
    expect(retrySpy).toHaveBeenCalledTimes(1);

    // Collapsed sidebar shows the rail button instead of the card.
    await wrapper.find("#sidebar-collapse-toggle").trigger("click");
    await settle();
    const rail = wrapper.find("#sidebar-app-update.sidebar-update-rail");
    expect(rail.exists()).toBe(true);
    expect(rail.attributes("data-status")).toBe("error");
    expect(rail.attributes("data-tooltip")).toContain("network boom");
    expect(rail.find(".sidebar-update-dot").exists()).toBe(true);
    await rail.trigger("click");
    expect(retrySpy).toHaveBeenCalledTimes(2);
  });
});

describe("DesktopTitleBar", () => {
  it("renders window controls, collector progress and theme toggle", async () => {
    const { wrapper, pinia, router } = await mountWithMemoryRouter(DesktopTitleBar, {
      route: { name: "recommend" },
      beforeMount: () => {
        useCollectorStore().status = collectorStatusFixture({
          running: true,
          progress: {
            active: true,
            message: "Collecting from PubMed",
            percent: 37,
            sources: [],
          },
        });
      },
    });

    expect(wrapper.find("header#desktop-titlebar.desktop-titlebar").exists()).toBe(true);
    expect(wrapper.find("#desktop-titlebar").classes()).not.toContain("is-macos");
    expect(wrapper.find(".desktop-titlebar-traffic-lights").exists()).toBe(false);
    expect(wrapper.find(".desktop-titlebar-brand img.desktop-titlebar-logo").exists()).toBe(true);
    expect(wrapper.find(".desktop-titlebar-drag").attributes("data-tauri-drag-region")).toBeDefined();
    expect(wrapper.find("#theme-toggle").exists()).toBe(true);
    expect(wrapper.find("#desktop-window-minimize").exists()).toBe(true);
    expect(wrapper.find("#desktop-window-maximize").exists()).toBe(true);
    expect(wrapper.find("#desktop-window-close").classes()).toContain("is-close");

    const progress = wrapper.find("#desktop-collector-progress");
    expect(progress.exists()).toBe(true);
    expect(progress.text()).toContain("37%");
    expect(progress.attributes("data-tooltip")).toBe("Collecting from PubMed");
    expect(progress.find(".desktop-titlebar-progress-track span").attributes("style")).toContain("width: 37%");

    await progress.trigger("click");
    await settle();
    expect(router.currentRoute.value.name).toBe("settings");

    const theme = useThemeStore(pinia);
    expect(theme.resolved).toBe("light");
    await wrapper.find("#theme-toggle").trigger("click");
    await settle();
    expect(theme.resolved).toBe("dark");
    expect(document.documentElement.dataset.theme).toBe("dark");
  });

  it("minimizes to taskbar and hides to tray only on close, confirming while collecting", async () => {
    const { wrapper, pinia } = await mountWithMemoryRouter(DesktopTitleBar, {
      route: { name: "recommend" },
    });
    const config = useConfigStore(pinia);
    config.config.general.minimizeToTray = true;

    await wrapper.find("#desktop-window-minimize").trigger("click");
    await settle();
    expect(mockState.windowCalls).toContain("minimize");
    expect(mockState.windowCalls).not.toContain("hide");

    mockState.windowCalls = [];
    await wrapper.find("#desktop-window-close").trigger("click");
    await settle();
    expect(mockState.windowCalls).toContain("hide");
    expect(mockState.windowCalls).not.toContain("minimize");
    expect(mockState.windowCalls).not.toContain("close");

    config.config.general.minimizeToTray = false;
    mockState.windowCalls = [];
    await wrapper.find("#desktop-window-minimize").trigger("click");
    await settle();
    expect(mockState.windowCalls).toContain("minimize");

    await wrapper.find("#desktop-window-close").trigger("click");
    await settle();
    expect(mockState.windowCalls).toContain("close");

    // While collection is running, close asks for confirmation first.
    const collector = useCollectorStore(pinia);
    collector.status = collectorStatusFixture({ running: true });
    await settle();
    mockState.windowCalls = [];
    await wrapper.find("#desktop-window-close").trigger("click");
    await settle();
    expect(mockState.windowCalls).not.toContain("close");
    const confirm = useConfirmStore(pinia);
    expect(confirm.current?.message).toBe(t("titlebar.closeWhileCollecting"));
    expect(confirm.current?.danger).toBe(true);
    confirm.accept();
    await settle();
    expect(mockState.windowCalls).toContain("close");
  });

  it("falls back to minimizing when the system tray is unavailable", async () => {
    const { wrapper, pinia } = await mountWithMemoryRouter(DesktopTitleBar, {
      route: { name: "recommend" },
    });
    const config = useConfigStore(pinia);
    config.config.general.minimizeToTray = true;
    config.trayAvailable = false;
    const ui = useUiStore(pinia);
    mockState.windowCalls = [];

    await wrapper.find("#desktop-window-minimize").trigger("click");
    await settle();
    expect(mockState.windowCalls).toContain("minimize");
    expect(mockState.windowCalls).not.toContain("hide");

    mockState.windowCalls = [];
    await wrapper.find("#desktop-window-close").trigger("click");
    await settle();
    expect(mockState.windowCalls).toContain("minimize");
    expect(mockState.windowCalls).not.toContain("hide");
    expect(mockState.windowCalls).not.toContain("close");
    expect(ui.toast.visible).toBe(true);
    expect(ui.toast.message).toBe(t("titlebar.trayUnavailable"));
  });

  it("toggles maximize state, refreshes labels and reacts to resize events", async () => {
    const { wrapper } = await mountWithMemoryRouter(DesktopTitleBar);
    expect(wrapper.find("#desktop-window-maximize").attributes("aria-label")).toBe(t("titlebar.maximizeWindow"));
    expect(mockState.resizeHandlers.length).toBeGreaterThan(0);

    await wrapper.find("#desktop-window-maximize").trigger("click");
    await settle();
    expect(mockState.windowCalls).toContain("toggleMaximize");
    expect(mockState.windowMaximized).toBe(true);
    expect(wrapper.find("#desktop-window-maximize").attributes("aria-label")).toBe(t("titlebar.restoreWindow"));
  });

  it("renders macOS traffic lights on the left and reuses the shared window actions", async () => {
    Object.defineProperty(window.navigator, "platform", {
      configurable: true,
      value: "MacIntel",
    });
    const { wrapper, pinia } = await mountWithMemoryRouter(DesktopTitleBar, {
      route: { name: "recommend" },
    });

    expect(wrapper.find("#desktop-titlebar").classes()).toContain("is-macos");
    const trafficLights = wrapper.find(".desktop-titlebar-traffic-lights");
    expect(trafficLights.exists()).toBe(true);
    expect(trafficLights.findAll("button").map((button) => button.attributes("id"))).toEqual([
      "desktop-window-close",
      "desktop-window-minimize",
      "desktop-window-maximize",
    ]);
    expect(wrapper.find(".desktop-titlebar-traffic-lights + .desktop-titlebar-brand").exists()).toBe(true);
    expect(wrapper.findAll(".window-control")).toHaveLength(0);
    expect(wrapper.find("#theme-toggle").exists()).toBe(true);
    expect(wrapper.find("#desktop-window-close").attributes("data-tooltip")).toBe(t("titlebar.close"));
    expect(wrapper.find("#desktop-window-minimize").attributes("aria-label")).toBe(t("titlebar.minimize"));

    await wrapper.find("#desktop-window-minimize").trigger("click");
    await settle();
    expect(mockState.windowCalls).toContain("minimize");

    mockState.windowCalls = [];
    await wrapper.find("#desktop-window-maximize").trigger("click");
    await settle();
    expect(mockState.windowCalls).toContain("toggleMaximize");
    expect(mockState.windowMaximized).toBe(true);
    expect(wrapper.find("#desktop-window-maximize").attributes("aria-label")).toBe(t("titlebar.restoreWindow"));
    expect(wrapper.find("#desktop-window-maximize").attributes("data-tooltip")).toBe(t("titlebar.restore"));

    useConfigStore(pinia).config.general.minimizeToTray = true;
    mockState.windowCalls = [];
    await wrapper.find("#desktop-window-close").trigger("click");
    await settle();
    expect(mockState.windowCalls).toContain("hide");
    expect(mockState.windowCalls).not.toContain("close");
  });

  it("keeps PDF titlebar tools alongside macOS traffic lights", async () => {
    Object.defineProperty(window.navigator, "platform", {
      configurable: true,
      value: "MacIntel",
    });
    const { wrapper } = await mountWithMemoryRouter(DesktopTitleBar, {
      route: { name: "pdf-window" },
      props: { pdfWindow: true },
      beforeMount: () => {
        useUiStore().openPdfViewer("paper-1");
        useContentStore().rememberPaper(samplePaper({
          id: "paper-1",
          title: "Window Paper Title",
        }));
      },
    });

    expect(wrapper.find(".desktop-titlebar-traffic-lights").exists()).toBe(true);
    expect(wrapper.find(".desktop-titlebar-actions .window-control").exists()).toBe(false);
    expect(wrapper.find("#desktop-titlebar-pdf-tools").exists()).toBe(true);
    expect(wrapper.findAll(".desktop-titlebar-divider")).toHaveLength(1);
  });

  it("renders PDF tabs, activates them and closes them", async () => {
    const { wrapper, pinia } = await mountWithMemoryRouter(DesktopTitleBar, {
      route: { name: "recommend" },
      beforeMount: () => {
        const content = useContentStore();
        content.rememberPaper(samplePaper({
          id: "paper-1",
          title: "First Full Paper Title",
          shortTitle: "First Short",
        }));
        content.rememberPaperTitle("paper-2", "Second Paper Title");
        const ui = useUiStore();
        ui.openPdfViewer("paper-1");
        ui.openPdfViewer("paper-2");
        ui.activatePdfTab("paper-1");
      },
    });

    const nav = wrapper.find("nav.desktop-pdf-tabs");
    expect(nav.exists()).toBe(true);
    expect(nav.attributes("aria-label")).toBe(t("titlebar.pdfTabsLabel"));
    const tabs = wrapper.findAll(".desktop-pdf-tab");
    expect(tabs).toHaveLength(2);
    expect(tabs[0].attributes("data-pdf-tab")).toBe("paper-1");
    expect(tabs[0].classes()).toContain("is-active");
    expect(tabs[0].find(".desktop-pdf-tab-title").text()).toBe("First Short");
    expect(tabs[0].find(".desktop-pdf-tab-main").attributes("aria-current")).toBe("page");
    expect(tabs[0].find(".desktop-pdf-tab-main").attributes("data-tooltip")).toBe("First Full Paper Title");
    expect(tabs[1].find(".desktop-pdf-tab-title").text()).toBe("Second Paper Title");

    await tabs[1].find(".desktop-pdf-tab-main").trigger("click");
    await settle();
    expect(useUiStore(pinia).pdfViewerId).toBe("paper-2");
    expect(wrapper.findAll(".desktop-pdf-tab")[1].classes()).toContain("is-active");

    await wrapper.findAll(".desktop-pdf-tab")[0].find(".desktop-pdf-tab-close").trigger("click");
    await settle();
    expect(useUiStore(pinia).pdfTabIds).toEqual(["paper-2"]);
    expect(wrapper.findAll(".desktop-pdf-tab")).toHaveLength(1);
  });

  it("uses the compact PDF window titlebar variant", async () => {
    const { wrapper, pinia } = await mountWithMemoryRouter(DesktopTitleBar, {
      route: { name: "pdf-window" },
      props: { pdfWindow: true },
      beforeMount: () => {
        const ui = useUiStore();
        ui.openPdfViewer("paper-1");
        useContentStore().rememberPaper(samplePaper({
          id: "paper-1",
          title: "Window Paper Title",
        }));
        useCollectorStore().status = collectorStatusFixture({ running: true });
      },
    });

    expect(wrapper.find("nav.desktop-pdf-tabs").exists()).toBe(false);
    expect(wrapper.find("#desktop-collector-progress").exists()).toBe(false);
    expect(wrapper.find(".desktop-titlebar-document-name").text()).toBe("Window Paper Title");
    expect(wrapper.find("#desktop-titlebar-pdf-status").exists()).toBe(true);
    expect(wrapper.find("#desktop-titlebar-pdf-tools").exists()).toBe(true);
    expect(wrapper.findAll(".desktop-titlebar-divider")).toHaveLength(2);
    expect(useUiStore(pinia).pdfViewerId).toBe("paper-1");

    // PDF window minimizes/close normally even when minimizeToTray is enabled.
    useConfigStore(pinia).config.general.minimizeToTray = true;
    await wrapper.find("#desktop-window-minimize").trigger("click");
    await flushPromises();
    expect(mockState.windowCalls).toContain("minimize");
    expect(mockState.windowCalls).not.toContain("hide");
  });
});
