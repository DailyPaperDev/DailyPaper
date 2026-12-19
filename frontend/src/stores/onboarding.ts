import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { changeDataDirApi, completeOnboardingApi, getSetupStatusApi } from "../services/setup";
import type { SetupStatusResponse } from "../types/api";
import { useUiStore } from "./ui";

export const useOnboardingStore = defineStore("onboarding", () => {
  const ui = useUiStore();

  const loaded = ref(false);
  const active = ref(false);
  const status = ref<SetupStatusResponse | null>(null);
  const step = ref(1);
  const saving = ref(false);
  const replay = ref(false);
  const lastError = ref("");
  let loadingPromise: Promise<void> | null = null;

  const totalSteps = 4;
  const dataDir = computed(() => status.value?.dataDir || "");
  const journalsSelected = computed(() => status.value?.journals.selected.length || 0);
  const aiConfigured = computed(() => Boolean(status.value?.aiConfigured));

  async function refresh(): Promise<SetupStatusResponse | null> {
    try {
      const next = await getSetupStatusApi();
      status.value = next;
      lastError.value = "";
      return next;
    } catch (error) {
      lastError.value = `读取首次设置状态失败：${error instanceof Error ? error.message : String(error)}`;
      ui.showToast(lastError.value, true);
      return null;
    }
  }

  async function load(): Promise<void> {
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
      if (result.changed && !quiet) ui.showToast(`数据目录已切换到 ${result.dataDir}`);
      return true;
    } catch (error) {
      lastError.value = `设置数据目录失败：${error instanceof Error ? error.message : String(error)}`;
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
    } catch (error) {
      lastError.value = `保存引导状态失败：${error instanceof Error ? error.message : String(error)}`;
      ui.showToast(lastError.value, true);
    } finally {
      saving.value = false;
    }
  }

  function open(): void {
    replay.value = true;
    step.value = 1;
    active.value = true;
    void refresh();
  }

  function go(nextStep: number): void {
    step.value = Math.max(1, Math.min(totalSteps, nextStep));
  }

  return {
    loaded, active, status, step, saving, replay, lastError, totalSteps,
    dataDir, journalsSelected, aiConfigured,
    load, refresh, saveDataDir, complete, open, go,
  };
});
