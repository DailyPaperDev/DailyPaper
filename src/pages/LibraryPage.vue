<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, watch } from "vue";
import AppIcon from "../components/ui/AppIcon.vue";
import { useRoute } from "vue-router";
import { useI18n } from "vue-i18n";
import { errorMessage, readStorage, removeStorage, writeStorage } from "../domain";
import {
  libraryAddedDate,
  libraryAuthorsText,
  libraryAvailableTags,
  libraryDoiText,
  libraryDoiUrl,
  libraryJournalText,
} from "../domain/library";
import { applyQueryPatch, currentRouteTarget, useRouteWriter } from "../composables/useUrlQuery";
import { useLibraryColumns, type LibraryColumnKey } from "../composables/useLibraryColumns";
import { useLibraryImport } from "../composables/useLibraryImport";
import { parseLibraryRouteState, type LibraryRouteState } from "../domain/urlState";
import { collectionIcon } from "../domain/libraryIcons";
import { useLibraryStore, LIBRARY_PAGE_SIZE } from "../stores/library";
import { useContentStore } from "../stores/content";
import { useUiStore } from "../stores/ui";
import type {
  LibraryAttachment,
  LibraryCollection,
  LibraryPaperItem,
  LibraryPdfSource,
  LibraryTag,
} from "../types/api";
import CollectionIconPicker from "../components/library/CollectionIconPicker.vue";
import LibraryDetailsPanel from "../components/library/LibraryDetailsPanel.vue";
import LibraryDuplicateDialog from "../components/library/LibraryDuplicateDialog.vue";
import ContextMenu from "../components/ui/ContextMenu.vue";
import IconButton from "../components/ui/IconButton.vue";
import PagerBar from "../components/ui/PagerBar.vue";
import FlowerIcon from "../components/ui/FlowerIcon.vue";
import { useConfirmStore } from "../stores/confirm";

const LIBRARY_SIDEBAR_STORAGE_KEY = "dailypaper.librarySidebarWidth";
const LIBRARY_SIDEBAR_COLLAPSE_WIDTH = 32;
const LIBRARY_SIDEBAR_MAX_WIDTH = 360;
const LIBRARY_DETAILS_STORAGE_KEY = "dailypaper.libraryDetailsWidth";
const LIBRARY_DETAILS_MIN_WIDTH = 260;
const LIBRARY_DETAILS_MAX_WIDTH = 640;

const { t } = useI18n();
const route = useRoute();
const writer = useRouteWriter();
const ui = useUiStore();
const library = useLibraryStore();
const content = useContentStore();
const confirmDialog = useConfirmStore();

const {
  LIBRARY_COLUMNS,
  tableRef,
  tableScrollRef,

  visibleColumnSet,
  visibleColumnDefs,
  headerColumns,
  effectiveWidths,
  effectiveTableWidth,
  resizingColumn,
  sortState,
  toggleColumn,
  resetColumns,
  sortIcon,
  ariaSort,
  toggleSort,
  startColumnResize,
  autoFitColumn,
} = useLibraryColumns();

let hydrated = false;
const layoutRef = ref<HTMLElement | null>(null);
const sidebarRef = ref<HTMLElement | null>(null);
const sidebarHidden = ref(false);
const doiInput = ref("");
const doiInputRef = ref<HTMLInputElement | null>(null);
const addMenuWrapRef = ref<HTMLElement | null>(null);
const addMenuOpen = ref(false);
const addMenuMode = ref<"menu" | "doi">("menu");
const headerMenu = ref<{ x: number; y: number } | null>(null);
const newCollectionOpen = ref(false);
const newCollectionName = ref("");
const creatingCollection = ref(false);
const editingCollectionId = ref<string | null>(null);
const editingCollectionName = ref("");
const savingCollection = ref(false);
const savingCollectionIcon = ref(false);
const iconPickerCollectionId = ref<string | null>(null);
const deletingIds = reactive(new Set<string>());
const selectedPaperId = ref<string | null>(null);
const showTrash = ref(false);
const restoringIds = reactive(new Set<string>());
const purgingIds = reactive(new Set<string>());
const sidebarMenu = ref<{ kind: "collection" | "tag"; id: string; x: number; y: number } | null>(null);
const editingTagId = ref<string | null>(null);
const editingTagName = ref("");
const savingTag = ref(false);
const rowMenu = ref<{ paperId: string; x: number; y: number; mode: "menu" | "tags" } | null>(null);
const rowMenuTagInputRef = ref<HTMLInputElement | null>(null);
const rowMenuTagDraft = ref("");
let lastRowClick: { paperId: string; at: number } | null = null;

function clampLibrarySidebarWidth(value: number): number {
  return Math.min(
    LIBRARY_SIDEBAR_MAX_WIDTH,
    Math.max(LIBRARY_SIDEBAR_COLLAPSE_WIDTH + 1, Math.round(value)),
  );
}

function clampLibraryDetailsWidth(value: number): number {
  return Math.min(
    LIBRARY_DETAILS_MAX_WIDTH,
    Math.max(LIBRARY_DETAILS_MIN_WIDTH, Math.round(value)),
  );
}

function initialLibrarySidebarWidth(): number | null {
  const stored = Number(readStorage(LIBRARY_SIDEBAR_STORAGE_KEY));
  if (Number.isFinite(stored) && stored > 0) return clampLibrarySidebarWidth(stored);
  return null;
}

function initialLibraryDetailsWidth(): number | null {
  const stored = Number(readStorage(LIBRARY_DETAILS_STORAGE_KEY));
  if (Number.isFinite(stored) && stored > 0) return clampLibraryDetailsWidth(stored);
  return null;
}

const sidebarWidth = ref<number | null>(initialLibrarySidebarWidth());
const detailsWidth = ref<number | null>(initialLibraryDetailsWidth());
const layoutStyle = computed<Record<string, string>>(() => {
  const style: Record<string, string> = {};
  if (!sidebarHidden.value && sidebarWidth.value !== null) {
    style["--library-sidebar-width"] = `${sidebarWidth.value}px`;
  }
  if (detailsWidth.value !== null) {
    style["--library-details-width"] = `${detailsWidth.value}px`;
  }
  return style;
});
let sidebarResizeDragging = false;
let sidebarResizeStartWidth: number | null = null;
let detailsResizeDragging = false;

const {
  duplicatePrompt,
  duplicateBusy,
  dragActive,
  dropQueue,
  confirmDuplicateDecision,
  cancelDuplicateDecision,
  jumpFromDuplicate,
  addPdfToLibrary,
  addPdfToPaper,
} = useLibraryImport({
  selectPaperId: (paperId) => {
    selectedPaperId.value = paperId;
  },
  locatePaper: (paper) => library.locatePaper(paper),
});

const selectedPaper = computed<LibraryPaperItem | null>(() => (
  library.visibleItems.find((paper) => paper.id === selectedPaperId.value) || null
));
const rowMenuPaper = computed<LibraryPaperItem | null>(() => (
  library.visibleItems.find((paper) => paper.id === rowMenu.value?.paperId) || null
));
const rowMenuAvailableTags = computed(() => libraryAvailableTags(
  library.tags,
  rowMenuPaper.value?.userTags || [],
));
const activeFilters = computed(() => {
  const query = library.query.trim();
  if (!query) return [];
  return [{
    key: "query",
    label: `“${query}”`,
    clear: () => library.setQuery(""),
  }];
});

function persistSidebarWidth(): void {
  if (sidebarWidth.value === null) removeStorage(LIBRARY_SIDEBAR_STORAGE_KEY);
  else writeStorage(LIBRARY_SIDEBAR_STORAGE_KEY, String(sidebarWidth.value));
}

function startSidebarResize(event: PointerEvent): void {
  if (event.button !== 0) return;
  event.preventDefault();
  sidebarResizeDragging = true;
  sidebarResizeStartWidth = sidebarWidth.value;
  document.documentElement.classList.add("library-sidebar-resizing");
  window.addEventListener("pointermove", onSidebarResizeMove);
  window.addEventListener("pointerup", stopSidebarResize);
  window.addEventListener("pointercancel", stopSidebarResize);
}

function onSidebarResizeMove(event: PointerEvent): void {
  if (!sidebarResizeDragging) return;
  const rect = layoutRef.value?.getBoundingClientRect();
  if (!rect) return;
  const raw = event.clientX - rect.left;
  if (raw <= LIBRARY_SIDEBAR_COLLAPSE_WIDTH) {
    if (!sidebarHidden.value) {
      sidebarHidden.value = true;
      if (sidebarResizeStartWidth !== null) sidebarWidth.value = sidebarResizeStartWidth;
    }
    return;
  }
  sidebarHidden.value = false;
  sidebarWidth.value = Math.min(
    LIBRARY_SIDEBAR_MAX_WIDTH,
    Math.max(LIBRARY_SIDEBAR_COLLAPSE_WIDTH + 1, Math.round(raw)),
  );
}

function stopSidebarResize(): void {
  if (!sidebarResizeDragging) return;
  sidebarResizeDragging = false;
  sidebarResizeStartWidth = null;
  document.documentElement.classList.remove("library-sidebar-resizing");
  window.removeEventListener("pointermove", onSidebarResizeMove);
  window.removeEventListener("pointerup", stopSidebarResize);
  window.removeEventListener("pointercancel", stopSidebarResize);
  if (!sidebarHidden.value && sidebarWidth.value !== null) {
    sidebarWidth.value = clampLibrarySidebarWidth(sidebarWidth.value);
    persistSidebarWidth();
  }
}

function resetSidebarWidth(): void {
  sidebarHidden.value = false;
  sidebarWidth.value = null;
  removeStorage(LIBRARY_SIDEBAR_STORAGE_KEY);
}

function revealSidebar(): void {
  sidebarHidden.value = false;
}

function persistDetailsWidth(): void {
  if (detailsWidth.value === null) removeStorage(LIBRARY_DETAILS_STORAGE_KEY);
  else writeStorage(LIBRARY_DETAILS_STORAGE_KEY, String(detailsWidth.value));
}

function startDetailsResize(event: PointerEvent): void {
  if (event.button !== 0) return;
  event.preventDefault();
  detailsResizeDragging = true;
  document.documentElement.classList.add("library-details-resizing");
  window.addEventListener("pointermove", onDetailsResizeMove);
  window.addEventListener("pointerup", stopDetailsResize);
  window.addEventListener("pointercancel", stopDetailsResize);
}

function onDetailsResizeMove(event: PointerEvent): void {
  if (!detailsResizeDragging) return;
  const rect = layoutRef.value?.getBoundingClientRect();
  if (!rect) return;
  detailsWidth.value = clampLibraryDetailsWidth(rect.right - event.clientX);
}

function stopDetailsResize(): void {
  if (!detailsResizeDragging) return;
  detailsResizeDragging = false;
  document.documentElement.classList.remove("library-details-resizing");
  window.removeEventListener("pointermove", onDetailsResizeMove);
  window.removeEventListener("pointerup", stopDetailsResize);
  window.removeEventListener("pointercancel", stopDetailsResize);
  if (detailsWidth.value !== null) persistDetailsWidth();
}

function resetDetailsWidth(): void {
  detailsWidth.value = null;
  removeStorage(LIBRARY_DETAILS_STORAGE_KEY);
}

function sameAsRoute(state: LibraryRouteState): boolean {
  return library.loaded
    && library.query === state.query
    && library.collectionId === state.collectionId
    && library.tagId === state.tagId
    && library.sort === state.sort
    && library.page === state.page;
}

function writeRoute(): void {
  if (!hydrated) return;
  void writer.write((current) => {
    if (current.name !== "library") return null;
    const query = applyQueryPatch(current.query, {
      q: library.query || null,
      collection: library.collectionId || null,
      tag: library.tagId || null,
      sort: library.sort !== "added" ? library.sort : null,
      page: library.page > 1 ? library.page : null,
      pageSize: null,
    });
    return currentRouteTarget(current, query);
  });
}

function syncFromRoute(force = false): void {
  if (route.name !== "library") return;
  const state = parseLibraryRouteState(route.query);
  if (force || !sameAsRoute(state)) library.applyRouteState(state);
  hydrated = true;
  writeRoute();
}

watch(() => route.fullPath, () => {
  if (route.name !== "library" || writer.isWriting()) return;
  syncFromRoute();
});
watch(
  () => [library.query, library.collectionId, library.tagId, library.sort, library.page],
  () => writeRoute(),
);
watch(() => library.visibleItems, (items) => {
  if (selectedPaperId.value && !items.some((item) => item.id === selectedPaperId.value)) {
    selectedPaperId.value = null;
  }
  if (rowMenu.value && !items.some((item) => item.id === rowMenu.value?.paperId)) {
    closeRowMenu();
  }
});
watch(
  () => [selectedPaperId.value, showTrash.value] as const,
  ([paperId, trashVisible]) => {
    if (!paperId || trashVisible) return;
    void library.loadPdfSources(paperId).catch(() => {});
  },
  { immediate: true },
);

function onDocumentPointerDown(event: PointerEvent): void {
  const element = event.target instanceof Element ? event.target : null;
  if (addMenuOpen.value && !element?.closest(".library-add-wrap")) {
    closeAddMenu();
  }
  if (selectedPaperId.value && event.button === 0 && !showTrash.value) {
    if (element && !element.closest(`
      .library-details,
      .library-details-resizer,
      .library-row,
      .context-menu,
      .library-duplicate-dialog,
      .library-drop-overlay,
      .library-inline-form,
      .app-select__menu,
      button,
      a,
      input,
      textarea,
      select,
      label,
      [role='menu']
    `)) {
      selectedPaperId.value = null;
    }
  }
}

function onDocumentKeydown(event: KeyboardEvent): void {
  if (event.key !== "Escape") return;
  if (sidebarMenu.value) closeSidebarMenu();
  if (rowMenu.value) closeRowMenu();
  if (addMenuOpen.value) closeAddMenu(true);
  if (headerMenu.value) closeHeaderMenu();
}

onMounted(() => {
  syncFromRoute(true);
  void fetchAction(() => library.loadTrash(), "library.trashLoadFailed");
  document.addEventListener("pointerdown", onDocumentPointerDown);
  document.addEventListener("keydown", onDocumentKeydown);
});
onBeforeUnmount(() => {
  closeRowMenu();
  closeSidebarMenu();
  stopSidebarResize();
  stopDetailsResize();
  document.removeEventListener("pointerdown", onDocumentPointerDown);
  document.removeEventListener("keydown", onDocumentKeydown);
});

const headingBase = computed(() => {
  if (showTrash.value) return t("library.trash");
  return library.activeCollection?.name || t("library.allPapers");
});
const headingTag = computed(() => (
  showTrash.value ? "" : library.activeTag?.name || ""
));
function onSearchInput(event: Event): void {
  library.setQuery((event.target as HTMLInputElement).value);
}

function selectPaper(paper: LibraryPaperItem): void {
  selectedPaperId.value = paper.id;
}

function onRowClick(paper: LibraryPaperItem, event?: MouseEvent): void {
  if (event && event.button !== 0) return;
  const now = performance.now();
  if (lastRowClick && lastRowClick.paperId === paper.id && now - lastRowClick.at < 380) {
    lastRowClick = null;
    openFirstAttachment(paper);
    return;
  }
  lastRowClick = { paperId: paper.id, at: now };
  selectPaper(paper);
}

function closeRowMenu(): void {
  if (!rowMenu.value) return;
  rowMenu.value = null;
  rowMenuTagDraft.value = "";
}

function openRowMenu(paper: LibraryPaperItem, event: MouseEvent): void {
  closeSidebarMenu();
  closeHeaderMenu();
  rowMenu.value = { paperId: paper.id, x: event.clientX, y: event.clientY, mode: "menu" };
  rowMenuTagDraft.value = "";
}

function switchRowMenuToTags(): void {
  if (!rowMenu.value) return;
  rowMenu.value = { ...rowMenu.value, mode: "tags" };
  rowMenuTagDraft.value = "";
  void nextTick(() => {
    rowMenuTagInputRef.value?.focus();
  });
}

function submitRowMenuTags(): void {
  const paper = rowMenuPaper.value;
  if (!paper) {
    closeRowMenu();
    return;
  }
  const names = rowMenuTagDraft.value
    .split(/[,，;；、\n]+/)
    .map((name) => name.trim())
    .filter(Boolean);
  closeRowMenu();
  if (names.length) void addTags(paper, names);
}

function addRowMenuTag(tag: LibraryTag): void {
  const paper = rowMenuPaper.value;
  closeRowMenu();
  if (paper) void addTags(paper, [tag.name]);
}

function openRowMenuPdf(): void {
  const paper = rowMenuPaper.value;
  closeRowMenu();
  if (paper) openFirstAttachment(paper);
}

function addRowMenuCollection(paper: LibraryPaperItem, collectionId: string): void {
  closeRowMenu();
  void addCollection(paper, collectionId);
}

function addRowMenuPdf(paper: LibraryPaperItem): void {
  closeRowMenu();
  void addPdfToPaper(paper);
}

async function downloadRowMenuPdf(paper: LibraryPaperItem): Promise<void> {
  closeRowMenu();
  if (library.pdfDownloadingIds.has(paper.id)) return;
  ui.showToast(t("library.pdfDownloading"));
  const downloaded = await fetchAction(
    () => library.downloadPdf(paper.id),
    "library.pdfDownloadFailed",
  );
  if (!downloaded) return;
  ui.showToast(t("library.pdfDownloaded"));
}

async function downloadSelectedPdf(
  paper: LibraryPaperItem,
  source: LibraryPdfSource,
): Promise<void> {
  if (library.pdfDownloadingIds.has(paper.id)) return;
  ui.showToast(t("library.pdfDownloading"));
  const downloaded = await fetchAction(
    () => library.downloadPdf(paper.id, source.url),
    "library.pdfDownloadFailed",
  );
  if (!downloaded) return;
  ui.showToast(t("library.pdfDownloaded"));
}

function refreshSelectedPdfSources(paper: LibraryPaperItem): void {
  void library.loadPdfSources(paper.id, true).catch(() => {});
}

async function refreshRowMenuMetadata(paper: LibraryPaperItem): Promise<void> {
  closeRowMenu();
  const updated = await fetchAction(
    () => library.refreshMetadata(paper.id),
    "library.metadataUpdateFailed",
  );
  if (updated === null) return;
  if (selectedPaperId.value === paper.id) {
    void library.loadPdfSources(paper.id, true).catch(() => {});
  }
  if (updated) ui.showToast(t("library.metadataUpdated"));
  else ui.showToast(t("library.metadataUpdateFailed", { error: t("library.metadataNotFound") }), true);
}

async function deleteRowMenuPaper(paper: LibraryPaperItem): Promise<void> {
  closeRowMenu();
  const confirmed = await confirmDialog.ask({
    message: t("library.confirmDeletePaper", { title: paper.title }),
    danger: true,
  });
  if (!confirmed) return;
  const ok = await runAction(() => library.deletePaper(paper.id), "library.paperDeleteFailed");
  if (!ok) return;
  if (selectedPaperId.value === paper.id) selectedPaperId.value = null;
  ui.showToast(t("library.paperDeleted"));
}

function openTrash(): void {
  showTrash.value = true;
  selectedPaperId.value = null;
  closeRowMenu();
  closeHeaderMenu();
  closeAddMenu();
  closeSidebarMenu();
  void fetchAction(() => library.loadTrash(), "library.trashLoadFailed");
}

function leaveTrash(): boolean {
  const was = showTrash.value;
  showTrash.value = false;
  return was;
}

function selectAll(): void {
  leaveTrash();
  selectedPaperId.value = null;
  if (library.collectionId) library.setCollection(null);
  if (library.tagId) library.setTag(null);
}

function selectCollection(collection: LibraryCollection): void {
  leaveTrash();
  if (library.collectionId === collection.id) library.setCollection(null);
  else library.setCollection(collection.id);
}

function selectTag(tag: LibraryTag): void {
  leaveTrash();
  if (library.tagId === tag.id) library.setTag(null);
  else library.setTag(tag.id);
}

function closeSidebarMenu(): void {
  sidebarMenu.value = null;
}

function openCollectionMenu(collection: LibraryCollection, event: MouseEvent): void {
  closeRowMenu();
  closeHeaderMenu();
  closeAddMenu();
  sidebarMenu.value = {
    kind: "collection",
    id: collection.id,
    x: event.clientX,
    y: event.clientY,
  };
}

function openTagMenu(tag: LibraryTag, event: MouseEvent): void {
  closeRowMenu();
  closeHeaderMenu();
  closeAddMenu();
  sidebarMenu.value = {
    kind: "tag",
    id: tag.id,
    x: event.clientX,
    y: event.clientY,
  };
}

const sidebarMenuCollection = computed<LibraryCollection | null>(() => {
  const menu = sidebarMenu.value;
  if (!menu || menu.kind !== "collection") return null;
  return library.collections.find((collection) => collection.id === menu.id) || null;
});

const sidebarMenuTag = computed<LibraryTag | null>(() => {
  const menu = sidebarMenu.value;
  if (!menu || menu.kind !== "tag") return null;
  return library.tags.find((tag) => tag.id === menu.id) || null;
});

const iconPickerCollection = computed<LibraryCollection | null>(() => (
  library.collections.find((collection) => collection.id === iconPickerCollectionId.value) || null
));

function openCollectionIconPicker(collection: LibraryCollection): void {
  closeSidebarMenu();
  closeRowMenu();
  closeHeaderMenu();
  closeAddMenu();
  iconPickerCollectionId.value = collection.id;
}

function closeCollectionIconPicker(): void {
  if (savingCollectionIcon.value) return;
  iconPickerCollectionId.value = null;
}

async function chooseCollectionIcon(iconId: string): Promise<void> {
  const collection = iconPickerCollection.value;
  if (!collection || savingCollectionIcon.value) return;
  if (collectionIcon(collection.icon).id === iconId) {
    closeCollectionIconPicker();
    return;
  }
  savingCollectionIcon.value = true;
  const ok = await runAction(
    () => library.updateCollectionIcon(collection.id, iconId),
    "library.collectionSaveFailed",
  );
  savingCollectionIcon.value = false;
  if (!ok) return;
  closeCollectionIconPicker();
  ui.showToast(t("library.collectionIconUpdated"));
}

function startTagRename(tag: LibraryTag): void {
  closeSidebarMenu();
  editingTagId.value = tag.id;
  editingTagName.value = tag.name;
  void nextTick(() => sidebarRef.value?.querySelector<HTMLInputElement>(".library-edit-tag-input")?.focus());
}

function cancelTagRename(): void {
  editingTagId.value = null;
  editingTagName.value = "";
}

async function submitTagRename(): Promise<void> {
  const id = editingTagId.value;
  const name = editingTagName.value.trim();
  if (!id || !name || savingTag.value) return;
  savingTag.value = true;
  const ok = await runAction(() => library.renameTag(id, name), "library.tagSaveFailed");
  savingTag.value = false;
  if (!ok) return;
  cancelTagRename();
  ui.showToast(t("library.tagRenamed"));
}

function trashDeletedDate(value: string): string {
  return (value || "").slice(0, 10);
}

function trashMeta(item: LibraryPaperItem & { deletedAt: string }): string {
  const parts: string[] = [];
  const authors = libraryAuthorsText(item);
  const journal = libraryJournalText(item);
  const doi = libraryDoiText(item);
  if (authors) parts.push(authors);
  if (journal) parts.push(journal);
  if (doi) parts.push(doi);
  const deleted = trashDeletedDate(item.deletedAt);
  if (deleted) parts.push(`${t("library.deletedAt")} ${deleted}`);
  return parts.join(" · ");
}

async function restoreTrashedPaper(item: LibraryPaperItem & { deletedAt: string }): Promise<void> {
  if (restoringIds.has(item.id) || purgingIds.has(item.id)) return;
  restoringIds.add(item.id);
  const ok = await runAction(() => library.restorePaper(item.id), "library.paperRestoreFailed");
  restoringIds.delete(item.id);
  if (ok) ui.showToast(t("library.paperRestored"));
}

async function purgeTrashedPaper(item: LibraryPaperItem & { deletedAt: string }): Promise<void> {
  if (purgingIds.has(item.id) || restoringIds.has(item.id)) return;
  const confirmed = await confirmDialog.ask({
    message: t("library.confirmPurgePaper", { title: item.title }),
    danger: true,
  });
  if (!confirmed) return;
  purgingIds.add(item.id);
  const ok = await runAction(() => library.purgePaper(item.id), "library.paperPurgeFailed");
  purgingIds.delete(item.id);
  if (ok) ui.showToast(t("library.paperPurged"));
}

function toggleNewCollection(): void {
  closeSidebarMenu();
  newCollectionOpen.value = !newCollectionOpen.value;
  newCollectionName.value = "";
  if (newCollectionOpen.value) {
    void nextTick(() => sidebarRef.value?.querySelector<HTMLInputElement>(".library-new-collection-input")?.focus());
  }
}

async function runAction(action: () => Promise<unknown>, errorKey: string): Promise<boolean> {
  try {
    await action();
    return true;
  } catch (error) {
    ui.showToast(t(errorKey, { error: errorMessage(error) }), true);
    return false;
  }
}

async function fetchAction<T>(action: () => Promise<T>, errorKey: string): Promise<T | null> {
  try {
    return await action();
  } catch (error) {
    ui.showToast(t(errorKey, { error: errorMessage(error) }), true);
    return null;
  }
}

async function submitNewCollection(): Promise<void> {
  const name = newCollectionName.value.trim();
  if (!name || creatingCollection.value) return;
  creatingCollection.value = true;
  const created = await fetchAction(() => library.createCollection(name), "library.collectionSaveFailed");
  creatingCollection.value = false;
  if (!created) return;
  newCollectionOpen.value = false;
  newCollectionName.value = "";
  ui.showToast(t("library.collectionCreated", { name: created.name }));
}

function startRename(collection: LibraryCollection): void {
  closeSidebarMenu();
  editingCollectionId.value = collection.id;
  editingCollectionName.value = collection.name;
  void nextTick(() => sidebarRef.value?.querySelector<HTMLInputElement>(".library-edit-collection-input")?.focus());
}

function cancelRename(): void {
  editingCollectionId.value = null;
  editingCollectionName.value = "";
}

async function submitRename(): Promise<void> {
  const id = editingCollectionId.value;
  const name = editingCollectionName.value.trim();
  if (!id || !name || savingCollection.value) return;
  savingCollection.value = true;
  const ok = await runAction(() => library.renameCollection(id, name), "library.collectionSaveFailed");
  savingCollection.value = false;
  if (!ok) return;
  cancelRename();
  ui.showToast(t("library.collectionRenamed"));
}

async function removeCollection(collection: LibraryCollection): Promise<void> {
  closeSidebarMenu();
  const confirmed = await confirmDialog.ask({
    message: t("library.confirmDeleteCollection", { name: collection.name }),
    danger: true,
  });
  if (!confirmed) return;
  if (await runAction(() => library.deleteCollection(collection.id), "library.collectionSaveFailed")) {
    ui.showToast(t("library.collectionDeleted"));
  }
}

async function removeTag(tag: LibraryTag): Promise<void> {
  closeSidebarMenu();
  const confirmed = await confirmDialog.ask({
    message: t("library.confirmDeleteTag", { name: tag.name }),
    danger: true,
  });
  if (!confirmed) return;
  if (await runAction(() => library.deleteTag(tag.id), "library.tagDeleteFailed")) {
    ui.showToast(t("library.tagDeleted"));
  }
}

function closeAddMenu(restoreFocus = false): void {
  if (library.addingDoi) return;
  addMenuOpen.value = false;
  addMenuMode.value = "menu";
  if (restoreFocus) {
    void nextTick(() => {
      addMenuWrapRef.value?.querySelector<HTMLButtonElement>(".library-add-btn")?.focus();
    });
  }
}

function toggleAddMenu(): void {
  if (library.addingDoi) return;
  if (addMenuOpen.value) {
    closeAddMenu();
    return;
  }
  closeHeaderMenu();
  closeSidebarMenu();
  addMenuOpen.value = true;
  addMenuMode.value = "menu";
}

function startAddPdfFromMenu(): void {
  if (library.importing) return;
  closeAddMenu();
  void addPdfToLibrary();
}

function openDoiInput(): void {
  addMenuMode.value = "doi";
  void nextTick(() => doiInputRef.value?.focus());
}

function openHeaderMenu(event: MouseEvent): void {
  event.preventDefault();
  if (showTrash.value || !library.visibleItems.length) return;
  closeRowMenu();
  closeSidebarMenu();
  if (!library.addingDoi) closeAddMenu();
  headerMenu.value = { x: event.clientX, y: event.clientY };
}

function closeHeaderMenu(): void {
  headerMenu.value = null;
}

async function submitDoi(): Promise<void> {
  const doi = doiInput.value.trim();
  if (!doi) {
    ui.showToast(t("library.doiRequired"), true);
    return;
  }
  if (library.addingDoi) return;
  const result = await fetchAction(() => library.addByDoi(doi), "library.doiAddFailed");
  if (!result) return;
  doiInput.value = "";
  addMenuOpen.value = false;
  addMenuMode.value = "menu";
  if (result.downloadError) {
    ui.showToast(t("library.doiAddedNoPdf", { error: result.downloadError }), true);
  } else if (result.attachment) {
    ui.showToast(t("library.doiAddedDownloaded"));
  } else {
    ui.showToast(t("library.doiAddedExisting"));
  }
}

function openAttachment(paper: LibraryPaperItem, attachment: LibraryAttachment): void {
  ui.setPdfAttachment(paper.id, attachment.id);
  ui.openPdfViewer(paper.id);
}

function openFirstAttachment(paper: LibraryPaperItem): void {
  const attachment = paper.attachments?.[0];
  if (!attachment) return;
  openAttachment(paper, attachment);
}

async function deleteAttachment(paper: LibraryPaperItem, attachment: LibraryAttachment): Promise<void> {
  if (deletingIds.has(attachment.id)) return;
  const confirmed = await confirmDialog.ask({
    message: t("library.attachmentDeleteConfirm", { name: attachment.displayName }),
    danger: true,
  });
  if (!confirmed) return;
  deletingIds.add(attachment.id);
  if (ui.pdfViewerId === paper.id && ui.pdfAttachmentFor(paper.id) === attachment.id) {
    ui.closePdfTab(paper.id);
  }
  const ok = await runAction(() => library.deleteAttachment(attachment.id), "library.attachmentDeleteFailed");
  deletingIds.delete(attachment.id);
  if (ok) ui.showToast(t("library.attachmentDeleted"));
}

async function createCollectionForPaper(paper: LibraryPaperItem, name: string): Promise<void> {
  const created = await fetchAction(() => library.createCollection(name), "library.collectionSaveFailed");
  if (!created) return;
  const latest = content.paperById(paper.id) as LibraryPaperItem | null;
  const current = latest?.collectionIds || paper.collectionIds || [];
  if (!current.includes(created.id)) {
    const ok = await runAction(
      () => library.setPaperCollections(paper.id, [...current, created.id]),
      "library.collectionSaveFailed",
    );
    if (!ok) return;
  }
  ui.showToast(t("library.collectionCreatedAndAdded", { name: created.name }));
}

async function addCollection(paper: LibraryPaperItem, collectionId: string): Promise<void> {
  const current = paper.collectionIds || [];
  if (current.includes(collectionId)) return;
  if (await runAction(
    () => library.setPaperCollections(paper.id, [...current, collectionId]),
    "library.relationSaveFailed",
  )) {
    ui.showToast(t("library.collectionAdded"));
  }
}

async function removeCollectionFromPaper(paper: LibraryPaperItem, collectionId: string): Promise<void> {
  const next = (paper.collectionIds || []).filter((id) => id !== collectionId);
  if (await runAction(() => library.setPaperCollections(paper.id, next), "library.relationSaveFailed")) {
    ui.showToast(t("library.collectionRemoved"));
  }
}

async function addTags(paper: LibraryPaperItem, names: string[]): Promise<void> {
  const currentNames = (paper.userTags || []).map((tag) => tag.name);
  const seen = new Set(currentNames.map((name) => name.toLowerCase()));
  const nextNames = [...currentNames];
  for (const raw of names) {
    const name = raw.trim();
    if (!name || seen.has(name.toLowerCase())) continue;
    seen.add(name.toLowerCase());
    nextNames.push(name);
  }
  if (nextNames.length === currentNames.length) return;
  if (await runAction(() => library.setPaperTags(paper.id, nextNames), "library.tagUpdateFailed")) {
    ui.showToast(t("library.tagAdded"));
  }
}

async function removeTagFromPaper(paper: LibraryPaperItem, tag: LibraryTag): Promise<void> {
  const next = (paper.userTags || []).filter((item) => item.id !== tag.id).map((item) => item.name);
  await runAction(() => library.setPaperTags(paper.id, next), "library.tagUpdateFailed");
}

function cellText(paper: LibraryPaperItem, key: LibraryColumnKey): string {
  if (key === "authors") return libraryAuthorsText(paper);
  if (key === "journal") return libraryJournalText(paper);
  if (key === "published") return paper.published || "";
  if (key === "added") return libraryAddedDate(paper);
  return "";
}

function displayDoi(paper: LibraryPaperItem): string {
  return libraryDoiText(paper);
}

function doiUrl(paper: LibraryPaperItem): string {
  return libraryDoiUrl(displayDoi(paper));
}

function paperRating(paper: LibraryPaperItem): number | null {
  const rating = content.ratingOf(paper.id);
  return rating && rating > 0 ? rating : null;
}
</script>

<template>
  <section class="tab-view library-view" id="library-view" :aria-label="t('library.aria')">
    <div
      ref="layoutRef"
      class="library-layout"
      :class="{ 'has-details': selectedPaper !== null, 'is-sidebar-hidden': sidebarHidden }"
      :style="layoutStyle"
    >
      <aside v-show="!sidebarHidden" ref="sidebarRef" class="library-sidebar" :aria-label="t('library.sidebarLabel')">
        <div class="library-sidebar-head">
          <span class="library-sidebar-title">{{ t("library.title") }}</span>
        </div>
        <button
          type="button"
          class="library-sidebar-item library-all-item"
          :class="{ 'is-active': !showTrash && !library.collectionId && !library.tagId }"
          @click="selectAll"
        >
          <AppIcon name="library" />
          <span class="library-sidebar-item-label">{{ t("library.allPapers") }}</span>
          <span class="library-sidebar-item-count">{{ library.allCount }}</span>
        </button>

        <section class="library-sidebar-section">
          <div class="library-sidebar-section-head">
            <span>{{ t("library.collections") }}</span>
            <IconButton
              icon="plus"
              :tooltip="t('library.newCollection')"
              :label="t('library.newCollection')"
              @click="toggleNewCollection"
            />
          </div>
          <form
            v-if="newCollectionOpen"
            class="library-inline-form library-new-collection-form"
            @submit.prevent="submitNewCollection"
          >
            <input
              v-model="newCollectionName"
              class="library-new-collection-input"
              type="text"
              maxlength="80"
              autocomplete="off"
              :placeholder="t('library.collectionNamePlaceholder')"
              :aria-label="t('library.collectionNamePlaceholder')"
              @keydown.escape.prevent="toggleNewCollection"
            >
            <IconButton
              type="submit"
              icon="check"
              :disabled="creatingCollection || !newCollectionName.trim()"
              :label="t('common.confirm')"
            />
            <IconButton
              icon="x"
              :label="t('common.cancel')"
              @click="toggleNewCollection"
            />
          </form>
          <div v-if="library.collections.length" class="library-sidebar-list">
            <div
              v-for="collection in library.collections"
              :key="collection.id"
              class="library-sidebar-row"
              :class="{ 'is-active': !showTrash && library.collectionId === collection.id }"
            >
              <form
                v-if="editingCollectionId === collection.id"
                class="library-inline-form library-rename-collection-form"
                @submit.prevent="submitRename"
              >
                <input
                  v-model="editingCollectionName"
                  class="library-edit-collection-input"
                  type="text"
                  maxlength="80"
                  autocomplete="off"
                  :aria-label="t('library.renameCollection')"
                  @keydown.escape.prevent="cancelRename"
                >
                <IconButton
                  type="submit"
                  icon="check"
                  :disabled="savingCollection || !editingCollectionName.trim()"
                  :label="t('common.confirm')"
                />
                <IconButton
                  icon="x"
                  :label="t('common.cancel')"
                  @click="cancelRename"
                />
              </form>
              <button
                v-else
                type="button"
                class="library-sidebar-item"
                :class="{ 'is-active': !showTrash && library.collectionId === collection.id }"
                :aria-current="!showTrash && library.collectionId === collection.id ? 'true' : undefined"
                @contextmenu.prevent.stop="openCollectionMenu(collection, $event)"
                @click="selectCollection(collection)"
              >
                <AppIcon
                  :name="collectionIcon(collection.icon).icon"
                  :style="{ color: collectionIcon(collection.icon).color }"
                />
                <span class="library-sidebar-item-label">{{ collection.name }}</span>
                <span class="library-sidebar-item-count">{{ collection.paperCount }}</span>
              </button>
            </div>
          </div>
          <p v-else-if="!newCollectionOpen" class="library-sidebar-empty">{{ t("library.noCollections") }}</p>
        </section>

        <section class="library-sidebar-section">
          <div class="library-sidebar-section-head">
            <span>{{ t("library.tags") }}</span>
          </div>
          <div v-if="library.tags.length" class="library-sidebar-list">
            <div
              v-for="tag in library.tags"
              :key="tag.id"
              class="library-sidebar-row library-tag-row"
            >
              <form
                v-if="editingTagId === tag.id"
                class="library-inline-form library-rename-tag-form"
                @submit.prevent="submitTagRename"
              >
                <input
                  v-model="editingTagName"
                  class="library-edit-tag-input"
                  type="text"
                  maxlength="80"
                  autocomplete="off"
                  :aria-label="t('library.renameTag')"
                  @keydown.escape.prevent="cancelTagRename"
                >
                <IconButton
                  type="submit"
                  icon="check"
                  :disabled="savingTag || !editingTagName.trim()"
                  :label="t('common.confirm')"
                />
                <IconButton
                  icon="x"
                  :label="t('common.cancel')"
                  @click="cancelTagRename"
                />
              </form>
              <button
                v-else
                type="button"
                class="library-sidebar-item"
                :class="{ 'is-active': !showTrash && library.tagId === tag.id }"
                :aria-current="!showTrash && library.tagId === tag.id ? 'true' : undefined"
                @contextmenu.prevent.stop="openTagMenu(tag, $event)"
                @click="selectTag(tag)"
              >
                <span class="library-tag-hash" aria-hidden="true">#</span>
                <span class="library-sidebar-item-label">{{ tag.name }}</span>
                <span class="library-sidebar-item-count">{{ tag.paperCount }}</span>
              </button>
            </div>
          </div>
          <p v-else class="library-sidebar-empty">{{ t("library.noTags") }}</p>
        </section>

        <section class="library-sidebar-section library-sidebar-trash-section">
          <button
            type="button"
            class="library-sidebar-item library-trash-item"
            :class="{ 'is-active': showTrash }"
            :aria-current="showTrash ? 'true' : undefined"
            @click="openTrash"
          >
            <AppIcon name="trash-2" />
            <span class="library-sidebar-item-label">{{ t("library.trash") }}</span>
            <span class="library-sidebar-item-count">{{ library.trashItems.length }}</span>
          </button>
        </section>
      </aside>
      <div
        v-show="!sidebarHidden"
        class="library-sidebar-resizer"
        role="separator"
        aria-orientation="vertical"
        :aria-label="t('library.sidebarResizeAria')"
        @pointerdown="startSidebarResize"
        @dblclick="resetSidebarWidth"
      ></div>
      <button
        v-if="sidebarHidden"
        type="button"
        id="library-sidebar-reveal"
        class="library-sidebar-reveal"
        :aria-label="t('library.sidebarRevealAria')"
        :data-tooltip="t('library.sidebarRevealTooltip')"
        @pointerdown="startSidebarResize"
        @dblclick="revealSidebar"
      ></button>

      <div class="library-main">
        <header class="library-main-head">
          <div class="library-heading-block">
            <h2 class="section-title" id="library-title">
              <template v-if="headingTag">
                <span class="library-heading-base">{{ headingBase }}</span>{{ " " }}<span class="library-heading-tag">#{{ headingTag }}</span>
              </template>
              <template v-else>{{ headingBase }}</template>
            </h2>
          </div>
          <div v-if="!showTrash" class="library-head-actions">
            <div class="library-search-wrap">
              <AppIcon name="search" class="library-search-icon" />
              <label class="sr-only" for="library-search-input">{{ t("library.searchAria") }}</label>
              <input
                id="library-search-input"
                type="search"
                autocomplete="off"
                spellcheck="false"
                :placeholder="t('library.searchPlaceholder')"
                :aria-label="t('library.searchAria')"
                aria-controls="library-list"
                :value="library.query"
                @input="onSearchInput"
              >
            </div>
            <div
              ref="addMenuWrapRef"
              class="library-add-wrap"
              @keydown.escape.stop.prevent="closeAddMenu(true)"
            >
              <IconButton
                id="library-add-btn"
                class="library-add-btn"
                :disabled="library.importingFor === 'new' || library.addingDoi"
                :tooltip="library.addingDoi ? t('library.doiAdding') : t('library.addMenuAria')"
                :label="library.addingDoi ? t('library.doiAdding') : t('library.addMenuAria')"
                aria-haspopup="menu"
                :aria-expanded="addMenuOpen"
                @click="toggleAddMenu"
              >
                <AppIcon
                  :name="library.importingFor === 'new' || library.addingDoi ? 'loader-circle' : 'plus'"
                  :spinning="library.importingFor === 'new' || library.addingDoi"
                />
              </IconButton>
              <div
                v-if="addMenuOpen"
                class="library-add-popover"
                :class="{ 'is-doi': addMenuMode === 'doi' }"
                :role="addMenuMode === 'menu' ? 'menu' : 'dialog'"
                :aria-label="t('library.addMenuAria')"
              >
                <template v-if="addMenuMode === 'menu'">
                  <button
                    id="library-add-pdf-option"
                    type="button"
                    class="library-add-option"
                    role="menuitem"
                    :disabled="library.importing"
                    @click="startAddPdfFromMenu"
                  >
                    <AppIcon name="upload" />
                    <span>{{ t("library.addPdf") }}</span>
                  </button>
                  <button
                    id="library-add-doi-option"
                    type="button"
                    class="library-add-option"
                    role="menuitem"
                    @click="openDoiInput"
                  >
                    <AppIcon name="link" />
                    <span>{{ t("library.doiAdd") }}</span>
                  </button>
                </template>
                <form v-else class="library-doi-form" @submit.prevent="submitDoi">
                  <label class="sr-only" for="library-doi-input">{{ t("library.doiInputLabel") }}</label>
                  <div class="library-doi-field">
                    <input
                      id="library-doi-input"
                      ref="doiInputRef"
                      v-model="doiInput"
                      class="library-doi-input"
                      type="text"
                      autocomplete="off"
                      spellcheck="false"
                      maxlength="300"
                      :placeholder="t('library.doiPlaceholder')"
                      :aria-label="t('library.doiAria')"
                      :disabled="library.addingDoi"
                    >
                    <button
                      type="submit"
                      class="library-doi-submit"
                      :disabled="library.addingDoi || !doiInput.trim()"
                      :aria-label="library.addingDoi ? t('library.doiAdding') : t('library.doiAdd')"
                      :data-tooltip="library.addingDoi ? t('library.doiAdding') : t('library.doiAdd')"
                    >
                      <AppIcon
                        :name="library.addingDoi ? 'loader-circle' : 'plus'"
                        :spinning="library.addingDoi"
                      />
                    </button>
                  </div>
                  <p v-if="library.addingDoi" class="library-doi-status" role="status" aria-live="polite">
                    {{ t("library.doiAdding") }}
                  </p>
                </form>
              </div>
            </div>
          </div>
        </header>

        <div v-if="dropQueue" class="library-drop-progress" role="status" aria-live="polite">
          <AppIcon name="loader-circle" class="is-spinning" />
          <span>{{ t("library.droppingProgress", { current: dropQueue.current, total: dropQueue.total }) }}</span>
        </div>

        <div
          v-if="!showTrash && activeFilters.length"
          class="library-active-filters"
          role="status"
          aria-live="polite"
        >
          <span v-for="filter in activeFilters" :key="filter.key" class="filter-chip-group">
            <strong class="keyword-filter-chip">{{ filter.label }}</strong>
            <button type="button" class="text-btn keyword-filter-clear" @click="filter.clear">{{ t("common.clear") }}</button>
          </span>
        </div>

        <p v-if="library.error" class="settings-status settings-error" role="alert">
          {{ t("library.loadFailed", { error: library.error }) }}
        </p>

        <div v-if="showTrash" id="library-trash" class="library-trash-view" :aria-label="t('library.trashAria')">
          <div v-if="library.trashItems.length" class="library-trash-list">
            <article
              v-for="item in library.trashItems"
              :key="item.id"
              class="library-trash-row"
              :data-paper-id="item.id"
            >
              <div class="library-trash-main">
                <h3 class="library-trash-title">{{ item.title }}</h3>
                <p class="library-trash-meta">{{ trashMeta(item) }}</p>
              </div>
              <div class="library-trash-actions">
                <button
                  type="button"
                  class="text-btn library-trash-restore"
                  :disabled="restoringIds.has(item.id) || purgingIds.has(item.id)"
                  @click="restoreTrashedPaper(item)"
                >
                  <AppIcon
                    :name="restoringIds.has(item.id) ? 'loader-circle' : 'arrow-left'"
                    :spinning="restoringIds.has(item.id)"
                  />
                  {{ restoringIds.has(item.id) ? t("library.restoringPaper") : t("library.restorePaper") }}
                </button>
                <button
                  type="button"
                  class="text-btn library-trash-purge"
                  :disabled="purgingIds.has(item.id) || restoringIds.has(item.id)"
                  @click="purgeTrashedPaper(item)"
                >
                  <AppIcon
                    :name="purgingIds.has(item.id) ? 'loader-circle' : 'trash-2'"
                    :spinning="purgingIds.has(item.id)"
                  />
                  {{ purgingIds.has(item.id) ? t("library.purgingPaper") : t("library.purgePaper") }}
                </button>
              </div>
            </article>
          </div>
          <div v-else-if="!library.trashLoading" class="empty-state library-empty library-trash-empty" id="library-trash-empty">
            <p class="empty-title">{{ t("library.trashEmpty") }}</p>
            <p class="empty-hint">{{ t("library.trashEmptyHint") }}</p>
          </div>
          <div v-else class="library-loading" role="status">
            <AppIcon name="loader-circle" class="is-spinning" />
            {{ t("library.loading") }}
          </div>
        </div>

        <div v-else class="library-table-shell">
          <div v-if="library.visibleItems.length" id="library-list" ref="tableScrollRef" class="library-table-scroll">
            <table
              ref="tableRef"
              class="library-table is-fixed-columns"
              :style="{ width: `${effectiveTableWidth}px` }"
              :aria-label="t('library.aria')"
            >
              <colgroup>
                <col
                  v-for="column in headerColumns"
                  :key="column.key"
                  :class="`library-col-${column.key}`"
                  :style="{ width: `${effectiveWidths[column.key]}px` }"
                >
              </colgroup>
              <thead @contextmenu.prevent="openHeaderMenu">
                <tr>
                  <th
                    v-for="column in headerColumns"
                    :key="column.key"
                    scope="col"
                    class="library-th"
                    :class="[`library-th-${column.key}`, { 'is-resizing': resizingColumn === column.key }]"
                    :data-column="column.key"
                    :aria-sort="column.sortField ? ariaSort(column.sortField) : undefined"
                  >
                    <button
                      v-if="column.sortField"
                      type="button"
                      class="library-sort-btn"
                      :aria-label="t('library.sortBy', { column: t(column.labelKey) })"
                      @click="toggleSort(column.sortField)"
                    >
                      <span>{{ t(column.labelKey) }}</span>
                      <span
                        class="library-sort-arrow"
                        :class="{ 'is-active': sortState.field === column.sortField }"
                        aria-hidden="true"
                      >
                        <AppIcon :name="sortIcon(column.sortField)" />
                      </span>
                    </button>
                    <span v-else class="library-th-label">{{ t(column.labelKey) }}</span>
                    <span
                      class="library-col-resizer"
                      role="separator"
                      aria-orientation="vertical"
                      :aria-label="t('library.resizeColumn', { column: t(column.labelKey) })"
                      :title="t('library.resizeColumnHint')"
                      @pointerdown="startColumnResize(column.key, $event)"
                      @dblclick="autoFitColumn(column.key, $event)"
                      @click.stop
                    ></span>
                  </th>
                </tr>
              </thead>
              <tbody>
                <tr
                  v-for="paper in library.visibleItems"
                  :key="paper.id"
                  class="library-row"
                  :class="{ 'is-selected': selectedPaperId === paper.id }"
                  :data-paper-id="paper.id"
                  tabindex="0"
                  @click="onRowClick(paper, $event)"
                  @contextmenu.prevent="openRowMenu(paper, $event)"
                  @keydown.enter.prevent="selectPaper(paper)"
                  @keydown.space.prevent="selectPaper(paper)"
                >
                  <td class="library-td library-td-title" data-column="title">
                    <span class="library-row-title">{{ paper.title }}</span>
                  </td>
                  <td
                    v-for="column in visibleColumnDefs"
                    :key="column.key"
                    class="library-td"
                    :class="`library-td-${column.key}`"
                    :data-column="column.key"
                  >
                    <template v-if="column.key === 'doi'">
                      <a
                        v-if="displayDoi(paper)"
                        class="library-row-doi"
                        :href="doiUrl(paper)"
                        target="_blank"
                        rel="noopener"
                        @click.stop
                      >{{ displayDoi(paper) }}</a>
                      <span v-else class="library-cell-empty">—</span>
                    </template>
                    <template v-else-if="column.key === 'tags'">
                      <template v-if="paper.userTags?.length">
                        <span
                          v-for="tag in paper.userTags.slice(0, 2)"
                          :key="tag.id"
                          class="library-row-tag"
                        >#{{ tag.name }}</span>
                        <span v-if="paper.userTags.length > 2" class="library-row-more">+{{ paper.userTags.length - 2 }}</span>
                      </template>
                      <span v-else class="library-cell-empty">—</span>
                    </template>
                    <template v-else-if="column.key === 'attachments'">
                      <button
                        v-if="paper.attachments?.length"
                        type="button"
                        class="library-row-pdf-btn"
                        :aria-label="t('library.openPdfCount', { count: paper.attachments.length })"
                        @click.stop="openFirstAttachment(paper)"
                        @dblclick.stop
                      >
                        <AppIcon name="file-pdf" />
                        <span>{{ paper.attachments.length }}</span>
                      </button>
                      <span v-else class="library-cell-empty">—</span>
                    </template>
                    <template v-else-if="column.key === 'rating'">
                      <span v-if="paperRating(paper)" class="library-row-rating">
                        <FlowerIcon class="rate-flower is-filled library-row-flower" />
                        <span>{{ paperRating(paper) }}</span>
                      </span>
                      <span v-else class="library-cell-empty">—</span>
                    </template>
                    <span v-else>{{ cellText(paper, column.key) || "—" }}</span>
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
          <div v-else-if="library.loaded && !library.loading" class="empty-state library-empty" id="library-empty">
            <template v-if="library.allCount === 0">
              <p class="empty-title">{{ t("library.emptyTitle") }}</p>
              <p class="empty-hint">{{ t("library.emptyHint") }}</p>
            </template>
            <template v-else>
              <p class="empty-title">{{ t("library.emptyFiltered") }}</p>
              <button type="button" class="text-btn" @click="library.resetFilters()">{{ t("library.resetFilters") }}</button>
            </template>
          </div>
          <div v-else-if="library.loading && !library.visibleItems.length" class="library-loading" role="status">
            <AppIcon name="loader-circle" class="is-spinning" />
            {{ t("library.loading") }}
          </div>
        </div>

        <PagerBar
          v-if="library.total > LIBRARY_PAGE_SIZE"
          id="library-pagination"
          class="library-pagination"
          :aria-label="t('library.paginationAria')"
          :page="library.page"
          :total-pages="library.totalPages"
          :total="library.total"
          :has-prev="library.hasPrev"
          :has-next="library.hasNext"
          @prev="library.setPage(library.page - 1)"
          @next="library.setPage(library.page + 1)"
        />
      </div>

      <div
        v-if="selectedPaper"
        class="library-details-resizer"
        role="separator"
        aria-orientation="vertical"
        :aria-label="t('library.detailsResizeAria')"
        @pointerdown="startDetailsResize"
        @dblclick="resetDetailsWidth"
      ></div>

      <LibraryDetailsPanel
        v-if="selectedPaper"
        :key="selectedPaper.id"
        :paper="selectedPaper"
        :collections="library.collections"
        :available-tags="library.tags"
        :deleting-ids="deletingIds"
        :adding-pdf="library.importingFor === selectedPaper.id"
        :pdf-sources="library.pdfSourcesByPaper[selectedPaper.id] || []"
        :pdf-sources-loading="library.pdfSourcesLoadingIds.has(selectedPaper.id)"
        :pdf-sources-error="library.pdfSourcesErrors[selectedPaper.id] || ''"
        :downloading-pdf="library.pdfDownloadingIds.has(selectedPaper.id)"
        @close="selectedPaperId = null"
        @open-attachment="openAttachment"
        @delete-attachment="deleteAttachment"
        @add-pdf="addPdfToPaper"
        @download-pdf-source="downloadSelectedPdf"
        @refresh-pdf-sources="refreshSelectedPdfSources"
        @create-collection="createCollectionForPaper"
        @add-collection="addCollection"
        @remove-collection="removeCollectionFromPaper"
        @add-tags="addTags"
        @remove-tag="removeTagFromPaper"
      />
    </div>

    <ContextMenu
      :open="headerMenu !== null"
      :x="headerMenu?.x ?? 0"
      :y="headerMenu?.y ?? 0"
      :width="210"
      :aria-label="t('library.columnsMenuAria')"
      @close="closeHeaderMenu"
    >
      <p class="library-columns-menu-title">{{ t("library.columnsMenuTitle") }}</p>
      <button
        v-for="column in LIBRARY_COLUMNS"
        :key="column.key"
        type="button"
        class="library-row-menu-item library-header-column-item"
        :class="{ 'is-checked': visibleColumnSet.has(column.key) }"
        role="menuitemcheckbox"
        :aria-checked="visibleColumnSet.has(column.key) ? 'true' : 'false'"
        @click="toggleColumn(column.key)"
      >
        <span class="library-column-check" aria-hidden="true">
          <AppIcon v-if="visibleColumnSet.has(column.key)" name="check" />
        </span>
        <span>{{ t(column.labelKey) }}</span>
      </button>
      <div class="library-row-menu-separator"></div>
      <button type="button" class="library-row-menu-item" role="menuitem" @click="resetColumns">
        <AppIcon name="refresh-cw" />
        <span>{{ t("library.columnsReset") }}</span>
      </button>
    </ContextMenu>

    <ContextMenu
      :open="sidebarMenu !== null && (sidebarMenuCollection !== null || sidebarMenuTag !== null)"
      :x="sidebarMenu?.x ?? 0"
      :y="sidebarMenu?.y ?? 0"
      :width="176"
      :aria-label="sidebarMenu?.kind === 'tag' ? t('library.tagActions') : t('library.collectionActions')"
      @close="closeSidebarMenu"
    >
      <template v-if="sidebarMenu?.kind === 'collection' && sidebarMenuCollection">
        <button
          type="button"
          class="library-row-menu-item library-sidebar-menu-icon"
          role="menuitem"
          @click="openCollectionIconPicker(sidebarMenuCollection)"
        >
          <AppIcon name="palette" />
          <span>{{ t("library.collectionIcon") }}</span>
        </button>
        <button
          type="button"
          class="library-row-menu-item library-sidebar-menu-rename"
          role="menuitem"
          @click="startRename(sidebarMenuCollection)"
        >
          <AppIcon name="pencil" />
          <span>{{ t("library.renameCollection") }}</span>
        </button>
        <button
          type="button"
          class="library-row-menu-item library-sidebar-menu-delete is-danger"
          role="menuitem"
          @click="removeCollection(sidebarMenuCollection)"
        >
          <AppIcon name="trash-2" />
          <span>{{ t("library.deleteCollection") }}</span>
        </button>
      </template>
      <template v-else-if="sidebarMenu?.kind === 'tag' && sidebarMenuTag">
        <button
          type="button"
          class="library-row-menu-item library-sidebar-menu-rename"
          role="menuitem"
          @click="startTagRename(sidebarMenuTag)"
        >
          <AppIcon name="pencil" />
          <span>{{ t("library.renameTag") }}</span>
        </button>
        <button
          type="button"
          class="library-row-menu-item library-sidebar-menu-delete is-danger"
          role="menuitem"
          @click="removeTag(sidebarMenuTag)"
        >
          <AppIcon name="trash-2" />
          <span>{{ t("library.deleteTag") }}</span>
        </button>
      </template>
    </ContextMenu>

    <ContextMenu
      :open="rowMenu !== null && rowMenuPaper !== null"
      :x="rowMenu?.x ?? 0"
      :y="rowMenu?.y ?? 0"
      :width="216"
      :aria-label="t('library.contextMenuAria')"
      @close="closeRowMenu"
    >
      <template v-if="rowMenu && rowMenuPaper">
      <template v-if="rowMenu.mode === 'menu'">
        <button
          v-if="rowMenuPaper.attachments?.length"
          type="button"
          class="library-row-menu-item"
          role="menuitem"
          @click="openRowMenuPdf"
        >
          <AppIcon name="file-pdf" class="library-pdf-icon" />
          <span>{{ t("library.contextOpenPdf") }}</span>
        </button>
        <div v-if="rowMenuPaper.attachments?.length" class="library-row-menu-separator"></div>
        <p class="library-row-menu-label">{{ t("library.contextAddToCollection") }}</p>
        <div v-if="library.collections.length" class="library-row-menu-list">
          <button
            v-for="collection in library.collections"
            :key="collection.id"
            type="button"
            class="library-row-menu-item"
            role="menuitem"
            :class="{ 'is-checked': rowMenuPaper.collectionIds?.includes(collection.id) }"
            @click="addRowMenuCollection(rowMenuPaper, collection.id)"
          >
            <AppIcon
              :name="collectionIcon(collection.icon).icon"
              :style="{ color: collectionIcon(collection.icon).color }"
            />
            <span class="library-row-menu-text">{{ collection.name }}</span>
            <AppIcon
              v-if="rowMenuPaper.collectionIds?.includes(collection.id)"
              name="check"
              class="library-row-menu-check"
            />
          </button>
        </div>
        <p v-else class="library-row-menu-empty">{{ t("library.noCollections") }}</p>
        <div class="library-row-menu-separator"></div>
        <button
          type="button"
          class="library-row-menu-item"
          role="menuitem"
          @click="switchRowMenuToTags"
        >
          <AppIcon name="tag" />
          <span>{{ t("library.contextAddTags") }}</span>
        </button>
        <button
          type="button"
          class="library-row-menu-item"
          role="menuitem"
          @click="addRowMenuPdf(rowMenuPaper)"
        >
          <AppIcon name="paperclip" />
          <span>{{ t("library.contextAddPdf") }}</span>
        </button>
        <button
          v-if="!rowMenuPaper.attachments?.length"
          type="button"
          class="library-row-menu-item"
          role="menuitem"
          :disabled="library.pdfDownloadingIds.has(rowMenuPaper.id)"
          @click="downloadRowMenuPdf(rowMenuPaper)"
        >
          <AppIcon
            :name="library.pdfDownloadingIds.has(rowMenuPaper.id) ? 'loader-circle' : 'download'"
            :spinning="library.pdfDownloadingIds.has(rowMenuPaper.id)"
          />
          <span>{{ t("library.contextDownloadPdf") }}</span>
        </button>
        <div class="library-row-menu-separator"></div>
        <button
          type="button"
          class="library-row-menu-item"
          role="menuitem"
          @click="refreshRowMenuMetadata(rowMenuPaper)"
        >
          <AppIcon name="refresh-cw" />
          <span>{{ t("library.contextRefreshMetadata") }}</span>
        </button>
        <button
          type="button"
          class="library-row-menu-item is-danger"
          role="menuitem"
          @click="deleteRowMenuPaper(rowMenuPaper)"
        >
          <AppIcon name="trash-2" />
          <span>{{ t("library.contextDeletePaper") }}</span>
        </button>
      </template>
      <form v-else class="library-row-menu-tag-form" @submit.prevent="submitRowMenuTags">
        <label class="library-row-menu-label" for="library-row-menu-tag-input">
          {{ t("library.contextAddTags") }}
        </label>
        <div class="library-row-menu-tag-row">
          <AppIcon name="tag" />
          <input
            id="library-row-menu-tag-input"
            ref="rowMenuTagInputRef"
            v-model="rowMenuTagDraft"
            type="text"
            maxlength="256"
            autocomplete="off"
            spellcheck="false"
            :placeholder="t('library.contextTagPlaceholder')"
            :aria-label="t('library.contextTagPlaceholder')"
            @keydown.escape.prevent="closeRowMenu"
          >
        </div>
        <div v-if="rowMenuAvailableTags.length" class="library-row-menu-tag-suggestions">
          <p class="library-row-menu-label">{{ t("library.existingTags") }}</p>
          <div class="library-tag-suggestion-list">
            <button
              v-for="tag in rowMenuAvailableTags"
              :key="tag.id"
              type="button"
              class="library-tag-suggestion"
              role="menuitem"
              :data-tooltip="t('library.addExistingTag', { name: tag.name })"
              :aria-label="t('library.addExistingTag', { name: tag.name })"
              @click="addRowMenuTag(tag)"
            >
              <AppIcon name="plus" />
              <span>#{{ tag.name }}</span>
            </button>
          </div>
        </div>
      </form>
      </template>
    </ContextMenu>

    <CollectionIconPicker
      :open="iconPickerCollection !== null"
      :selected="iconPickerCollection?.icon"
      :busy="savingCollectionIcon"
      @close="closeCollectionIconPicker"
      @select="chooseCollectionIcon"
    />

    <LibraryDuplicateDialog
      v-if="duplicatePrompt"
      :open="true"
      :metadata="duplicatePrompt.metadata"
      :candidates="duplicatePrompt.candidates"
      :busy="duplicateBusy"
      @close="cancelDuplicateDecision"
      @confirm="confirmDuplicateDecision"
      @jump="jumpFromDuplicate"
    />

    <div v-if="dragActive" class="library-drop-overlay" aria-hidden="true">
      <div class="library-drop-card">
        <AppIcon name="upload" />
        <strong>{{ t("library.dropTitle") }}</strong>
        <span>{{ t("library.dropHint") }}</span>
      </div>
    </div>
  </section>
</template>
