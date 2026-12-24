import "./setup-mocks";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { enableAutoUnmount } from "@vue/test-utils";
import SettingsPage from "../../src/pages/SettingsPage.vue";
import { joinList, translate as t } from "../../src/i18n";
import { useConfigStore } from "../../src/stores/config";
import { useContentStore } from "../../src/stores/content";
import { usePdfStore } from "../../src/stores/pdf";
import { useThemeStore } from "../../src/stores/theme";
import { useUiStore } from "../../src/stores/ui";
import {
  aiFeatures,
  bootstrapFixture,
  collectorStatusFixture,
  preferencesResponseFixture,
  providerFixture,
} from "./fixtures";
import {
  mockConfigPersistence,
  mountPage,
  resetPageTestState,
  settle,
} from "./helpers";
import {
  invocationsOf,
  mockState,
  setInvokeHandler,
  setInvokeHandlers,
} from "./mocks";

enableAutoUnmount(afterEach);

const JOURNALS = {
  ok: true,
  available: ["Nature", "Science", "Cell"],
  selected: ["Nature"],
  groups: { core: ["Nature", "Science"], extended: ["Cell"] },
};

function setupSettingsHandlers(): void {
  setInvokeHandlers({
    get_ai_providers: () => ({
      ok: true,
      providers: [providerFixture()],
      defaultId: "provider-1",
      configured: true,
    }),
    get_ai_features: () => ({ ok: true, features: aiFeatures() }),
    get_collector_status: () => collectorStatusFixture({
      schedule: { enabled: true, times: ["06:00", "12:00"], nextRunAt: null },
    }),
    get_collector_journals: () => JOURNALS,
    save_collector_journals: (args: Record<string, unknown>) => ({
      ...JOURNALS,
      selected: (args.journals as string[]) ?? [],
    }),
    update_collector_schedule: (args: Record<string, unknown>) => ({
      ok: true,
      enabled: Boolean(args.enabled),
      times: (args.times as string[]) ?? ["06:00"],
      nextRunAt: null,
    }),
    get_pdf_settings: () => ({ ok: true, autoDownload: true, dir: "/home/data/pdf" }),
    save_pdf_settings: (args: Record<string, unknown>) => ({
      ok: true,
      autoDownload: Boolean(args.autoDownload),
      dir: "/home/data/pdf",
    }),
    get_local_paths: () => ({ ok: true, dataDir: "/home/user/DailyPaper" }),
    get_preferences: () => preferencesResponseFixture(),
    save_ai_features: (args: Record<string, unknown>) => ({
      ok: true,
      features: { ...aiFeatures(), ...(args.features as Record<string, boolean>) },
    }),
    update_ai_provider: () => ({
      ok: true,
      providers: [providerFixture({ apiKeyHint: "sk-...new" })],
      defaultId: "provider-1",
      configured: true,
    }),
    trigger_collect: () => ({ running: true }),
    open_onboarding_window: () => null,
    open_external_url: () => ({ ok: true }),
  });
}

beforeEach(() => {
  resetPageTestState();
  setupSettingsHandlers();
  mockConfigPersistence();
});

describe("SettingsPage navigation and app section", () => {
  it("renders the settings shell, six nav entries and the default app section", async () => {
    const { wrapper } = await mountPage(SettingsPage, {
      route: { name: "settings" },
      settleRounds: 8,
    });

    expect(wrapper.find("#settings-view.tab-view.settings-view").exists()).toBe(true);
    expect(wrapper.find("#settings-view").attributes("aria-label")).toBe(t("settingsPage.aria"));
    expect(wrapper.find(".settings-layout").exists()).toBe(true);
    const nav = wrapper.find("aside.settings-nav");
    expect(nav.exists()).toBe(true);
    expect(nav.attributes("aria-label")).toBe(t("settingsPage.navAria"));
    const navItems = nav.findAll(".settings-nav-item");
    expect(navItems.map((item) => item.attributes("data-settings-section"))).toEqual([
      "app",
      "appearance",
      "collector",
      "ai",
      "data",
      "recommend",
    ]);
    expect(navItems.map((item) => item.find(".settings-nav-label").text())).toEqual([
      t("settingsPage.nav.app"),
      t("settingsPage.nav.appearance"),
      t("settingsPage.nav.collector"),
      t("settingsPage.nav.ai"),
      t("settingsPage.nav.data"),
      t("settingsPage.nav.recommend"),
    ]);
    expect(navItems[0].classes()).toContain("is-active");
    expect(navItems[0].attributes("aria-current")).toBe("page");
    expect(nav.find("#onboarding-reopen-btn").exists()).toBe(true);

    expect(wrapper.find(".settings-content-head .section-title").text()).toBe(t("settingsPage.nav.app"));
    const appPanel = wrapper.find("#app-settings.settings-panel");
    expect(appPanel.exists()).toBe(true);
    expect(appPanel.findAll(".settings-card")).toHaveLength(3);
    const updateCard = appPanel.findAll(".settings-card")[0];
    expect(updateCard.find(".settings-card-title").text()).toBe(t("settingsPage.updates.cardTitle"));
    expect(updateCard.find("#refresh-button").text()).toBe(t("settingsPage.updates.check"));
    expect(updateCard.find(".settings-status").text()).toBe(
      t("settingsPage.updates.currentVersion", { version: "0.4.1" }),
    );
    expect(appPanel.find("#settings-autostart").exists()).toBe(true);
    expect(appPanel.find("#settings-minimize-to-tray").exists()).toBe(true);
    expect(appPanel.find("#settings-github-btn").exists()).toBe(true);
    const changelog = appPanel.find("#settings-changelog.advanced-details");
    expect(changelog.exists()).toBe(true);
    expect(changelog.find("summary").text()).toBe(t("settingsPage.project.changelog"));
    expect(changelog.findAll(".changelog-entry").length).toBeGreaterThan(0);

    // Initially loaded data from the backend is reflected in the page.
    expect(invocationsOf("get_ai_providers")).toHaveLength(1);
    expect(invocationsOf("get_ai_features")).toHaveLength(1);
    expect(invocationsOf("get_collector_status")).toHaveLength(1);
    expect(invocationsOf("get_collector_journals")).toHaveLength(1);
    expect(invocationsOf("get_pdf_settings")).toHaveLength(1);
    expect(invocationsOf("get_local_paths")).toHaveLength(1);
  });

  it("switches all six sections by click and mirrors the active section in the URL", async () => {
    const { wrapper, router } = await mountPage(SettingsPage, {
      route: { name: "settings" },
      settleRounds: 8,
    });

    const sections = [
      { id: "appearance", panel: "#appearance-settings", query: "appearance" },
      { id: "collector", panel: "#collector-settings", query: "collector" },
      { id: "ai", panel: "#ai-settings-form", query: "ai" },
      { id: "data", panel: "#pdf-settings", query: "data" },
      { id: "recommend", panel: "#recommend-settings", query: "recommend" },
      { id: "app", panel: "#app-settings", query: null },
    ];

    for (const section of sections) {
      await wrapper.find(`[data-settings-section="${section.id}"]`).trigger("click");
      await settle(6);

      const item = wrapper.find(`[data-settings-section="${section.id}"]`);
      expect(item.classes()).toContain("is-active");
      expect(item.attributes("aria-current")).toBe("page");
      expect(wrapper.find(section.panel).exists()).toBe(true);
      expect(wrapper.find(".settings-content-head .section-title").text())
        .toBe(t(`settingsPage.nav.${section.id}`));
      if (section.query) {
        expect(router.currentRoute.value.name).toBe("settings");
        expect(router.currentRoute.value.query.section).toBe(section.query);
      } else {
        expect(router.currentRoute.value.query.section).toBeUndefined();
      }
    }
  });

  it("hydrates section, schedule and paths editors from the URL", async () => {
    const { wrapper } = await mountPage(SettingsPage, {
      route: { name: "settings", query: { section: "collector", schedule: "1", paths: "1" } },
      settleRounds: 8,
    });

    expect(wrapper.find("#collector-settings").exists()).toBe(true);
    expect(wrapper.find("#schedule-editor").exists()).toBe(true);
    expect(wrapper.findAll("#schedule-editor .schedule-row")).toHaveLength(2);

    await wrapper.find('[data-settings-section="data"]').trigger("click");
    await settle(6);
    expect(wrapper.find("#pdf-settings").exists()).toBe(true);
    expect(wrapper.find("#path-migration-editor").exists()).toBe(true);
  });

  it("updates appearance theme, language and sidebar defaults through the config store", async () => {
    const { wrapper, pinia } = await mountPage(SettingsPage, {
      route: { name: "settings", query: { section: "appearance" } },
      settleRounds: 8,
    });

    const appearance = wrapper.find("#appearance-settings");
    expect(appearance.exists()).toBe(true);
    expect(appearance.findAll(".settings-card")).toHaveLength(3);
    const themeGroup = appearance.find('.settings-segmented[role="group"]');
    const themeButtons = themeGroup.findAll(".settings-segment");
    expect(themeButtons.map((button) => button.text())).toEqual([
      t("settingsPage.appearance.themeSystem"),
      t("settingsPage.appearance.themeLight"),
      t("settingsPage.appearance.themeDark"),
    ]);
    expect(themeButtons[0].classes()).toContain("is-active");
    await themeButtons[2].trigger("click");
    await settle(6);
    expect(useConfigStore(pinia).config.appearance.theme).toBe("dark");
    expect(useThemeStore(pinia).resolved).toBe("dark");
    expect(document.documentElement.dataset.theme).toBe("dark");
    expect(themeButtons[2].classes()).toContain("is-active");
    expect(themeButtons[2].attributes("aria-pressed")).toBe("true");

    const languageGroup = appearance.findAll('.settings-segmented[role="group"]')[1];
    const languageButtons = languageGroup.findAll(".settings-segment");
    expect(languageButtons.map((button) => button.text())).toEqual([
      t("language.zh"),
      t("language.en"),
    ]);
    expect(languageButtons[0].attributes("aria-pressed")).toBe("true");
    await languageButtons[1].trigger("click");
    await settle(6);
    expect(useConfigStore(pinia).config.general.language).toBe("en-US");
    expect(document.documentElement.dataset.language).toBe("en-US");
    expect(document.documentElement.lang).toBe("en-US");
    expect(languageButtons[1].attributes("aria-pressed")).toBe("true");

    const sidebarToggle = appearance.find("#settings-sidebar-default");
    expect((sidebarToggle.element as HTMLInputElement).checked).toBe(false);
    await sidebarToggle.setValue(true);
    await settle(6);
    expect(useConfigStore(pinia).config.appearance.sidebarCollapsedByDefault).toBe(true);
    const saved = invocationsOf("save_app_config").at(-1);
    expect((saved?.args?.config as { appearance: { sidebarCollapsedByDefault: boolean } } | undefined)
      ?.appearance.sidebarCollapsedByDefault).toBe(true);
  });

  it("reopens onboarding and opens the project link", async () => {
    const { wrapper } = await mountPage(SettingsPage, {
      route: { name: "settings" },
      settleRounds: 8,
    });
    await wrapper.find("#onboarding-reopen-btn").trigger("click");
    await wrapper.find("#settings-github-btn").trigger("click");
    await settle(4);

    expect(invocationsOf("open_onboarding_window")).toHaveLength(1);
    const external = invocationsOf("open_external_url");
    expect(external).toHaveLength(1);
    expect(external[0].args).toMatchObject({ url: "https://github.com/DailyPaperDev/DailyPaper" });
  });
});

describe("SettingsPage collector section", () => {
  it("renders collector parameters, sources, range, schedule and journals", async () => {
    const { wrapper } = await mountPage(SettingsPage, {
      route: { name: "settings", query: { section: "collector" } },
      settleRounds: 8,
    });

    const panel = wrapper.find("#collector-settings");
    expect(panel.exists()).toBe(true);
    expect(panel.findAll(".settings-card")).toHaveLength(4);
    expect((panel.find("#collector-concurrency").element as HTMLInputElement).value).toBe("16");
    expect((panel.find("#collector-max-per-source").element as HTMLInputElement).value).toBe("25");
    expect(panel.findAll(".settings-source-row")).toHaveLength(3);
    expect(panel.find(".collect-range").exists()).toBe(true);
    expect(panel.find("#collect-apply-btn").text()).toBe(t("settingsPage.collector.collectNow"));
    expect(panel.find("#schedule-summary").text()).toBe(
      t("stores.collector.scheduleDaily", { times: joinList(["06:00", "12:00"]) }),
    );
    expect(panel.find("#toggle-schedule-btn").exists()).toBe(true);
    expect(panel.find("#toggle-journals-btn").exists()).toBe(true);
    const journals = panel.find(".collector-journals");
    expect(journals.exists()).toBe(true);
    expect(journals.findAll(".journal-group-title").map((node) => node.text())).toEqual([
      t("settingsPage.collector.coreJournals"),
      t("settingsPage.collector.extendedJournals"),
    ]);
    expect(journals.findAll(".collector-journal-item input").map((input) => (input.element as HTMLInputElement).checked))
      .toEqual([true, false, false]);
  });

  it("updates collector preferences, schedule, journals and starts collection with the range", async () => {
    const { wrapper, pinia } = await mountPage(SettingsPage, {
      route: { name: "settings", query: { section: "collector" } },
      settleRounds: 8,
    });
    const panel = wrapper.find("#collector-settings");
    const config = useConfigStore(pinia);

    // Debounced numeric preference save happens via change event.
    await panel.find("#collector-concurrency").setValue("20");
    await panel.find("#collector-concurrency").trigger("change");
    await settle(6);
    expect(config.config.collector.concurrency).toBe(20);
    expect((invocationsOf("save_app_config").at(-1)?.args?.config as { collector: { concurrency: number } } | undefined)
      ?.collector.concurrency).toBe(20);

    // Source toggle saves the full source map.
    const europeToggle = panel.findAll(".settings-source-row input")[0];
    expect((europeToggle.element as HTMLInputElement).checked).toBe(true);
    await europeToggle.setValue(false);
    await settle(6);
    expect(config.config.collector.sources.europepmc).toBe(false);
    expect((invocationsOf("save_app_config").at(-1)?.args?.config as {
      collector: { sources: Record<string, boolean> };
    } | undefined)?.collector.sources).toMatchObject({ europepmc: false, pubmed: true, biorxiv: true });

    // Schedule editor toggles from URL parameter and persists added times.
    expect(panel.find("#schedule-summary").exists()).toBe(true);
    await panel.find("#toggle-schedule-btn").trigger("click");
    await settle(4);
    expect(panel.find("#schedule-editor").exists()).toBe(true);
    const timeInputs = panel.findAll("#schedule-editor .schedule-row input");
    expect(timeInputs.map((input) => (input.element as HTMLInputElement).value)).toEqual(["06:00", "12:00"]);
    await panel.find("#add-schedule-time-btn").trigger("click");
    await settle(6);
    expect(invocationsOf("update_collector_schedule").at(-1)?.args).toMatchObject({
      times: ["06:00", "12:00", "18:00"],
      enabled: true,
    });
    expect(panel.findAll("#schedule-editor .schedule-row input").map((input) => (input.element as HTMLInputElement).value))
      .toEqual(["06:00", "12:00", "18:00"]);

    // Journal shortcuts save immediately.
    const journalButtons = panel.findAll(".collector-journals .settings-actions .text-btn");
    expect(journalButtons.map((button) => button.text())).toEqual([
      t("settingsPage.collector.selectAll"),
      t("settingsPage.collector.selectCore"),
      t("settingsPage.collector.clear"),
    ]);
    await journalButtons[1].trigger("click");
    await settle(6);
    expect(invocationsOf("save_collector_journals").at(-1)?.args).toMatchObject({
      journals: ["Nature", "Science"],
    });

    // Collect now uses the default 30-day collect range.
    await panel.find("#collect-apply-btn").trigger("click");
    await settle(6);
    const trigger = invocationsOf("trigger_collect").at(-1);
    expect(trigger?.args).toMatchObject({ apply: true, range: { days: 30 } });
    expect(panel.find("#collect-apply-btn").attributes("disabled")).toBeDefined();
    expect(panel.find("#collect-apply-btn").text()).toBe(t("settingsPage.collector.collecting"));
  });
});

describe("SettingsPage AI and data sections", () => {
  it("renders AI features, provider list and saves an updated API key", async () => {
    setInvokeHandler("get_ai_features", () => ({ ok: true, features: aiFeatures({ insights: false }) }));
    const { wrapper, pinia, router } = await mountPage(SettingsPage, {
      route: { name: "settings", query: { section: "ai" } },
      settleRounds: 8,
      beforeMount: () => {
        useContentStore().applyBootstrap(bootstrapFixture({
          aiConfigured: true,
          aiFeatures: aiFeatures({ insights: false }),
        }));
      },
    });

    const panel = wrapper.find("#ai-settings-form");
    expect(panel.exists()).toBe(true);
    const toggles = panel.find("#ai-feature-toggles");
    expect(toggles.findAll(".ai-feature-toggle")).toHaveLength(3);
    expect((panel.find("#ai-feature-translation").element as HTMLInputElement).checked).toBe(true);
    expect((panel.find("#ai-feature-insights").element as HTMLInputElement).checked).toBe(false);
    await panel.find("#ai-feature-insights").setValue(true);
    await settle(6);
    expect(invocationsOf("save_ai_features").at(-1)?.args).toMatchObject({
      features: { insights: true },
    });
    expect((panel.find("#ai-feature-insights").element as HTMLInputElement).checked).toBe(true);

    const providerList = panel.find(".provider-list");
    expect(providerList.exists()).toBe(true);
    const row = providerList.find(".provider-row");
    expect(row.exists()).toBe(true);
    expect(row.find(".provider-name").text()).toContain("OpenAI Compatible");
    expect(row.find(".provider-badge").text()).toBe(t("settingsPage.ai.defaultBadge"));
    expect(row.find(".provider-meta").text()).toContain("gpt-4o-mini");
    const actionTexts = row.findAll(".provider-actions .text-btn").map((button) => button.text());
    expect(actionTexts).toEqual([
      t("settingsPage.ai.test"),
      t("settingsPage.ai.edit"),
      t("settingsPage.ai.delete"),
    ]);

    const editButton = row.findAll(".provider-actions .text-btn")
      .find((button) => button.text() === t("settingsPage.ai.edit"));
    await editButton!.trigger("click");
    await settle(6);
    const form = panel.find("#provider-form.provider-form");
    expect(form.exists()).toBe(true);
    expect(router.currentRoute.value.query.provider).toBe("provider-1");
    expect((form.find("#ai-api-key-input").element as HTMLInputElement).value).toBe("");
    const saveKey = form.find("#ai-save-key-btn");
    expect(saveKey.attributes("disabled")).toBeDefined();
    await form.find("#ai-api-key-input").setValue("sk-new-key");
    await settle();
    expect(saveKey.attributes("disabled")).toBeUndefined();
    await saveKey.trigger("click");
    await settle(6);
    expect(invocationsOf("update_ai_provider").at(-1)?.args).toMatchObject({
      providerId: "provider-1",
      input: expect.objectContaining({ apiKey: "sk-new-key" }),
    });
    expect(useUiStore(pinia).toast).toMatchObject({
      message: t("settingsPage.toasts.apiKeySaved"),
      visible: true,
      isError: false,
    });

    const collapse = form.findAll(".settings-actions .text-btn")
      .find((button) => button.text() === t("settingsPage.ai.collapse"));
    await collapse!.trigger("click");
    await settle(4);
    expect(panel.find("#provider-form").exists()).toBe(false);
    expect(router.currentRoute.value.query.provider).toBeUndefined();
  });

  it("applies feature toggles optimistically while saving and keeps the confirmed state", async () => {
    let resolveSave: (value: unknown) => void = () => {};
    const pending = new Promise((resolve) => {
      resolveSave = resolve;
    });
    setInvokeHandler("save_ai_features", () => pending);
    setInvokeHandler("get_ai_features", () => ({
      ok: true,
      features: aiFeatures({ insights: false }),
    }));
    const { wrapper } = await mountPage(SettingsPage, {
      route: { name: "settings", query: { section: "ai" } },
      settleRounds: 8,
      beforeMount: () => {
        useContentStore().applyBootstrap(bootstrapFixture({
          aiConfigured: true,
          aiFeatures: aiFeatures({ insights: false }),
        }));
      },
    });

    const toggle = wrapper.find("#ai-feature-insights");
    expect((toggle.element as HTMLInputElement).checked).toBe(false);
    await toggle.setValue(true);
    await settle(2);

    const input = toggle.element as HTMLInputElement;
    expect(input.checked).toBe(true);
    expect(input.disabled).toBe(true);

    resolveSave({ ok: true, features: aiFeatures({ insights: true }) });
    await settle(6);
    expect((toggle.element as HTMLInputElement).checked).toBe(true);
    expect((toggle.element as HTMLInputElement).disabled).toBe(false);
  });

  it("rolls back a feature toggle when the save fails", async () => {
    let rejectSave: (reason: unknown) => void = () => {};
    const pending = new Promise((_resolve, reject) => {
      rejectSave = reject;
    });
    setInvokeHandler("save_ai_features", () => pending);
    const { wrapper } = await mountPage(SettingsPage, {
      route: { name: "settings", query: { section: "ai" } },
      settleRounds: 8,
      beforeMount: () => {
        useContentStore().applyBootstrap(bootstrapFixture({
          aiConfigured: true,
          aiFeatures: aiFeatures({ translation: true }),
        }));
      },
    });

    const toggle = wrapper.find("#ai-feature-translation");
    expect((toggle.element as HTMLInputElement).checked).toBe(true);
    await toggle.setValue(false);
    await settle(2);

    const input = toggle.element as HTMLInputElement;
    expect(input.checked).toBe(false);
    expect(input.disabled).toBe(true);

    rejectSave(new Error("save failed"));
    await settle(6);
    expect((toggle.element as HTMLInputElement).checked).toBe(true);
    expect((toggle.element as HTMLInputElement).disabled).toBe(false);
  });

  it("toggles PDF auto-download and edits the data directory path", async () => {
    const { wrapper, pinia } = await mountPage(SettingsPage, {
      route: { name: "settings", query: { section: "data" } },
      settleRounds: 8,
    });

    const panel = wrapper.find("#pdf-settings");
    expect(panel.exists()).toBe(true);
    const autoDownload = panel.find("#pdf-auto-download");
    expect((autoDownload.element as HTMLInputElement).checked).toBe(true);
    await autoDownload.setValue(false);
    await settle(6);
    expect(invocationsOf("save_pdf_settings").at(-1)?.args).toMatchObject({ autoDownload: false });
    expect(usePdfStore(pinia).autoDownload).toBe(false);
    expect((panel.find("#pdf-auto-download").element as HTMLInputElement).checked).toBe(false);

    expect(panel.find("#paths-data").text()).toBe("/home/user/DailyPaper");
    const toggleEditor = panel.find("#toggle-path-editor-btn");
    expect(toggleEditor.text()).toBe(t("settingsPage.data.changePath"));
    await toggleEditor.trigger("click");
    await settle(4);
    expect(panel.find("#path-migration-editor").exists()).toBe(true);
    expect(panel.find("#migrate-data-dir-btn").attributes("disabled")).toBeDefined();

    mockState.dialogResults.push("/home/user/NewData");
    await panel.find("#pick-new-data-dir-btn").trigger("click");
    await settle(4);
    expect(mockState.dialogCalls.at(-1)).toMatchObject({
      directory: true,
      multiple: false,
      defaultPath: "/home/user/DailyPaper",
    });
    expect(panel.find(".settings-picked-path code").text()).toBe("/home/user/NewData");
    expect(panel.find("#migrate-data-dir-btn").attributes("disabled")).toBeUndefined();

    const cancel = panel.find("#path-migration-editor .settings-actions .text-btn");
    await cancel.trigger("click");
    await settle(4);
    expect(panel.find("#path-migration-editor").exists()).toBe(false);
  });
});

describe("SettingsPage recommend section", () => {
  it("renders RecommendationSettings with loaded profile/archive state and jumps to AI setup", async () => {
    setInvokeHandler("get_preferences", () => preferencesResponseFixture({
      recommendation: {
        hasSignal: true,
        stats: { rated: 3, positive: 2, negative: 1, neutral: 0 },
        positiveTags: ["ai"],
        negativeTags: ["crypto"],
      },
      hiddenCount: 1,
      recommendationProfile: {
        keywords: ["ai", "health"],
        description: "focus on methods",
        aiEnabled: false,
        aiError: null,
        updatedAt: "2026-06-01T00:00:00Z",
      },
      archives: [{
        id: "arch-1",
        label: "June ratings",
        source: "auto",
        createdAt: "2026-06-01T00:00:00Z",
        count: 3,
        stats: { positive: 2, negative: 1, neutral: 0 },
        ratings: {},
      }],
      aiConfigured: false,
    }));

    const { wrapper, router } = await mountPage(SettingsPage, {
      route: { name: "settings", query: { section: "recommend" } },
      settleRounds: 8,
    });

    expect(invocationsOf("get_preferences")).toHaveLength(1);
    expect(wrapper.find("#recommend-settings.settings-panel").exists()).toBe(true);
    const settings = wrapper.find("#settings-recommend.recommend-settings");
    expect(settings.exists()).toBe(true);
    expect(settings.find("#preferences-summary").text()).toContain(t("recommendationSettings.ratedCount", { count: 3 }));
    expect(settings.find(".pos-text").text()).toBe("ai");
    expect(settings.find(".neg-text").text()).toBe("crypto");
    const keywords = settings.find("#recommend-keywords-input");
    expect((keywords.element as HTMLInputElement).value).toBe("ai，health");
    expect((settings.find("#recommend-description-input").element as HTMLTextAreaElement).value)
      .toBe("focus on methods");
    expect(settings.findAll("#rating-archives .archive-item")).toHaveLength(1);
    expect(settings.find(".archive-title").text()).toBe("June ratings");

    const configureLink = settings.find("#recommend-ai-settings-link");
    expect(configureLink.exists()).toBe(true);
    await configureLink.trigger("click");
    await settle(6);

    expect(wrapper.find('[data-settings-section="ai"]').classes()).toContain("is-active");
    expect(wrapper.find("#ai-settings-form").exists()).toBe(true);
    expect(router.currentRoute.value.query.section).toBe("ai");
  });
});
