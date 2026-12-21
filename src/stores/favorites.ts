import { defineStore } from "pinia";
import { computed, nextTick, reactive, ref } from "vue";
import { usePagedRequest } from "../composables/usePagedRequest";
import { buildAiPrompt, paperAnchorTop, restorePaperAnchor } from "../domain";
import {
  exportFavoritesMarkdownApi,
  fetchFavoritesPageApi,
  lookupFavoritePdfApi,
  saveFavoriteNoteApi,
  setFavoriteApi,
} from "../services/favorites";
import type { FavoritesPageResponse, Paper } from "../types/api";
import { useContentStore } from "./content";
import { useUiStore } from "./ui";

export const useFavoritesStore = defineStore("favorites", () => {
  const content = useContentStore();
  const ui = useUiStore();

  const favoriteBusy = ref(false);
  const pdfLoadingIds = reactive(new Set<string>());
  const error = ref("");
  const totalFavorites = ref(0);
  const hiddenCount = ref(0);
  const pagePaperIds = ref<string[]>([]);

  const visiblePapers = computed<Paper[]>(() => {
    const papers: Paper[] = [];
    for (const id of pagePaperIds.value) {
      const paper = content.paperById(id);
      if (!paper) continue;
      if (!ui.showHidden && content.ratingOf(id) === 1) continue;
      papers.push(paper);
    }
    return papers;
  });
  const meta = computed<string>(() => (
    totalFavorites.value ? `已收藏 ${totalFavorites.value} 篇` : "还没有收藏论文"
  ));

  function applyResponse(response: FavoritesPageResponse): void {
    content.applyPage(response);
    content.setFavoriteCount(response.totalFavorites);
    totalFavorites.value = response.totalFavorites;
    hiddenCount.value = response.hiddenCount;
    pagePaperIds.value = response.items.map((paper) => paper.id);
  }

  const pager = usePagedRequest<FavoritesPageResponse>({
    fetchPage: (page, pageSize) => {
      error.value = "";
      return fetchFavoritesPageApi({ page, pageSize, showHidden: ui.showHidden });
    },
    applyPage: applyResponse,
    onError: (cause) => {
      error.value = cause instanceof Error ? cause.message : String(cause);
    },
  });
  const { page, total, totalPages, loading, loaded, hasPrev, hasNext, load, setPage, setPageSize } = pager;

  function markHiddenLocally(): void {
    if (total.value > 0) total.value -= 1;
    hiddenCount.value += 1;
    totalPages.value = total.value > 0 ? Math.max(1, Math.ceil(total.value / ui.pageSize)) : 1;
  }

  async function reload(): Promise<void> {
    if (loaded.value) await load();
  }

  async function applyRouteState(pageNumber: number): Promise<void> {
    page.value = Math.max(1, pageNumber || 1);
    await load();
  }

  async function toggleFavorite(paperId: string, favorite: boolean): Promise<void> {
    if (favoriteBusy.value) return;
    favoriteBusy.value = true;
    const anchorTop = paperAnchorTop(paperId);
    const wasFavorite = Boolean(content.favoriteRecord(paperId));
    try {
      const result = await setFavoriteApi(paperId, favorite);
      content.applyFavoriteMutation(result);
      const delta = (result.favorite ? 1 : 0) - (wasFavorite ? 1 : 0);
      if (delta) content.adjustFavoriteCount(delta);
      if (loaded.value) {
        if (ui.currentPage === "favorites") await load();
        else void load();
      }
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
      const result = await saveFavoriteNoteApi(paperId, note);
      content.applyFavoriteMutation(result);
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
      content.applyFavoritePdf(result);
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
    if (!content.aiFeatures.insights) return;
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

  async function exportFavoritesMarkdown(): Promise<void> {
    try {
      const markdown = await exportFavoritesMarkdownApi();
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
      ui.showToast(`已导出 ${totalFavorites.value} 篇收藏为 Markdown`);
    } catch (error) {
      ui.showToast(`导出失败：${error instanceof Error ? error.message : String(error)}`, true);
    }
  }

  return {
    pdfLoadingIds,
    loading,
    loaded,
    error,
    page,
    total,
    totalPages,
    totalFavorites,
    hiddenCount,
    visiblePapers,
    meta,
    hasPrev,
    hasNext,
    load,
    markHiddenLocally,
    reload,
    applyRouteState,
    setPage,
    setPageSize,
    toggleFavorite,
    saveFavoriteNote,
    lookupFavoritePdf,
    copyAiPrompt,
    exportFavoritesMarkdown,
  };
});
