import { defineStore } from "pinia";
import { computed, nextTick, reactive, ref } from "vue";
import { buildAiPrompt, buildFavoritesMarkdown, paperAnchorTop, restorePaperAnchor } from "../domain";
import {
  lookupFavoritePdfApi,
  saveFavoriteNoteApi,
  setFavoriteApi,
} from "../services/favorites";
import type { Paper } from "../types/api";
import { useContentStore } from "./content";
import { useUiStore } from "./ui";

export const useFavoritesStore = defineStore("favorites", () => {
  const content = useContentStore();
  const ui = useUiStore();

  const favoriteBusy = ref(false);
  const pdfLoadingIds = reactive(new Set<string>());

  const favorites = computed(() => content.favorites);
  const all = computed<Paper[]>(() => content.favoritePapers);
  const eligible = computed<Paper[]>(() => {
    const ratings = content.feedback?.ratings || {};
    if (ui.showHidden) return all.value;
    return all.value.filter((paper) => ratings[paper.id] !== 1);
  });
  const meta = computed<string>(() => (
    favorites.value.length ? `已收藏 ${favorites.value.length} 篇` : "还没有收藏论文"
  ));

  async function toggleFavorite(paperId: string, favorite: boolean): Promise<void> {
    if (favoriteBusy.value) return;
    favoriteBusy.value = true;
    const anchorTop = paperAnchorTop(paperId);
    try {
      const updated = await setFavoriteApi(paperId, favorite);
      content.applyData(updated);
      await nextTick();
      restorePaperAnchor(paperId, anchorTop);
      ui.showToast(favorite ? "已收藏" : "已取消收藏");
    } catch (error) {
      ui.showToast(`收藏操作失败：${error instanceof Error ? error.message : String(error)}`, true);
    } finally {
      favoriteBusy.value = false;
    }
  }

  async function saveFavoriteNote(paperId: string, note: string): Promise<void> {
    if (favoriteBusy.value) return;
    favoriteBusy.value = true;
    const anchorTop = paperAnchorTop(paperId);
    try {
      const updated = await saveFavoriteNoteApi(paperId, note);
      content.applyData(updated);
      await nextTick();
      restorePaperAnchor(paperId, anchorTop);
      ui.showToast("笔记已保存");
    } catch (error) {
      ui.showToast(`笔记保存失败：${error instanceof Error ? error.message : String(error)}`, true);
    } finally {
      favoriteBusy.value = false;
    }
  }

  async function lookupFavoritePdf(paperId: string): Promise<void> {
    if (pdfLoadingIds.has(paperId)) return;
    pdfLoadingIds.add(paperId);
    const anchorTop = paperAnchorTop(paperId);
    let result = null;
    let failure: unknown = null;
    try {
      result = await lookupFavoritePdfApi(paperId);
      content.applyData(result);
    } catch (error) {
      failure = error;
    }
    pdfLoadingIds.delete(paperId);
    await nextTick();
    restorePaperAnchor(paperId, anchorTop);
    if (failure) {
      ui.showToast(`PDF 查找失败：${failure instanceof Error ? failure.message : String(failure)}`, true);
    } else if (result) {
      ui.showToast(result.message || (result.found ? "已找到开放获取资源" : "未找到开放获取 PDF"), false);
    }
  }

  async function copyAiPrompt(paperId: string): Promise<void> {
    const paper = content.paperById(paperId);
    if (!paper) return;
    const text = buildAiPrompt(paper);
    let copied = false;
    try {
      if (navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(text);
        copied = true;
      }
    } catch {
      copied = false;
    }
    if (!copied) {
      try {
        const helper = document.createElement("textarea");
        helper.value = text;
        helper.style.position = "fixed";
        helper.style.opacity = "0";
        document.body.appendChild(helper);
        helper.select();
        copied = document.execCommand("copy");
        helper.remove();
      } catch {
        copied = false;
      }
    }
    ui.showToast(copied ? "已复制解读提示词" : "复制失败", !copied);
  }

  function exportFavoritesMarkdown(): void {
    if (!content.data) return;
    const markdown = buildFavoritesMarkdown(
      content.data.favorites,
      content.paperById,
      content.data.feedback.ratings,
      content.data.feedback.ratingsLabels,
    );
    if (!markdown) return;
    const blob = new Blob([markdown], { type: "text/markdown;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const link = document.createElement("a");
    const date = new Date().toISOString().slice(0, 10);
    link.href = url;
    link.download = `DailyPaper-favorites-${date}.md`;
    document.body.appendChild(link);
    link.click();
    link.remove();
    window.setTimeout(() => URL.revokeObjectURL(url), 1000);
    ui.showToast(`已导出 ${content.data.favorites.length} 篇收藏为 Markdown`);
  }

  return {
    favoriteBusy,
    pdfLoadingIds,
    favorites,
    all,
    eligible,
    meta,
    toggleFavorite,
    saveFavoriteNote,
    lookupFavoritePdf,
    copyAiPrompt,
    exportFavoritesMarkdown,
  };
});
