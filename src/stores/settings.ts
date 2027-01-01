import { errorMessage } from "../domain";
import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { router } from "../router";
import {
  clearAiKeyApi,
  getAiFeaturesApi,
  saveAiFeaturesApi,
} from "../services/settings";
import {
  createProviderApi,
  deleteProviderApi,
  getProvidersApi,
  setDefaultProviderApi,
  testProviderApi,
  updateProviderApi,
  type ProviderInput,
} from "../services/aiproviders";
import type { AiFeatureKey, AiProvider, AiProvidersResponse } from "../types/api";
import { usePoolStore } from "./pool";
import { useContentStore } from "./content";
import { useFavoritesStore } from "./favorites";
import { usePreferencesStore } from "./preferences";
import { useReadingStore } from "./reading";
import { useRecommendationStore } from "./recommendation";
import { useUiStore } from "./ui";
import { useConfirmStore } from "./confirm";
import { translate as t } from "../i18n";

export const useSettingsStore = defineStore("settings", () => {
  const content = useContentStore();
  const ui = useUiStore();
  const reading = useReadingStore();

  const providers = ref<AiProvider[]>([]);
  const defaultId = ref<string | null>(null);
  const featureSaving = ref(false);
  let providerRefreshVersion = 0;

  const activeProvider = computed<AiProvider | null>(
    () => providers.value.find((item) => item.id === defaultId.value) ?? providers.value[0] ?? null,
  );
  function applyProviderState(data: AiProvidersResponse): void {
    providers.value = Array.isArray(data?.providers) ? data.providers : [];
    defaultId.value = data?.defaultId ?? null;
    content.setAiConfigured(Boolean(data?.configured));
  }

  async function refresh(): Promise<void> {
    const version = ++providerRefreshVersion;
    try {
      const [providerState, featureState] = await Promise.all([
        getProvidersApi(),
        getAiFeaturesApi(),
      ]);
      if (version === providerRefreshVersion) applyProviderState(providerState);
      if (featureState?.features) content.setAiFeatures(featureState.features);
    } catch (error) {
      if (version !== providerRefreshVersion) return;
      ui.showToast(t("stores.settings.readFailed", { error: errorMessage(error) }), true);
    }
  }

  async function setFeature(key: AiFeatureKey, enabled: boolean): Promise<boolean> {
    if (featureSaving.value) return false;
    featureSaving.value = true;
    const previous = content.aiFeatures[key];
    content.setAiFeatures({ [key]: enabled });
    try {
      const result = await saveAiFeaturesApi({ [key]: enabled });
      content.setAiFeatures(result.features);
      if (key === "recommendation" && previous !== enabled) {
        const recommendation = useRecommendationStore();
        const pool = usePoolStore();
        const favorites = useFavoritesStore();
        const preferences = usePreferencesStore();
        const tasks: Promise<unknown>[] = [];
        if (recommendation.loaded) tasks.push(recommendation.reload());
        if (pool.loaded) tasks.push(pool.reload());
        if (favorites.loaded) tasks.push(favorites.reload());
        if (preferences.loaded) tasks.push(preferences.refresh());
        await Promise.all(tasks);
      }
      const labelKeys: Record<AiFeatureKey, string> = {
        translation: "stores.settings.featureTranslation",
        insights: "stores.settings.featureInsights",
        recommendation: "stores.settings.featureRecommendation",
        agentFollowUps: "stores.settings.featureAgentFollowUps",
        agentMemory: "stores.settings.featureAgentMemory",
        agentAutoCompact: "stores.settings.featureAgentAutoCompact",
      };
      const state = enabled ? t("stores.settings.enabled") : t("stores.settings.disabled");
      ui.showToast(t("stores.settings.featureToggled", { state, label: t(labelKeys[key]) }));
      return true;
    } catch (error) {
      content.setAiFeatures({ [key]: previous });
      ui.showToast(t("stores.settings.saveFeatureFailed", { error: errorMessage(error) }), true);
      return false;
    } finally {
      featureSaving.value = false;
    }
  }

  async function clear(): Promise<void> {
    const confirmDialog = useConfirmStore();
    if (!(await confirmDialog.ask({ message: t("stores.settings.clearConfirm"), danger: true }))) return;
    try {
      await clearAiKeyApi();
      await refresh();
      ui.showToast(t("stores.settings.keyCleared"));
    } catch (error) {
      ui.showToast(t("stores.settings.clearFailed", { error: errorMessage(error) }), true);
    }
  }

  async function mutateProvider(
    request: () => Promise<AiProvidersResponse>,
    failKey: string,
    successKey?: string,
    after?: () => Promise<void>,
  ): Promise<boolean> {
    try {
      const state = await request();
      providerRefreshVersion += 1;
      applyProviderState(state);
      if (successKey) ui.showToast(t(successKey));
      if (after) await after();
      return true;
    } catch (error) {
      ui.showToast(t(failKey, { error: errorMessage(error) }), true);
      return false;
    }
  }

  async function create(input: ProviderInput, quiet = false): Promise<boolean> {
    return mutateProvider(
      () => createProviderApi(input),
      "stores.settings.addFailed",
      quiet ? undefined : "stores.settings.providerAdded",
    );
  }

  async function update(id: string, input: ProviderInput, quiet = false): Promise<boolean> {
    return mutateProvider(
      () => updateProviderApi(id, input),
      "stores.settings.saveFailed",
      quiet ? undefined : "stores.settings.providerSaved",
      resumePendingTranslation,
    );
  }

  async function remove(id: string): Promise<void> {
    const confirmDialog = useConfirmStore();
    if (!(await confirmDialog.ask({ message: t("stores.settings.deleteConfirm"), danger: true }))) return;
    await mutateProvider(() => deleteProviderApi(id), "stores.settings.deleteFailed", "stores.settings.providerDeleted");
  }

  async function setDefault(id: string): Promise<void> {
    await mutateProvider(() => setDefaultProviderApi(id), "stores.settings.switchFailed", "stores.settings.defaultSwitched");
  }

  async function test(id: string): Promise<void> {
    ui.showToast(t("stores.settings.testing"));
    try {
      const result = await testProviderApi(id);
      if (result.ok) {
        ui.showToast(t("stores.settings.testSuccess"));
      } else {
        ui.showToast(t("stores.settings.testFailed", { category: result.category || "unknown", error: result.error || t("common.unknownError") }), true);
      }
    } catch (error) {
      ui.showToast(t("stores.settings.testRequestFailed", { error: errorMessage(error) }), true);
    }
  }

  async function resumePendingTranslation(): Promise<void> {
    const pending = reading.pendingTranslationPaperId;
    reading.pendingTranslationPaperId = null;
    const pendingTitle = reading.pendingTitleTranslationPaperId;
    reading.pendingTitleTranslationPaperId = null;
    const pendingInsight = reading.pendingInsight;
    reading.pendingInsight = null;
    if (pending || pendingTitle || pendingInsight) {
      await router.push({ name: "recommend" });
    }
    if (pending) {
      await reading.translateAbstract(pending);
    }
    if (pendingTitle) {
      await reading.translateTitle(pendingTitle);
    }
    if (pendingInsight) {
      await reading.generateInsight(pendingInsight.paperId, pendingInsight.field);
    }
  }

  return {
    providers, activeProvider, featureSaving,
    refresh, clear, create, update, remove, setDefault, test, setFeature,
  };
});
