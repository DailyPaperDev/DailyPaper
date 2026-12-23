import { errorMessage } from "../domain";
import { schedule as defaultCollectorSchedule } from "../../config/collector.json";
import { defineStore } from "pinia";
import { computed, onScopeDispose, ref } from "vue";
import {
  getCollectorJournalsApi,
  getCollectorStatusApi,
  onCollectorProgressApi,
  saveCollectorJournalsApi,
  saveCollectorScheduleApi,
  triggerCollectApi,
} from "../services/collector";
import type {
  CollectRangeRequest,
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
  const statusText = computed(() => {
    if (!status.value) return t("stores.collector.reading");
    if (status.value.running) return progressMessage.value || t("stores.collector.collecting");
    if (status.value.lastError) return t("stores.collector.lastFailed", { error: status.value.lastError });
    const report = status.value.lastReport;
    if (!status.value.hasPapers && !report) return t("stores.collector.notCollected");
    if (!status.value.hasPapers && report?.rawHits === 0) return t("stores.collector.noMatches");
    if (!report) return status.value.lastRunAt
      ? t("stores.collector.lastRun", { time: status.value.lastRunAt })
      : t("stores.collector.neverRun");
    const added = report.applied || report.newCount;
    if (!added) return t("stores.collector.lastHitNoNew", { hits: report.rawHits });
    return t("stores.collector.lastRunAdded", { added })
      + (report.applied ? t("stores.collector.applied") : t("stores.collector.preview"));
  });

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
    status, running, schedule, scheduleSummary, progress, percent, progressMessage, failedSources, statusText,
    availableJournals, selectedJournals, journalGroups,
    refresh, refreshJournals, saveJournals, saveSchedule, selectAll, selectCore, clearJournals, trigger,
  };
});
