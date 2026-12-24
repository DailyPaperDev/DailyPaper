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

  const activeProvider = computed<AiProvider | null>(
    () => providers.value.find((item) => item.id === defaultId.value) ?? providers.value[0] ?? null,
  );
  const statusText = computed<string>(() => {
    const active = activeProvider.value;
    if (!active?.configured) return t("stores.settings.statusNoKey");
    return t("stores.settings.statusProvider", { name: active.name, model: active.model, hint: active.apiKeyHint || t("stores.settings.statusConfigured") });
  });

  function applyProviderState(data: AiProvidersResponse): void {
    providers.value = data.providers;
    defaultId.value = data.defaultId;
    content.setAiConfigured(Boolean(data.configured));
  }

  async function refresh(): Promise<void> {
    try {
      const [providerState, featureState] = await Promise.all([
        getProvidersApi(),
        getAiFeaturesApi(),
      ]);
      applyProviderState(providerState);
      content.setAiFeatures(featureState.features);
    } catch (error) {
      ui.showToast(t("stores.settings.readFailed", { error: errorMessage(error) }), true);
    }
  }

  async function setFeature(key: AiFeatureKey, enabled: boolean): Promise<boolean> {
    if (featureSaving.value) return false;
    featureSaving.value = true;
    const previous = content.aiFeatures[key];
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
      };
      const state = enabled ? t("stores.settings.enabled") : t("stores.settings.disabled");
      ui.showToast(t("stores.settings.featureToggled", { state, label: t(labelKeys[key]) }));
      return true;
    } catch (error) {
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

  async function create(input: ProviderInput, quiet = false): Promise<boolean> {
    try {
      applyProviderState(await createProviderApi(input));
      if (!quiet) ui.showToast(t("stores.settings.providerAdded"));
      return true;
    } catch (error) {
      ui.showToast(t("stores.settings.addFailed", { error: errorMessage(error) }), true);
      return false;
    }
  }

  async function update(id: string, input: ProviderInput, quiet = false): Promise<boolean> {
    try {
      applyProviderState(await updateProviderApi(id, input));
      if (!quiet) ui.showToast(t("stores.settings.providerSaved"));
      await resumePendingTranslation();
      return true;
    } catch (error) {
      ui.showToast(t("stores.settings.saveFailed", { error: errorMessage(error) }), true);
      return false;
    }
  }

  async function remove(id: string): Promise<void> {
    const confirmDialog = useConfirmStore();
    if (!(await confirmDialog.ask({ message: t("stores.settings.deleteConfirm"), danger: true }))) return;
    try {
      applyProviderState(await deleteProviderApi(id));
      ui.showToast(t("stores.settings.providerDeleted"));
    } catch (error) {
      ui.showToast(t("stores.settings.deleteFailed", { error: errorMessage(error) }), true);
    }
  }

  async function setDefault(id: string): Promise<void> {
    try {
      applyProviderState(await setDefaultProviderApi(id));
      ui.showToast(t("stores.settings.defaultSwitched"));
    } catch (error) {
      ui.showToast(t("stores.settings.switchFailed", { error: errorMessage(error) }), true);
    }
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
    const pendingInsight = reading.pendingInsight;
    reading.pendingInsight = null;
    if (pending || pendingInsight) {
      await router.push({ name: "recommend" });
    }
    if (pending) {
      await reading.translateAbstract(pending);
    }
    if (pendingInsight) {
      await reading.generateInsight(pendingInsight.paperId, pendingInsight.field);
    }
  }

  return {
    providers, activeProvider, statusText, featureSaving,
    refresh, clear, create, update, remove, setDefault, test, setFeature,
  };
});
