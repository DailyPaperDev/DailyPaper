import { errorMessage } from "../domain";
import { defineStore } from "pinia";
import { computed, nextTick, reactive, ref } from "vue";
import { usePagedRequest } from "../composables/usePagedRequest";
import { buildAiPrompt, paperAnchorTop, restorePaperAnchor } from "../domain";
import {
  exportFavoritesMarkdownApi,
  fetchFavoritesPageApi,
  lookupFavoritePdfApi,
  resumeFavoritePdfDownloadsApi,
  saveFavoriteNoteApi,
  setFavoriteApi,
} from "../services/favorites";
import type {
  FavoritePdfAttemptState,
  FavoritePdfProgress,
  FavoritePdfResponse,
  FavoritesPageResponse,
  Paper,
} from "../types/api";
import { useContentStore } from "./content";
import { useUiStore } from "./ui";
import { translate as t } from "../i18n";

export const useFavoritesStore = defineStore("favorites", () => {
  const content = useContentStore();
  const ui = useUiStore();

  const favoriteBusy = ref(false);
  const pdfLoadingIds = reactive(new Set<string>());
  const pdfStatesById = reactive<Record<string, FavoritePdfAttemptState>>({});
  const pdfProgressById = reactive<Record<string, string>>({});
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
    totalFavorites.value
      ? t("favorites.metaCount", { count: totalFavorites.value })
      : t("favorites.metaEmpty")
  ));

  function emptyPdfState(paperId: string): FavoritePdfAttemptState {
    return {
      paperId,
      attempts: 0,
      maxAttempts: 3,
      autoExhausted: false,
      lastError: null,
      lastAttemptAt: null,
    };
  }

  function applyPdfState(state: FavoritePdfAttemptState | null | undefined): void {
    if (!state?.paperId) return;
    if (state.attempts > 0 || state.autoExhausted || state.lastError) {
      pdfStatesById[state.paperId] = { ...state };
    } else {
      delete pdfStatesById[state.paperId];
    }
  }

  function applyPdfStateFromResponse(result: FavoritePdfResponse): void {
    applyPdfState({
      paperId: result.paperId,
      attempts: result.attempts,
      maxAttempts: result.maxAttempts,
      autoExhausted: result.autoExhausted,
      lastError: result.lastError ?? null,
      lastAttemptAt: result.lastAttemptAt ?? null,
    });
  }

  function pdfStateOf(paperId: string): FavoritePdfAttemptState {
    return pdfStatesById[paperId] || emptyPdfState(paperId);
  }

  function applyResponse(response: FavoritesPageResponse): void {
    content.applyPage(response);
    content.setFavoriteCount(response.totalFavorites);
    totalFavorites.value = response.totalFavorites;
    hiddenCount.value = response.hiddenCount;
    const ids = response.items.map((paper) => paper.id);
    pagePaperIds.value = ids;
    const idSet = new Set(ids);
    for (const id of Object.keys(pdfStatesById)) {
      if (idSet.has(id)) delete pdfStatesById[id];
    }
    for (const state of Object.values(response.pdfStates || {})) {
      if (idSet.has(state.paperId)) applyPdfState(state);
    }
  }

  const pager = usePagedRequest<FavoritesPageResponse>({
    fetchPage: (page, pageSize) => {
      error.value = "";
      return fetchFavoritesPageApi({ page, pageSize, showHidden: ui.showHidden });
    },
    applyPage: applyResponse,
    onError: (cause) => {
      error.value = errorMessage(cause);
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
      if (favorite && !wasFavorite) {
        delete pdfStatesById[paperId];
        delete pdfProgressById[paperId];
      }
      if (favorite && result.pdfAutoStarted) {
        pdfLoadingIds.add(paperId);
      } else if (!favorite) {
        pdfLoadingIds.delete(paperId);
        delete pdfProgressById[paperId];
        delete pdfStatesById[paperId];
      }
      const delta = (result.favorite ? 1 : 0) - (wasFavorite ? 1 : 0);
      if (delta) content.adjustFavoriteCount(delta);
      if (loaded.value) {
        if (ui.currentPage === "favorites") await load();
        else void load();
      }
      await nextTick();
      restorePaperAnchor(paperId, anchorTop);
      ui.showToast(favorite ? t("favorites.marked") : t("favorites.unmarked"));
    } catch (error) {
      ui.showToast(t("favorites.toggleFailed", { error: errorMessage(error) }), true);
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
      ui.showToast(t("favorites.noteSaved"));
    } catch (error) {
      ui.showToast(t("favorites.noteSaveFailed", { error: errorMessage(error) }), true);
    } finally {
      favoriteBusy.value = false;
    }
  }

  async function lookupFavoritePdf(paperId: string): Promise<void> {
    if (pdfLoadingIds.has(paperId)) return;
    pdfLoadingIds.add(paperId);
    pdfProgressById[paperId] = t("favorites.retryingPdf");
    const anchorTop = paperAnchorTop(paperId);
    let result: FavoritePdfResponse | null = null;
    let failure: unknown = null;
    try {
      result = await lookupFavoritePdfApi(paperId);
      content.applyFavoritePdf(result);
      applyPdfStateFromResponse(result);
    } catch (error) {
      failure = error;
    }
    pdfLoadingIds.delete(paperId);
    delete pdfProgressById[paperId];
    await nextTick();
    restorePaperAnchor(paperId, anchorTop);
    if (failure) {
      ui.showToast(t("favorites.pdfLookupFailed", { error: errorMessage(failure) }), true);
    } else if (result) {
      if (result.localPdf) {
        ui.showToast(t("favorites.pdfDownloaded"));
      } else {
        ui.showToast(result.downloadError || result.message || t("favorites.oaNotFound"), true);
      }
    }
  }

  function handlePdfProgressEvent(progress: FavoritePdfProgress): void {
    if (!progress || typeof progress.paperId !== "string" || !progress.paperId) return;
    const paperId = progress.paperId;
    if (progress.state) applyPdfState(progress.state);
    if (progress.response) {
      content.applyFavoritePdf(progress.response);
      applyPdfStateFromResponse(progress.response);
    }
    if (progress.message) pdfProgressById[paperId] = progress.message;
    switch (progress.phase) {
      case "started":
      case "attempting":
      case "retrying":
        pdfLoadingIds.add(paperId);
        break;
      case "ready":
        pdfLoadingIds.delete(paperId);
        delete pdfProgressById[paperId];
        ui.showToast(t("favorites.pdfAutoDownloaded"));
        break;
      case "failed": {
        pdfLoadingIds.delete(paperId);
        delete pdfProgressById[paperId];
        const attempts = progress.state?.attempts ?? progress.maxAttempts ?? 3;
        const reason = progress.state?.lastError || progress.message || t("common.unknownError");
        ui.showToast(t("favorites.pdfAutoFailed", { attempts, reason }), true);
        break;
      }
      case "cancelled":
        pdfLoadingIds.delete(paperId);
        delete pdfProgressById[paperId];
        break;
      default:
        break;
    }
  }

  async function resumePdfDownloads(): Promise<void> {
    try {
      await resumeFavoritePdfDownloadsApi();
    } catch {
      // Resuming background downloads is best-effort during startup.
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
    ui.showToast(copied ? t("favorites.promptCopied") : t("favorites.copyFailed"), !copied);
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
      ui.showToast(t("favorites.exported", { count: totalFavorites.value }));
    } catch (error) {
      ui.showToast(t("favorites.exportFailed", { error: errorMessage(error) }), true);
    }
  }

  return {
    pdfLoadingIds,
    pdfProgressById,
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
    handlePdfProgressEvent,
    resumePdfDownloads,
    pdfStateOf,
    copyAiPrompt,
    exportFavoritesMarkdown,
  };
});
