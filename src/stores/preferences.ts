import { errorMessage } from "../domain";
import { defineStore } from "pinia";
import { nextTick, ref } from "vue";
import { paperAnchorTop, restorePaperAnchor } from "../domain";
import {
  archiveFeedbackApi,
  deleteFeedbackArchiveApi,
  restoreFeedbackArchiveApi,
  saveFeedbackApi,
} from "../services/feedback";
import { getPreferencesApi } from "../services/preferences";
import {
  fetchRecommendationPageApi,
  saveRecommendationProfileApi,
} from "../services/recommendation";
import { rebuildDailyRecommendationApi } from "../services/daily";
import type { RatingArchive } from "../types/api";
import { usePoolStore } from "./pool";
import { useContentStore } from "./content";
import { useFavoritesStore } from "./favorites";
import { useRecommendationStore } from "./recommendation";
import { useUiStore } from "./ui";
import { translate as t } from "../i18n";

export const usePreferencesStore = defineStore("preferences", () => {
  const content = useContentStore();
  const ui = useUiStore();
  const recommendation = useRecommendationStore();
  const pool = usePoolStore();
  const favorites = useFavoritesStore();

  const saving = ref(false);
  const archiveArmed = ref(false);
  const deleteArmedId = ref<string | null>(null);
  const profileSaving = ref(false);
  const profileError = ref("");
  const hiddenCount = ref(0);
  const loading = ref(false);
  const loaded = ref(false);
  let archiveTimer: number | undefined;
  let deleteTimer: number | undefined;

  function disarmArchive(): void {
    archiveArmed.value = false;
    if (archiveTimer) {
      window.clearTimeout(archiveTimer);
      archiveTimer = undefined;
    }
  }

  function disarmDelete(): void {
    deleteArmedId.value = null;
    if (deleteTimer) {
      window.clearTimeout(deleteTimer);
      deleteTimer = undefined;
    }
  }

  async function refresh(): Promise<void> {
    loading.value = true;
    try {
      const response = await getPreferencesApi();
      content.applyPreferences(response);
      hiddenCount.value = response.hiddenCount;
      loaded.value = true;
    } catch (error) {
      ui.showToast(t("stores.preferences.readFailed", { error: errorMessage(error) }), true);
    } finally {
      loading.value = false;
    }
  }

  function isRecordComplete(ids: string[] | null | undefined): boolean {
    if (!Array.isArray(ids)) return false;
    return ids.every((id) => content.ratingOf(id) !== null);
  }

  async function submitRating(paperId: string, clickedRating: number): Promise<void> {
    if (saving.value || !content.ready) return;
    saving.value = true;
    const current = content.ratingOf(paperId);
    const nextRating = current === clickedRating ? null : clickedRating;
    const beforeIds = recommendation.loaded && recommendation.record
      ? recommendation.record.recommendedIds
      : null;
    const wasComplete = Boolean(beforeIds && isRecordComplete(beforeIds));
    const anchorTop = paperAnchorTop(paperId);
    try {
      const result = await saveFeedbackApi(paperId, nextRating);
      content.setRating(paperId, result.rating ?? null);
      if (nextRating === 1) ui.showHidden = false;
      if (nextRating === 1 || current === 1) void refresh();
      if (nextRating === 1 && !ui.showHidden && ui.currentPage === "favorites" && favorites.loaded) {
        favorites.markHiddenLocally();
      }
      if (ui.currentPage === "recommend" && recommendation.loaded) {
        const nowIds = recommendation.record?.recommendedIds;
        const nowComplete = Boolean(nowIds && isRecordComplete(nowIds));
        if (wasComplete !== nowComplete || nextRating === 1) {
          await recommendation.reload();
          await nextTick();
          restorePaperAnchor(paperId, anchorTop);
        }
      } else if (ui.currentPage !== "daily") {
        await nextTick();
        restorePaperAnchor(paperId, anchorTop);
      }
      if (nextRating === null) ui.showToast(t("stores.preferences.ratingCleared"));
      else if (nextRating === 1 && ui.currentPage === "daily") ui.showToast(t("stores.preferences.markedNotInterested"));
      else if (nextRating === 1) ui.showToast(t("stores.preferences.hidden"));
      else ui.showToast(t("stores.preferences.saved"));
    } catch (error) {
      ui.showToast(t("stores.preferences.saveFailed", { error: errorMessage(error) }), true);
    } finally {
      saving.value = false;
    }
  }

  async function archiveAllRatings(): Promise<void> {
    if (saving.value) return;
    if (!archiveArmed.value) {
      archiveArmed.value = true;
      archiveTimer = window.setTimeout(() => {
        archiveArmed.value = false;
        archiveTimer = undefined;
      }, 3000);
      return;
    }
    disarmArchive();
    saving.value = true;
    try {
      const result = await archiveFeedbackApi();
      content.clearRatings();
      ui.showHidden = false;
      await Promise.all([recommendation.reload(), pool.reload(), refresh()]);
      ui.showToast(t("stores.preferences.archived", { count: result.archive?.count ?? 0 }));
    } catch (error) {
      ui.showToast(t("stores.preferences.archiveFailed", { error: errorMessage(error) }), true);
    } finally {
      saving.value = false;
    }
  }

  async function restoreArchive(archiveItem: RatingArchive): Promise<void> {
    if (saving.value) return;
    disarmDelete();
    saving.value = true;
    try {
      const result = await restoreFeedbackArchiveApi(archiveItem.id);
      content.replaceRatings(result.restoredArchive?.ratings || {});
      ui.showHidden = false;
      await Promise.all([
        recommendation.reload(),
        pool.reload(),
        favorites.reload(),
        refresh(),
      ]);
      ui.showToast(
        result.archivedCurrent
          ? t("stores.preferences.restoredWithArchive")
          : t("stores.preferences.restored"),
      );
    } catch (error) {
      ui.showToast(t("stores.preferences.restoreFailed", { error: errorMessage(error) }), true);
    } finally {
      saving.value = false;
    }
  }

  async function deleteArchive(archiveItem: RatingArchive): Promise<void> {
    if (saving.value) return;
    if (deleteArmedId.value !== archiveItem.id) {
      disarmDelete();
      deleteArmedId.value = archiveItem.id;
      deleteTimer = window.setTimeout(() => {
        deleteArmedId.value = null;
        deleteTimer = undefined;
      }, 3000);
      return;
    }
    disarmDelete();
    saving.value = true;
    try {
      await deleteFeedbackArchiveApi(archiveItem.id);
      await refresh();
      ui.showToast(t("stores.preferences.archiveDeleted"));
    } catch (error) {
      ui.showToast(t("stores.preferences.deleteFailed", { error: errorMessage(error) }), true);
    } finally {
      saving.value = false;
    }
  }

  async function saveProfile(keywords: string[], description: string, aiEnabled: boolean, quiet = false): Promise<void> {
    if (profileSaving.value) return;
    profileError.value = "";
    profileSaving.value = true;
    try {
      const requestAiEnabled = Boolean(aiEnabled && content.aiFeatures.recommendation);
      const saved = await saveRecommendationProfileApi({
        keywords,
        description,
        aiEnabled: requestAiEnabled,
      });
      content.setProfile(saved.profile);

      let rebuilt = false;
      let completed = false;
      let targetDate: string | null = null;
      let targetIds: string[] | null | undefined;
      if (recommendation.loaded && recommendation.record) {
        targetDate = recommendation.record.date;
        targetIds = recommendation.record.recommendedIds;
        if (Array.isArray(targetIds)) {
          if (!isRecordComplete(targetIds)) {
            const refreshed = await rebuildDailyRecommendationApi(targetDate);
            rebuilt = Boolean(refreshed.rebuilt);
          } else {
            completed = true;
          }
        }
      } else {
        const status = await fetchRecommendationPageApi({
          date: null,
          page: 1,
          pageSize: 1,
          showHidden: ui.showHidden,
        });
        if (status.record && Array.isArray(status.record.recommendedIds)) {
          targetDate = status.record.date;
          targetIds = status.record.recommendedIds;
          if (!status.complete) {
            const refreshed = await rebuildDailyRecommendationApi(targetDate);
            rebuilt = Boolean(refreshed.rebuilt);
          } else {
            completed = true;
          }
        }
      }

      await Promise.all([
        recommendation.reload(),
        pool.reload(),
        refresh(),
      ]);
      if (!quiet) {
        if (saved.aiStatus?.fallback) {
          ui.showToast(t("stores.preferences.profileSavedFallback"), true);
        } else {
          const base = saved.aiStatus?.applied ? t("stores.preferences.profileAiUpdated") : t("stores.preferences.profileSaved");
          const suffix = rebuilt ? t("stores.preferences.suffixRebuilt") : (completed ? t("stores.preferences.suffixCompleted") : "");
          ui.showToast(base + suffix);
        }
      }
    } catch (error) {
      const message = errorMessage(error);
      profileError.value = message;
      if (!quiet) ui.showToast(t("stores.preferences.saveFailed", { error: message }), true);
    } finally {
      profileSaving.value = false;
    }
  }

  function toggleHidden(): void {
    ui.showHidden = !ui.showHidden;
    void recommendation.reload();
    void favorites.reload();
  }

  return {
    saving,
    archiveArmed,
    deleteArmedId,
    profileSaving,
    profileError,
    hiddenCount,
    loading,
    loaded,
    refresh,
    submitRating,
    archiveAllRatings,
    restoreArchive,
    deleteArchive,
    saveProfile,
    toggleHidden,
  };
});
