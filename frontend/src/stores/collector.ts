import { defineStore } from "pinia";
import { computed, ref } from "vue";
import {
  getCollectorJournalsApi,
  getCollectorStatusApi,
  saveCollectorJournalsApi,
  triggerCollectApi,
} from "../services/collector";
import type { CollectorStatus } from "../types/api";
import { useAppStore } from "./app";
import { useUiStore } from "./ui";

export const useCollectorStore = defineStore("collector", () => {
  const app = useAppStore();
  const ui = useUiStore();

  const status = ref<CollectorStatus | null>(null);
  const availableJournals = ref<string[]>([]);
  const selectedJournals = ref<string[]>([]);
  let pollTimer: number | null = null;

  const running = computed(() => status.value?.running ?? false);
  const statusText = computed(() => {
    if (!status.value) return "读取中…";
    if (status.value.running) return "采集中，请稍候…";
    if (status.value.lastError) return `上次采集失败：${status.value.lastError}`;
    const report = status.value.lastReport;
    if (!status.value.hasPapers && !report) return "尚无论文，请开始首次采集。";
    if (!status.value.hasPapers && report?.rawHits === 0) return "采集已完成，当前没有匹配论文；可调整期刊后重试。";
    if (!report) return status.value.lastRunAt ? `上次采集 ${status.value.lastRunAt}` : "尚未运行过采集";
    const applied = report.applied ? `，入池 ${report.applied} 篇` : "，无新增";
    return `上次采集：命中 ${report.rawHits} · 新增 ${report.newCount}${applied}`;
  });

  async function refresh(): Promise<void> {
    try {
      status.value = await getCollectorStatusApi();
    } catch (error) {
      ui.showToast(`读取采集状态失败：${error instanceof Error ? error.message : String(error)}`, true);
    }
  }

  async function refreshJournals(): Promise<void> {
    try {
      const data = await getCollectorJournalsApi();
      availableJournals.value = data.available;
      selectedJournals.value = data.selected;
    } catch (error) {
      ui.showToast(`读取期刊列表失败：${error instanceof Error ? error.message : String(error)}`, true);
    }
  }

  async function saveJournals(): Promise<void> {
    if (selectedJournals.value.length === 0) {
      ui.showToast("至少选择一个期刊", true);
      return;
    }
    try {
      const data = await saveCollectorJournalsApi(selectedJournals.value);
      selectedJournals.value = data.selected;
      ui.showToast(`已保存 ${data.selected.length} 个期刊`);
    } catch (error) {
      ui.showToast(`保存期刊列表失败：${error instanceof Error ? error.message : String(error)}`, true);
    }
  }

  async function selectAll(): Promise<void> {
    selectedJournals.value = [...availableJournals.value];
  }

  async function clearJournals(): Promise<void> {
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
      await refresh();
      if (!running.value) {
        stopPolling();
        await app.checkForUpdates(true);
      }
    }, 2000);
  }

  async function trigger(apply: boolean): Promise<void> {
    if (running.value) {
      ui.showToast("已有采集任务正在运行", true);
      return;
    }
    try {
      await triggerCollectApi(apply);
      ui.showToast(apply ? "已启动采集并自动入池" : "已启动预览采集（不入池）");
      await refresh();
      startPolling();
    } catch (error) {
      ui.showToast(`启动采集失败：${error instanceof Error ? error.message : String(error)}`, true);
    }
  }

  return {
    status, running, statusText,
    availableJournals, selectedJournals,
    refresh, refreshJournals, saveJournals, selectAll, clearJournals, trigger, stopPolling,
  };
});
