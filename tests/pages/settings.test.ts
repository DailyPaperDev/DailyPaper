import "./setup-mocks";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { enableAutoUnmount, type DOMWrapper } from "@vue/test-utils";
import SettingsPage from "../../src/pages/SettingsPage.vue";
import { joinList, translate as t } from "../../src/i18n";
import { useConfigStore } from "../../src/stores/config";
import { useCollectorStore } from "../../src/stores/collector";
import { useConfirmStore } from "../../src/stores/confirm";
import { useContentStore } from "../../src/stores/content";
import { usePdfStore } from "../../src/stores/pdf";
import { useThemeStore } from "../../src/stores/theme";
import { useUiStore } from "../../src/stores/ui";
import { AI_PROVIDER_PRESETS } from "../../src/domain/aiProviderPresets";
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
import { makeCollectorArxivCategories, makeCollectorBiorxivCategories } from "../unit/helpers";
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

const ARXIV_CATEGORIES = makeCollectorArxivCategories();
const BIORXIV_CATEGORIES = makeCollectorBiorxivCategories();

function modelValues(form: DOMWrapper<Element>): string[] {
  return form.findAll(".ai-model-row").map((row) => {
    const input = row.find<HTMLInputElement>(".ai-model-row__input");
    return input.exists()
      ? input.element.value
      : row.find(".ai-model-row__summary-id").text();
  });
}

async function expandAllModelRows(form: DOMWrapper<Element>): Promise<void> {
  for (const toggle of form.findAll(".ai-model-row__toggle")) {
    if (toggle.attributes("aria-expanded") === "false") await toggle.trigger("click");
  }
}

function modalQuery<T extends Element>(selector: string): T | null {
  return document.body.querySelector<T>(selector);
}

function modalQueryAll<T extends Element>(selector: string): T[] {
  return [...document.body.querySelectorAll<T>(selector)];
}

async function modalClick(action: string): Promise<void> {
  const button = modalQuery<HTMLButtonElement>(`[data-action="${action}"]`);
  expect(button).not.toBeNull();
  button!.click();
  await settle();
}

async function modalSetSearch(value: string): Promise<void> {
  const input = modalQuery<HTMLInputElement>(".provider-model-discovery__search");
  expect(input).not.toBeNull();
  input!.value = value;
  input!.dispatchEvent(new Event("input", { bubbles: true }));
  await settle();
}

async function modalSetCandidate(id: string, checked: boolean): Promise<void> {
  const input = modalQuery<HTMLInputElement>(
    `.ai-model-candidate[data-model-id="${id}"] input[type="checkbox"]`,
  );
  expect(input).not.toBeNull();
  if (input!.checked !== checked) {
    input!.click();
    await settle();
  }
}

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
    get_collector_arxiv_categories: () => ARXIV_CATEGORIES,
    save_collector_arxiv_categories: (args: Record<string, unknown>) => ({
      ...ARXIV_CATEGORIES,
      selected: (args.categories as string[]) ?? [],
      modified: true,
    }),
    get_collector_biorxiv_categories: () => BIORXIV_CATEGORIES,
    save_collector_biorxiv_categories: (args: Record<string, unknown>) => ({
      ...BIORXIV_CATEGORIES,
      selected: (args.categories as string[]) ?? [],
      modified: true,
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
    create_ai_provider: () => ({
      ok: true,
      providers: [providerFixture()],
      defaultId: "provider-1",
      configured: true,
    }),
    delete_ai_provider: () => ({
      ok: true,
      providers: [],
      defaultId: null,
      configured: false,
    }),
    set_default_ai_provider: () => ({
      ok: true,
      providers: [providerFixture()],
      defaultId: "provider-1",
      configured: true,
    }),
    test_ai_provider: () => ({ ok: true }),
    discover_ai_models: () => ({ models: [], truncated: false, total: 0 }),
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
  it("renders the settings shell, grouped nav entries and the default app section", async () => {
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
    const navGroups = nav.findAll(".settings-nav-group");
    expect(navGroups.map((group) => group.attributes("data-nav-group"))).toEqual([
      "application",
      "content",
      "storage",
    ]);
    expect(navGroups.map((group) => group.find(".settings-nav-group-title").text())).toEqual([
      t("settingsPage.navGroups.application"),
      t("settingsPage.navGroups.content"),
      t("settingsPage.navGroups.storage"),
    ]);
    const navItems = nav.findAll(".settings-nav-item");
    expect(navItems.map((item) => item.attributes("data-settings-section"))).toEqual([
      "app",
      "appearance",
      "collector",
      "recommend",
      "ai",
      "data",
    ]);
    expect(navItems.map((item) => item.find(".settings-nav-label").text())).toEqual([
      t("settingsPage.nav.app"),
      t("settingsPage.nav.appearance"),
      t("settingsPage.nav.collector"),
      t("settingsPage.nav.recommend"),
      t("settingsPage.nav.ai"),
      t("settingsPage.nav.data"),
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
    expect(appPanel.find("#settings-feedback-email").text()).toBe("suncoolhotice@gmail.com");
    expect(appPanel.find("#settings-feedback-copy").exists()).toBe(true);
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
    expect(invocationsOf("get_local_paths")).toHaveLength(0);
  });

  it("copies the feedback email and shows a confirmation toast", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(window.navigator, "clipboard", {
      configurable: true,
      value: { writeText },
    });
    const { wrapper, pinia } = await mountPage(SettingsPage, {
      route: { name: "settings" },
      settleRounds: 8,
    });

    await wrapper.find("#settings-feedback-copy").trigger("click");
    await settle();

    expect(writeText).toHaveBeenCalledWith("suncoolhotice@gmail.com");
    expect(useUiStore(pinia).toast).toMatchObject({
      message: t("settingsPage.project.feedbackEmailCopied"),
      isError: false,
    });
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
    expect(panel.findAll(".settings-card")).toHaveLength(7);
    expect(panel.findAll(".settings-group")).toHaveLength(2);
    expect(panel.findAll(".settings-group-title").map((node) => node.text())).toEqual([
      t("settingsPage.collector.sections.scope"),
      t("settingsPage.collector.sections.run"),
    ]);
    expect(panel.find("#collection-preset-settings").exists()).toBe(true);
    expect((panel.find("#collector-concurrency").element as HTMLInputElement).value).toBe("16");
    expect((panel.find("#collector-max-per-source").element as HTMLInputElement).value).toBe("25");
    expect(panel.findAll(".settings-source-row")).toHaveLength(7);
    expect(panel.find(".collect-range").exists()).toBe(true);
    expect(panel.find("#collect-apply-btn").text()).toBe(t("settingsPage.collector.collectNow"));
    expect(panel.find("#schedule-summary").text()).toBe(
      t("stores.collector.scheduleDaily", { times: joinList(["06:00", "12:00"]) }),
    );
    expect(panel.find("#toggle-schedule-btn").exists()).toBe(true);
    expect(panel.find("#toggle-journals-btn").exists()).toBe(true);
    expect(panel.find("#journal-scope-count").text()).toBe(
      t("settingsPage.collector.journalsCount", { selected: 1, total: 3 }),
    );
    const presetSection = panel.find("#collection-preset-settings");
    expect(presetSection.classes()).toContain("collection-preset-section");
    expect(presetSection.classes()).not.toContain("settings-card");
    expect(presetSection.find(".settings-card-title").text()).toBe(t("collectorPresets.title"));
    expect(presetSection.find(".collector-preset-head").exists()).toBe(false);
    const arxivCard = panel.find("#arxiv-category-settings");
    expect(arxivCard.exists()).toBe(true);
    expect(arxivCard.findAll(".collector-journal-item input").map((input) => (input.element as HTMLInputElement).value))
      .toEqual(["cs.LG", "cs.CV", "stat.ML", "q-bio.GN"]);
    expect(arxivCard.findAll(".collector-journal-item input").map((input) => (input.element as HTMLInputElement).checked))
      .toEqual([true, false, false, true]);
    const biorxivCard = panel.find("#biorxiv-category-settings");
    expect(biorxivCard.exists()).toBe(true);
    expect(biorxivCard.findAll(".collector-journal-item input").map((input) => (input.element as HTMLInputElement).value))
      .toEqual(BIORXIV_CATEGORIES.available);
    expect(biorxivCard.findAll(".collector-journal-item input").map((input) => (input.element as HTMLInputElement).checked))
      .toEqual([true, true, true, true, true]);
    const journals = panel.find(".collector-journals:not(.arxiv-categories):not(.biorxiv-categories)");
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

    // Typing updates only the local draft; leaving the field commits it.
    const concurrencyInput = panel.find("#collector-concurrency");
    (concurrencyInput.element as HTMLInputElement).value = "20";
    await concurrencyInput.trigger("input");
    await settle(6);
    expect(config.config.collector.concurrency).toBe(16);
    await concurrencyInput.trigger("change");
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
    } | undefined)?.collector.sources).toMatchObject({
      europepmc: false,
      pubmed: true,
      biorxiv: true,
      arxiv: true,
      openalex: true,
      frontiers: true,
      mdpi: true,
    });

    // Schedule editor toggles from URL parameter and persists added times.
    expect(panel.find("#schedule-summary").exists()).toBe(true);
    await panel.find("#toggle-schedule-btn").trigger("click");
    await settle(4);
    expect(panel.find("#schedule-editor").exists()).toBe(true);
    const timeInputs = panel.findAll("#schedule-editor .schedule-row input");
    expect(timeInputs.map((input) => (input.element as HTMLInputElement).value)).toEqual(["06:00", "12:00"]);
    (timeInputs[0].element as HTMLInputElement).value = "07:30";
    await timeInputs[0].trigger("input");
    await settle(6);
    expect(invocationsOf("update_collector_schedule")).toHaveLength(0);
    await timeInputs[0].trigger("change");
    await settle(6);
    expect(invocationsOf("update_collector_schedule").at(-1)?.args).toMatchObject({
      times: ["07:30", "12:00"],
      enabled: true,
    });
    await panel.find("#add-schedule-time-btn").trigger("click");
    await settle(6);
    expect(invocationsOf("update_collector_schedule").at(-1)?.args).toMatchObject({
      times: ["07:30", "12:00", "06:00"],
      enabled: true,
    });
    expect(panel.findAll("#schedule-editor .schedule-row input").map((input) => (input.element as HTMLInputElement).value))
      .toEqual(["07:30", "12:00", "06:00"]);

    // Individual journal checkbox changes save immediately.
    const journalCheckboxes = panel.findAll(
      ".collector-journals:not(.arxiv-categories):not(.biorxiv-categories) .collector-journal-item input",
    );
    await journalCheckboxes[2].setValue(true);
    await settle(6);
    expect(invocationsOf("save_collector_journals").at(-1)?.args).toMatchObject({
      journals: ["Nature", "Cell"],
    });

    // Journal shortcuts save immediately.
    const journalButtons = panel.findAll(
      ".collector-journals:not(.arxiv-categories):not(.biorxiv-categories) .settings-actions .text-btn",
    );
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
    expect(invocationsOf("save_collector_arxiv_categories").at(-1)?.args).toMatchObject({
      categories: ARXIV_CATEGORIES.selected,
    });
    expect(invocationsOf("save_collector_biorxiv_categories").at(-1)?.args).toMatchObject({
      categories: BIORXIV_CATEGORIES.selected,
    });
    const trigger = invocationsOf("trigger_collect").at(-1);
    expect(trigger?.args).toMatchObject({ apply: true, range: { days: 30 } });
    expect(panel.find("#collect-apply-btn").attributes("disabled")).toBeDefined();
    expect(panel.find("#collect-apply-btn").text()).toBe(t("settingsPage.collector.collecting"));
  });

  it("loads and persists selected arXiv categories", async () => {
    const { wrapper } = await mountPage(SettingsPage, {
      route: { name: "settings", query: { section: "collector" } },
      settleRounds: 8,
    });
    const card = wrapper.find("#arxiv-category-settings");
    expect(card.exists()).toBe(true);
    expect(invocationsOf("get_collector_arxiv_categories")).toHaveLength(1);

    const inputs = card.findAll<HTMLInputElement>(".collector-journal-item input");
    await inputs[1].setValue(true);
    await settle(6);

    expect(invocationsOf("save_collector_arxiv_categories").at(-1)?.args).toMatchObject({
      categories: ["cs.LG", "q-bio.GN", "cs.CV"],
    });
    expect(inputs[1].element.checked).toBe(true);
  });

  it("lets readers remove every arXiv category and blocks collection until one is selected", async () => {
    const { wrapper, pinia } = await mountPage(SettingsPage, {
      route: { name: "settings", query: { section: "collector" } },
      settleRounds: 8,
    });
    const card = wrapper.find("#arxiv-category-settings");
    const collector = useCollectorStore(pinia);

    await card.get<HTMLInputElement>('.collector-journal-item input[value="cs.LG"]').setValue(false);
    await settle(6);
    expect(collector.selectedArxivCategories).toEqual(["q-bio.GN"]);
    expect(invocationsOf("save_collector_arxiv_categories").at(-1)?.args).toMatchObject({
      categories: ["q-bio.GN"],
    });

    await card.get<HTMLInputElement>('.collector-journal-item input[value="q-bio.GN"]').setValue(false);
    await settle(6);
    expect(collector.selectedArxivCategories).toEqual([]);
    expect(card.get(".collector-category-hint").classes()).toContain("is-error");
    expect(invocationsOf("save_collector_arxiv_categories")).toHaveLength(1);

    await wrapper.find("#collect-apply-btn").trigger("click");
    await settle(4);
    expect(invocationsOf("trigger_collect")).toHaveLength(0);
    expect(useUiStore(pinia).toast).toMatchObject({
      isError: true,
      message: t("settingsPage.toasts.needArxivCategory"),
    });
  });

  it("blocks collection when no journal is selected", async () => {
    const { wrapper, pinia } = await mountPage(SettingsPage, {
      route: { name: "settings", query: { section: "collector" } },
      settleRounds: 8,
    });
    const journalCard = wrapper.find("#journal-scope-settings");
    const clear = journalCard.findAll(".settings-actions .text-btn")
      .find((button) => button.text() === t("settingsPage.collector.clear"));
    expect(clear).toBeDefined();
    await clear!.trigger("click");
    await settle(4);
    expect(useCollectorStore(pinia).selectedJournals).toEqual([]);
    expect(useUiStore(pinia).toast).toMatchObject({
      isError: true,
      message: t("settingsPage.toasts.keepOneJournal"),
    });

    await wrapper.find("#collect-apply-btn").trigger("click");
    await settle(4);
    expect(invocationsOf("trigger_collect")).toHaveLength(0);
    expect(invocationsOf("save_collector_journals")).toHaveLength(0);
    expect(useUiStore(pinia).toast).toMatchObject({
      isError: true,
      message: t("settingsPage.toasts.needJournal"),
    });
  });

  it("combines multiple professional presets and clears preset state after manual edits", async () => {
    const { wrapper, pinia } = await mountPage(SettingsPage, {
      route: { name: "settings", query: { section: "collector" } },
      settleRounds: 8,
    });
    const panel = wrapper.find("#collector-settings");
    const presetSection = panel.find("#collection-preset-settings");
    const collector = useCollectorStore(pinia);
    expect(presetSection.find(".collector-preset-head").exists()).toBe(false);

    const fields = presetSection.findAll(".collector-preset-field");
    expect(fields.map((field) => field.text())).toEqual([
      "生命科学",
      "物理学",
      "数学",
      "计算机与人工智能",
      "化学",
      "工程与技术",
      "经济与金融",
    ]);
    await fields[1].trigger("click");
    expect(presetSection.findAll(".collector-preset-option strong").map((node) => node.text())).toEqual(
      expect.arrayContaining(["力学", "电磁学与光学", "凝聚态物理"]),
    );

    await fields[0].trigger("click");
    const applyMolecularCell = presetSection.get(
      `[aria-label="${t("collectorPresets.applyAria", { name: "分子与细胞生物学" })}"]`,
    );
    await applyMolecularCell.trigger("click");
    await settle(8);

    expect(applyMolecularCell.attributes("aria-pressed")).toBe("true");
    expect(invocationsOf("save_collector_journals").at(-1)?.args).toMatchObject({
      journals: ["Nature", "Science", "Cell"],
    });
    expect(invocationsOf("save_collector_biorxiv_categories").at(-1)?.args).toMatchObject({
      categories: ["Molecular Biology", "Cell Biology"],
    });
    expect(invocationsOf("save_collector_arxiv_categories")).toHaveLength(0);

    await presetSection.findAll(".collector-preset-field")[3].trigger("click");
    const machineLearning = presetSection.get(
      `[aria-label="${t("collectorPresets.applyAria", { name: "机器学习与人工智能" })}"]`,
    );
    await machineLearning.trigger("click");
    await settle(8);

    expect(machineLearning.attributes("aria-pressed")).toBe("true");
    expect(collector.selectedJournals).toEqual(["Nature", "Science", "Cell"]);
    expect(collector.selectedArxivCategories).toEqual(["cs.LG", "stat.ML", "cs.CV"]);
    expect(collector.selectedBiorxivCategories).toEqual(["Molecular Biology", "Cell Biology"]);
    expect(invocationsOf("save_collector_journals").at(-1)?.args).toMatchObject({
      journals: ["Nature", "Science", "Cell"],
    });
    expect(invocationsOf("save_collector_arxiv_categories").at(-1)?.args).toMatchObject({
      categories: ["cs.LG", "stat.ML", "cs.CV"],
    });

    await presetSection.findAll(".collector-preset-field")[0].trigger("click");
    expect(presetSection.get(
      `[aria-label="${t("collectorPresets.applyAria", { name: "分子与细胞生物学" })}"]`,
    ).attributes("aria-pressed")).toBe("true");

    const journalInputs = panel.findAll<HTMLInputElement>(
      ".collector-journals:not(.arxiv-categories):not(.biorxiv-categories) .collector-journal-item input",
    );
    expect(journalInputs.every((input) => input.element.checked)).toBe(true);
    await journalInputs[0].setValue(false);
    await settle(6);

    expect(invocationsOf("save_collector_journals").at(-1)?.args).toMatchObject({
      journals: ["Science", "Cell"],
    });
    expect(presetSection.get(
      `[aria-label="${t("collectorPresets.applyAria", { name: "分子与细胞生物学" })}"]`,
    ).attributes("aria-pressed")).toBe("false");
    await presetSection.findAll(".collector-preset-field")[3].trigger("click");
    expect(presetSection.get(
      `[aria-label="${t("collectorPresets.applyAria", { name: "机器学习与人工智能" })}"]`,
    ).attributes("aria-pressed")).toBe("false");
  });

  it("toggles presets off on a second click and removes their contributions from the union", async () => {
    const { wrapper, pinia } = await mountPage(SettingsPage, {
      route: { name: "settings", query: { section: "collector" } },
      settleRounds: 8,
    });
    const collector = useCollectorStore(pinia);
    const presetSection = wrapper.find("#collection-preset-settings");

    await presetSection.get(
      `[aria-label="${t("collectorPresets.applyAria", { name: "分子与细胞生物学" })}"]`,
    ).trigger("click");
    await settle(8);
    expect(collector.selectedBiorxivCategories).toEqual(["Molecular Biology", "Cell Biology"]);

    await presetSection.findAll(".collector-preset-field")[3].trigger("click");
    const machineLearning = presetSection.get(
      `[aria-label="${t("collectorPresets.applyAria", { name: "机器学习与人工智能" })}"]`,
    );
    await machineLearning.trigger("click");
    await settle(8);

    expect(collector.selectedJournals).toEqual(["Nature", "Science", "Cell"]);
    expect(collector.selectedArxivCategories).toEqual(["cs.LG", "stat.ML", "cs.CV"]);
    expect(collector.selectedBiorxivCategories).toEqual(["Molecular Biology", "Cell Biology"]);
    expect(invocationsOf("save_collector_arxiv_categories").at(-1)?.args).toMatchObject({
      categories: ["cs.LG", "stat.ML", "cs.CV"],
    });

    await machineLearning.trigger("click");
    await settle(8);
    expect(machineLearning.attributes("aria-pressed")).toBe("false");
    expect(collector.selectedArxivCategories).toEqual([]);
    expect(collector.selectedJournals).toEqual(["Nature", "Science", "Cell"]);
    expect(collector.selectedBiorxivCategories).toEqual(["Molecular Biology", "Cell Biology"]);
    expect(invocationsOf("save_collector_arxiv_categories")).toHaveLength(1);

    await presetSection.findAll(".collector-preset-field")[0].trigger("click");
    const molecularCell = presetSection.get(
      `[aria-label="${t("collectorPresets.applyAria", { name: "分子与细胞生物学" })}"]`,
    );
    expect(molecularCell.attributes("aria-pressed")).toBe("true");
    await molecularCell.trigger("click");
    await settle(8);

    expect(molecularCell.attributes("aria-pressed")).toBe("false");
    expect(collector.selectedJournals).toEqual([]);
    expect(collector.selectedArxivCategories).toEqual([]);
    expect(collector.selectedBiorxivCategories).toEqual([]);
    const savedJournalArgs = invocationsOf("save_collector_journals")
      .map((invocation) => invocation.args?.journals as string[]);
    const savedBiorxivArgs = invocationsOf("save_collector_biorxiv_categories")
      .map((invocation) => invocation.args?.categories as string[]);
    expect(savedJournalArgs.length).toBeGreaterThan(0);
    expect(savedJournalArgs.every((journals) => journals.length > 0)).toBe(true);
    expect(savedBiorxivArgs.length).toBeGreaterThan(0);
    expect(savedBiorxivArgs.every((categories) => categories.length > 0)).toBe(true);
  });

  it("highlights a preset that matches the saved selection when settings opens", async () => {
    setInvokeHandler("get_collector_journals", () => ({ ...JOURNALS, selected: JOURNALS.available }));
    setInvokeHandler(
      "get_collector_biorxiv_categories",
      () => makeCollectorBiorxivCategories({ selected: ["Molecular Biology", "Cell Biology"] }),
    );
    const { wrapper } = await mountPage(SettingsPage, {
      route: { name: "settings", query: { section: "collector" } },
      settleRounds: 8,
    });
    const presetSection = wrapper.find("#collection-preset-settings");
    expect(presetSection.get(
      `[aria-label="${t("collectorPresets.applyAria", { name: "分子与细胞生物学" })}"]`,
    ).attributes("aria-pressed")).toBe("true");
  });

  it("loads and persists selected bioRxiv categories", async () => {
    setInvokeHandler(
      "get_collector_biorxiv_categories",
      () => makeCollectorBiorxivCategories({ selected: ["Genomics", "Cell Biology"] }),
    );
    const { wrapper } = await mountPage(SettingsPage, {
      route: { name: "settings", query: { section: "collector" } },
      settleRounds: 8,
    });
    const card = wrapper.find("#biorxiv-category-settings");
    expect(card.exists()).toBe(true);
    expect(invocationsOf("get_collector_biorxiv_categories")).toHaveLength(1);

    const inputs = card.findAll<HTMLInputElement>(".collector-journal-item input");
    expect(inputs.map((input) => input.element.checked)).toEqual([false, true, false, false, true]);
    await inputs[0].setValue(true);
    await settle(6);

    expect(invocationsOf("save_collector_biorxiv_categories").at(-1)?.args).toMatchObject({
      categories: ["Genomics", "Cell Biology", "Bioinformatics"],
    });
    expect(inputs[0].element.checked).toBe(true);
  });

  it("requires bioRxiv categories before starting collection", async () => {
    setInvokeHandler(
      "get_collector_biorxiv_categories",
      () => makeCollectorBiorxivCategories({ selected: [] }),
    );
    const { wrapper, pinia } = await mountPage(SettingsPage, {
      route: { name: "settings", query: { section: "collector" } },
      settleRounds: 8,
    });

    await wrapper.find("#collect-apply-btn").trigger("click");
    await settle(4);
    expect(invocationsOf("trigger_collect")).toHaveLength(0);
    expect(useUiStore(pinia).toast).toMatchObject({
      isError: true,
      message: t("settingsPage.toasts.needBiorxivCategory"),
    });
  });
});

describe("SettingsPage AI and data sections", () => {
  it("keeps the add AI service card collapsed by default until requested", async () => {
    setInvokeHandler("get_ai_providers", () => ({
      ok: true,
      providers: [],
      defaultId: null,
      configured: false,
    }));
    const { wrapper, router } = await mountPage(SettingsPage, {
      route: { name: "settings", query: { section: "ai" } },
      settleRounds: 8,
      beforeMount: () => {
        useContentStore().applyBootstrap(bootstrapFixture({ aiConfigured: false }));
      },
    });

    expect(wrapper.find('.ai-provider-card[data-provider-id="new"]').exists()).toBe(false);
    expect(wrapper.find("form#provider-form").exists()).toBe(false);
    expect(router.currentRoute.value.query.provider).toBeUndefined();
    const add = wrapper.find(".ai-providers__add");
    expect(add.exists()).toBe(true);
    expect(add.text()).toBe(t("settingsPage.ai.add"));

    await add.trigger("click");
    await settle(6);
    expect(wrapper.find('.ai-provider-card[data-provider-id="new"]').exists()).toBe(true);
    expect(wrapper.find("form#provider-form").exists()).toBe(true);
    expect(router.currentRoute.value.query.provider).toBe("new");
  });

  it("renders AI features and provider cards, then opens the inline editor", async () => {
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
    expect(toggles.findAll(".ai-feature-toggle")).toHaveLength(6);
    expect(toggles.findAll(".ai-feature-name").map((label) => label.text())).toEqual([
      t("settingsPage.ai.featureTranslation"),
      t("settingsPage.ai.featureInsights"),
      t("settingsPage.ai.featureRecommendation"),
      t("settingsPage.ai.featureAgentFollowUps"),
      t("settingsPage.ai.featureAgentMemory"),
      t("settingsPage.ai.featureAgentAutoCompact"),
    ]);
    expect((panel.find("#ai-feature-translation").element as HTMLInputElement).checked).toBe(true);
    expect((panel.find("#ai-feature-insights").element as HTMLInputElement).checked).toBe(false);
    expect((panel.find("#ai-feature-agent-follow-ups").element as HTMLInputElement).checked).toBe(true);
    expect((panel.find("#ai-feature-agent-memory").element as HTMLInputElement).checked).toBe(true);
    expect((panel.find("#ai-feature-agent-auto-compact").element as HTMLInputElement).checked).toBe(true);
    await panel.find("#ai-feature-insights").setValue(true);
    await settle(6);
    expect(invocationsOf("save_ai_features").at(-1)?.args).toMatchObject({
      features: { insights: true },
    });
    expect((panel.find("#ai-feature-insights").element as HTMLInputElement).checked).toBe(true);
    await panel.find("#ai-feature-agent-follow-ups").setValue(false);
    await settle(6);
    expect(invocationsOf("save_ai_features").at(-1)?.args).toMatchObject({
      features: { agentFollowUps: false },
    });
    expect((panel.find("#ai-feature-agent-follow-ups").element as HTMLInputElement).checked).toBe(false);
    await panel.find("#ai-feature-agent-memory").setValue(false);
    await settle(6);
    expect(invocationsOf("save_ai_features").at(-1)?.args).toMatchObject({
      features: { agentMemory: false },
    });
    expect((panel.find("#ai-feature-agent-memory").element as HTMLInputElement).checked).toBe(false);
    await panel.find("#ai-feature-agent-auto-compact").setValue(false);
    await settle(6);
    expect(invocationsOf("save_ai_features").at(-1)?.args).toMatchObject({
      features: { agentAutoCompact: false },
    });
    expect((panel.find("#ai-feature-agent-auto-compact").element as HTMLInputElement).checked).toBe(false);

    const card = panel.find('.ai-provider-card[data-provider-id="provider-1"]');
    expect(card.exists()).toBe(true);
    expect(card.find(".ai-provider-card__name").text()).toBe("OpenAI Compatible");
    expect(card.findAll(".ai-provider-card__tag").map((tag) => tag.text())).toEqual([
      t("settingsPage.ai.providerTypeResponses"),
      t("settingsPage.ai.defaultBadge"),
    ]);
    expect(card.find(".ai-provider-card__dot.is-configured").attributes("aria-label"))
      .toBe(t("settingsPage.ai.credentialConfigured"));
    const actionTexts = card.findAll(".ai-provider-card__actions .ai-provider-card__action")
      .map((button) => button.text());
    expect(actionTexts).toEqual([
      t("settingsPage.ai.test"),
      t("settingsPage.ai.edit"),
      t("settingsPage.ai.delete"),
    ]);

    const editButton = card.findAll(".ai-provider-card__actions .ai-provider-card__action")
      .find((button) => button.text() === t("settingsPage.ai.edit"));
    await editButton!.trigger("click");
    await settle(6);
    const form = card.find("form#provider-form.ai-provider-editor");
    expect(form.exists()).toBe(true);
    expect(card.classes()).toContain("is-open");
    expect(router.currentRoute.value.query.provider).toBe("provider-1");
    expect(form.find(".ai-key-display__value").text()).toBe("sk-...abcd");
    expect(form.find("#ai-api-key-input").exists()).toBe(false);
    expect(form.findAll(".ai-model-row__summary-id").map((node) => node.text()))
      .toEqual(["gpt-4o-mini"]);
    expect(form.find(".ai-model-row__input").exists()).toBe(false);

    const cancel = form.find(".ai-provider-editor__cancel");
    await cancel.trigger("click");
    await settle(6);
    expect(panel.find("#provider-form").exists()).toBe(false);
    expect(router.currentRoute.value.query.provider).toBeUndefined();
    expect(invocationsOf("update_ai_provider")).toHaveLength(0);

    const deleteButton = card.findAll(".ai-provider-card__actions .ai-provider-card__action")
      .find((button) => button.text() === t("settingsPage.ai.delete"));
    await deleteButton!.trigger("click");
    await settle(2);
    const confirm = useConfirmStore(pinia);
    expect(confirm.current?.message).toBe(t("stores.settings.deleteConfirm"));
    confirm.accept();
    await settle(6);
    expect(invocationsOf("delete_ai_provider").at(-1)?.args).toMatchObject({ providerId: "provider-1" });
  });

  it("saves an updated API key and preserves a blank key when editing", async () => {
    const { wrapper, pinia, router } = await mountPage(SettingsPage, {
      route: { name: "settings", query: { section: "ai", provider: "provider-1" } },
      settleRounds: 8,
      beforeMount: () => {
        useContentStore().applyBootstrap(bootstrapFixture({ aiConfigured: true }));
      },
    });

    const form = wrapper.find("form#provider-form.ai-provider-editor");
    expect(form.exists()).toBe(true);
    await form.find(`[aria-label="${t("settingsPage.ai.apiKeyReplace")}"]`).trigger("click");
    const keyInput = form.find("#ai-api-key-input");
    expect((keyInput.element as HTMLInputElement).value).toBe("");
    const save = form.find(".ai-provider-editor__save");
    expect(save.attributes("disabled")).toBeUndefined();
    await keyInput.setValue("sk-new-key");
    await settle();
    await form.trigger("submit");
    await settle(6);
    expect(invocationsOf("update_ai_provider").at(-1)?.args).toMatchObject({
      providerId: "provider-1",
      input: expect.objectContaining({
        apiKey: "sk-new-key",
        models: ["gpt-4o-mini"],
      }),
    });
    expect(invocationsOf("update_ai_provider").at(-1)?.args?.input).not.toHaveProperty("clearApiKey");
    expect(useUiStore(pinia).toast).toMatchObject({
      message: t("stores.settings.providerSaved"),
      visible: true,
      isError: false,
    });
    expect(wrapper.find("#provider-form").exists()).toBe(false);
    expect(router.currentRoute.value.query.provider).toBeUndefined();

    const { wrapper: second } = await mountPage(SettingsPage, {
      route: { name: "settings", query: { section: "ai", provider: "provider-1" } },
      settleRounds: 8,
      beforeMount: () => {
        useContentStore().applyBootstrap(bootstrapFixture({ aiConfigured: true }));
      },
    });
    const secondForm = second.find("form#provider-form.ai-provider-editor");
    await secondForm.trigger("submit");
    await settle(6);
    const blankKeyInput = invocationsOf("update_ai_provider").at(-1)?.args?.input as Record<string, unknown>;
    expect(blankKeyInput).toMatchObject({ apiKey: "", models: ["gpt-4o-mini"] });
    expect(blankKeyInput).not.toHaveProperty("clearApiKey");
  });

  it("stages clearing an existing API key and submits clearApiKey", async () => {
    const { wrapper } = await mountPage(SettingsPage, {
      route: { name: "settings", query: { section: "ai", provider: "provider-1" } },
      settleRounds: 8,
      beforeMount: () => {
        useContentStore().applyBootstrap(bootstrapFixture({ aiConfigured: true }));
      },
    });

    const form = wrapper.find("form#provider-form.ai-provider-editor");
    await form.find(`[aria-label="${t("settingsPage.ai.apiKeyClear")}"]`).trigger("click");
    const keyInput = form.find("#ai-api-key-input");
    expect((keyInput.element as HTMLInputElement).value).toBe("");
    expect((keyInput.element as HTMLInputElement).placeholder)
      .toBe(t("settingsPage.ai.apiKeyClearPending"));
    await form.trigger("submit");
    await settle(6);
    expect(invocationsOf("update_ai_provider").at(-1)?.args).toMatchObject({
      providerId: "provider-1",
      input: expect.objectContaining({ apiKey: "", clearApiKey: true }),
    });
  });

  it("requires an API key when creating a provider and validates the model list", async () => {
    setInvokeHandler("get_ai_providers", () => ({
      ok: true,
      providers: [providerFixture({ models: ["gpt-4o", "gpt-4.1"] })],
      defaultId: "provider-1",
      configured: true,
    }));
    const { wrapper, router } = await mountPage(SettingsPage, {
      route: { name: "settings", query: { section: "ai" } },
      settleRounds: 8,
      beforeMount: () => {
        useContentStore().applyBootstrap(bootstrapFixture({ aiConfigured: true }));
      },
    });

    const card = wrapper.find('.ai-provider-card[data-provider-id="provider-1"]');
    await card.findAll(".ai-provider-card__action")
      .find((button) => button.text() === t("settingsPage.ai.edit"))!.trigger("click");
    await settle(6);
    let form = wrapper.find("form#provider-form.ai-provider-editor");
    await expandAllModelRows(form);
    expect(modelValues(form))
      .toEqual(["gpt-4o-mini", "gpt-4o", "gpt-4.1"]);

    await form.find(".ai-model-add-btn").trigger("click");
    await settle();
    expect(modelValues(form)).toEqual(["gpt-4o-mini", "gpt-4o", "gpt-4.1", ""]);
    expect(form.find(".ai-model-error").text()).toBe(t("settingsPage.ai.modelEmptyError"));
    expect(form.find(".ai-provider-editor__save").attributes("disabled")).toBeDefined();
    await form.findAll(".ai-model-row__input").at(-1)!.setValue("gpt-4.5");
    await settle();
    expect(form.find(".ai-model-error").exists()).toBe(false);
    expect(form.find(".ai-provider-editor__save").attributes("disabled")).toBeUndefined();

    await form.findAll(".ai-model-default-btn")[1].trigger("click");
    await settle();
    expect(modelValues(form))
      .toEqual(["gpt-4o", "gpt-4o-mini", "gpt-4.1", "gpt-4.5"]);
    await form.findAll(".ai-model-remove-btn")[2].trigger("click");
    await settle();
    expect(modelValues(form))
      .toEqual(["gpt-4o", "gpt-4o-mini", "gpt-4.5"]);
    await form.trigger("submit");
    await settle(6);
    expect(invocationsOf("update_ai_provider").at(-1)?.args).toMatchObject({
      providerId: "provider-1",
      input: expect.objectContaining({
        model: "gpt-4o",
        models: ["gpt-4o", "gpt-4o-mini", "gpt-4.5"],
      }),
    });

    await wrapper.find(".ai-providers__add").trigger("click");
    await settle(6);
    const newCard = wrapper.find('.ai-provider-card[data-provider-id="new"]');
    expect(newCard.exists()).toBe(true);
    form = newCard.find("form#provider-form.ai-provider-editor");
    expect(router.currentRoute.value.query.provider).toBe("new");
    expect(form.find(".ai-provider-editor__note").text()).toBe(t("settingsPage.ai.modelEmptyError"));
    await form.find(".ai-model-row__input").setValue("gpt-4o-mini");
    await settle();
    expect(form.find(".ai-provider-editor__note").text()).toBe(t("settingsPage.ai.apiKeyRequired"));
    expect(form.find(".ai-provider-editor__save").attributes("disabled")).toBeDefined();
    await form.find("#ai-api-key-input").setValue("sk-create");
    await settle();
    expect(form.find(".ai-provider-editor__note").exists()).toBe(false);
    expect(form.find(".ai-provider-editor__save").attributes("disabled")).toBeUndefined();
    await form.trigger("submit");
    await settle(6);
    expect(invocationsOf("create_ai_provider").at(-1)?.args).toMatchObject({
      input: expect.objectContaining({
        name: "OpenAI Compatible",
        providerType: "openai-compatible",
        model: "gpt-4o-mini",
        apiKey: "sk-create",
      }),
    });
    expect(wrapper.find("#provider-form").exists()).toBe(false);
    expect(router.currentRoute.value.query.provider).toBeUndefined();
  });

  it("edits model limits and keeps specs synchronized across rename, default change and removal", async () => {
    setInvokeHandler("get_ai_providers", () => ({
      ok: true,
      providers: [providerFixture({
        models: ["gpt-4o", "gpt-4.1"],
        modelSpecs: [
          { id: "gpt-4o-mini", contextWindow: 128000, maxOutputTokens: 8192 },
          { id: "gpt-4o", contextWindow: 256000 },
          { id: "gpt-4.1", contextWindow: 1000000, maxOutputTokens: 32768 },
        ],
      })],
      defaultId: "provider-1",
      configured: true,
    }));
    const { wrapper } = await mountPage(SettingsPage, {
      route: { name: "settings", query: { section: "ai", provider: "provider-1" } },
      settleRounds: 8,
      beforeMount: () => {
        useContentStore().applyBootstrap(bootstrapFixture({ aiConfigured: true }));
      },
    });

    const form = wrapper.find("form#provider-form.ai-provider-editor");
    await expandAllModelRows(form);
    const limitValue = (row: ReturnType<typeof form.findAll>[number], field: string) => (
      row.find<HTMLInputElement>(`[data-limit-field="${field}"]`).element.value
    );
    let rows = form.findAll(".ai-model-row");
    expect(rows.map((row) => limitValue(row, "contextWindow"))).toEqual([
      "128000", "256000", "1000000",
    ]);
    expect(rows.map((row) => limitValue(row, "maxOutputTokens"))).toEqual(["8192", "", "32768"]);

    await rows[0].find('[data-limit-field="contextWindow"]').setValue("200000");
    await settle();
    await rows[0].find('[data-limit-field="maxOutputTokens"]').setValue("12000");
    await settle();

    await form.findAll(".ai-model-default-btn")[1].trigger("click");
    await settle();
    rows = form.findAll(".ai-model-row");
    expect(rows.map((row) => (row.find(".ai-model-row__input").element as HTMLInputElement).value))
      .toEqual(["gpt-4o", "gpt-4o-mini", "gpt-4.1"]);
    expect(rows.map((row) => limitValue(row, "contextWindow"))).toEqual([
      "256000", "200000", "1000000",
    ]);
    expect(rows.map((row) => limitValue(row, "maxOutputTokens"))).toEqual(["", "12000", "32768"]);

    await rows[1].find(".ai-model-row__input").setValue("gpt-4o-mini-renamed");
    await settle();
    await form.findAll(".ai-model-remove-btn")[2].trigger("click");
    await settle();
    rows = form.findAll(".ai-model-row");
    expect(rows.map((row) => (row.find(".ai-model-row__input").element as HTMLInputElement).value))
      .toEqual(["gpt-4o", "gpt-4o-mini-renamed"]);
    expect(rows.map((row) => limitValue(row, "contextWindow"))).toEqual(["256000", "200000"]);

    await form.trigger("submit");
    await settle(6);
    expect(invocationsOf("update_ai_provider").at(-1)?.args).toMatchObject({
      providerId: "provider-1",
      input: expect.objectContaining({
        model: "gpt-4o",
        models: ["gpt-4o", "gpt-4o-mini-renamed"],
        modelSpecs: [
          { id: "gpt-4o", contextWindow: 256000 },
          { id: "gpt-4o-mini-renamed", contextWindow: 200000, maxOutputTokens: 12000 },
        ],
      }),
    });
  });

  it("blocks saving invalid model limits and displays validation feedback", async () => {
    setInvokeHandler("get_ai_providers", () => ({
      ok: true,
      providers: [providerFixture({
        modelSpecs: [{ id: "gpt-4o-mini", contextWindow: 8192, maxOutputTokens: 4096 }],
      })],
      defaultId: "provider-1",
      configured: true,
    }));
    const { wrapper } = await mountPage(SettingsPage, {
      route: { name: "settings", query: { section: "ai", provider: "provider-1" } },
      settleRounds: 8,
      beforeMount: () => {
        useContentStore().applyBootstrap(bootstrapFixture({ aiConfigured: true }));
      },
    });

    const form = wrapper.find("form#provider-form.ai-provider-editor");
    await expandAllModelRows(form);
    const contextInput = form.find('[data-limit-field="contextWindow"]');
    const maxOutputInput = form.find('[data-limit-field="maxOutputTokens"]');
    await maxOutputInput.setValue("8192");
    await settle();

    expect(form.find(".ai-model-error").text())
      .toBe(t("settingsPage.ai.modelSpecOutputLessThanContextError"));
    expect(form.find(".ai-provider-editor__note").text())
      .toBe(t("settingsPage.ai.modelSpecOutputLessThanContextError"));
    expect(maxOutputInput.attributes("aria-invalid")).toBe("true");
    expect(form.find(".ai-provider-editor__save").attributes("disabled")).toBeDefined();
    await form.trigger("submit");
    await settle(4);
    expect(invocationsOf("update_ai_provider")).toHaveLength(0);

    await contextInput.setValue("0");
    await settle();
    expect(form.find(".ai-model-error").text()).toBe(
      t("settingsPage.ai.modelSpecPositiveIntegerError", { field: t("settingsPage.ai.contextWindow") }),
    );
    expect(contextInput.attributes("aria-invalid")).toBe("true");
  });

  it("restores the advanced fold from the URL and submits the edited Base URL", async () => {
    const { wrapper, router } = await mountPage(SettingsPage, {
      route: { name: "settings", query: { section: "ai", provider: "provider-1", advanced: "1" } },
      settleRounds: 8,
      beforeMount: () => {
        useContentStore().applyBootstrap(bootstrapFixture({ aiConfigured: true }));
      },
    });

    const form = wrapper.find("form#provider-form.ai-provider-editor");
    expect(form.exists()).toBe(true);
    const foldBody = form.find(".ai-provider-editor__advanced .settings-fold__body");
    expect(foldBody.attributes("hidden")).toBeUndefined();
    const baseUrl = form.find(".ai-provider-editor__advanced input.ai-input");
    expect((baseUrl.element as HTMLInputElement).value).toBe("https://api.openai.com/v1");
    await baseUrl.setValue("https://proxy.example/v1");
    await form.trigger("submit");
    await settle(6);
    expect(invocationsOf("update_ai_provider").at(-1)?.args).toMatchObject({
      providerId: "provider-1",
      input: expect.objectContaining({ baseUrl: "https://proxy.example/v1" }),
    });
    expect(router.currentRoute.value.query.advanced).toBeUndefined();
  });

  it("fills preset fields and clears discovered candidates when switching presets", async () => {
    setInvokeHandler("discover_ai_models", () => ({
      models: [{ id: "model-a" }, { id: "model-b" }],
      truncated: false,
      total: 2,
    }));
    const { wrapper } = await mountPage(SettingsPage, {
      route: { name: "settings", query: { section: "ai" } },
      settleRounds: 8,
      beforeMount: () => {
        useContentStore().applyBootstrap(bootstrapFixture({ aiConfigured: true }));
      },
    });

    await wrapper.find(".ai-providers__add").trigger("click");
    await settle(6);
    const form = wrapper.find("form#provider-form.ai-provider-editor");
    await form.find("#ai-api-key-input").setValue("sk-preset");
    await form.find('[data-action="discover-models"]').trigger("click");
    await settle(6);
    expect(modalQuery(".provider-model-discovery__dialog")).not.toBeNull();
    await modalClick("apply-models");
    expect(modelValues(form))
      .toEqual(["model-a", "model-b"]);

    await form.find("#ai-provider-preset").trigger("click");
    await settle(2);
    const preset = AI_PROVIDER_PRESETS.find((item) => item.id === "deepseek");
    expect(preset).toBeDefined();
    const presetOption = [...document.body.querySelectorAll<HTMLButtonElement>("#ai-provider-preset-menu .app-select-option")]
      .find((option) => option.textContent?.trim() === preset!.name);
    expect(presetOption).toBeDefined();
    presetOption!.click();
    await settle(4);

    expect((form.find(".ai-provider-editor__pair input.ai-input").element as HTMLInputElement).value)
      .toBe(preset!.name);
    expect(form.find("#ai-provider-type").text()).toContain(t("settingsPage.ai.providerTypeCompletions"));
    const baseUrl = form.find(".ai-provider-editor__advanced input.ai-input");
    expect((baseUrl.element as HTMLInputElement).value).toBe(preset!.baseUrl);
    expect(modalQuery(".provider-model-discovery__dialog")).toBeNull();
    expect(modelValues(form)).toEqual([""]);

    await form.find("#ai-provider-preset").trigger("click");
    await settle(2);
    const customOption = [...document.body.querySelectorAll<HTMLButtonElement>("#ai-provider-preset-menu .app-select-option")]
      .find((option) => option.textContent?.trim() === t("settingsPage.ai.customProviderPreset"));
    expect(customOption).toBeDefined();
    customOption!.click();
    await settle(4);
    expect(form.find("#ai-provider-preset").text()).toContain(t("settingsPage.ai.customProviderPreset"));
    expect((form.find(".ai-provider-editor__pair input.ai-input").element as HTMLInputElement).value)
      .toBe(preset!.name);
    expect((baseUrl.element as HTMLInputElement).value).toBe(preset!.baseUrl);
  });

  it("discovers models for a new provider, applies a searched selection and saves the payload", async () => {
    setInvokeHandler("discover_ai_models", () => ({
      models: [
        { id: "model-a", name: "Model A" },
        { id: "model-b", name: "Model B", contextWindow: 128000, maxOutputTokens: 8192 },
        { id: "model-c", name: "Model C" },
      ],
      truncated: false,
      total: 3,
    }));
    const { wrapper, router } = await mountPage(SettingsPage, {
      route: { name: "settings", query: { section: "ai" } },
      settleRounds: 8,
      beforeMount: () => {
        useContentStore().applyBootstrap(bootstrapFixture({ aiConfigured: true }));
      },
    });

    await wrapper.find(".ai-providers__add").trigger("click");
    await settle(6);
    const form = wrapper.find("form#provider-form.ai-provider-editor");
    const fetchButton = form.find('[data-action="discover-models"]');
    expect(fetchButton.attributes("disabled")).toBeDefined();
    await form.find("#ai-api-key-input").setValue("sk-create");
    expect(fetchButton.attributes("disabled")).toBeUndefined();
    await fetchButton.trigger("click");
    await settle(6);

    expect(invocationsOf("discover_ai_models").at(-1)?.args).toEqual({
      input: {
        providerType: "openai-compatible",
        baseUrl: "https://api.openai.com/v1",
        apiKey: "sk-create",
      },
    });
    expect(modalQueryAll(".ai-model-candidate")).toHaveLength(3);
    await modalClick("clear-all");
    await modalSetSearch("MODEL-B");
    expect(modalQueryAll(".ai-model-candidate")).toHaveLength(1);
    await modalSetCandidate("model-b", true);
    await modalClick("apply-models");

    expect(modelValues(form)).toEqual(["model-b"]);
    await form.trigger("submit");
    await settle(6);
    expect(invocationsOf("create_ai_provider").at(-1)?.args).toMatchObject({
      input: expect.objectContaining({
        model: "model-b",
        models: ["model-b"],
        modelSpecs: [{ id: "model-b", contextWindow: 128000, maxOutputTokens: 8192 }],
        apiKey: "sk-create",
      }),
    });
    expect(router.currentRoute.value.query.provider).toBeUndefined();
  });

  it("reuses the saved key when editing and keeps configured models absent from discovery", async () => {
    setInvokeHandler("get_ai_providers", () => ({
      ok: true,
      providers: [providerFixture({
        modelSpecs: [{ id: "gpt-4o-mini", contextWindow: 64000 }],
      })],
      defaultId: "provider-1",
      configured: true,
    }));
    setInvokeHandler("discover_ai_models", () => ({
      models: [
        { id: "gpt-4o", contextWindow: 128000, maxOutputTokens: 8192 },
        { id: "gpt-4.1" },
      ],
      truncated: false,
      total: 2,
    }));
    const { wrapper } = await mountPage(SettingsPage, {
      route: { name: "settings", query: { section: "ai", provider: "provider-1" } },
      settleRounds: 8,
      beforeMount: () => {
        useContentStore().applyBootstrap(bootstrapFixture({ aiConfigured: true }));
      },
    });

    const form = wrapper.find("form#provider-form.ai-provider-editor");
    await form.find('[data-action="discover-models"]').trigger("click");
    await settle(6);
    expect(invocationsOf("discover_ai_models").at(-1)?.args).toEqual({
      input: {
        providerId: "provider-1",
        providerType: "openai-compatible",
        baseUrl: "https://api.openai.com/v1",
      },
    });
    expect(modalQuery(".provider-model-discovery__preserved")?.textContent).toContain("gpt-4o-mini");

    await modalSetCandidate("gpt-4o", true);
    await modalClick("apply-models");
    expect(modelValues(form)).toEqual(["gpt-4o-mini", "gpt-4o"]);

    await form.trigger("submit");
    await settle(6);
    const input = invocationsOf("update_ai_provider").at(-1)?.args?.input as Record<string, unknown>;
    expect(input).toMatchObject({
      model: "gpt-4o-mini",
      models: ["gpt-4o-mini", "gpt-4o"],
      modelSpecs: [
        { id: "gpt-4o-mini", contextWindow: 64000 },
        { id: "gpt-4o", contextWindow: 128000, maxOutputTokens: 8192 },
      ],
      apiKey: "",
    });
    expect(input).not.toHaveProperty("clearApiKey");
  });

  it("reports discovery failures without blocking manual model editing and saving", async () => {
    setInvokeHandler("discover_ai_models", () => {
      throw new Error("provider unavailable");
    });
    const { wrapper } = await mountPage(SettingsPage, {
      route: { name: "settings", query: { section: "ai", provider: "provider-1" } },
      settleRounds: 8,
      beforeMount: () => {
        useContentStore().applyBootstrap(bootstrapFixture({ aiConfigured: true }));
      },
    });

    const form = wrapper.find("form#provider-form.ai-provider-editor");
    await form.find('[data-action="discover-models"]').trigger("click");
    await settle(6);
    expect(modalQuery(".provider-model-discovery__dialog")?.textContent).toContain(t("settingsPage.ai.discoverModelsFailed", {
      error: "provider unavailable",
    }));
    await modalClick("close-discovery");
    expect(modalQuery(".provider-model-discovery__dialog")).toBeNull();

    await expandAllModelRows(form);
    const modelInput = form.find(".ai-model-row__input");
    await modelInput.setValue("manual-model");
    await form.trigger("submit");
    await settle(6);
    expect(invocationsOf("update_ai_provider").at(-1)?.args).toMatchObject({
      providerId: "provider-1",
      input: expect.objectContaining({
        model: "manual-model",
        models: ["manual-model"],
      }),
    });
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

  it("reads the current directory again when returning to data settings after onboarding", async () => {
    const { wrapper } = await mountPage(SettingsPage, {
      route: { name: "settings", query: { section: "data" } },
      settleRounds: 8,
    });
    expect(wrapper.get("#paths-data").text()).toBe("/home/user/DailyPaper");
    await wrapper.get('[data-settings-section="app"]').trigger("click");
    await settle();
    setInvokeHandler("get_local_paths", { ok: true, dataDir: "\\\\?\\E:\\Papers" });
    await wrapper.get('[data-settings-section="data"]').trigger("click");
    await settle();
    expect(wrapper.get("#paths-data").text()).toBe("E:\\Papers");
  });

  it("shows a directory read error instead of leaving the loading label on screen", async () => {
    setInvokeHandler("get_local_paths", () => { throw new Error("cannot read directory"); });
    const { wrapper } = await mountPage(SettingsPage, {
      route: { name: "settings", query: { section: "data" } },
      settleRounds: 8,
    });
    expect(wrapper.get('#paths-settings [role="alert"]').text()).toContain("cannot read directory");
    expect(wrapper.get("#paths-settings").text()).not.toContain(t("settingsPage.data.reading"));
  });

  it("displays Windows paths throughout migration and sends the original target to the backend", async () => {
    const picked = "\\\\?\\UNC\\server\\papers";
    const display = "\\\\server\\papers";
    setInvokeHandlers({
      get_local_paths: { ok: true, dataDir: "\\\\?\\D:\\DailyPaper" },
      get_path_migration_status: { running: false, result: { ok: true, dataDir: picked } },
    });
    const { wrapper, pinia } = await mountPage(SettingsPage, {
      route: { name: "settings", query: { section: "data", paths: "1" } },
      settleRounds: 8,
    });
    expect(wrapper.get("#paths-data").text()).toBe("D:\\DailyPaper");
    mockState.dialogResults.push(picked);
    await wrapper.get("#pick-new-data-dir-btn").trigger("click");
    await settle();
    expect(wrapper.get(".settings-picked-path code").text()).toBe(display);
    const confirm = useConfirmStore(pinia);
    await wrapper.get("#migrate-data-dir-btn").trigger("click");
    expect(confirm.current?.message).toContain(display);
    confirm.accept();
    await settle();
    expect(confirm.current?.message).toBe(t("settingsPage.toasts.migrationConfirm2"));
    confirm.accept();
    await vi.waitFor(() => expect(wrapper.get("#paths-data").text()).toBe(display));
    expect(invocationsOf("migrate_data_dir")[0]?.args).toEqual({ dataDir: picked });
    expect(useUiStore(pinia).toast.message).toBe(t("settingsPage.toasts.migrationSuccess", { path: display }));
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
