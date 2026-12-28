import { errorMessage } from "../domain";
import { schedule as defaultCollectorSchedule } from "../../config/collector.json";
import { defineStore } from "pinia";
import { computed, onScopeDispose, ref } from "vue";
import {
  getCollectorArxivCategoriesApi,
  getCollectorBiorxivCategoriesApi,
  getCollectorJournalsApi,
  getCollectorStatusApi,
  onCollectorProgressApi,
  saveCollectorArxivCategoriesApi,
  saveCollectorBiorxivCategoriesApi,
  saveCollectorJournalsApi,
  saveCollectorScheduleApi,
  triggerCollectApi,
} from "../services/collector";
import type {
  CollectRangeRequest,
  CollectorCategoryGroup,
  CollectorCategorySelectionResponse,
  CollectorJournalGroups,
  CollectorProgress,
  CollectorSchedule,
  CollectorStatus,
} from "../types/api";
import { useAppStore } from "./app";
import { useUiStore } from "./ui";
import { joinList, translate as t } from "../i18n";

export const useCollectorStore = defineStore("collector", () => {
  const app = useAppStore();
  const ui = useUiStore();

  const status = ref<CollectorStatus | null>(null);
  const availableJournals = ref<string[]>([]);
  const selectedJournals = ref<string[]>([]);
  const journalGroups = ref<CollectorJournalGroups>({ core: [], extended: [] });
  const availableArxivCategories = ref<string[]>([]);
  const selectedArxivCategories = ref<string[]>([]);
  const arxivCategoryGroups = ref<CollectorCategoryGroup[]>([]);
  const arxivCategoryDefaults = ref<string[]>([]);
  const maxSelectedArxivCategories = ref(20);
  const availableBiorxivCategories = ref<string[]>([]);
  const selectedBiorxivCategories = ref<string[]>([]);
  const biorxivCategoryGroups = ref<CollectorCategoryGroup[]>([]);
  const biorxivCategoryDefaults = ref<string[]>([]);
  const maxSelectedBiorxivCategories = ref(27);
  let pollTimer: number | null = null;
  let finalizeTimer: number | null = null;
  let unlistenProgress: (() => void) | null = null;
  let listenerPromise: Promise<void> | null = null;
  let listenerReady = false;
  let listenerFailed = false;
  let finalizeHandled = false;

  const running = computed(() => status.value?.running ?? false);
  const schedule = computed<CollectorSchedule>(() => {
    const configured = status.value?.schedule;
    if (configured) return configured;
    return {
      enabled: status.value?.enabled ?? defaultCollectorSchedule.enabled ?? true,
      times: defaultCollectorSchedule.times?.length ? [...defaultCollectorSchedule.times] : ["06:00"],
      nextRunAt: status.value?.nextRunAt ?? null,
    };
  });
  const scheduleSummary = computed(() => {
    if (!schedule.value.enabled) return t("stores.collector.scheduleOff");
    const times = schedule.value.times || [];
    return times.length
      ? t("stores.collector.scheduleDaily", { times: joinList(times) })
      : t("stores.collector.scheduleUnset");
  });
  const progress = computed(() => status.value?.progress ?? null);
  const percent = computed(() => progress.value?.percent ?? (status.value?.lastReport ? 100 : 0));
  const progressMessage = computed(() => {
    if (progress.value?.message) return progress.value.message;
    return running.value ? t("stores.collector.collecting") : "";
  });
  const failedSources = computed(() => (status.value?.lastReport?.sources ?? []).filter((item) => !item.ok));
  async function ensureProgressListener(): Promise<void> {
    if (listenerReady || listenerFailed) return;
    if (!listenerPromise) {
      listenerPromise = onCollectorProgressApi(handleProgress)
        .then((unlisten) => {
          unlistenProgress = unlisten;
          listenerReady = true;
        })
        .catch(() => {
          // Fall back to status polling if Tauri event listening is unavailable.
          listenerFailed = true;
        })
        .finally(() => {
          listenerPromise = null;
        });
    }
    await listenerPromise;
  }

  function scheduleFinalize(): void {
    if (finalizeTimer !== null) window.clearTimeout(finalizeTimer);
    finalizeTimer = window.setTimeout(() => {
      finalizeTimer = null;
      void finalizeRun();
    }, 120);
  }

  async function finalizeRun(): Promise<void> {
    stopPolling();
    await refresh(true);
    if (status.value?.running) {
      if (!listenerReady) startPolling();
      return;
    }
    if (finalizeHandled) return;
    finalizeHandled = true;
    await app.checkForUpdates(true);
  }

  function handleProgress(progress: CollectorProgress): void {
    if (progress.active) finalizeHandled = false;
    if (status.value) {
      status.value = { ...status.value, running: progress.active, progress };
    } else if (progress.active) {
      void refresh(true);
    }
    if (progress.active) {
      if (finalizeTimer !== null) {
        window.clearTimeout(finalizeTimer);
        finalizeTimer = null;
      }
      return;
    }
    scheduleFinalize();
  }

  async function refresh(silent = false): Promise<void> {
    await ensureProgressListener();
    try {
      status.value = await getCollectorStatusApi();
      if (status.value.running && !listenerReady && pollTimer === null) startPolling();
      if (!status.value.running && pollTimer !== null) stopPolling();
    } catch (error) {
      if (!silent) ui.showToast(t("stores.collector.readStatusFailed", { error: errorMessage(error) }), true);
    }
  }

  async function refreshJournals(): Promise<void> {
    try {
      const data = await getCollectorJournalsApi();
      availableJournals.value = data.available;
      selectedJournals.value = data.selected;
      journalGroups.value = data.groups || { core: data.available, extended: [] };
    } catch (error) {
      ui.showToast(t("stores.collector.readJournalsFailed", { error: errorMessage(error) }), true);
    }
  }

  async function saveJournals(quiet = false): Promise<boolean> {
    if (selectedJournals.value.length === 0) {
      ui.showToast(t("stores.collector.atLeastOneJournal"), true);
      return false;
    }
    try {
      const data = await saveCollectorJournalsApi(selectedJournals.value);
      selectedJournals.value = data.selected;
      if (data.groups) journalGroups.value = data.groups;
      if (!quiet) ui.showToast(t("stores.collector.journalsSaved", { count: data.selected.length }));
      return true;
    } catch (error) {
      ui.showToast(t("stores.collector.saveJournalsFailed", { error: errorMessage(error) }), true);
      return false;
    }
  }

  function applyArxivCategories(data: CollectorCategorySelectionResponse): void {
    const available = data.available || [];
    availableArxivCategories.value = available;
    selectedArxivCategories.value = data.selected || [];
    arxivCategoryGroups.value = data.groups?.length
      ? data.groups
      : [{ id: "all", categories: available }];
    arxivCategoryDefaults.value = data.defaults || [];
    maxSelectedArxivCategories.value = data.maxSelected > 0 ? data.maxSelected : 20;
  }

  async function refreshArxivCategories(): Promise<void> {
    try {
      applyArxivCategories(await getCollectorArxivCategoriesApi());
    } catch (error) {
      ui.showToast(t("stores.collector.readArxivCategoriesFailed", { error: errorMessage(error) }), true);
    }
  }

  async function saveArxivCategories(quiet = false): Promise<boolean> {
    if (selectedArxivCategories.value.length === 0) {
      ui.showToast(t("stores.collector.atLeastOneArxivCategory"), true);
      return false;
    }
    try {
      const data = await saveCollectorArxivCategoriesApi(selectedArxivCategories.value);
      applyArxivCategories(data);
      if (!quiet) ui.showToast(t("stores.collector.arxivCategoriesSaved", { count: data.selected.length }));
      return true;
    } catch (error) {
      ui.showToast(t("stores.collector.saveArxivCategoriesFailed", { error: errorMessage(error) }), true);
      return false;
    }
  }

  function restoreDefaultArxivCategories(): void {
    if (arxivCategoryDefaults.value.length) {
      selectedArxivCategories.value = [...arxivCategoryDefaults.value];
    }
  }

  function applyBiorxivCategories(data: CollectorCategorySelectionResponse): void {
    const available = data.available || [];
    availableBiorxivCategories.value = available;
    selectedBiorxivCategories.value = data.selected || [];
    biorxivCategoryGroups.value = data.groups?.length
      ? data.groups
      : [{ id: "all", categories: available }];
    biorxivCategoryDefaults.value = data.defaults || [];
    maxSelectedBiorxivCategories.value = data.maxSelected > 0 ? data.maxSelected : 27;
  }

  async function refreshBiorxivCategories(): Promise<void> {
    try {
      applyBiorxivCategories(await getCollectorBiorxivCategoriesApi());
    } catch (error) {
      ui.showToast(t("stores.collector.readBiorxivCategoriesFailed", { error: errorMessage(error) }), true);
    }
  }

  async function saveBiorxivCategories(quiet = false): Promise<boolean> {
    if (selectedBiorxivCategories.value.length === 0) {
      ui.showToast(t("stores.collector.atLeastOneBiorxivCategory"), true);
      return false;
    }
    try {
      const data = await saveCollectorBiorxivCategoriesApi(selectedBiorxivCategories.value);
      applyBiorxivCategories(data);
      if (!quiet) ui.showToast(t("stores.collector.biorxivCategoriesSaved", { count: data.selected.length }));
      return true;
    } catch (error) {
      ui.showToast(t("stores.collector.saveBiorxivCategoriesFailed", { error: errorMessage(error) }), true);
      return false;
    }
  }

  function restoreDefaultBiorxivCategories(): void {
    if (biorxivCategoryDefaults.value.length) {
      selectedBiorxivCategories.value = [...biorxivCategoryDefaults.value];
    }
  }

  async function saveSchedule(times: string[], enabled = true, quiet = false): Promise<boolean> {
    try {
      const data = await saveCollectorScheduleApi(times, enabled);
      if (status.value) {
        status.value = {
          ...status.value,
          enabled: data.enabled,
          scheduledHour: data.scheduledHour ?? status.value.scheduledHour,
          nextRunAt: data.nextRunAt,
          schedule: {
            enabled: data.enabled,
            times: data.times,
            scheduledHour: data.scheduledHour,
            nextRunAt: data.nextRunAt,
          },
        };
      } else {
        await refresh(true);
      }
      if (!quiet) ui.showToast(t("stores.collector.scheduleSaved", { times: joinList(data.times) }));
      return true;
    } catch (error) {
      ui.showToast(t("stores.collector.saveScheduleFailed", { error: errorMessage(error) }), true);
      return false;
    }
  }

  function selectAll(): void {
    selectedJournals.value = [...availableJournals.value];
  }

  function selectCore(): void {
    selectedJournals.value = [...journalGroups.value.core];
  }

  function clearJournals(): void {
    selectedJournals.value = [];
  }

  function stopPolling(): void {
    if (pollTimer !== null) {
      window.clearInterval(pollTimer);
      pollTimer = null;
    }
  }

  function startPolling(): void {
    stopPolling();
    pollTimer = window.setInterval(async () => {
      await refresh(true);
      if (!running.value) {
        stopPolling();
        await app.checkForUpdates(true);
      }
    }, 800);
  }

  async function trigger(
    apply: boolean,
    range: CollectRangeRequest | null = null,
  ): Promise<boolean> {
    if (running.value) {
      ui.showToast(t("stores.collector.alreadyRunning"), true);
      return false;
    }
    try {
      await ensureProgressListener();
      finalizeHandled = false;
      const result = await triggerCollectApi(apply, null, range);
      ui.showToast(apply ? t("stores.collector.started") : t("stores.collector.startedPreview"));
      if (result.running) {
        if (status.value) {
          status.value = { ...status.value, running: true };
        } else {
          await refresh(true);
        }
      } else {
        await refresh(true);
      }
      if (!listenerReady) startPolling();
      return true;
    } catch (error) {
      ui.showToast(t("stores.collector.startFailed", { error: errorMessage(error) }), true);
      return false;
    }
  }

  onScopeDispose(() => {
    stopPolling();
    if (finalizeTimer !== null) {
      window.clearTimeout(finalizeTimer);
      finalizeTimer = null;
    }
    if (unlistenProgress) {
      unlistenProgress();
      unlistenProgress = null;
    }
  });

  void ensureProgressListener();

  return {
    status, running, schedule, scheduleSummary, progress, percent, progressMessage, failedSources,
    availableJournals, selectedJournals, journalGroups,
    availableArxivCategories, selectedArxivCategories, arxivCategoryGroups,
    arxivCategoryDefaults, maxSelectedArxivCategories,
    availableBiorxivCategories, selectedBiorxivCategories, biorxivCategoryGroups,
    biorxivCategoryDefaults, maxSelectedBiorxivCategories,
    refresh, refreshJournals, saveJournals, saveSchedule, selectAll, selectCore, clearJournals, trigger,
    refreshArxivCategories, saveArxivCategories, restoreDefaultArxivCategories,
    refreshBiorxivCategories, saveBiorxivCategories, restoreDefaultBiorxivCategories,
  };
});
