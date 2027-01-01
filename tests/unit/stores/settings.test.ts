import { flushPromises } from "@vue/test-utils";
import { createPinia, setActivePinia } from "pinia";
import { beforeEach, describe, expect, it, vi } from "vitest";

const hoisted = vi.hoisted(() => ({
  clearAiKey: null as any,
  getAiFeatures: null as any,
  saveAiFeatures: null as any,
  getProviders: null as any,
  createProvider: null as any,
  updateProvider: null as any,
  deleteProvider: null as any,
  setDefaultProvider: null as any,
  testProvider: null as any,
  push: null as any,
  translateAbstract: null as any,
  generateInsight: null as any,
  reading: null as any,
  recommendation: null as any,
  pool: null as any,
  favorites: null as any,
  preferences: null as any,
  recommendationReload: null as any,
  poolReload: null as any,
  favoritesReload: null as any,
  preferencesRefresh: null as any,
}));

vi.mock("../../../src/services/settings", () => ({
  clearAiKeyApi: (...args: unknown[]) => hoisted.clearAiKey(...args),
  getAiFeaturesApi: (...args: unknown[]) => hoisted.getAiFeatures(...args),
  saveAiFeaturesApi: (...args: unknown[]) => hoisted.saveAiFeatures(...args),
}));

vi.mock("../../../src/services/aiproviders", () => ({
  getProvidersApi: (...args: unknown[]) => hoisted.getProviders(...args),
  createProviderApi: (...args: unknown[]) => hoisted.createProvider(...args),
  updateProviderApi: (...args: unknown[]) => hoisted.updateProvider(...args),
  deleteProviderApi: (...args: unknown[]) => hoisted.deleteProvider(...args),
  setDefaultProviderApi: (...args: unknown[]) => hoisted.setDefaultProvider(...args),
  testProviderApi: (...args: unknown[]) => hoisted.testProvider(...args),
}));

vi.mock("../../../src/router", () => ({
  router: { push: (...args: unknown[]) => hoisted.push(...args) },
}));

vi.mock("../../../src/stores/reading", () => ({
  useReadingStore: () => hoisted.reading,
}));

vi.mock("../../../src/stores/recommendation", () => ({
  useRecommendationStore: () => hoisted.recommendation,
}));

vi.mock("../../../src/stores/pool", () => ({
  usePoolStore: () => hoisted.pool,
}));

vi.mock("../../../src/stores/favorites", () => ({
  useFavoritesStore: () => hoisted.favorites,
}));

vi.mock("../../../src/stores/preferences", () => ({
  usePreferencesStore: () => hoisted.preferences,
}));

import { translate as t } from "../../../src/i18n";
import { useConfirmStore } from "../../../src/stores/confirm";
import { useContentStore } from "../../../src/stores/content";
import { useSettingsStore } from "../../../src/stores/settings";
import { useUiStore } from "../../../src/stores/ui";
import type { AiProvider, AiProvidersResponse } from "../../../src/types/api";
import { deferred, makeAiFeatures, makeBootstrap } from "../helpers";

function provider(overrides: Partial<AiProvider> = {}): AiProvider {
  return {
    id: "prov-1",
    name: "Provider One",
    providerType: "openai-compatible",
    baseUrl: "https://api.openai.com/v1",
    model: "gpt-test",
    apiKeyHint: "sk-...1",
    configured: true,
    isDefault: true,
    ...overrides,
  };
}

function providersResponse(overrides: Partial<AiProvidersResponse> = {}): AiProvidersResponse {
  return {
    ok: true,
    providers: [provider(), provider({ id: "prov-2", name: "Provider Two", isDefault: false })],
    defaultId: "prov-1",
    configured: true,
    ...overrides,
  };
}

function setup() {
  const content = useContentStore();
  content.applyBootstrap(makeBootstrap({
    aiConfigured: false,
    aiFeatures: {
      translation: true,
      insights: true,
      recommendation: true,
      agentFollowUps: true,
      agentMemory: true,
      agentAutoCompact: true,
    },
  }));
  const ui = useUiStore();
  const settings = useSettingsStore();
  return { content, ui, settings };
}

beforeEach(() => {
  window.localStorage.clear();
  setActivePinia(createPinia());
  hoisted.clearAiKey = vi.fn().mockResolvedValue({ ok: true, configured: false });
  hoisted.getAiFeatures = vi.fn().mockResolvedValue({
    ok: true,
    features: {
      translation: true,
      insights: true,
      recommendation: true,
      agentFollowUps: true,
      agentMemory: true,
      agentAutoCompact: true,
    },
  });
  hoisted.saveAiFeatures = vi.fn();
  hoisted.getProviders = vi.fn().mockResolvedValue(providersResponse());
  hoisted.createProvider = vi.fn();
  hoisted.updateProvider = vi.fn();
  hoisted.deleteProvider = vi.fn();
  hoisted.setDefaultProvider = vi.fn();
  hoisted.testProvider = vi.fn();
  hoisted.push = vi.fn().mockResolvedValue(undefined);
  hoisted.translateAbstract = vi.fn().mockResolvedValue(undefined);
  hoisted.generateInsight = vi.fn().mockResolvedValue(undefined);
  hoisted.reading = {
    pendingTranslationPaperId: null,
    pendingInsight: null,
    translateAbstract: (...args: unknown[]) => hoisted.translateAbstract(...args),
    generateInsight: (...args: unknown[]) => hoisted.generateInsight(...args),
  };
  hoisted.recommendation = {
    loaded: false,
    reload: (...args: unknown[]) => hoisted.recommendationReload(...args),
  };
  hoisted.pool = {
    loaded: false,
    reload: (...args: unknown[]) => hoisted.poolReload(...args),
  };
  hoisted.favorites = {
    loaded: false,
    reload: (...args: unknown[]) => hoisted.favoritesReload(...args),
  };
  hoisted.preferences = {
    loaded: false,
    refresh: (...args: unknown[]) => hoisted.preferencesRefresh(...args),
  };
  hoisted.recommendationReload = vi.fn().mockResolvedValue(undefined);
  hoisted.poolReload = vi.fn().mockResolvedValue(undefined);
  hoisted.favoritesReload = vi.fn().mockResolvedValue(undefined);
  hoisted.preferencesRefresh = vi.fn().mockResolvedValue(undefined);
});

describe("useSettingsStore providers and refresh", () => {
  it("starts with no active provider", () => {
    const { settings } = setup();
    expect(settings.providers).toEqual([]);
    expect(settings.activeProvider).toBeNull();
  });

  it("refreshes providers and AI features, including fallback default selection", async () => {
    hoisted.getProviders.mockResolvedValueOnce(providersResponse({ defaultId: "missing" }));
    hoisted.getAiFeatures.mockResolvedValueOnce({
      ok: true,
      features: {
        translation: false,
        insights: true,
        recommendation: false,
        agentFollowUps: true,
        agentMemory: true,
        agentAutoCompact: true,
      },
    });
    const { settings, content } = setup();

    await settings.refresh();
    expect(settings.providers).toHaveLength(2);
    expect(settings.activeProvider?.id).toBe("prov-1");
    expect(content.aiConfigured).toBe(true);
    expect(content.aiFeatures).toEqual({
      translation: false,
      insights: true,
      recommendation: false,
      agentFollowUps: true,
      agentMemory: true,
      agentAutoCompact: true,
    });

    hoisted.getProviders.mockResolvedValueOnce(providersResponse({ defaultId: "prov-2", configured: false }));
    await settings.refresh();
    expect(settings.activeProvider?.id).toBe("prov-2");
    expect(content.aiConfigured).toBe(false);
  });

  it("reports refresh failures", async () => {
    hoisted.getProviders.mockRejectedValueOnce(new Error("backend offline"));
    const { settings, ui } = setup();
    await settings.refresh();
    expect(ui.toast).toMatchObject({
      visible: true,
      isError: true,
      message: t("stores.settings.readFailed", { error: "backend offline" }),
    });
    expect(settings.providers).toEqual([]);
  });

  it("ignores a stale refresh that resolves after a provider mutation", async () => {
    const stale = deferred<AiProvidersResponse>();
    const fresh = providersResponse({
      providers: [provider({ id: "prov-new", name: "New Provider", isDefault: true })],
      defaultId: "prov-new",
    });
    hoisted.getProviders.mockReturnValueOnce(stale.promise);
    hoisted.createProvider.mockResolvedValueOnce(fresh);
    const { settings } = setup();

    const refreshing = settings.refresh();
    await settings.create({ name: "New Provider" });
    stale.resolve(providersResponse());
    await refreshing;
    await flushPromises();

    expect(settings.activeProvider?.id).toBe("prov-new");
  });
});

describe("useSettingsStore setFeature", () => {
  it("saves a feature toggle and updates content state", async () => {
    hoisted.saveAiFeatures.mockResolvedValueOnce({
      ok: true,
      features: makeAiFeatures({ translation: false }),
    });
    const { settings, content, ui } = setup();

    const promise = settings.setFeature("translation", false);
    expect(settings.featureSaving).toBe(true);
    await expect(promise).resolves.toBe(true);
    expect(hoisted.saveAiFeatures).toHaveBeenCalledWith({ translation: false });
    expect(content.aiFeatures.translation).toBe(false);
    expect(settings.featureSaving).toBe(false);
    expect(ui.toast).toMatchObject({
      isError: false,
      message: t("stores.settings.featureToggled", {
        state: t("stores.settings.disabled"),
        label: t("stores.settings.featureTranslation"),
      }),
    });
  });

  it("saves the agent follow-up toggle and reports its label", async () => {
    hoisted.saveAiFeatures.mockResolvedValueOnce({
      ok: true,
      features: makeAiFeatures({ agentFollowUps: false }),
    });
    const { settings, content, ui } = setup();

    await expect(settings.setFeature("agentFollowUps", false)).resolves.toBe(true);
    expect(hoisted.saveAiFeatures).toHaveBeenCalledWith({ agentFollowUps: false });
    expect(content.aiFeatures.agentFollowUps).toBe(false);
    expect(ui.toast).toMatchObject({
      isError: false,
      message: t("stores.settings.featureToggled", {
        state: t("stores.settings.disabled"),
        label: t("stores.settings.featureAgentFollowUps"),
      }),
    });
  });

  it("optimistically applies the toggle before the save resolves", async () => {
    const pending = deferred<{ ok: boolean; features: ReturnType<typeof makeAiFeatures> }>();
    hoisted.saveAiFeatures.mockReturnValueOnce(pending.promise);
    const { settings, content } = setup();

    const promise = settings.setFeature("translation", false);
    expect(settings.featureSaving).toBe(true);
    expect(content.aiFeatures.translation).toBe(false);

    pending.resolve({ ok: true, features: makeAiFeatures({ translation: false }) });
    await expect(promise).resolves.toBe(true);
    expect(content.aiFeatures.translation).toBe(false);
    expect(settings.featureSaving).toBe(false);
  });

  it("rolls back the optimistic toggle when the save fails", async () => {
    const pending = deferred<{ ok: boolean; features: ReturnType<typeof makeAiFeatures> }>();
    hoisted.saveAiFeatures.mockReturnValueOnce(pending.promise);
    const { settings, content } = setup();

    const promise = settings.setFeature("insights", false);
    expect(settings.featureSaving).toBe(true);
    expect(content.aiFeatures.insights).toBe(false);

    pending.reject(new Error("network down"));
    await expect(promise).resolves.toBe(false);
    expect(content.aiFeatures.insights).toBe(true);
    expect(settings.featureSaving).toBe(false);
  });

  it("ignores toggles while a save is already in flight", async () => {
    const pending = deferred<{ ok: boolean; features: ReturnType<typeof makeAiFeatures> }>();
    hoisted.saveAiFeatures.mockReturnValueOnce(pending.promise);
    const { settings } = setup();

    const first = settings.setFeature("insights", false);
    await expect(settings.setFeature("translation", false)).resolves.toBe(false);
    expect(hoisted.saveAiFeatures).toHaveBeenCalledTimes(1);

    pending.resolve({ ok: true, features: makeAiFeatures({ insights: false }) });
    await expect(first).resolves.toBe(true);
  });

  it("reloads dependent stores when the recommendation feature changes", async () => {
    hoisted.recommendation.loaded = true;
    hoisted.pool.loaded = true;
    hoisted.favorites.loaded = true;
    hoisted.preferences.loaded = true;
    hoisted.saveAiFeatures.mockResolvedValueOnce({
      ok: true,
      features: makeAiFeatures({ recommendation: false }),
    });
    const { settings } = setup();

    await settings.setFeature("recommendation", false);
    expect(hoisted.recommendationReload).toHaveBeenCalledTimes(1);
    expect(hoisted.poolReload).toHaveBeenCalledTimes(1);
    expect(hoisted.favoritesReload).toHaveBeenCalledTimes(1);
    expect(hoisted.preferencesRefresh).toHaveBeenCalledTimes(1);
  });

  it("skips dependent reloads for unloaded stores or unchanged recommendation values", async () => {
    hoisted.saveAiFeatures.mockResolvedValueOnce({
      ok: true,
      features: makeAiFeatures({ recommendation: false }),
    });
    const { settings } = setup();

    await settings.setFeature("recommendation", false);
    expect(hoisted.recommendationReload).not.toHaveBeenCalled();
    expect(hoisted.poolReload).not.toHaveBeenCalled();
    expect(hoisted.favoritesReload).not.toHaveBeenCalled();
    expect(hoisted.preferencesRefresh).not.toHaveBeenCalled();

    hoisted.recommendation.loaded = true;
    hoisted.saveAiFeatures.mockResolvedValueOnce({
      ok: true,
      features: makeAiFeatures({ recommendation: false }),
    });
    await settings.setFeature("recommendation", false);
    expect(hoisted.recommendationReload).not.toHaveBeenCalled();
  });

  it("reports feature save failures and restores the busy flag", async () => {
    hoisted.saveAiFeatures.mockRejectedValueOnce(new Error("permission denied"));
    const { settings, ui, content } = setup();

    await expect(settings.setFeature("translation", false)).resolves.toBe(false);
    expect(content.aiFeatures.translation).toBe(true);
    expect(settings.featureSaving).toBe(false);
    expect(ui.toast).toMatchObject({
      isError: true,
      message: t("stores.settings.saveFeatureFailed", { error: "permission denied" }),
    });
  });
});

describe("useSettingsStore clear and provider mutations", () => {
  it("clears the AI key after confirmation", async () => {
    const { settings, ui } = setup();
    const confirm = useConfirmStore();

    const promise = settings.clear();
    expect(confirm.current?.danger).toBe(true);
    confirm.cancel();
    await promise;
    expect(hoisted.clearAiKey).not.toHaveBeenCalled();

    const second = settings.clear();
    confirm.accept();
    await second;
    expect(hoisted.clearAiKey).toHaveBeenCalledTimes(1);
    expect(hoisted.getProviders).toHaveBeenCalledTimes(1);
    expect(ui.toast).toMatchObject({
      isError: false,
      message: t("stores.settings.keyCleared"),
    });
  });

  it("reports key clear failures", async () => {
    hoisted.clearAiKey.mockRejectedValueOnce(new Error("clear failed"));
    const { settings, ui } = setup();
    const promise = settings.clear();
    useConfirmStore().accept();
    await promise;
    expect(ui.toast).toMatchObject({
      isError: true,
      message: t("stores.settings.clearFailed", { error: "clear failed" }),
    });
  });

  it("creates providers and optionally suppresses the success toast", async () => {
    hoisted.createProvider.mockResolvedValueOnce(providersResponse());
    const { settings, ui, content } = setup();
    const input = {
      name: "Provider One",
      providerType: "openai-compatible",
      baseUrl: "https://api.openai.com/v1",
      model: "gpt-test",
      apiKey: "sk-key",
      isDefault: true,
    };

    await expect(settings.create(input)).resolves.toBe(true);
    expect(hoisted.createProvider).toHaveBeenCalledWith(input);
    expect(settings.providers).toHaveLength(2);
    expect(content.aiConfigured).toBe(true);
    expect(ui.toast).toMatchObject({
      isError: false,
      message: t("stores.settings.providerAdded"),
    });

    ui.hideToast();
    hoisted.createProvider.mockResolvedValueOnce(providersResponse());
    await expect(settings.create(input, true)).resolves.toBe(true);
    expect(ui.toast.visible).toBe(false);
  });

  it("reports provider creation failures", async () => {
    hoisted.createProvider.mockRejectedValueOnce(new Error("invalid provider"));
    const { settings, ui } = setup();
    await expect(settings.create({ name: "x" })).resolves.toBe(false);
    expect(ui.toast).toMatchObject({
      isError: true,
      message: t("stores.settings.addFailed", { error: "invalid provider" }),
    });
  });

  it("updates providers and resumes pending translation and insight work", async () => {
    hoisted.reading.pendingTranslationPaperId = "p1";
    hoisted.reading.pendingInsight = { paperId: "p2", field: "method" };
    hoisted.updateProvider.mockResolvedValueOnce(providersResponse({ defaultId: "prov-2" }));
    const { settings, ui } = setup();

    await expect(settings.update("prov-1", { name: "Updated" })).resolves.toBe(true);
    expect(hoisted.updateProvider).toHaveBeenCalledWith("prov-1", { name: "Updated" });
    expect(settings.activeProvider?.id).toBe("prov-2");
    expect(hoisted.push).toHaveBeenCalledWith({ name: "recommend" });
    expect(hoisted.reading.pendingTranslationPaperId).toBeNull();
    expect(hoisted.reading.pendingInsight).toBeNull();
    expect(hoisted.translateAbstract).toHaveBeenCalledWith("p1");
    expect(hoisted.generateInsight).toHaveBeenCalledWith("p2", "method");
    expect(ui.toast).toMatchObject({ isError: false, message: t("stores.settings.providerSaved") });
    await flushPromises();
  });

  it("skips navigation when no pending AI work exists and suppresses quiet toasts", async () => {
    hoisted.updateProvider.mockResolvedValueOnce(providersResponse());
    const { settings, ui } = setup();
    await expect(settings.update("prov-1", { name: "Updated" }, true)).resolves.toBe(true);
    expect(hoisted.push).not.toHaveBeenCalled();
    expect(hoisted.translateAbstract).not.toHaveBeenCalled();
    expect(ui.toast.visible).toBe(false);
  });

  it("does not resume pending work when an update fails", async () => {
    hoisted.reading.pendingTranslationPaperId = "p1";
    hoisted.updateProvider.mockRejectedValueOnce(new Error("save failed"));
    const { settings, ui } = setup();
    await expect(settings.update("prov-1", { name: "Updated" })).resolves.toBe(false);
    expect(hoisted.translateAbstract).not.toHaveBeenCalled();
    expect(hoisted.reading.pendingTranslationPaperId).toBe("p1");
    expect(ui.toast).toMatchObject({
      isError: true,
      message: t("stores.settings.saveFailed", { error: "save failed" }),
    });
  });

  it("deletes providers only after confirmation", async () => {
    const { settings, ui } = setup();
    const confirm = useConfirmStore();

    const canceled = settings.remove("prov-1");
    expect(confirm.current?.danger).toBe(true);
    confirm.cancel();
    await canceled;
    expect(hoisted.deleteProvider).not.toHaveBeenCalled();

    hoisted.deleteProvider.mockResolvedValueOnce(providersResponse({ providers: [], defaultId: null }));
    const accepted = settings.remove("prov-1");
    confirm.accept();
    await accepted;
    expect(hoisted.deleteProvider).toHaveBeenCalledWith("prov-1");
    expect(settings.providers).toEqual([]);
    expect(ui.toast).toMatchObject({
      isError: false,
      message: t("stores.settings.providerDeleted"),
    });

    hoisted.deleteProvider.mockRejectedValueOnce(new Error("in use"));
    const failed = settings.remove("prov-1");
    confirm.accept();
    await failed;
    expect(ui.toast).toMatchObject({
      isError: true,
      message: t("stores.settings.deleteFailed", { error: "in use" }),
    });
  });

  it("switches the default provider", async () => {
    hoisted.setDefaultProvider.mockResolvedValueOnce(providersResponse({ defaultId: "prov-2" }));
    const { settings, ui } = setup();
    await settings.setDefault("prov-2");
    expect(hoisted.setDefaultProvider).toHaveBeenCalledWith("prov-2");
    expect(settings.activeProvider?.id).toBe("prov-2");
    expect(ui.toast).toMatchObject({
      isError: false,
      message: t("stores.settings.defaultSwitched"),
    });

    hoisted.setDefaultProvider.mockRejectedValueOnce(new Error("not found"));
    await settings.setDefault("missing");
    expect(ui.toast).toMatchObject({
      isError: true,
      message: t("stores.settings.switchFailed", { error: "not found" }),
    });
  });

  it("tests provider connections with success, failure and request error toasts", async () => {
    const { settings, ui } = setup();

    hoisted.testProvider.mockResolvedValueOnce({ ok: true });
    await settings.test("prov-1");
    expect(ui.toast).toMatchObject({ isError: false, message: t("stores.settings.testSuccess") });

    hoisted.testProvider.mockResolvedValueOnce({ ok: false, category: "auth", error: "bad key" });
    await settings.test("prov-1");
    expect(ui.toast).toMatchObject({
      isError: true,
      message: t("stores.settings.testFailed", { category: "auth", error: "bad key" }),
    });

    hoisted.testProvider.mockRejectedValueOnce(new Error("network"));
    await settings.test("prov-1");
    expect(ui.toast).toMatchObject({
      isError: true,
      message: t("stores.settings.testRequestFailed", { error: "network" }),
    });
  });
});
