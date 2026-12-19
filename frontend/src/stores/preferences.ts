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
import { useArchiveStore } from "./archive";
import { useContentStore } from "./content";
import { useFavoritesStore } from "./favorites";
import { useRecommendationStore } from "./recommendation";
import { useUiStore } from "./ui";

export const usePreferencesStore = defineStore("preferences", () => {
  const content = useContentStore();
  const ui = useUiStore();
  const recommendation = useRecommendationStore();
  const archive = useArchiveStore();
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
      ui.showToast(`读取偏好失败：${error instanceof Error ? error.message : String(error)}`, true);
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
      if (nextRating === 1 && !ui.showHidden) {
        if (ui.currentPage === "daily" && archive.loaded) archive.markHiddenLocally();
        if (ui.currentPage === "favorites" && favorites.loaded) favorites.markHiddenLocally();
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
      if (nextRating === null) ui.showToast("已取消评分");
      else if (nextRating === 1) ui.showToast("已隐藏");
      else ui.showToast("已保存");
    } catch (error) {
      ui.showToast(`保存失败：${error instanceof Error ? error.message : String(error)}`, true);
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
      await Promise.all([recommendation.reload(), archive.reload(), refresh()]);
      ui.showToast(`已归档 ${result.archive?.count ?? 0} 条评分，可在下方重新启用`);
    } catch (error) {
      ui.showToast(`归档失败：${error instanceof Error ? error.message : String(error)}`, true);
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
        archive.reload(),
        favorites.reload(),
        refresh(),
      ]);
      ui.showToast(
        result.archivedCurrent
          ? "已重新启用档案评分，原评分已自动归档"
          : "已重新启用档案评分",
      );
    } catch (error) {
      ui.showToast(`启用失败：${error instanceof Error ? error.message : String(error)}`, true);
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
      ui.showToast("已删除评分档案");
    } catch (error) {
      ui.showToast(`删除失败：${error instanceof Error ? error.message : String(error)}`, true);
    } finally {
      saving.value = false;
    }
  }

  async function saveProfile(keywords: string[], description: string, aiEnabled: boolean): Promise<void> {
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
        archive.reload(),
        refresh(),
      ]);
      if (saved.aiStatus?.fallback) {
        ui.showToast("偏好已保存；AI 解析失败，当前使用关键词匹配", true);
      } else {
        const base = saved.aiStatus?.applied ? "AI 推荐偏好已更新" : "推荐偏好已保存";
        const suffix = rebuilt ? "，推荐已刷新" : (completed ? "；今日推荐已完成，将用于后续推荐" : "");
        ui.showToast(base + suffix);
      }
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      profileError.value = message;
      ui.showToast(`保存失败：${message}`, true);
    } finally {
      profileSaving.value = false;
    }
  }

  function toggleHidden(): void {
    ui.showHidden = !ui.showHidden;
    void recommendation.reload();
    void archive.reload();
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
    disarmArchive,
    disarmDelete,
    submitRating,
    archiveAllRatings,
    restoreArchive,
    deleteArchive,
    saveProfile,
    toggleHidden,
  };
});
