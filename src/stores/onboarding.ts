import { errorMessage, formatDataDir } from "../domain";
import { defineStore } from "pinia";
import { ref } from "vue";
import { changeDataDirApi, completeOnboardingApi, getSetupStatusApi } from "../services/setup";
import type { SetupStatusResponse } from "../types/api";
import { useUiStore } from "./ui";
import { translate as t } from "../i18n";

export const useOnboardingStore = defineStore("onboarding", () => {
  const ui = useUiStore();

  const loaded = ref(false);
  const active = ref(false);
  const status = ref<SetupStatusResponse | null>(null);
  const step = ref(1);
  const collectionStarted = ref(false);
  const saving = ref(false);
  const replay = ref(false);
  const lastError = ref("");
  let loadingPromise: Promise<void> | null = null;

  const totalSteps = 4;

  async function refresh(): Promise<SetupStatusResponse | null> {
    try {
      const next = await getSetupStatusApi();
      status.value = next;
      lastError.value = "";
      return next;
    } catch (error) {
      lastError.value = t("stores.onboarding.readStateFailed", { error: errorMessage(error) });
      ui.showToast(lastError.value, true);
      return null;
    }
  }

  async function load(): Promise<void> {
    if (loaded.value) return;
    if (loadingPromise) return loadingPromise;
    loadingPromise = (async () => {
      try {
        const next = await refresh();
        if (next && !replay.value) {
          active.value = Boolean(next.firstRun);
        }
      } finally {
        loaded.value = true;
        loadingPromise = null;
      }
    })();
    return loadingPromise;
  }

  async function saveDataDir(path: string, quiet = false): Promise<boolean> {
    saving.value = true;
    lastError.value = "";
    try {
      const result = await changeDataDirApi(path);
      status.value = result;
      if (result.changed && !quiet) ui.showToast(t("stores.onboarding.dataDirSwitched", { path: formatDataDir(result.dataDir) }));
      return true;
    } catch (error) {
      lastError.value = t("stores.onboarding.dataDirFailed", { error: errorMessage(error) });
      ui.showToast(lastError.value, true);
      return false;
    } finally {
      saving.value = false;
    }
  }

  async function complete(skipped = false): Promise<void> {
    saving.value = true;
    lastError.value = "";
    try {
      const next = await completeOnboardingApi(skipped);
      status.value = next;
      active.value = false;
      replay.value = false;
      step.value = 1;
      collectionStarted.value = false;
    } catch (error) {
      lastError.value = t("stores.onboarding.saveStateFailed", { error: errorMessage(error) });
      ui.showToast(lastError.value, true);
    } finally {
      saving.value = false;
    }
  }

  function open(startStep = 1, started = false): void {
    replay.value = true;
    step.value = Math.max(1, Math.min(totalSteps, startStep));
    collectionStarted.value = started;
    active.value = true;
    void refresh();
  }

  function go(nextStep: number): void {
    step.value = Math.max(1, Math.min(totalSteps, nextStep));
  }

  function closeReplay(): void {
    if (!replay.value) return;
    replay.value = false;
    active.value = false;
    step.value = 1;
    collectionStarted.value = false;
  }

  function setCollectionStarted(value = true): void {
    collectionStarted.value = value;
  }

  return {
    loaded, active, status, step, collectionStarted, saving, lastError,
    load, saveDataDir, complete, open, closeReplay, go, setCollectionStarted,
  };
});
