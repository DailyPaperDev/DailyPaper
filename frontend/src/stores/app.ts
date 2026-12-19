import { defineStore } from "pinia";
import { ref } from "vue";
import { fetchAppData } from "../services/content";
import { useArchiveStore } from "./archive";
import { useContentStore } from "./content";
import { useFavoritesStore } from "./favorites";
import { usePreferencesStore } from "./preferences";
import { useRecommendationStore } from "./recommendation";
import { useUiStore } from "./ui";

export const useAppStore = defineStore("app", () => {
  const content = useContentStore();
  const archive = useArchiveStore();
  const recommendation = useRecommendationStore();
  const favorites = useFavoritesStore();
  const preferences = usePreferencesStore();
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
      content.applyBootstrap(fresh);
      ready.value = true;
      startPolling();
    } catch (error) {
      fatalError.value = error instanceof Error ? error.message : String(error || "未知错误");
    }
  }

  async function checkForUpdates(manual = false, silent = false): Promise<void> {
    if (updateCheckInFlight.value || !content.ready) return;
    updateCheckInFlight.value = true;
    try {
      const fresh = await fetchAppData();
      if (fresh.signature === content.signature) {
        if (manual && !silent) ui.showToast(`已是最新 · 共 ${fresh.summary.paperCount} 篇论文`);
        return;
      }
      const oldLatest = content.summary?.latestRun || content.meta.latestRun || null;
      const oldCount = content.summary?.paperCount ?? 0;
      const wasShowingLatestDay = archive.loaded && archive.scope === "day" && archive.date === oldLatest;
      const oldDailyTop = recommendation.records[0]?.date || null;
      content.applyBootstrap(fresh);

      if (archive.loaded) {
        if (wasShowingLatestDay && fresh.summary.latestRun && fresh.summary.latestRun !== oldLatest) {
          archive.setDate(fresh.summary.latestRun);
        } else if (archive.date && !fresh.runs.some((run) => run.date === archive.date)) {
          archive.setDate(fresh.summary.latestRun || fresh.runs[0]?.date || "");
        } else {
          archive.reload();
        }
      }
      if (recommendation.loaded) {
        const nextTop = fresh.summary.latestRun || null;
        if (nextTop && nextTop !== oldDailyTop
          && (!recommendation.dailyDate || recommendation.dailyDate === oldDailyTop)) {
          recommendation.dailyDate = nextTop;
        }
        await recommendation.reload();
        if (ui.currentPage === "recommend" && recommendation.record
          && recommendation.record.recommendedIds === null) {
          await recommendation.ensureDailyRecommendation();
        }
      }
      if (favorites.loaded) await favorites.reload();
      if (preferences.loaded) await preferences.refresh();
      const added = fresh.summary.paperCount - oldCount;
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
      if (!document.hidden) void checkForUpdates(false);
    }, 30000);
    document.addEventListener("visibilitychange", () => {
      if (!document.hidden) void checkForUpdates(false);
    });
    window.addEventListener("focus", () => { void checkForUpdates(false); });
  }

  return { ready, fatalError, updateCheckInFlight, init, checkForUpdates };
});
