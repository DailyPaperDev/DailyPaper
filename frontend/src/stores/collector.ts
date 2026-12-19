import { defineStore } from "pinia";
import { computed, ref } from "vue";
import {
  getCollectorJournalsApi,
  getCollectorStatusApi,
  saveCollectorJournalsApi,
  triggerCollectApi,
} from "../services/collector";
import type { CollectorJournalGroups, CollectorStatus } from "../types/api";
import { useAppStore } from "./app";
import { useUiStore } from "./ui";

export const useCollectorStore = defineStore("collector", () => {
  const app = useAppStore();
  const ui = useUiStore();

  const status = ref<CollectorStatus | null>(null);
  const availableJournals = ref<string[]>([]);
  const selectedJournals = ref<string[]>([]);
  const journalGroups = ref<CollectorJournalGroups>({ core: [], extended: [] });
  let pollTimer: number | null = null;

  const running = computed(() => status.value?.running ?? false);
  const progress = computed(() => status.value?.progress ?? null);
  const percent = computed(() => progress.value?.percent ?? (status.value?.lastReport ? 100 : 0));
  const progressMessage = computed(() => {
    if (progress.value?.message) return progress.value.message;
    return running.value ? "正在采集…" : "";
  });
  const failedSources = computed(() => (status.value?.lastReport?.sources ?? []).filter((item) => !item.ok));
  const statusText = computed(() => {
    if (!status.value) return "读取中…";
    if (status.value.running) return progressMessage.value || "正在采集…";
    if (status.value.lastError) return `上次采集失败：${status.value.lastError}`;
    const report = status.value.lastReport;
    if (!status.value.hasPapers && !report) return "尚未采集，可从公开来源获取首批论文。";
    if (!status.value.hasPapers && report?.rawHits === 0) return "采集完成，暂无匹配论文；可调整期刊后重试。";
    if (!report) return status.value.lastRunAt ? `上次采集：${status.value.lastRunAt}` : "尚未运行过采集";
    const added = report.applied || report.newCount;
    if (!added) return `上次采集：命中 ${report.rawHits} 条，无新增`;
    return `上次采集：新增 ${added} 篇${report.applied ? "已入池" : "（预览）"}`;
  });

  async function refresh(silent = false): Promise<void> {
    try {
      status.value = await getCollectorStatusApi();
      if (status.value.running && pollTimer === null) startPolling();
    } catch (error) {
      if (!silent) ui.showToast(`读取采集状态失败：${error instanceof Error ? error.message : String(error)}`, true);
    }
  }

  async function refreshJournals(): Promise<void> {
    try {
      const data = await getCollectorJournalsApi();
      availableJournals.value = data.available;
      selectedJournals.value = data.selected;
      journalGroups.value = data.groups || { core: data.available, extended: [] };
    } catch (error) {
      ui.showToast(`读取期刊列表失败：${error instanceof Error ? error.message : String(error)}`, true);
    }
  }

  async function saveJournals(quiet = false): Promise<boolean> {
    if (selectedJournals.value.length === 0) {
      ui.showToast("至少选择一个期刊", true);
      return false;
    }
    try {
      const data = await saveCollectorJournalsApi(selectedJournals.value);
      selectedJournals.value = data.selected;
      if (data.groups) journalGroups.value = data.groups;
      if (!quiet) ui.showToast(`已保存 ${data.selected.length} 个期刊`);
      return true;
    } catch (error) {
      ui.showToast(`保存期刊列表失败：${error instanceof Error ? error.message : String(error)}`, true);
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

  async function trigger(apply: boolean): Promise<void> {
    if (running.value) {
      ui.showToast("已有采集任务正在运行", true);
      return;
    }
    try {
      await triggerCollectApi(apply);
      ui.showToast(apply ? "已启动采集，稍候自动刷新" : "已启动预览采集（不入池）");
      await refresh(true);
      startPolling();
    } catch (error) {
      ui.showToast(`启动采集失败：${error instanceof Error ? error.message : String(error)}`, true);
    }
  }

  return {
    status, running, progress, percent, progressMessage, failedSources, statusText,
    availableJournals, selectedJournals, journalGroups,
    refresh, refreshJournals, saveJournals, selectAll, selectCore, clearJournals, trigger, stopPolling,
  };
});
