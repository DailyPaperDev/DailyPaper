import { defineStore } from "pinia";
import { nextTick, ref } from "vue";
import { paperAnchorTop, restorePaperAnchor } from "../domain";
import {
  archiveFeedbackApi,
  deleteFeedbackArchiveApi,
  restoreFeedbackArchiveApi,
  saveFeedbackApi,
} from "../services/feedback";
import { rebuildDailyRecommendationApi } from "../services/daily";
import { saveRecommendationProfileApi } from "../services/recommendation";
import type { RatingArchive } from "../types/api";
import { useArchiveStore } from "./archive";
import { useContentStore } from "./content";
import { useRecommendationStore } from "./recommendation";
import { useUiStore } from "./ui";

export const usePreferencesStore = defineStore("preferences", () => {
  const content = useContentStore();
  const ui = useUiStore();
  const recommendation = useRecommendationStore();
  const archive = useArchiveStore();

  const saving = ref(false);
  const archiveArmed = ref(false);
  const deleteArmedId = ref<string | null>(null);
  const profileSaving = ref(false);
  const profileError = ref("");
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

  async function submitRating(paperId: string, clickedRating: number): Promise<void> {
    if (saving.value || !content.data) return;
    saving.value = true;
    const current = content.data.feedback.ratings[paperId] || null;
    const nextRating = current === clickedRating ? null : clickedRating;
    const beforeRecord = ui.currentPage === "recommend" ? recommendation.record : null;
    const wasComplete = ui.currentPage === "recommend" && content.isDailyComplete(beforeRecord);
    const anchorTop = paperAnchorTop(paperId);
    try {
      const updated = await saveFeedbackApi(paperId, nextRating);
      content.applyData(updated);
      if (nextRating === 1) ui.showHidden = false;
      if (ui.currentPage === "recommend") {
        const nowComplete = content.isDailyComplete(recommendation.record);
        if (!(wasComplete && nowComplete)) {
          recommendation.rebuildOrder();
          await nextTick();
          restorePaperAnchor(paperId, anchorTop);
        }
      } else if (ui.currentPage === "daily") {
        // The archive order stays frozen while the reader is on that page.
      } else {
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
      const updated = await archiveFeedbackApi();
      content.applyData(updated);
      ui.showHidden = false;
      recommendation.rebuildOrder();
      archive.rebuild();
      const count = updated.archive?.count ?? 0;
      ui.showToast(`已归档 ${count} 条评分，可在下方重新启用`);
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
      const updated = await restoreFeedbackArchiveApi(archiveItem.id);
      content.applyData(updated);
      ui.showHidden = false;
      recommendation.rebuildOrder();
      archive.rebuild();
      ui.showToast(
        updated.archivedCurrent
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
      const updated = await deleteFeedbackArchiveApi(archiveItem.id);
      content.applyData(updated);
      recommendation.rebuildOrder();
      archive.rebuild();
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
      const saved = await saveRecommendationProfileApi({ keywords, description, aiEnabled });
      content.applyData(saved);
      let rebuilt = false;
      let completed = false;
      const target = recommendation.record;
      if (target && Array.isArray(target.recommendedIds)) {
        if (!content.isDailyComplete(target)) {
          const refreshed = await rebuildDailyRecommendationApi(target.date);
          content.applyData(refreshed);
          rebuilt = Boolean(refreshed.rebuilt);
        } else {
          completed = true;
        }
      }
      recommendation.rebuildOrder();
      archive.rebuild();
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
    recommendation.rebuildOrder();
    archive.rebuild();
  }

  return {
    saving,
    archiveArmed,
    deleteArmedId,
    profileSaving,
    profileError,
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
