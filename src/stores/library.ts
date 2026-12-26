import { defineStore } from "pinia";
import { computed, reactive, ref } from "vue";
import { errorMessage } from "../domain";
import type { LibraryRouteState } from "../domain/urlState";
import { usePagedRequest } from "../composables/usePagedRequest";
import {
  addLibraryByDoiApi,
  createLibraryCollectionApi,
  deleteLibraryAttachmentApi,
  deleteLibraryCollectionApi,
  deleteLibraryPaperApi,
  deleteLibraryTagApi,
  downloadLibraryPdfApi,
  fetchLibraryPageApi,
  getLibraryPdfSourcesApi,
  getLibraryTrashApi,
  importLibraryPdfApi,
  purgeLibraryPaperApi,
  refreshLibraryMetadataApi,
  renameLibraryCollectionApi,
  setLibraryCollectionIconApi,
  renameLibraryTagApi,
  restoreLibraryPaperApi,
  sendLibraryPaperApi,
  setLibraryPaperCollectionsApi,
  setLibraryPaperTagsApi,
  type LibraryImportPdfOptions,
} from "../services/library";
import type {
  LibraryCollection,
  LibraryDoiResponse,
  LibraryPageResponse,
  LibraryPaperItem,
  LibraryPdfDownloadResponse,
  LibraryPdfImportResponse,
  LibraryPdfSource,
  LibrarySendResponse,
  LibrarySort,
  LibraryTag,
  LibraryTrashItem,
} from "../types/api";
import { useContentStore } from "./content";

export const LIBRARY_PAGE_SIZE = 50;

export const useLibraryStore = defineStore("library", () => {
  const content = useContentStore();

  const query = ref("");
  const collectionId = ref<string | null>(null);
  const tagId = ref<string | null>(null);
  const sort = ref<LibrarySort>("added");
  const collections = ref<LibraryCollection[]>([]);
  const tags = ref<LibraryTag[]>([]);
  const allCount = ref(0);
  const pagePaperIds = ref<string[]>([]);
  const trashItems = ref<LibraryTrashItem[]>([]);
  const trashLoaded = ref(false);
  const trashLoading = ref(false);
  const error = ref("");
  const importingFor = ref<string | "new" | null>(null);
  const addingDoi = ref(false);
  const metadataRefreshingIds = reactive(new Set<string>());
  const pdfDownloadingIds = reactive(new Set<string>());
  const pdfSourcesByPaper = reactive<Record<string, LibraryPdfSource[]>>({});
  const pdfSourcesErrors = reactive<Record<string, string>>({});
  const pdfSourcesLoadingIds = reactive(new Set<string>());
  const pdfSourcesLoadedIds = reactive(new Set<string>());
  let queryTimer: number | undefined;

  const importing = computed(() => importingFor.value !== null);
  const visibleItems = computed<LibraryPaperItem[]>(() => pagePaperIds.value
    .map((id) => content.paperById(id) as LibraryPaperItem | null)
    .filter((item): item is LibraryPaperItem => Boolean(item)));
  const activeCollection = computed<LibraryCollection | null>(() => (
    collections.value.find((collection) => collection.id === collectionId.value) || null
  ));
  const activeTag = computed<LibraryTag | null>(() => (
    tags.value.find((tag) => tag.id === tagId.value) || null
  ));

  function applyResponse(response: LibraryPageResponse): void {
    content.applyPage(response);
    collections.value = response.collections;
    tags.value = response.tags;
    allCount.value = response.allCount;
    query.value = response.query;
    collectionId.value = response.collectionId;
    tagId.value = response.tagId;
    sort.value = response.sort;
    pagePaperIds.value = response.items.map((item) => item.id);
  }

  const pager = usePagedRequest<LibraryPageResponse>({
    pageSize: LIBRARY_PAGE_SIZE,
    fetchPage: (page, pageSize) => {
      error.value = "";
      return fetchLibraryPageApi({
        query: query.value,
        collectionId: collectionId.value,
        tagId: tagId.value,
        sort: sort.value,
        page,
        pageSize,
      });
    },
    applyPage: applyResponse,
    onError: (cause) => {
      error.value = errorMessage(cause);
    },
  });
  const { page, total, totalPages, loading, loaded, hasPrev, hasNext, load, cancelPending, resetPage, setPage, setPageSize } = pager;

  function clearQueryTimer(): void {
    if (queryTimer) {
      window.clearTimeout(queryTimer);
      queryTimer = undefined;
    }
  }

  function applyRouteState(next: LibraryRouteState): void {
    clearQueryTimer();
    query.value = next.query;
    collectionId.value = next.collectionId;
    tagId.value = next.tagId;
    sort.value = next.sort;
    page.value = Math.max(1, next.page);
    void load();
  }

  function setQuery(value: string): void {
    query.value = value;
    resetPage();
    clearQueryTimer();
    cancelPending();
    queryTimer = window.setTimeout(() => {
      queryTimer = undefined;
      void load();
    }, 180);
  }

  function setCollection(value: string | null): void {
    collectionId.value = value && value.trim() ? value.trim() : null;
    resetPage();
    void load();
  }

  function setTag(value: string | null): void {
    tagId.value = value && value.trim() ? value.trim() : null;
    resetPage();
    void load();
  }

  function setSort(value: LibrarySort): void {
    sort.value = value;
    resetPage();
    void load();
  }

  function resetFilters(): void {
    clearQueryTimer();
    query.value = "";
    collectionId.value = null;
    tagId.value = null;
    sort.value = "added";
    resetPage();
    void load();
  }

  async function ensureCollections(): Promise<LibraryCollection[]> {
    if (!loaded.value) await load();
    return collections.value;
  }

  async function refresh(): Promise<void> {
    await load();
  }

  async function loadTrash(): Promise<void> {
    if (trashLoading.value) return;
    trashLoading.value = true;
    try {
      const response = await getLibraryTrashApi();
      trashItems.value = response.items || [];
      trashLoaded.value = true;
    } finally {
      trashLoading.value = false;
    }
  }

  async function createCollection(name: string): Promise<LibraryCollection> {
    const result = await createLibraryCollectionApi(name);
    await load();
    return result.collection;
  }

  async function renameCollection(id: string, name: string): Promise<LibraryCollection> {
    const result = await renameLibraryCollectionApi(id, name);
    await load();
    return result.collection;
  }

  async function updateCollectionIcon(id: string, icon: string): Promise<LibraryCollection> {
    const result = await setLibraryCollectionIconApi(id, icon);
    await load();
    return result.collection;
  }

  async function deleteCollection(id: string): Promise<void> {
    await deleteLibraryCollectionApi(id);
    if (collectionId.value === id) collectionId.value = null;
    await load();
  }

  async function setPaperCollections(paperId: string, ids: string[]): Promise<void> {
    await setLibraryPaperCollectionsApi(paperId, ids);
    await load();
  }

  async function setPaperTags(paperId: string, names: string[]): Promise<void> {
    await setLibraryPaperTagsApi(paperId, names);
    await load();
  }

  async function renameTag(id: string, name: string): Promise<LibraryTag> {
    const result = await renameLibraryTagApi(id, name);
    await load();
    return result.tag;
  }

  async function deleteTag(id: string): Promise<void> {
    await deleteLibraryTagApi(id);
    if (tagId.value === id) tagId.value = null;
    await load();
  }

  async function deletePaper(paperId: string): Promise<void> {
    await deleteLibraryPaperApi(paperId);
    invalidatePdfSources(paperId);
    await load();
    await loadTrash();
  }

  async function restorePaper(paperId: string): Promise<void> {
    await restoreLibraryPaperApi(paperId);
    await loadTrash();
    await load();
  }

  async function purgePaper(paperId: string): Promise<void> {
    await purgeLibraryPaperApi(paperId);
    invalidatePdfSources(paperId);
    await loadTrash();
  }

  async function refreshMetadata(paperId: string): Promise<boolean> {
    if (metadataRefreshingIds.has(paperId)) return false;
    metadataRefreshingIds.add(paperId);
    try {
      const result = await refreshLibraryMetadataApi(paperId);
      if (result.updated) invalidatePdfSources(paperId);
      await load();
      return result.updated;
    } finally {
      metadataRefreshingIds.delete(paperId);
    }
  }

  function invalidatePdfSources(paperId?: string): void {
    if (paperId) {
      delete pdfSourcesByPaper[paperId];
      delete pdfSourcesErrors[paperId];
      pdfSourcesLoadedIds.delete(paperId);
      return;
    }
    for (const key of Object.keys(pdfSourcesByPaper)) delete pdfSourcesByPaper[key];
    for (const key of Object.keys(pdfSourcesErrors)) delete pdfSourcesErrors[key];
    pdfSourcesLoadedIds.clear();
  }

  async function loadPdfSources(
    paperId: string,
    force = false,
  ): Promise<LibraryPdfSource[]> {
    if (pdfSourcesLoadingIds.has(paperId)) return pdfSourcesByPaper[paperId] ?? [];
    if (!force && pdfSourcesLoadedIds.has(paperId)) return pdfSourcesByPaper[paperId] ?? [];
    pdfSourcesLoadingIds.add(paperId);
    delete pdfSourcesErrors[paperId];
    try {
      const response = await getLibraryPdfSourcesApi(paperId);
      const sources = Array.isArray(response?.sources) ? response.sources : [];
      pdfSourcesByPaper[paperId] = sources;
      if (response?.error) pdfSourcesErrors[paperId] = response.error;
      pdfSourcesLoadedIds.add(paperId);
      return sources;
    } catch (error) {
      pdfSourcesErrors[paperId] = errorMessage(error);
      throw error;
    } finally {
      pdfSourcesLoadingIds.delete(paperId);
    }
  }

  async function downloadPdf(
    paperId: string,
    sourceUrl: string | null = null,
  ): Promise<LibraryPdfDownloadResponse | null> {
    if (pdfDownloadingIds.has(paperId)) return null;
    pdfDownloadingIds.add(paperId);
    try {
      const result = await downloadLibraryPdfApi(paperId, sourceUrl);
      if (loaded.value) await load();
      return result;
    } finally {
      pdfDownloadingIds.delete(paperId);
    }
  }

  async function importPdf(
    filePath: string,
    paperId: string | null = null,
    collectionId: string | null = null,
    options?: LibraryImportPdfOptions,
  ): Promise<LibraryPdfImportResponse> {
    importingFor.value = paperId ?? "new";
    try {
      const result = await importLibraryPdfApi(filePath, paperId, collectionId, options);
      if (!result.needsConfirmation) await load();
      return result;
    } finally {
      importingFor.value = null;
    }
  }

  async function locatePaper(paper: LibraryPaperItem): Promise<void> {
    clearQueryTimer();
    query.value = paper.title.trim().slice(0, 500);
    collectionId.value = null;
    tagId.value = null;
    resetPage();
    cancelPending();
    await load();
  }

  async function sendPaper(
    paperId: string,
    collectionId: string | null = null,
  ): Promise<LibrarySendResponse> {
    const result = await sendLibraryPaperApi(paperId, collectionId);
    if (loaded.value) await load();
    return result;
  }

  async function addByDoi(doi: string): Promise<LibraryDoiResponse> {
    addingDoi.value = true;
    try {
      const result = await addLibraryByDoiApi(doi, true);
      await load();
      return result;
    } finally {
      addingDoi.value = false;
    }
  }

  async function deleteAttachment(attachmentId: string): Promise<void> {
    await deleteLibraryAttachmentApi(attachmentId);
    await load();
  }

  return {
    query,
    collectionId,
    tagId,
    sort,
    collections,
    tags,
    allCount,
    trashItems,
    trashLoaded,
    trashLoading,
    metadataRefreshingIds,
    pdfDownloadingIds,
    pdfSourcesByPaper,
    pdfSourcesErrors,
    pdfSourcesLoadingIds,
    pdfSourcesLoadedIds,
    page,
    total,
    totalPages,
    loaded,
    loading,
    error,
    importing,
    importingFor,
    addingDoi,
    visibleItems,
    activeCollection,
    activeTag,
    hasPrev,
    hasNext,
    ensureCollections,
    refresh,
    loadTrash,
    applyRouteState,
    setQuery,
    setCollection,
    setTag,
    setSort,
    resetFilters,
    setPage,
    setPageSize,
    createCollection,
    renameCollection,
    updateCollectionIcon,
    deleteCollection,
    setPaperCollections,
    setPaperTags,
    renameTag,
    deleteTag,
    deletePaper,
    restorePaper,
    purgePaper,
    refreshMetadata,
    invalidatePdfSources,
    loadPdfSources,
    downloadPdf,
    importPdf,
    locatePaper,
    sendPaper,
    addByDoi,
    deleteAttachment,
  };
});
