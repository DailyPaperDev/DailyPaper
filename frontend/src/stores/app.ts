import { defineStore } from "pinia";
import { ref } from "vue";
import { contentSignature } from "../domain/signature";
import { router } from "../router";
import { fetchAppData } from "../services/content";
import { useArchiveStore } from "./archive";
import { useContentStore } from "./content";
import { useRecommendationStore } from "./recommendation";
import { useUiStore } from "./ui";

export const useAppStore = defineStore("app", () => {
  const content = useContentStore();
  const archive = useArchiveStore();
  const recommendation = useRecommendationStore();
  const ui = useUiStore();

  const ready = ref(false);
  const fatalError = ref("");
  const initialized = ref(false);
  const updateCheckInFlight = ref(false);
  let pollingStarted = false;

  async function init(): Promise<void> {
    if (initialized.value) return;
    initialized.value = true;
    try {
      const fresh = await fetchAppData();
      content.applyData(fresh);
      archive.ensureDefaults();
      if (router.currentRoute.value.name === "recommend") {
        await recommendation.ensureDailyRecommendation();
        recommendation.rebuildOrder();
      }
      ready.value = true;
      startPolling();
    } catch (error) {
      fatalError.value = error instanceof Error ? error.message : String(error || "未知错误");
    }
  }

  async function checkForUpdates(manual = false, silent = false): Promise<void> {
    if (updateCheckInFlight.value || !content.data) return;
    updateCheckInFlight.value = true;
    try {
      const fresh = await fetchAppData();
      const signature = contentSignature(fresh);
      if (signature === content.dataSignature) {
        if (manual && !silent) ui.showToast(`已是最新 · 共 ${fresh.papers.length} 篇论文`);
        return;
      }
      const oldLatest = content.data.meta.latestRun || content.data.runs[0]?.date;
      const wasShowingLatestDay = archive.scope === "day" && archive.date === oldLatest;
      const oldDailyTop = recommendation.records[0]?.date || null;
      const oldCount = content.data.papers.length;
      content.applyData(fresh);
      if (!fresh.runs.some((run) => run.date === archive.date)) {
        archive.setDate(fresh.meta.latestRun || fresh.runs[0]?.date || "");
      } else if (wasShowingLatestDay && fresh.meta.latestRun && fresh.meta.latestRun !== oldLatest) {
        archive.setDate(fresh.meta.latestRun);
      }
      const newDailyTop = recommendation.records[0]?.date || null;
      if (newDailyTop && newDailyTop !== oldDailyTop
        && (!recommendation.dailyDate || recommendation.dailyDate === oldDailyTop)) {
        recommendation.dailyDate = newDailyTop;
      }
      if (ui.currentPage === "recommend") {
        await recommendation.ensureDailyRecommendation();
        recommendation.rebuildOrder();
      }
      archive.rebuild();
      const added = fresh.papers.length - oldCount;
      if (!silent) ui.showToast(added > 0 ? `已载入更新：新增 ${added} 篇论文` : "日报内容已更新");
    } catch (error) {
      if (manual && !silent) ui.showToast(`检查更新失败：${error instanceof Error ? error.message : String(error)}`, true);
    } finally {
      updateCheckInFlight.value = false;
    }
  }

  function startPolling(): void {
    if (pollingStarted) return;
    pollingStarted = true;
    window.setInterval(() => {
      if (!document.hidden) checkForUpdates(false);
    }, 30000);
    document.addEventListener("visibilitychange", () => {
      if (!document.hidden) checkForUpdates(false);
    });
    window.addEventListener("focus", () => checkForUpdates(false));
  }

  return { ready, fatalError, updateCheckInFlight, init, checkForUpdates };
});
