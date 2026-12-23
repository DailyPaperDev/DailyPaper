import { errorMessage } from "../domain";
import { getVersion } from "@tauri-apps/api/app";
import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { fetchAppData } from "../services/content";
import { usePoolStore } from "./pool";
import { useContentStore } from "./content";
import { useFavoritesStore } from "./favorites";
import { usePreferencesStore } from "./preferences";
import { useRecommendationStore } from "./recommendation";
import { useUiStore } from "./ui";
import { translate as t } from "../i18n";

export type AppUpdateStatus = "idle" | "checking" | "downloading" | "ready" | "installing" | "error";

const APP_UPDATE_INTERVAL_MS = 6 * 60 * 60 * 1000;
const APP_UPDATE_START_DELAY_MS = 8000;

export const useAppStore = defineStore("app", () => {
  const content = useContentStore();
  const pool = usePoolStore();
  const recommendation = useRecommendationStore();
  const favorites = useFavoritesStore();
  const preferences = usePreferencesStore();
  const ui = useUiStore();

  const ready = ref(false);
  const fatalError = ref("");
  const initialized = ref(false);
  const updateCheckInFlight = ref(false);
  const appUpdateStatus = ref<AppUpdateStatus>("idle");
  const appUpdateVersion = ref("");
  const appUpdateProgress = ref<number | null>(null);
  const appUpdateError = ref("");
  const appUpdateBusy = computed(() => appUpdateStatus.value === "checking"
    || appUpdateStatus.value === "downloading"
    || appUpdateStatus.value === "installing");
  let pollingStarted = false;
  let updatePollingStarted = false;
  let appUpdateInFlight = false;
  let pendingUpdate: Update | null = null;
  let appUpdateCheckedAt = 0;

  async function init(options: { poll?: boolean } = {}): Promise<void> {
    if (initialized.value || fatalError.value) return;
    initialized.value = true;
    try {
      const fresh = await fetchAppData();
      content.applyBootstrap(fresh);
      ready.value = true;
      if (options.poll !== false) {
        startPolling();
        startUpdatePolling();
      }
    } catch (error) {
      fatalError.value = errorMessage(error);
    }
  }

  async function checkForUpdates(manual = false, silent = false): Promise<void> {
    if (updateCheckInFlight.value || !content.ready) return;
    updateCheckInFlight.value = true;
    try {
      const fresh = await fetchAppData();
      if (fresh.signature === content.signature) {
        if (manual && !silent) ui.showToast(t("stores.app.latestCount", { count: fresh.summary.paperCount }));
        return;
      }
      const oldCount = content.summary?.paperCount ?? 0;
      const oldDailyTop = recommendation.records[0]?.date || null;
      content.applyBootstrap(fresh);

      if (pool.loaded) await pool.reload();
      if (recommendation.loaded) {
        const nextTop = fresh.summary.latestRun || null;
        if (nextTop && nextTop !== oldDailyTop
          && (!recommendation.dailyDate || recommendation.dailyDate === oldDailyTop)) {
          recommendation.dailyDate = nextTop;
        }
        await recommendation.reload();
        if (ui.currentPage === "recommend" && recommendation.record
          && (recommendation.record.recommendedIds === null
            || !recommendation.record.completed)) {
          await recommendation.ensureDailyRecommendation();
        }
      }
      if (favorites.loaded) await favorites.reload();
      if (preferences.loaded) await preferences.refresh();
      const added = fresh.summary.paperCount - oldCount;
      if (!silent) ui.showToast(added > 0 ? t("stores.app.loadedUpdate", { count: added }) : t("stores.app.contentUpdated"));
    } catch (error) {
      if (manual && !silent) ui.showToast(t("stores.app.checkFailed", { error: errorMessage(error) }), true);
    } finally {
      updateCheckInFlight.value = false;
    }
  }

  async function releasePendingUpdate(): Promise<void> {
    const current = pendingUpdate;
    pendingUpdate = null;
    if (current) {
      try {
        await current.close();
      } catch {
        // The update resource may already be released after installation.
      }
    }
  }

  async function currentAppVersion(): Promise<string> {
    try {
      return await getVersion();
    } catch {
      return "";
    }
  }

  async function checkAppUpdate(manual = false): Promise<void> {
    if (appUpdateInFlight) {
      if (!manual) return;
      if (appUpdateStatus.value === "ready") {
        ui.showToast(t("stores.app.updateReadySidebar", { version: appUpdateVersion.value }));
      } else if (appUpdateStatus.value === "downloading") {
        ui.showToast(appUpdateProgress.value === null
          ? t("stores.app.downloadingVersion", { version: appUpdateVersion.value })
          : t("stores.app.downloadingVersionPercent", { version: appUpdateVersion.value, progress: appUpdateProgress.value }));
      }
      return;
    }
    if (manual && appUpdateStatus.value === "ready") {
      ui.showToast(t("stores.app.updateReadySidebar", { version: appUpdateVersion.value }));
      return;
    }
    if (!manual && import.meta.env.DEV) return;
    if (!manual && (appUpdateStatus.value === "ready" || appUpdateStatus.value === "downloading")) return;
    const now = Date.now();
    if (!manual && appUpdateCheckedAt > 0 && now - appUpdateCheckedAt < APP_UPDATE_INTERVAL_MS) return;

    appUpdateInFlight = true;
    appUpdateStatus.value = "checking";
    appUpdateVersion.value = "";
    appUpdateProgress.value = null;
    appUpdateError.value = "";
    await releasePendingUpdate();
    let startedDownload = false;
    try {
      const update = await check();
      appUpdateCheckedAt = Date.now();
      if (!update) {
        appUpdateStatus.value = "idle";
        if (manual) {
          const version = await currentAppVersion();
          ui.showToast(version ? t("stores.app.upToDateVersion", { version }) : t("stores.app.upToDate"));
        }
        return;
      }
      pendingUpdate = update;
      appUpdateVersion.value = update.version;
      appUpdateStatus.value = "downloading";
      startedDownload = true;
      if (manual) ui.showToast(t("stores.app.updateFound", { version: update.version }));
      let contentLength = 0;
      let downloaded = 0;
      await update.download((event) => {
        if (event.event === "Started") {
          contentLength = event.data.contentLength ?? 0;
          downloaded = 0;
          appUpdateProgress.value = contentLength > 0 ? 0 : null;
        } else if (event.event === "Progress") {
          downloaded += event.data.chunkLength;
          if (contentLength > 0) {
            appUpdateProgress.value = Math.min(100, Math.round((downloaded / contentLength) * 100));
          }
        } else if (event.event === "Finished") {
          appUpdateProgress.value = 100;
        }
      });
      appUpdateProgress.value = 100;
      appUpdateStatus.value = "ready";
      ui.showToast(t("stores.app.updateDownloaded", { version: update.version }));
    } catch (error) {
      const message = errorMessage(error);
      await releasePendingUpdate();
      if (startedDownload && appUpdateVersion.value) {
        appUpdateStatus.value = "error";
        appUpdateError.value = message;
      } else {
        appUpdateStatus.value = "idle";
      }
      if (manual) ui.showToast(t("stores.app.checkFailed", { error: message }), true);
    } finally {
      appUpdateInFlight = false;
      if (appUpdateStatus.value === "checking") appUpdateStatus.value = "idle";
    }
  }

  async function installAppUpdate(): Promise<void> {
    if (appUpdateStatus.value !== "ready" || !pendingUpdate) return;
    const update = pendingUpdate;
    appUpdateStatus.value = "installing";
    appUpdateError.value = "";
    ui.showToast(t("stores.app.restartingUpdate", { version: appUpdateVersion.value }));
    try {
      await update.install();
      await relaunch();
    } catch (error) {
      appUpdateStatus.value = "ready";
      ui.showToast(t("stores.app.installFailed", { error: errorMessage(error) }), true);
    }
  }

  async function retryAppUpdate(): Promise<void> {
    if (appUpdateInFlight) return;
    await releasePendingUpdate();
    appUpdateStatus.value = "idle";
    appUpdateError.value = "";
    await checkAppUpdate(true);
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

  function startUpdatePolling(): void {
    if (updatePollingStarted) return;
    updatePollingStarted = true;
    window.setTimeout(() => {
      if (!document.hidden) void checkAppUpdate(false);
    }, APP_UPDATE_START_DELAY_MS);
    window.setInterval(() => {
      if (!document.hidden) void checkAppUpdate(false);
    }, APP_UPDATE_INTERVAL_MS);
  }

  return {
    ready,
    fatalError,
    init,
    checkForUpdates,
    appUpdateStatus,
    appUpdateVersion,
    appUpdateProgress,
    appUpdateError,
    appUpdateBusy,
    checkAppUpdate,
    installAppUpdate,
    retryAppUpdate,
  };
});
