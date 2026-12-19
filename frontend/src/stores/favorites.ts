import { defineStore } from "pinia";
import { computed, nextTick, reactive, ref } from "vue";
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
  const loading = ref(false);
  const loaded = ref(false);
  const error = ref("");
  const page = ref(1);
  const pageSize = computed<number>(() => ui.pageSize);
  const total = ref(0);
  const totalPages = ref(1);
  const totalFavorites = ref(0);
  const hiddenCount = ref(0);
  const pagePaperIds = ref<string[]>([]);
  let requestSeq = 0;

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
  const hasPrev = computed<boolean>(() => page.value > 1);
  const hasNext = computed<boolean>(() => page.value < totalPages.value);

  function applyResponse(response: FavoritesPageResponse): void {
    content.applyPage(response);
    content.setFavoriteCount(response.totalFavorites);
    totalFavorites.value = response.totalFavorites;
    hiddenCount.value = response.hiddenCount;
    total.value = response.total;
    totalPages.value = response.totalPages;
    page.value = response.page;
    pagePaperIds.value = response.items.map((paper) => paper.id);
  }

  async function load(): Promise<void> {
    const seq = ++requestSeq;
    loading.value = true;
    error.value = "";
    try {
      const response = await fetchFavoritesPageApi({
        page: page.value,
        pageSize: ui.pageSize,
        showHidden: ui.showHidden,
      });
      if (seq !== requestSeq) return;
      if (response.total > 0 && response.page > response.totalPages) {
        page.value = response.totalPages;
        await load();
        return;
      }
      applyResponse(response);
      loaded.value = true;
    } catch (cause) {
      if (seq !== requestSeq) return;
      error.value = cause instanceof Error ? cause.message : String(cause);
    } finally {
      if (seq === requestSeq) loading.value = false;
    }
  }

  function markHiddenLocally(): void {
    if (total.value > 0) total.value -= 1;
    hiddenCount.value += 1;
    totalPages.value = total.value > 0 ? Math.max(1, Math.ceil(total.value / ui.pageSize)) : 1;
  }

  async function reload(): Promise<void> {
    if (loaded.value) await load();
  }

  function setPage(value: number): void {
    const next = Math.max(1, Math.min(totalPages.value, value));
    if (next === page.value) return;
    page.value = next;
    void load();
  }

  function setPageSize(value: number): void {
    if (value === ui.pageSize) return;
    ui.setPageSize(value);
    page.value = 1;
    void load();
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
      if (loaded.value && ui.currentPage === "favorites") {
        await load();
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
    favoriteBusy,
    pdfLoadingIds,
    loading,
    loaded,
    error,
    page,
    pageSize,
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
    setPage,
    setPageSize,
    toggleFavorite,
    saveFavoriteNote,
    lookupFavoritePdf,
    copyAiPrompt,
    exportFavoritesMarkdown,
  };
});
