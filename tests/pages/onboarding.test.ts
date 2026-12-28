import "./setup-mocks";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { enableAutoUnmount } from "@vue/test-utils";
import OnboardingPage from "../../src/pages/OnboardingPage.vue";
import { translate as t } from "../../src/i18n";
import { useCollectorStore } from "../../src/stores/collector";
import { useConfigStore } from "../../src/stores/config";
import { useOnboardingStore } from "../../src/stores/onboarding";
import { useThemeStore } from "../../src/stores/theme";
import {
  aiFeatures,
  collectorStatusFixture,
  providerFixture,
  setupStatusFixture,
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

const DATA_DIR = "/home/user/DailyPaper/data";

function setupOnboardingHandlers(): void {
  setInvokeHandlers({
    get_collector_status: () => collectorStatusFixture(),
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
    get_ai_providers: () => ({ ok: true, providers: [], defaultId: null, configured: false }),
    get_ai_features: () => ({ ok: true, features: aiFeatures() }),
    change_setup_data_dir: (args: Record<string, unknown>) => ({
      ...setupStatusFixture({ dataDir: String(args.dataDir) }),
      changed: true,
    }),
    complete_onboarding: () => setupStatusFixture({ firstRun: false }),
    create_ai_provider: () => ({
      ok: true,
      providers: [providerFixture({ id: "new-1", model: "gpt-4o", configured: true, isDefault: true })],
      defaultId: "new-1",
      configured: true,
    }),
    finish_onboarding_window: () => null,
    trigger_collect: () => ({ running: true }),
    open_onboarding_window: () => null,
  });
}

beforeEach(() => {
  resetPageTestState();
  setupOnboardingHandlers();
  mockConfigPersistence();
});

function prepareOnboardingStep(step: number, statusDataDir = DATA_DIR): void {
  const onboarding = useOnboardingStore();
  onboarding.loaded = true;
  onboarding.status = setupStatusFixture({ dataDir: statusDataDir });
  onboarding.go(step);
}

describe("OnboardingPage step 1 data directory", () => {
  it("renders the standalone onboarding layout, picks a folder and advances", async () => {
    const { wrapper, pinia } = await mountPage(OnboardingPage, {
      route: { name: "recommend" },
      settleRounds: 6,
      beforeMount: () => prepareOnboardingStep(1),
    });

    const page = wrapper.find(".onboarding-page");
    expect(page.exists()).toBe(true);
    expect(page.attributes("aria-label")).toBe(t("onboarding.aria"));
    expect(wrapper.find(".onboarding-panel").exists()).toBe(true);
    expect(wrapper.find(".onboarding-header .onboarding-logo").exists()).toBe(true);
    expect(wrapper.find(".onboarding-title").text()).toBe(t("onboarding.steps.dataDir"));
    expect(wrapper.find(".onboarding-controls #onboarding-theme-toggle").exists()).toBe(true);
    expect(wrapper.findAll(".onboarding-lang-switch .onboarding-lang-btn")).toHaveLength(2);
    expect(wrapper.find(".onboarding-close-btn").exists()).toBe(true);
    expect(wrapper.find(".onboarding-error").exists()).toBe(false);

    const step = wrapper.find(".onboarding-step-path");
    expect(step.exists()).toBe(true);
    expect(step.find(".onboarding-kicker").text()).toContain(t("onboarding.currentDataDir"));
    expect(step.find(".onboarding-current").text()).toBe(DATA_DIR);
    expect(step.find("#onboarding-pick-data-dir-btn").text()).toBe(t("onboarding.selectFolder"));

    // Theme and language controls update the shared config/theme state.
    await wrapper.find("#onboarding-theme-toggle").trigger("click");
    await settle(4);
    expect(useThemeStore(pinia).resolved).toBe("dark");
    expect(document.documentElement.dataset.theme).toBe("dark");
    const langButtons = wrapper.findAll(".onboarding-lang-btn");
    await langButtons[1].trigger("click");
    await settle(4);
    expect(useConfigStore(pinia).config.general.language).toBe("en-US");
    expect(document.documentElement.dataset.language).toBe("en-US");
    expect(document.documentElement.lang).toBe("en-US");

    mockState.dialogResults.push("/picked/data");
    await wrapper.find("#onboarding-pick-data-dir-btn").trigger("click");
    await settle(4);
    expect(mockState.dialogCalls.at(-1)).toMatchObject({
      directory: true,
      multiple: false,
      defaultPath: DATA_DIR,
    });
    expect(wrapper.find(".onboarding-picked-path").text()).toContain("/picked/data");
    expect(step.find(".onboarding-current").text()).toBe("/picked/data");
    expect(step.text()).not.toContain(DATA_DIR);
    expect(invocationsOf("change_setup_data_dir")).toHaveLength(0);

    const continueButton = wrapper.find(".onboarding-footer .primary-btn");
    await continueButton.trigger("click");
    await settle(6);

    expect(invocationsOf("change_setup_data_dir").at(-1)?.args).toMatchObject({
      dataDir: "/picked/data",
    });
    expect(useOnboardingStore(pinia).step).toBe(2);
    expect(wrapper.find(".onboarding-title").text()).toBe(t("onboarding.steps.journals"));
    expect(wrapper.find(".onboarding-step-journals .onboarding-journals").exists()).toBe(true);
    // Journals/model lists refresh after changing the data directory.
    expect(invocationsOf("get_collector_journals").length).toBeGreaterThan(1);
    expect(invocationsOf("get_ai_providers").length).toBeGreaterThan(1);
    await wrapper.get(".onboarding-footer .text-btn").trigger("click");
    expect(wrapper.get(".onboarding-current").text()).toBe("/picked/data");
    expect(wrapper.get(".onboarding-kicker").text()).toContain(t("onboarding.currentDataDir"));
    expect(wrapper.find('[data-action="reset-data-dir"]').exists()).toBe(false);
  });

  it("shows the chosen directory immediately and saves it before skipping the other steps", async () => {
    mockState.windowLabel = "onboarding";
    const picked = "\\\\?\\D:\\文献 库";
    const { wrapper } = await mountPage(OnboardingPage, {
      route: { name: "recommend" },
      beforeMount: () => prepareOnboardingStep(1, "\\\\?\\C:\\Default"),
    });
    const picker = wrapper.get("#onboarding-pick-data-dir-btn");
    expect(wrapper.get(".onboarding-current").text()).toBe("C:\\Default");
    mockState.dialogResults.push("C:\\Default", picked, null);
    await picker.trigger("click");
    await settle();
    expect(wrapper.get('[data-action="skip-onboarding"]').text()).toBe(t("onboarding.skip"));
    await picker.trigger("click");
    await settle();
    await picker.trigger("click");
    await settle();
    expect(wrapper.get(".onboarding-current").text()).toBe("D:\\文献 库");
    const skip = wrapper.get('[data-action="skip-onboarding"]');
    expect(skip.text()).toBe("保存并跳过");
    await skip.trigger("click");
    await settle();
    expect(invocationsOf("change_setup_data_dir").map(call => call.args)).toEqual([{ dataDir: picked }]);
    expect(mockState.invocations.map(call => call.command).filter(command =>
      ["change_setup_data_dir", "complete_onboarding", "finish_onboarding_window"].includes(command),
    )).toEqual([
      "change_setup_data_dir", "complete_onboarding", "finish_onboarding_window",
    ]);
  });

  it("stays on step one if saving before skip fails and lets the user undo the selection", async () => {
    setInvokeHandler("change_setup_data_dir", () => { throw new Error("directory in use"); });
    const { wrapper } = await mountPage(OnboardingPage, {
      route: { name: "recommend" },
      beforeMount: () => prepareOnboardingStep(1),
    });
    mockState.dialogResults.push("/busy");
    await wrapper.get("#onboarding-pick-data-dir-btn").trigger("click");
    await settle();
    const skip = wrapper.get('[data-action="skip-onboarding"]');
    await skip.trigger("click");
    await settle();
    expect(invocationsOf("complete_onboarding")).toHaveLength(0);
    expect(wrapper.get('[role="alert"]').text()).toContain("directory in use");
    expect(wrapper.get(".onboarding-current").text()).toBe("/busy");
    await wrapper.get('[data-action="reset-data-dir"]').trigger("click");
    expect(wrapper.get(".onboarding-current").text()).toBe(DATA_DIR);
    expect(wrapper.find('[role="alert"]').exists()).toBe(false);
    expect(skip.text()).toBe(t("onboarding.skip"));
  });

  it("skips onboarding from step 1 and completes the main-window flow", async () => {
    const { wrapper, pinia, router } = await mountPage(OnboardingPage, {
      route: { name: "settings" },
      settleRounds: 6,
      beforeMount: () => prepareOnboardingStep(1),
    });

    const skip = wrapper.find('[data-action="skip-onboarding"]');
    expect(skip.text()).toBe(t("onboarding.skip"));
    await skip.trigger("click");
    await settle(6);

    expect(invocationsOf("change_setup_data_dir")).toHaveLength(0);
    expect(invocationsOf("complete_onboarding").at(-1)?.args).toMatchObject({ skipped: true });
    expect(useOnboardingStore(pinia).active).toBe(false);
    expect(router.currentRoute.value.name).toBe("recommend");
  });
});

describe("OnboardingPage step 2 journals", () => {
  it("renders journals, validates empty selection and saves journals before continuing", async () => {
    const { wrapper, pinia } = await mountPage(OnboardingPage, {
      route: { name: "recommend" },
      settleRounds: 6,
      beforeMount: () => prepareOnboardingStep(2),
    });

    expect(wrapper.find(".onboarding-title").text()).toBe(t("onboarding.steps.journals"));
    expect(wrapper.find(".onboarding-step-journals").exists()).toBe(true);
    expect(wrapper.find(".onboarding-count").text()).toBe("1 / 3");
    expect(wrapper.findAll(".onboarding-journals .collector-journal-item input").map((input) => (input.element as HTMLInputElement).checked))
      .toEqual([true, false, false]);

    const actionButtons = wrapper.findAll(".onboarding-journal-actions .text-btn");
    expect(actionButtons.map((button) => button.text())).toEqual([
      t("onboarding.selectAll"),
      t("onboarding.selectCore"),
      t("onboarding.clear"),
    ]);

    // Clearing all journals shows an inline error and keeps the step.
    await actionButtons[2].trigger("click");
    await settle();
    expect(wrapper.find(".onboarding-count").text()).toBe("0 / 3");
    await wrapper.find(".onboarding-footer .primary-btn").trigger("click");
    await settle();
    expect(useOnboardingStore(pinia).step).toBe(2);
    expect(wrapper.find('.onboarding-error[role="alert"]').text()).toBe(
      t("onboarding.errors.needJournal"),
    );
    expect(invocationsOf("save_collector_journals")).toHaveLength(0);

    // Selecting core journals and continuing persists and advances to AI setup.
    await actionButtons[1].trigger("click");
    await settle();
    expect(wrapper.find(".onboarding-count").text()).toBe("2 / 3");
    await wrapper.find(".onboarding-footer .primary-btn").trigger("click");
    await settle(6);

    expect(invocationsOf("save_collector_journals").at(-1)?.args).toMatchObject({
      journals: ["Nature", "Science"],
    });
    expect(useOnboardingStore(pinia).step).toBe(3);
    expect(wrapper.find("#onboarding-provider-form").exists()).toBe(true);
  });

  it("navigates back to the previous step", async () => {
    const { wrapper, pinia } = await mountPage(OnboardingPage, {
      route: { name: "recommend" },
      settleRounds: 6,
      beforeMount: () => prepareOnboardingStep(2),
    });
    const previous = wrapper.findAll(".onboarding-footer .text-btn")[0];
    await previous.trigger("click");
    await settle();
    expect(useOnboardingStore(pinia).step).toBe(1);
  });

  it("applies a field preset and keeps explicit saving for the next step", async () => {
    const { wrapper, pinia } = await mountPage(OnboardingPage, {
      route: { name: "recommend" },
      settleRounds: 6,
      beforeMount: () => prepareOnboardingStep(2),
    });
    const preset = wrapper.get(".collector-preset-picker--onboarding");
    expect(preset.find(".collector-preset-title").text()).toBe(t("collectorPresets.title"));
    await preset.get(
      `[aria-label="${t("collectorPresets.applyAria", { name: "分子与细胞生物学" })}"]`,
    ).trigger("click");
    await settle();

    expect(useCollectorStore(pinia).selectedJournals).toEqual(["Nature", "Science", "Cell"]);
    expect(wrapper.find(".onboarding-count").text()).toBe("3 / 3");
    expect(invocationsOf("save_collector_journals")).toHaveLength(0);

    await wrapper.findAll(".onboarding-footer .primary-btn").at(-1)!.trigger("click");
    await settle(6);
    expect(invocationsOf("save_collector_journals").at(-1)?.args).toMatchObject({
      journals: ["Nature", "Science", "Cell"],
    });
    expect(useOnboardingStore(pinia).step).toBe(3);
  });
});

describe("OnboardingPage step 3 AI provider", () => {
  it("validates the API key and allows continuing later", async () => {
    const { wrapper, pinia } = await mountPage(OnboardingPage, {
      route: { name: "recommend" },
      settleRounds: 6,
      beforeMount: () => prepareOnboardingStep(3),
    });

    const form = wrapper.find("#onboarding-provider-form");
    expect(form.exists()).toBe(true);
    expect(wrapper.find(".onboarding-title").text()).toBe(t("onboarding.steps.ai"));
    expect(form.find(".provider-grid").exists()).toBe(true);
    expect(form.find("#onboarding-api-key-input").exists()).toBe(true);

    const footerButtons = wrapper.findAll(".onboarding-footer button");
    expect(footerButtons.map((button) => button.text())).toEqual([
      t("onboarding.previous"),
      t("onboarding.later"),
      t("onboarding.continue"),
    ]);
    await footerButtons[2].trigger("click");
    await settle();
    expect(wrapper.find('.onboarding-error[role="alert"]').text()).toBe(
      t("onboarding.errors.needApiKey"),
    );
    expect(invocationsOf("create_ai_provider")).toHaveLength(0);

    await footerButtons[1].trigger("click");
    await settle();
    expect(useOnboardingStore(pinia).step).toBe(4);
    expect(wrapper.find(".onboarding-step-collect").exists()).toBe(true);
  });

  it("creates a configured provider and advances to collection", async () => {
    const { wrapper, pinia } = await mountPage(OnboardingPage, {
      route: { name: "recommend" },
      settleRounds: 6,
      beforeMount: () => prepareOnboardingStep(3),
    });

    const form = wrapper.find("#onboarding-provider-form");
    await form.find("#onboarding-api-key-input").setValue("sk-onboarding-key");
    const modelInput = form.findAll(".provider-grid > label")[1].find("input");
    await modelInput.setValue("gpt-4o");
    await wrapper.find(".onboarding-footer .primary-btn").trigger("click");
    await settle(8);

    const call = invocationsOf("create_ai_provider").at(-1);
    expect(call?.args).toMatchObject({
      input: expect.objectContaining({
        apiKey: "sk-onboarding-key",
        model: "gpt-4o",
        isDefault: true,
      }),
    });
    expect(useOnboardingStore(pinia).step).toBe(4);
    expect(wrapper.find(".onboarding-title").text()).toBe(t("onboarding.steps.collect"));
    expect(wrapper.find(".onboarding-step-collect").exists()).toBe(true);
  });
});

describe("OnboardingPage step 4 collection and completion", () => {
  it("renders sources, range picker and collection controls", async () => {
    const { wrapper, pinia } = await mountPage(OnboardingPage, {
      route: { name: "recommend" },
      settleRounds: 6,
      beforeMount: () => prepareOnboardingStep(4),
    });

    expect(wrapper.find(".onboarding-title").text()).toBe(t("onboarding.steps.collect"));
    const collect = wrapper.find(".onboarding-step-collect");
    expect(collect.exists()).toBe(true);
    expect(collect.findAll(".onboarding-kicker").map((node) => node.text())).toEqual([
      t("onboarding.collectSources"),
      t("onboarding.arxivCategories"),
      t("onboarding.biorxivCategories"),
      t("collectRange.title"),
    ]);
    const sourceItems = collect.findAll(".onboarding-source-item");
    expect(sourceItems).toHaveLength(4);
    expect(sourceItems.map((item) => item.find("input").element.checked)).toEqual([true, true, true, true]);
    expect(sourceItems.map((item) => item.text())).toEqual([
      "Europe PMC",
      "PubMed",
      "bioRxiv",
      "arXiv",
    ]);
    expect(collect.find(".onboarding-arxiv-block").exists()).toBe(true);
    expect(collect.find(".onboarding-biorxiv-block").exists()).toBe(true);
    expect(collect.find(".collect-range").exists()).toBe(true);
    expect(collect.find(".collection-progress").exists()).toBe(false);

    const footerButtons = wrapper.findAll(".onboarding-footer button");
    expect(footerButtons.map((button) => button.text())).toEqual([
      t("onboarding.previous"),
      t("onboarding.enterFirst"),
      t("onboarding.startCollect"),
    ]);
    expect(footerButtons[2].attributes("disabled")).toBeUndefined();

    // Toggling a source persists through the config store.
    await sourceItems[1].find("input").setValue(false);
    await settle(6);
    expect(useConfigStore(pinia).config.collector.sources.pubmed).toBe(false);
    expect((invocationsOf("save_app_config").at(-1)?.args?.config as {
      collector: { sources: Record<string, boolean> };
    } | undefined)?.collector.sources).toMatchObject({ europepmc: true, pubmed: false, biorxiv: true, arxiv: true });
    expect((collect.findAll(".onboarding-source-item")[1].find("input").element as HTMLInputElement).checked)
      .toBe(false);
  });

  it("starts collection with the chosen range and shows progress", async () => {
    const { wrapper, pinia } = await mountPage(OnboardingPage, {
      route: { name: "recommend" },
      settleRounds: 6,
      beforeMount: () => prepareOnboardingStep(4),
    });

    const startButton = wrapper.findAll(".onboarding-footer .primary-btn").at(-1)!;
    await startButton.trigger("click");
    await settle(8);

    const trigger = invocationsOf("trigger_collect").at(-1);
    expect(trigger?.args).toMatchObject({ apply: true, range: { days: 30 } });
    expect(invocationsOf("save_collector_arxiv_categories").at(-1)?.args).toMatchObject({
      categories: ARXIV_CATEGORIES.selected,
    });
    expect(invocationsOf("save_collector_biorxiv_categories").at(-1)?.args).toMatchObject({
      categories: BIORXIV_CATEGORIES.selected,
    });
    expect(useOnboardingStore(pinia).collectionStarted).toBe(true);
    const progress = wrapper.find(".onboarding-step-collect .collection-progress");
    expect(progress.exists()).toBe(true);
    expect(progress.attributes("role")).toBe("status");
    expect(progress.find('.progress-track[role="progressbar"]').attributes("aria-valuenow")).toBe("0");
    expect(progress.find(".progress-meta strong").text()).toBe("0%");
  });

  it("requires an arXiv category before starting collection", async () => {
    setInvokeHandler("get_collector_arxiv_categories", () => makeCollectorArxivCategories({ selected: [] }));
    setInvokeHandler("save_collector_arxiv_categories", (args: Record<string, unknown>) => ({
      ...ARXIV_CATEGORIES,
      selected: (args.categories as string[]) ?? [],
      modified: true,
    }));
    const { wrapper, pinia } = await mountPage(OnboardingPage, {
      route: { name: "recommend" },
      settleRounds: 6,
      beforeMount: () => prepareOnboardingStep(4),
    });

    const collect = wrapper.find(".onboarding-step-collect");
    expect(collect.find(".onboarding-error").text()).toBe(t("onboarding.errors.needArxivCategory"));
    const startButton = wrapper.findAll(".onboarding-footer .primary-btn").at(-1)!;
    expect(startButton.attributes("disabled")).toBeDefined();

    const firstCategory = collect.find<HTMLInputElement>(".onboarding-arxiv-block .collector-journal-item input");
    await firstCategory.setValue(true);
    await settle();
    expect(useCollectorStore(pinia).selectedArxivCategories).toEqual(["cs.LG"]);
    expect(collect.find(".onboarding-error").exists()).toBe(false);
    expect(startButton.attributes("disabled")).toBeUndefined();

    await startButton.trigger("click");
    await settle(8);
    expect(invocationsOf("save_collector_arxiv_categories").at(-1)?.args).toMatchObject({
      categories: ["cs.LG"],
    });
    expect(invocationsOf("trigger_collect").at(-1)?.args).toMatchObject({ apply: true });
  });

  it("requires a bioRxiv category before starting collection", async () => {
    setInvokeHandler(
      "get_collector_biorxiv_categories",
      () => makeCollectorBiorxivCategories({ selected: [] }),
    );
    setInvokeHandler("save_collector_biorxiv_categories", (args: Record<string, unknown>) => ({
      ...BIORXIV_CATEGORIES,
      selected: (args.categories as string[]) ?? [],
      modified: true,
    }));
    const { wrapper, pinia } = await mountPage(OnboardingPage, {
      route: { name: "recommend" },
      settleRounds: 6,
      beforeMount: () => prepareOnboardingStep(4),
    });

    const collect = wrapper.find(".onboarding-step-collect");
    const biorxivBlock = collect.find(".onboarding-biorxiv-block");
    expect(biorxivBlock.exists()).toBe(true);
    expect(biorxivBlock.find(".onboarding-error").text()).toBe(
      t("onboarding.errors.needBiorxivCategory"),
    );
    const startButton = wrapper.findAll(".onboarding-footer .primary-btn").at(-1)!;
    expect(startButton.attributes("disabled")).toBeDefined();

    const firstCategory = biorxivBlock.find<HTMLInputElement>(".collector-journal-item input");
    await firstCategory.setValue(true);
    await settle();
    expect(useCollectorStore(pinia).selectedBiorxivCategories).toEqual(["Bioinformatics"]);
    expect(biorxivBlock.find(".onboarding-error").exists()).toBe(false);
    expect(startButton.attributes("disabled")).toBeUndefined();

    await startButton.trigger("click");
    await settle(8);
    expect(invocationsOf("save_collector_biorxiv_categories").at(-1)?.args).toMatchObject({
      categories: ["Bioinformatics"],
    });
    expect(invocationsOf("trigger_collect").at(-1)?.args).toMatchObject({ apply: true });
  });

  it("applies a category preset before starting collection without saving early", async () => {
    const { wrapper, pinia } = await mountPage(OnboardingPage, {
      route: { name: "recommend" },
      settleRounds: 6,
      beforeMount: () => prepareOnboardingStep(4),
    });
    const preset = wrapper.get(".onboarding-preset-block .collector-preset-picker--onboarding");
    await preset.get(
      `[aria-label="${t("collectorPresets.applyAria", { name: "生物信息与计算生物学" })}"]`,
    ).trigger("click");
    await settle();

    expect(useCollectorStore(pinia).selectedArxivCategories).toEqual(["q-bio.GN", "cs.LG", "stat.ML"]);
    expect(useCollectorStore(pinia).selectedBiorxivCategories).toEqual(["Bioinformatics", "Genomics"]);
    expect(invocationsOf("save_collector_arxiv_categories")).toHaveLength(0);
    expect(invocationsOf("save_collector_biorxiv_categories")).toHaveLength(0);

    await wrapper.findAll(".onboarding-footer .primary-btn").at(-1)!.trigger("click");
    await settle(8);
    expect(invocationsOf("save_collector_arxiv_categories").at(-1)?.args).toMatchObject({
      categories: ["q-bio.GN", "cs.LG", "stat.ML"],
    });
    expect(invocationsOf("save_collector_biorxiv_categories").at(-1)?.args).toMatchObject({
      categories: ["Bioinformatics", "Genomics"],
    });
    expect(invocationsOf("trigger_collect").at(-1)?.args).toMatchObject({ apply: true });
  });

  it("renders running progress sources and retries after failures", async () => {
    setInvokeHandler("get_collector_status", () => collectorStatusFixture({
      running: true,
      progress: {
        active: true,
        message: "Collecting papers",
        percent: 42,
        sources: [
          { source: "pubmed", status: "running", message: "Fetching page 2" },
          { source: "biorxiv", status: "done", message: "12 new" },
        ],
      },
    }));
    const runningMount = await mountPage(OnboardingPage, {
      route: { name: "recommend" },
      settleRounds: 6,
      beforeMount: () => {
        prepareOnboardingStep(4);
        useOnboardingStore().setCollectionStarted(true);
      },
    });
    const runningProgress = runningMount.wrapper.find(".onboarding-step-collect .collection-progress");
    expect(runningProgress.exists()).toBe(true);
    expect(runningProgress.find(".progress-meta").text()).toContain("Collecting papers");
    expect(runningProgress.find(".progress-meta strong").text()).toBe("42%");
    expect(runningProgress.find('.progress-track[role="progressbar"]').attributes("aria-valuenow")).toBe("42");
    expect(runningProgress.find(".progress-fill").attributes("style")).toContain("width: 42%");
    const sourceRows = runningProgress.findAll(".progress-sources li");
    expect(sourceRows.map((row) => row.classes()[0])).toEqual(["is-running", "is-done"]);
    expect(sourceRows[0].text()).toContain("Fetching page 2");
    const runningFooter = runningMount.wrapper.findAll(".onboarding-footer button");
    expect(runningFooter.map((button) => button.text())).toEqual([
      t("onboarding.previous"),
      t("onboarding.continueBackground"),
    ]);
    runningMount.wrapper.unmount();

    resetPageTestState();
    setupOnboardingHandlers();
    mockConfigPersistence();
    setInvokeHandler("get_collector_status", () => collectorStatusFixture({
      running: false,
      lastReport: {
        sources: [{ source: "pubmed", ok: false, error: "HTTP 500" }],
      },
      lastError: null,
    }));
    const failedMount = await mountPage(OnboardingPage, {
      route: { name: "recommend" },
      settleRounds: 6,
      beforeMount: () => {
        prepareOnboardingStep(4);
        useOnboardingStore().setCollectionStarted(true);
      },
    });
    const failedProgress = failedMount.wrapper.find(".onboarding-step-collect .collection-progress");
    expect(failedProgress.exists()).toBe(true);
    expect(failedProgress.find(".progress-fill").classes()).toContain("is-error");
    const error = failedProgress.find('.onboarding-error[role="alert"]');
    expect(error.exists()).toBe(true);
    expect(error.text()).toContain("pubmed");
    expect(error.text()).toContain("HTTP 500");
    const footerButtons = failedMount.wrapper.findAll(".onboarding-footer button");
    expect(footerButtons.map((button) => button.text())).toEqual([
      t("onboarding.previous"),
      t("onboarding.enterFirst"),
      t("onboarding.retrying"),
    ]);
    expect(footerButtons[2].attributes("disabled")).toBeUndefined();
  });

  it("shows the enter-app action once collection finishes successfully", async () => {
    setInvokeHandler("get_collector_status", () => collectorStatusFixture({
      running: false,
      lastReport: { sources: [{ source: "pubmed", ok: true, error: null }] },
    }));
    const { wrapper } = await mountPage(OnboardingPage, {
      route: { name: "recommend" },
      settleRounds: 6,
      beforeMount: () => {
        prepareOnboardingStep(4);
        useOnboardingStore().setCollectionStarted(true);
      },
    });
    const progress = wrapper.find(".onboarding-step-collect .collection-progress");
    expect(progress.exists()).toBe(true);
    expect(progress.find(".progress-meta").text()).toContain(t("onboarding.collectDone"));
    expect(wrapper.find(".onboarding-step-collect .onboarding-error").exists()).toBe(false);
    const footerButtons = wrapper.findAll(".onboarding-footer button");
    expect(footerButtons.map((button) => button.text())).toEqual([
      t("onboarding.previous"),
      t("onboarding.enterApp"),
    ]);
    expect(footerButtons[1].classes()).toContain("primary-btn");
  });

  it("completes from the collection step in the main window and navigates home", async () => {
    const { wrapper, pinia, router } = await mountPage(OnboardingPage, {
      route: { name: "favorites" },
      settleRounds: 6,
      beforeMount: () => prepareOnboardingStep(4),
    });

    const enter = wrapper.findAll(".onboarding-footer .text-btn")
      .find((button) => button.text() === t("onboarding.enterFirst"));
    expect(enter).toBeDefined();
    await enter!.trigger("click");
    await settle(8);

    expect(invocationsOf("complete_onboarding").at(-1)?.args).toMatchObject({ skipped: false });
    expect(useOnboardingStore(pinia).active).toBe(false);
    expect(router.currentRoute.value.name).toBe("recommend");
  });

  it("finishes through the standalone window IPC and closes from the header control", async () => {
    mockState.windowLabel = "onboarding";
    const { wrapper, pinia, router } = await mountPage(OnboardingPage, {
      route: { name: "favorites" },
      settleRounds: 6,
      beforeMount: () => prepareOnboardingStep(4),
    });

    await wrapper.find(".onboarding-close-btn").trigger("click");
    await settle();
    expect(mockState.windowCalls).toContain("close");

    const enter = wrapper.findAll(".onboarding-footer .text-btn")
      .find((button) => button.text() === t("onboarding.enterFirst"));
    await enter!.trigger("click");
    await settle(8);

    expect(invocationsOf("complete_onboarding").at(-1)?.args).toMatchObject({ skipped: false });
    expect(invocationsOf("finish_onboarding_window")).toHaveLength(1);
    expect(useOnboardingStore(pinia).active).toBe(false);
    expect(router.currentRoute.value.name).toBe("favorites");
  });
});
