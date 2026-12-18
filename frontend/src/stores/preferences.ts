import { defineStore } from "pinia";
import { nextTick, ref } from "vue";
import { paperAnchorTop, restorePaperAnchor } from "../domain";
import { resetFeedbackApi, saveFeedbackApi } from "../services/feedback";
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
  const clearArmed = ref(false);
  let clearTimer: number | undefined;

  function disarmClear(): void {
    clearArmed.value = false;
    if (clearTimer) {
      window.clearTimeout(clearTimer);
      clearTimer = undefined;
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

  async function clearAllRatings(): Promise<void> {
    if (saving.value) return;
    if (!clearArmed.value) {
      clearArmed.value = true;
      clearTimer = window.setTimeout(() => {
        clearArmed.value = false;
        clearTimer = undefined;
      }, 3000);
      return;
    }
    disarmClear();
    saving.value = true;
    try {
      const updated = await resetFeedbackApi();
      content.applyData(updated);
      ui.showHidden = false;
      recommendation.rebuildOrder();
      archive.rebuild();
      ui.showToast("已清空评分");
    } catch (error) {
      ui.showToast(`清空失败：${error instanceof Error ? error.message : String(error)}`, true);
    } finally {
      saving.value = false;
    }
  }

  function toggleHidden(): void {
    ui.showHidden = !ui.showHidden;
    recommendation.rebuildOrder();
    archive.rebuild();
  }

  return {
    saving,
    clearArmed,
    disarmClear,
    submitRating,
    clearAllRatings,
    toggleHidden,
  };
});
