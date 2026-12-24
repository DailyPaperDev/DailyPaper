<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, watch } from "vue";
import { useRoute } from "vue-router";
import { useI18n } from "vue-i18n";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { errorMessage, iconSvg, readStorage, writeStorage } from "../domain";
import { applyQueryPatch, currentRouteTarget, useRouteWriter } from "../composables/useUrlQuery";
import { parseLibraryRouteState, type LibraryRouteState } from "../domain/urlState";
import { pickPdfFile } from "../services/system";
import { useLibraryStore } from "../stores/library";
import { useContentStore } from "../stores/content";
import { DEFAULT_PAGE_SIZE, PAGE_SIZE_OPTIONS, useUiStore } from "../stores/ui";
import type {
  LibraryAttachment,
  LibraryCollection,
  LibraryDuplicateCandidate,
  LibraryPaperItem,
  LibraryPaperMetadata,
  LibraryPdfImportDecision,
  LibraryPdfImportResponse,
  LibrarySort,
  LibraryTag,
} from "../types/api";
import LibraryDetailsPanel from "../components/library/LibraryDetailsPanel.vue";
import LibraryDuplicateDialog from "../components/library/LibraryDuplicateDialog.vue";
import AppSelect from "../components/ui/AppSelect.vue";
import ContextMenu from "../components/ui/ContextMenu.vue";
import FlowerIcon from "../components/ui/FlowerIcon.vue";
import { useConfirmStore } from "../stores/confirm";

type LibraryColumnKey = "authors" | "journal" | "published" | "added" | "doi" | "tags" | "attachments" | "rating";
type LibraryWidthKey = "title" | LibraryColumnKey;
type SortableLibraryField = "title" | "authors" | "journal" | "published" | "added" | "rating";

interface LibraryColumnDef {
  key: LibraryColumnKey;
  labelKey: string;
  width: number;
  sortField?: SortableLibraryField;
}

const LIBRARY_COLUMNS: readonly LibraryColumnDef[] = [
  { key: "authors", labelKey: "library.columnAuthors", width: 140, sortField: "authors" },
  { key: "journal", labelKey: "library.columnJournal", width: 130, sortField: "journal" },
  { key: "published", labelKey: "library.columnPublished", width: 84, sortField: "published" },
  { key: "added", labelKey: "library.columnAdded", width: 84, sortField: "added" },
  { key: "doi", labelKey: "library.columnDoi", width: 150 },
  { key: "tags", labelKey: "library.columnTags", width: 120 },
  { key: "attachments", labelKey: "library.columnAttachments", width: 56 },
  { key: "rating", labelKey: "library.columnRating", width: 76, sortField: "rating" },
];
const DEFAULT_COLUMNS: readonly LibraryColumnKey[] = ["authors", "published", "added", "attachments"];
const COLUMNS_STORAGE_KEY = "dailypaper.library.columns.v1";
const COLUMN_WIDTHS_STORAGE_KEY = "dailypaper.library.columnWidths.v1";
const DEFAULT_COLUMN_WIDTHS: Record<LibraryWidthKey, number> = {
  title: 380,
  authors: 160,
  journal: 130,
  published: 84,
  added: 84,
  doi: 150,
  tags: 120,
  attachments: 56,
  rating: 76,
};
const COLUMN_MIN_WIDTHS: Record<LibraryWidthKey, number> = {
  title: 120,
  authors: 64,
  journal: 64,
  published: 76,
  added: 76,
  doi: 72,
  tags: 64,
  attachments: 50,
  rating: 58,
};
const COLUMN_MAX_WIDTHS: Record<LibraryWidthKey, number> = {
  title: 620,
  authors: 380,
  journal: 340,
  published: 140,
  added: 140,
  doi: 340,
  tags: 300,
  attachments: 100,
  rating: 110,
};
const SORTABLE_FIELDS: readonly SortableLibraryField[] = [
  "title",
  "authors",
  "journal",
  "published",
  "added",
  "rating",
];

function clampColumnWidth(key: LibraryWidthKey, width: number): number {
  const min = COLUMN_MIN_WIDTHS[key];
  const max = COLUMN_MAX_WIDTHS[key];
  return Math.round(Math.max(min, Math.min(max, width)));
}

function loadColumnWidths(): Record<LibraryWidthKey, number> | null {
  const raw = readStorage(COLUMN_WIDTHS_STORAGE_KEY);
  if (raw === null) return null;
  try {
    const parsed: unknown = JSON.parse(raw);
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) return null;
    const record = parsed as Record<string, unknown>;
    const result = {} as Record<LibraryWidthKey, number>;
    let found = false;
    for (const key of Object.keys(DEFAULT_COLUMN_WIDTHS) as LibraryWidthKey[]) {
      const value = record[key];
      if (typeof value === "number" && Number.isFinite(value)) {
        result[key] = clampColumnWidth(key, value);
        found = true;
      }
    }
    return found ? result : null;
  } catch {
    return null;
  }
}

function defaultDescending(field: SortableLibraryField): boolean {
  return field === "added" || field === "published" || field === "rating";
}

function parseSort(raw: string): { field: SortableLibraryField; desc: boolean } {
  const [fieldPart, direction] = raw.split("_");
  const field = SORTABLE_FIELDS.includes(fieldPart as SortableLibraryField)
    ? fieldPart as SortableLibraryField
    : "added";
  const desc = direction === "asc"
    ? false
    : direction === "desc"
      ? true
      : defaultDescending(field);
  return { field, desc };
}

function buildSortValue(field: SortableLibraryField, desc: boolean): LibrarySort {
  if (desc === defaultDescending(field)) return field;
  return `${field}_${desc ? "desc" : "asc"}` as LibrarySort;
}

function loadVisibleColumns(): LibraryColumnKey[] {
  const raw = readStorage(COLUMNS_STORAGE_KEY);
  if (raw === null) return [...DEFAULT_COLUMNS];
  try {
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [...DEFAULT_COLUMNS];
    const allowed = new Set<string>(LIBRARY_COLUMNS.map((column) => column.key));
    const selected = new Set(parsed.filter((key): key is string => (
      typeof key === "string" && allowed.has(key)
    )));
    return LIBRARY_COLUMNS.map((column) => column.key).filter((key) => selected.has(key));
  } catch {
    return [...DEFAULT_COLUMNS];
  }
}

const { t } = useI18n();
const route = useRoute();
const writer = useRouteWriter();
const ui = useUiStore();
const library = useLibraryStore();
const content = useContentStore();
const confirmDialog = useConfirmStore();

let hydrated = false;
const sidebarRef = ref<HTMLElement | null>(null);
const tableRef = ref<HTMLTableElement | null>(null);
const tableScrollRef = ref<HTMLDivElement | null>(null);
const columnsWrapRef = ref<HTMLElement | null>(null);
const columnsButtonRef = ref<HTMLButtonElement | null>(null);
const desiredColumnWidths = ref<Record<LibraryWidthKey, number>>(
  loadColumnWidths() ?? { ...DEFAULT_COLUMN_WIDTHS },
);
const tableViewportWidth = ref(0);
const resizingColumn = ref<LibraryWidthKey | null>(null);
const autoFitOrigins = ref<Partial<Record<LibraryWidthKey, number>>>({});
let resizeSession: {
  key: LibraryWidthKey;
  startX: number;
  initialWidths: Record<LibraryWidthKey, number>;
} | null = null;
let tableResizeObserver: ResizeObserver | undefined;
const doiInput = ref("");
const newCollectionOpen = ref(false);
const newCollectionName = ref("");
const creatingCollection = ref(false);
const editingCollectionId = ref<string | null>(null);
const editingCollectionName = ref("");
const savingCollection = ref(false);
const deletingIds = reactive(new Set<string>());
const dragActive = ref(false);
const dropQueue = ref<{ current: number; total: number } | null>(null);
const columnsMenuOpen = ref(false);
const visibleColumns = ref<LibraryColumnKey[]>(loadVisibleColumns());
const selectedPaperId = ref<string | null>(null);
const openCollectionMenuId = ref<string | null>(null);
const rowMenu = ref<{ paperId: string; x: number; y: number; mode: "menu" | "tags" } | null>(null);
const rowMenuTagInputRef = ref<HTMLInputElement | null>(null);
const rowMenuTagDraft = ref("");
interface PendingDuplicatePrompt {
  metadata: LibraryPaperMetadata;
  metadataMatched: boolean;
  candidates: LibraryDuplicateCandidate[];
  resolve: (decision: LibraryPdfImportDecision | null) => void;
}
const duplicatePrompt = ref<PendingDuplicatePrompt | null>(null);
const duplicateBusy = ref(false);
let lastRowClick: { paperId: string; at: number } | null = null;
let unlistenDragDrop: (() => void) | undefined;

const visibleColumnSet = computed(() => new Set(visibleColumns.value));
const visibleColumnDefs = computed(() => LIBRARY_COLUMNS.filter((column) => (
  visibleColumnSet.value.has(column.key)
)));
const visibleWidthKeys = computed<LibraryWidthKey[]>(() => (
  ["title", ...visibleColumnDefs.value.map((column) => column.key)]
));
const effectiveWidths = computed<Record<LibraryWidthKey, number>>(() => {
  const desired = desiredColumnWidths.value;
  const keys = visibleWidthKeys.value;
  const available = tableViewportWidth.value;
  const fillAvailable = Math.max(0, available - 1);
  const baseWidth = (key: LibraryWidthKey): number => desired[key] ?? DEFAULT_COLUMN_WIDTHS[key];
  const totalDesired = keys.reduce((sum, key) => sum + baseWidth(key), 0);
  const result = {} as Record<LibraryWidthKey, number>;
  if (available > 0 && totalDesired > 0 && totalDesired < available) {
    const flexKeys = keys.filter((key) => !(key in autoFitOrigins.value));
    if (flexKeys.length > 0 && flexKeys.length < keys.length) {
      const fixedTotal = keys
        .filter((key) => !flexKeys.includes(key))
        .reduce((sum, key) => sum + baseWidth(key), 0);
      const flexDesiredTotal = flexKeys.reduce((sum, key) => sum + baseWidth(key), 0);
      const flexAvailable = Math.max(0, fillAvailable - fixedTotal);
      const fixedResult = {} as Record<LibraryWidthKey, number>;
      for (const key of keys) {
        if (flexKeys.includes(key)) {
          fixedResult[key] = flexDesiredTotal > 0
            ? Math.floor(baseWidth(key) * (flexAvailable / flexDesiredTotal))
            : Math.floor(flexAvailable / flexKeys.length);
        } else {
          fixedResult[key] = baseWidth(key);
        }
      }
      Object.assign(result, fixedResult);
      const used = keys.reduce((sum, key) => sum + result[key], 0);
      if (flexKeys.length > 0) result[flexKeys[0]] += Math.max(0, fillAvailable - used);
      return result;
    }
    const scale = fillAvailable / totalDesired;
    for (const key of keys) {
      result[key] = Math.floor(baseWidth(key) * scale);
    }
    const used = keys.reduce((sum, key) => sum + result[key], 0);
    result.title += Math.max(0, fillAvailable - used);
    return result;
  }
  for (const key of keys) {
    result[key] = baseWidth(key);
  }
  return result;
});
const effectiveTableWidth = computed<number>(() => (
  visibleWidthKeys.value.reduce((sum, key) => sum + (effectiveWidths.value[key] ?? 0), 0)
));
const sortState = computed(() => parseSort(library.sort));
const selectedPaper = computed<LibraryPaperItem | null>(() => (
  library.visibleItems.find((paper) => paper.id === selectedPaperId.value) || null
));
const rowMenuPaper = computed<LibraryPaperItem | null>(() => (
  library.visibleItems.find((paper) => paper.id === rowMenu.value?.paperId) || null
));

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
      pageSize: ui.pageSize !== DEFAULT_PAGE_SIZE ? ui.pageSize : null,
    });
    return currentRouteTarget(current, query);
  });
}

function syncFromRoute(force = false): void {
  if (route.name !== "library") return;
  const state = parseLibraryRouteState(route.query, PAGE_SIZE_OPTIONS);
  const pageSizeChanged = state.pageSize !== null && state.pageSize !== ui.pageSize;
  if (pageSizeChanged) ui.setPageSize(state.pageSize!);
  if (force || pageSizeChanged || !sameAsRoute(state)) library.applyRouteState(state);
  hydrated = true;
  writeRoute();
}

watch(() => route.fullPath, () => {
  if (route.name !== "library" || writer.isWriting()) return;
  syncFromRoute();
});
watch(
  () => [library.query, library.collectionId, library.tagId, library.sort, library.page, ui.pageSize],
  () => writeRoute(),
);
watch(() => route.name, (name) => {
  if (name !== "library") dragActive.value = false;
});
watch(() => library.visibleItems, (items) => {
  if (selectedPaperId.value && !items.some((item) => item.id === selectedPaperId.value)) {
    selectedPaperId.value = null;
  }
  if (rowMenu.value && !items.some((item) => item.id === rowMenu.value?.paperId)) {
    closeRowMenu();
  }
});

function requestDuplicateDecision(
  result: LibraryPdfImportResponse,
): Promise<LibraryPdfImportDecision | null> {
  return new Promise((resolve) => {
    duplicatePrompt.value = {
      metadata: result.metadata ?? {
        doi: "",
        title: "",
        authors: [],
        journal: "",
        published: "",
        keywords: [],
      },
      metadataMatched: result.metadataMatched,
      candidates: result.duplicateCandidates,
      resolve,
    };
  });
}

function settleDuplicatePrompt(decision: LibraryPdfImportDecision | null): void {
  const prompt = duplicatePrompt.value;
  if (!prompt) return;
  duplicatePrompt.value = null;
  prompt.resolve(decision);
}

function confirmDuplicateDecision(decision: LibraryPdfImportDecision): void {
  if (duplicateBusy.value) return;
  settleDuplicatePrompt(decision);
}

function cancelDuplicateDecision(): void {
  if (duplicateBusy.value) return;
  settleDuplicatePrompt(null);
}

async function jumpFromDuplicate(paper: LibraryPaperItem): Promise<void> {
  if (duplicateBusy.value) return;
  settleDuplicatePrompt(null);
  selectedPaperId.value = paper.id;
  try {
    await library.locatePaper(paper);
  } catch (error) {
    ui.showToast(t("library.loadFailed", { error: errorMessage(error) }), true);
  }
}

interface PdfImportOutcome {
  canceled: boolean;
  result: LibraryPdfImportResponse | null;
  action: "new" | "addToPaper" | "replaceAttachment";
}

async function runPdfImport(
  filePath: string,
  targetPaperId: string | null,
  collectionId: string | null,
): Promise<PdfImportOutcome> {
  const inspection = await library.importPdf(filePath, targetPaperId, collectionId);
  if (!inspection.needsConfirmation) {
    if (inspection.paperId && library.visibleItems.some((item) => item.id === inspection.paperId)) {
      selectedPaperId.value = inspection.paperId;
    }
    return { canceled: false, result: inspection, action: "new" };
  }
  const candidates = inspection.duplicateCandidates;
  const decision = await requestDuplicateDecision(inspection);
  if (!decision) return { canceled: true, result: null, action: "new" };
  duplicateBusy.value = true;
  try {
    const committed = await library.importPdf(filePath, null, collectionId, {
      decision,
      metadata: inspection.metadata,
      metadataMatched: inspection.metadataMatched,
    });
    const target = decision.paperId
      ? candidates.find((candidate) => candidate.paper.id === decision.paperId)?.paper
      : null;
    if (target) {
      selectedPaperId.value = target.id;
      if (!library.visibleItems.some((item) => item.id === target.id)) {
        await library.locatePaper(target);
      }
    } else if (
      committed.paperId
      && library.visibleItems.some((item) => item.id === committed.paperId)
    ) {
      selectedPaperId.value = committed.paperId;
    }
    return { canceled: false, result: committed, action: decision.action };
  } finally {
    duplicateBusy.value = false;
  }
}

function showImportSuccessToast(outcome: PdfImportOutcome): void {
  if (!outcome.result) return;
  if (outcome.action === "replaceAttachment") {
    ui.showToast(t("library.pdfReplacedExisting"));
  } else if (outcome.action === "addToPaper") {
    ui.showToast(t("library.pdfAddedToExisting"));
  } else {
    ui.showToast(t(outcome.result.metadataMatched
      ? "library.pdfImportedMatched"
      : "library.pdfImportedExtracted"));
  }
}

function isPdfPath(path: string): boolean {
  const trimmed = path.trim();
  return trimmed.length > 0 && trimmed.toLowerCase().endsWith(".pdf");
}

function pdfPathsFromDrop(paths: readonly string[]): string[] {
  const seen = new Set<string>();
  const result: string[] = [];
  for (const raw of paths) {
    const path = typeof raw === "string" ? raw.trim() : "";
    if (!path || !isPdfPath(path) || seen.has(path)) continue;
    seen.add(path);
    result.push(path);
  }
  return result;
}

function canAcceptDrop(): boolean {
  return route.name === "library" && !ui.pdfViewerVisible;
}

async function importDroppedPdfs(paths: string[]): Promise<void> {
  if (library.importing || duplicatePrompt.value || dropQueue.value) {
    ui.showToast(t("library.dropBusy"), true);
    return;
  }
  const total = paths.length;
  let added = 0;
  let matched = 0;
  let skipped = 0;
  let failed = 0;
  let lastError = "";
  let lastOutcome: PdfImportOutcome | null = null;
  dropQueue.value = { current: 1, total };
  try {
    for (let index = 0; index < total; index += 1) {
      dropQueue.value = { current: index + 1, total };
      try {
        const outcome = await runPdfImport(paths[index], null, library.collectionId);
        if (outcome.canceled || !outcome.result) {
          skipped += 1;
          continue;
        }
        added += 1;
        lastOutcome = outcome;
        if (outcome.result.metadataMatched) matched += 1;
      } catch (error) {
        failed += 1;
        lastError = errorMessage(error);
      }
    }
  } finally {
    dropQueue.value = null;
  }
  if (failed === total) {
    ui.showToast(t("library.pdfImportFailed", { error: lastError }), true);
  } else if (failed > 0) {
    ui.showToast(t("library.droppedPartial", { added, failed, error: lastError }), true);
  } else if (skipped > 0) {
    ui.showToast(t("library.droppedCanceled", { added, skipped }));
  } else if (total === 1 && lastOutcome) {
    showImportSuccessToast(lastOutcome);
  } else if (total === 1) {
    ui.showToast(t(matched ? "library.pdfImportedMatched" : "library.pdfImportedExtracted"));
  } else {
    ui.showToast(t("library.droppedImported", { count: added }));
  }
}

async function attachDragDropListener(): Promise<void> {
  if (unlistenDragDrop) return;
  try {
    unlistenDragDrop = await getCurrentWebviewWindow().onDragDropEvent((event) => {
      if (!canAcceptDrop()) {
        dragActive.value = false;
        return;
      }
      const payload = event.payload;
      if (payload.type === "enter") {
        dragActive.value = payload.paths.some(isPdfPath);
      } else if (payload.type === "drop") {
        dragActive.value = false;
        const pdfPaths = pdfPathsFromDrop(payload.paths);
        if (!pdfPaths.length) {
          ui.showToast(t("library.dropOnlyPdf"), true);
          return;
        }
        void importDroppedPdfs(pdfPaths);
      } else if (payload.type === "leave") {
        dragActive.value = false;
      }
    });
  } catch {
    // Native drag-and-drop is best-effort if the window event bridge is unavailable.
  }
}

function onDocumentPointerDown(event: PointerEvent): void {
  const target = event.target as Node | null;
  if (columnsMenuOpen.value && !columnsWrapRef.value?.contains(target)) {
    columnsMenuOpen.value = false;
  }
  if (openCollectionMenuId.value) {
    const element = target instanceof Element ? target : null;
    if (!element?.closest(".library-sidebar-more-btn, .library-collection-menu")) {
      openCollectionMenuId.value = null;
    }
  }
}

function onDocumentKeydown(event: KeyboardEvent): void {
  if (event.key !== "Escape") return;
  if (columnsMenuOpen.value) {
    columnsMenuOpen.value = false;
    columnsButtonRef.value?.focus();
  }
  if (openCollectionMenuId.value) openCollectionMenuId.value = null;
  if (rowMenu.value) closeRowMenu();
}

function observeTableViewport(element: HTMLDivElement | null): void {
  tableResizeObserver?.disconnect();
  tableResizeObserver = undefined;
  if (!element) {
    tableViewportWidth.value = 0;
    return;
  }
  tableViewportWidth.value = element.clientWidth;
  if (typeof ResizeObserver === "undefined") return;
  tableResizeObserver = new ResizeObserver((entries) => {
    for (const entry of entries) {
      const target = entry.target as HTMLElement;
      if (target.clientWidth > 0) tableViewportWidth.value = target.clientWidth;
    }
  });
  tableResizeObserver.observe(element);
}

watch(tableScrollRef, (element) => observeTableViewport(element), { flush: "post" });

onMounted(() => {
  syncFromRoute(true);
  void attachDragDropListener();
  document.addEventListener("pointerdown", onDocumentPointerDown);
  document.addEventListener("keydown", onDocumentKeydown);
});
onBeforeUnmount(() => {
  unlistenDragDrop?.();
  unlistenDragDrop = undefined;
  closeRowMenu();
  endColumnResize();
  tableResizeObserver?.disconnect();
  tableResizeObserver = undefined;
  document.body.classList.remove("is-col-resizing");
  document.removeEventListener("pointerdown", onDocumentPointerDown);
  document.removeEventListener("keydown", onDocumentKeydown);
});

const heading = computed(() => {
  if (library.activeCollection) return library.activeCollection.name;
  if (library.activeTag) return `#${library.activeTag.name}`;
  return t("library.title");
});
const statsLine = computed(() => {
  const parts = [t("library.totalCount", { total: library.allCount })];
  if (library.collectionId || library.tagId || library.query.trim()) {
    parts.push(t("library.resultCount", { shown: library.total, total: library.allCount }));
  }
  return parts.join(" · ");
});
const pageSizeOptions = computed(() => PAGE_SIZE_OPTIONS.map((size) => ({
  value: size,
  label: t("pager.pageSizeOptionShort", { size }),
})));

function onSearchInput(event: Event): void {
  library.setQuery((event.target as HTMLInputElement).value);
}

function onPageSizeChange(value: string): void {
  library.setPageSize(Number(value));
}

function toggleColumnsMenu(): void {
  columnsMenuOpen.value = !columnsMenuOpen.value;
}

function toggleColumn(key: LibraryColumnKey): void {
  const next = new Set(visibleColumnSet.value);
  if (next.has(key)) next.delete(key);
  else next.add(key);
  visibleColumns.value = LIBRARY_COLUMNS
    .map((column) => column.key)
    .filter((columnKey) => next.has(columnKey));
  writeStorage(COLUMNS_STORAGE_KEY, JSON.stringify(visibleColumns.value));
}

function resetColumns(): void {
  visibleColumns.value = [...DEFAULT_COLUMNS];
  writeStorage(COLUMNS_STORAGE_KEY, JSON.stringify(visibleColumns.value));
}

function sortIcon(field: SortableLibraryField): "chevron-up" | "chevron-down" {
  const state = sortState.value;
  return state.field === field && state.desc ? "chevron-down" : "chevron-up";
}

function ariaSort(field: SortableLibraryField): "ascending" | "descending" | "none" {
  const state = sortState.value;
  if (state.field !== field) return "none";
  return state.desc ? "descending" : "ascending";
}

function toggleSort(field: SortableLibraryField): void {
  const current = sortState.value;
  const desc = current.field === field ? !current.desc : defaultDescending(field);
  library.setSort(buildSortValue(field, desc));
}

function persistColumnWidths(): void {
  writeStorage(COLUMN_WIDTHS_STORAGE_KEY, JSON.stringify(desiredColumnWidths.value));
}

function normalizeVisibleWidths(): void {
  const table = tableRef.value;
  if (!table) return;
  const next = { ...desiredColumnWidths.value };
  let changed = false;
  for (const header of table.querySelectorAll<HTMLTableCellElement>("thead th[data-column]")) {
    const key = header.dataset.column as LibraryWidthKey | undefined;
    if (!key || !(key in DEFAULT_COLUMN_WIDTHS)) continue;
    const rendered = Math.round(header.getBoundingClientRect().width);
    if (rendered > 0 && next[key] !== rendered) {
      next[key] = renderSafeWidth(key, rendered);
      changed = true;
    }
  }
  if (changed) desiredColumnWidths.value = next;
}

function renderSafeWidth(key: LibraryWidthKey, width: number): number {
  return Math.max(1, Math.round(width));
}

function clearAutoFitOrigin(key: LibraryWidthKey): void {
  if (!(key in autoFitOrigins.value)) return;
  const next = { ...autoFitOrigins.value };
  delete next[key];
  autoFitOrigins.value = next;
}

function removeResizeListeners(): void {
  window.removeEventListener("pointermove", onColumnResizeMove);
  window.removeEventListener("pointerup", endColumnResize);
  window.removeEventListener("pointercancel", endColumnResize);
}

function startColumnResize(key: LibraryWidthKey, event: PointerEvent): void {
  if (event.pointerType === "mouse" && event.button !== 0) return;
  normalizeVisibleWidths();
  clearAutoFitOrigin(key);
  const initialWidths = { ...desiredColumnWidths.value };
  resizeSession = { key, startX: event.clientX, initialWidths };
  resizingColumn.value = key;
  document.body.classList.add("is-col-resizing");
  removeResizeListeners();
  window.addEventListener("pointermove", onColumnResizeMove);
  window.addEventListener("pointerup", endColumnResize);
  window.addEventListener("pointercancel", endColumnResize);
}

function onColumnResizeMove(event: PointerEvent): void {
  if (!resizeSession) return;
  const { key, startX, initialWidths } = resizeSession;
  const delta = event.clientX - startX;
  const startWidth = initialWidths[key] ?? DEFAULT_COLUMN_WIDTHS[key];
  const nextWidth = clampColumnWidth(key, startWidth + delta);
  const appliedDelta = nextWidth - startWidth;
  const next = { ...initialWidths, [key]: nextWidth };
  const keys = visibleWidthKeys.value;
  const index = keys.indexOf(key);
  const rightKey = index >= 0 ? keys[index + 1] : undefined;
  if (rightKey) {
    const rightStart = initialWidths[rightKey] ?? DEFAULT_COLUMN_WIDTHS[rightKey];
    next[rightKey] = clampColumnWidth(rightKey, rightStart - appliedDelta);
  }
  desiredColumnWidths.value = next;
}

function endColumnResize(): void {
  if (!resizeSession) return;
  resizeSession = null;
  resizingColumn.value = null;
  document.body.classList.remove("is-col-resizing");
  removeResizeListeners();
  persistColumnWidths();
}

function naturalElementWidth(element: HTMLTableCellElement): number {
  const clone = element.cloneNode(true) as HTMLTableCellElement;
  clone.removeAttribute("data-column");
  clone.style.position = "absolute";
  clone.style.left = "-99999px";
  clone.style.top = "0";
  clone.style.width = "auto";
  clone.style.minWidth = "0";
  clone.style.maxWidth = "none";
  clone.style.height = "auto";
  clone.style.zIndex = "-1";
  clone.style.display = "inline-block";
  clone.style.visibility = "hidden";
  clone.style.pointerEvents = "none";
  clone.style.overflow = "visible";
  clone.style.textOverflow = "clip";
  clone.style.whiteSpace = "nowrap";
  if (element.tagName === "TH") {
    clone.querySelectorAll<HTMLElement>(".library-sort-btn").forEach((node) => {
      node.style.width = "auto";
    });
    clone.querySelectorAll<HTMLElement>(".library-sort-btn > span:first-child, .library-th-label").forEach((node) => {
      node.style.overflow = "visible";
      node.style.textOverflow = "clip";
    });
  } else {
    clone.querySelectorAll<HTMLElement>("*").forEach((node) => {
      node.style.overflow = "visible";
      node.style.textOverflow = "clip";
      node.style.maxWidth = "none";
    });
  }
  document.body.appendChild(clone);
  const width = clone.getBoundingClientRect().width;
  clone.remove();
  return width;
}

function measureOptimalWidth(key: LibraryWidthKey): number {
  const table = tableRef.value;
  if (!table) return DEFAULT_COLUMN_WIDTHS[key];
  let natural = 0;
  const header = table.querySelector<HTMLTableCellElement>(`thead th[data-column="${key}"]`);
  if (header) natural = Math.max(natural, naturalElementWidth(header));
  for (const row of table.querySelectorAll<HTMLTableRowElement>("tbody tr")) {
    const cell = row.querySelector<HTMLTableCellElement>(`td[data-column="${key}"]`);
    if (cell) natural = Math.max(natural, naturalElementWidth(cell));
  }
  return Math.ceil(natural + 10);
}

function autoFitColumn(key: LibraryWidthKey, event: MouseEvent): void {
  event.preventDefault();
  event.stopPropagation();
  if (key in autoFitOrigins.value) {
    const original = autoFitOrigins.value[key];
    if (original !== undefined) {
      desiredColumnWidths.value = {
        ...desiredColumnWidths.value,
        [key]: clampColumnWidth(key, original),
      };
    }
    clearAutoFitOrigin(key);
    persistColumnWidths();
    return;
  }
  normalizeVisibleWidths();
  const current = desiredColumnWidths.value[key] ?? DEFAULT_COLUMN_WIDTHS[key];
  const optimal = clampColumnWidth(key, measureOptimalWidth(key));
  autoFitOrigins.value = {
    ...autoFitOrigins.value,
    [key]: current,
  };
  desiredColumnWidths.value = {
    ...desiredColumnWidths.value,
    [key]: optimal,
  };
  persistColumnWidths();
}

function selectPaper(paper: LibraryPaperItem): void {
  selectedPaperId.value = paper.id;
}

function onRowClick(paper: LibraryPaperItem): void {
  const now = performance.now();
  if (lastRowClick && lastRowClick.paperId === paper.id && now - lastRowClick.at < 380) {
    lastRowClick = null;
    openFirstAttachment(paper);
    return;
  }
  lastRowClick = { paperId: paper.id, at: now };
  selectPaper(paper);
}

function closeDetails(): void {
  selectedPaperId.value = null;
}

function toggleCollectionMenu(collectionId: string): void {
  openCollectionMenuId.value = openCollectionMenuId.value === collectionId ? null : collectionId;
}

function closeRowMenu(): void {
  if (!rowMenu.value) return;
  rowMenu.value = null;
  rowMenuTagDraft.value = "";
}

function openRowMenu(paper: LibraryPaperItem, event: MouseEvent): void {
  selectPaper(paper);
  openCollectionMenuId.value = null;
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

function selectAll(): void {
  if (library.collectionId) library.setCollection(null);
  if (library.tagId) library.setTag(null);
}

function selectCollection(collection: LibraryCollection): void {
  if (library.collectionId === collection.id) library.setCollection(null);
  else library.setCollection(collection.id);
}

function selectTag(tag: LibraryTag): void {
  if (library.tagId === tag.id) library.setTag(null);
  else library.setTag(tag.id);
}

function resetAll(): void {
  library.resetFilters();
}

function toggleNewCollection(): void {
  newCollectionOpen.value = !newCollectionOpen.value;
  newCollectionName.value = "";
  if (newCollectionOpen.value) {
    void nextTick(() => sidebarRef.value?.querySelector<HTMLInputElement>(".library-new-collection-input")?.focus());
  }
}

async function submitNewCollection(): Promise<void> {
  const name = newCollectionName.value.trim();
  if (!name || creatingCollection.value) return;
  creatingCollection.value = true;
  try {
    const created = await library.createCollection(name);
    newCollectionOpen.value = false;
    newCollectionName.value = "";
    ui.showToast(t("library.collectionCreated", { name: created.name }));
  } catch (error) {
    ui.showToast(t("library.collectionSaveFailed", { error: errorMessage(error) }), true);
  } finally {
    creatingCollection.value = false;
  }
}

function startRename(collection: LibraryCollection): void {
  openCollectionMenuId.value = null;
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
  try {
    await library.renameCollection(id, name);
    cancelRename();
    ui.showToast(t("library.collectionRenamed"));
  } catch (error) {
    ui.showToast(t("library.collectionSaveFailed", { error: errorMessage(error) }), true);
  } finally {
    savingCollection.value = false;
  }
}

async function removeCollection(collection: LibraryCollection): Promise<void> {
  openCollectionMenuId.value = null;
  const confirmed = await confirmDialog.ask({
    message: t("library.confirmDeleteCollection", { name: collection.name }),
    danger: true,
  });
  if (!confirmed) return;
  try {
    await library.deleteCollection(collection.id);
    ui.showToast(t("library.collectionDeleted"));
  } catch (error) {
    ui.showToast(t("library.collectionSaveFailed", { error: errorMessage(error) }), true);
  }
}

async function removeTag(tag: LibraryTag): Promise<void> {
  const confirmed = await confirmDialog.ask({
    message: t("library.confirmDeleteTag", { name: tag.name }),
    danger: true,
  });
  if (!confirmed) return;
  try {
    await library.deleteTag(tag.id);
    ui.showToast(t("library.tagDeleted"));
  } catch (error) {
    ui.showToast(t("library.tagDeleteFailed", { error: errorMessage(error) }), true);
  }
}

async function addPdfToLibrary(): Promise<void> {
  if (library.importing || duplicatePrompt.value) return;
  try {
    const path = await pickPdfFile(t("library.addPdfTitle"));
    if (!path) return;
    const outcome = await runPdfImport(path, null, library.collectionId);
    if (outcome.canceled) return;
    showImportSuccessToast(outcome);
  } catch (error) {
    ui.showToast(t("library.pdfImportFailed", { error: errorMessage(error) }), true);
  }
}

async function addPdfToPaper(paper: LibraryPaperItem): Promise<void> {
  if (library.importing) return;
  try {
    const path = await pickPdfFile(t("library.addPdfToPaperTitle", { title: paper.title }));
    if (!path) return;
    await library.importPdf(path, paper.id, library.collectionId);
    ui.showToast(t("library.pdfAddedToPaper", { title: paper.title }));
  } catch (error) {
    ui.showToast(t("library.pdfImportFailed", { error: errorMessage(error) }), true);
  }
}

async function submitDoi(): Promise<void> {
  const doi = doiInput.value.trim();
  if (!doi) {
    ui.showToast(t("library.doiRequired"), true);
    return;
  }
  if (library.addingDoi) return;
  try {
    const result = await library.addByDoi(doi);
    doiInput.value = "";
    if (result.downloadError) {
      ui.showToast(t("library.doiAddedNoPdf", { error: result.downloadError }), true);
    } else if (result.attachment) {
      ui.showToast(t("library.doiAddedDownloaded"));
    } else {
      ui.showToast(t("library.doiAddedExisting"));
    }
  } catch (error) {
    ui.showToast(t("library.doiAddFailed", { error: errorMessage(error) }), true);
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
  try {
    if (ui.pdfViewerId === paper.id && ui.pdfAttachmentFor(paper.id) === attachment.id) {
      ui.closePdfTab(paper.id);
    }
    await library.deleteAttachment(attachment.id);
    ui.showToast(t("library.attachmentDeleted"));
  } catch (error) {
    ui.showToast(t("library.attachmentDeleteFailed", { error: errorMessage(error) }), true);
  } finally {
    deletingIds.delete(attachment.id);
  }
}

async function createCollectionForPaper(paper: LibraryPaperItem, name: string): Promise<void> {
  try {
    const created = await library.createCollection(name);
    const latest = content.paperById(paper.id) as LibraryPaperItem | null;
    const current = latest?.collectionIds || paper.collectionIds || [];
    if (!current.includes(created.id)) {
      await library.setPaperCollections(paper.id, [...current, created.id]);
    }
    ui.showToast(t("library.collectionCreatedAndAdded", { name: created.name }));
  } catch (error) {
    ui.showToast(t("library.collectionSaveFailed", { error: errorMessage(error) }), true);
  }
}

async function addCollection(paper: LibraryPaperItem, collectionId: string): Promise<void> {
  const current = paper.collectionIds || [];
  if (current.includes(collectionId)) return;
  try {
    await library.setPaperCollections(paper.id, [...current, collectionId]);
    ui.showToast(t("library.collectionAdded"));
  } catch (error) {
    ui.showToast(t("library.relationSaveFailed", { error: errorMessage(error) }), true);
  }
}

async function removeCollectionFromPaper(paper: LibraryPaperItem, collectionId: string): Promise<void> {
  const next = (paper.collectionIds || []).filter((id) => id !== collectionId);
  try {
    await library.setPaperCollections(paper.id, next);
    ui.showToast(t("library.collectionRemoved"));
  } catch (error) {
    ui.showToast(t("library.relationSaveFailed", { error: errorMessage(error) }), true);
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
  try {
    await library.setPaperTags(paper.id, nextNames);
    ui.showToast(t("library.tagAdded"));
  } catch (error) {
    ui.showToast(t("library.tagUpdateFailed", { error: errorMessage(error) }), true);
  }
}

async function removeTagFromPaper(paper: LibraryPaperItem, tag: LibraryTag): Promise<void> {
  const next = (paper.userTags || [])
    .filter((item) => item.id !== tag.id)
    .map((item) => item.name);
  try {
    await library.setPaperTags(paper.id, next);
  } catch (error) {
    ui.showToast(t("library.tagUpdateFailed", { error: errorMessage(error) }), true);
  }
}

function authorsText(paper: LibraryPaperItem): string {
  return (paper.authors || [])
    .map((author) => String(author || "").trim())
    .filter(Boolean)
    .join(", ");
}

function journalText(paper: LibraryPaperItem): string {
  const value = (paper.journal || "").trim();
  return value && value.toLowerCase() !== "library" ? value : "";
}

function displayDoi(paper: LibraryPaperItem): string {
  const value = (paper.doi || "").trim();
  return value && !value.toLowerCase().startsWith("local:") ? value : "";
}

function doiUrl(paper: LibraryPaperItem): string {
  return `https://doi.org/${displayDoi(paper)
    .split("/")
    .map((part) => encodeURIComponent(part))
    .join("/")}`;
}

function addedDate(paper: LibraryPaperItem): string {
  return (paper.poolAddedAt || paper.collectedDate || "").slice(0, 10);
}

function paperRating(paper: LibraryPaperItem): number | null {
  const rating = content.ratingOf(paper.id);
  return rating && rating > 0 ? rating : null;
}
</script>

<template>
  <section class="tab-view library-view" id="library-view" :aria-label="t('library.aria')">
    <div class="library-layout" :class="{ 'has-details': selectedPaper !== null }">
      <aside ref="sidebarRef" class="library-sidebar" :aria-label="t('library.sidebarLabel')">
        <div class="library-sidebar-head">
          <span class="library-sidebar-title">{{ t("library.title") }}</span>
          <span class="library-sidebar-total">{{ library.allCount }}</span>
        </div>
        <button
          type="button"
          class="library-sidebar-item library-all-item"
          :class="{ 'is-active': !library.collectionId && !library.tagId }"
          @click="selectAll"
        >
          <span class="icon-svg" aria-hidden="true" v-html="iconSvg('library')"></span>
          <span class="library-sidebar-item-label">{{ t("library.allPapers") }}</span>
          <span class="library-sidebar-item-count">{{ library.allCount }}</span>
        </button>

        <section class="library-sidebar-section">
          <div class="library-sidebar-section-head">
            <span>{{ t("library.collections") }}</span>
            <button
              type="button"
              class="icon-btn library-sidebar-icon-btn"
              :data-tooltip="t('library.newCollection')"
              :aria-label="t('library.newCollection')"
              @click="toggleNewCollection"
            >
              <span class="icon-svg" aria-hidden="true" v-html="iconSvg('plus')"></span>
            </button>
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
            <button
              type="submit"
              class="icon-btn"
              :disabled="creatingCollection || !newCollectionName.trim()"
              :aria-label="t('common.confirm')"
            >
              <span class="icon-svg" aria-hidden="true" v-html="iconSvg('check')"></span>
            </button>
            <button
              type="button"
              class="icon-btn"
              :aria-label="t('common.cancel')"
              @click="toggleNewCollection"
            >
              <span class="icon-svg" aria-hidden="true" v-html="iconSvg('x')"></span>
            </button>
          </form>
          <div v-if="library.collections.length" class="library-sidebar-list">
            <div
              v-for="collection in library.collections"
              :key="collection.id"
              class="library-sidebar-row has-menu"
              :class="{
                'is-active': library.collectionId === collection.id,
                'is-menu-open': openCollectionMenuId === collection.id,
              }"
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
                <button
                  type="submit"
                  class="icon-btn"
                  :disabled="savingCollection || !editingCollectionName.trim()"
                  :aria-label="t('common.confirm')"
                >
                  <span class="icon-svg" aria-hidden="true" v-html="iconSvg('check')"></span>
                </button>
                <button
                  type="button"
                  class="icon-btn"
                  :aria-label="t('common.cancel')"
                  @click="cancelRename"
                >
                  <span class="icon-svg" aria-hidden="true" v-html="iconSvg('x')"></span>
                </button>
              </form>
              <template v-else>
                <button
                  type="button"
                  class="library-sidebar-item"
                  :class="{ 'is-active': library.collectionId === collection.id }"
                  :aria-current="library.collectionId === collection.id ? 'true' : undefined"
                  @click="selectCollection(collection)"
                >
                  <span class="icon-svg" aria-hidden="true" v-html="iconSvg('folder')"></span>
                  <span class="library-sidebar-item-label">{{ collection.name }}</span>
                  <span class="library-sidebar-item-count">{{ collection.paperCount }}</span>
                </button>
                <button
                  type="button"
                  class="icon-btn library-sidebar-more-btn"
                  :data-tooltip="t('library.collectionActions')"
                  :aria-label="t('library.collectionActions')"
                  aria-haspopup="menu"
                  :aria-expanded="openCollectionMenuId === collection.id ? 'true' : 'false'"
                  @click.stop="toggleCollectionMenu(collection.id)"
                >
                  <span class="icon-svg" aria-hidden="true" v-html="iconSvg('more-horizontal')"></span>
                </button>
                <div
                  v-if="openCollectionMenuId === collection.id"
                  class="library-collection-menu"
                  role="menu"
                  :aria-label="t('library.collectionActions')"
                  @click.stop
                >
                  <button
                    type="button"
                    class="library-collection-menu-item"
                    role="menuitem"
                    @click="startRename(collection)"
                  >
                    <span class="icon-svg" aria-hidden="true" v-html="iconSvg('pencil')"></span>
                    <span>{{ t("library.renameCollection") }}</span>
                  </button>
                  <button
                    type="button"
                    class="library-collection-menu-item is-danger"
                    role="menuitem"
                    @click="removeCollection(collection)"
                  >
                    <span class="icon-svg" aria-hidden="true" v-html="iconSvg('trash-2')"></span>
                    <span>{{ t("library.deleteCollection") }}</span>
                  </button>
                </div>
              </template>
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
              :class="{ 'is-active': library.tagId === tag.id }"
            >
              <button
                type="button"
                class="library-sidebar-item"
                :class="{ 'is-active': library.tagId === tag.id }"
                :aria-current="library.tagId === tag.id ? 'true' : undefined"
                @click="selectTag(tag)"
              >
                <span class="library-tag-hash" aria-hidden="true">#</span>
                <span class="library-sidebar-item-label">{{ tag.name }}</span>
                <span class="library-sidebar-item-count">{{ tag.paperCount }}</span>
              </button>
              <div class="library-sidebar-row-actions">
                <button
                  type="button"
                  class="icon-btn"
                  :data-tooltip="t('library.deleteTag')"
                  :aria-label="t('library.deleteTag')"
                  @click="removeTag(tag)"
                >
                  <span class="icon-svg" aria-hidden="true" v-html="iconSvg('trash-2')"></span>
                </button>
              </div>
            </div>
          </div>
          <p v-else class="library-sidebar-empty">{{ t("library.noTags") }}</p>
        </section>
      </aside>

      <div class="library-main">
        <header class="library-main-head">
          <div class="library-heading-block">
            <h2 class="section-title" id="library-title">{{ heading }}</h2>
            <p class="library-stats" role="status" aria-live="polite">{{ statsLine }}</p>
          </div>
          <div class="library-head-actions">
            <button
              type="button"
              class="primary-btn library-import-pdf-btn"
              id="library-add-pdf-btn"
              :disabled="library.importing"
              @click="addPdfToLibrary"
            >
              <span
                class="icon-svg"
                :class="{ 'is-spinning': library.importingFor === 'new' }"
                aria-hidden="true"
                v-html="iconSvg(library.importingFor === 'new' ? 'loader-circle' : 'upload')"
              ></span>
              {{ library.importingFor === "new" ? t("library.addingPdf") : t("library.addPdf") }}
            </button>
            <form class="library-doi-form" @submit.prevent="submitDoi">
              <label class="sr-only" for="library-doi-input">{{ t("library.doiInputLabel") }}</label>
              <input
                id="library-doi-input"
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
              >
                <span
                  v-if="library.addingDoi"
                  class="icon-svg is-spinning"
                  aria-hidden="true"
                  v-html="iconSvg('loader-circle')"
                ></span>
                {{ library.addingDoi ? t("library.doiAdding") : t("library.doiAdd") }}
              </button>
            </form>
            <button
              type="button"
              class="icon-btn library-refresh-btn"
              :disabled="library.loading"
              :data-tooltip="t('library.refresh')"
              :aria-label="t('library.refreshAria')"
              @click="library.refresh()"
            >
              <span
                class="icon-svg"
                :class="{ 'is-spinning': library.loading }"
                aria-hidden="true"
                v-html="iconSvg('refresh-cw')"
              ></span>
            </button>
          </div>
        </header>

        <div class="library-toolbar">
          <div class="library-search-wrap">
            <span class="icon-svg library-search-icon" aria-hidden="true" v-html="iconSvg('search')"></span>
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
          <div ref="columnsWrapRef" class="library-columns">
            <button
              ref="columnsButtonRef"
              type="button"
              class="library-tool-btn"
              :class="{ 'is-active': columnsMenuOpen }"
              aria-haspopup="menu"
              :aria-expanded="columnsMenuOpen"
              :aria-label="t('library.columnsMenuAria')"
              @click="toggleColumnsMenu"
            >
              <span class="icon-svg" aria-hidden="true" v-html="iconSvg('columns')"></span>
              <span>{{ t("library.columns") }}</span>
            </button>
            <div
              v-if="columnsMenuOpen"
              class="library-columns-menu"
              role="menu"
              :aria-label="t('library.columnsMenuAria')"
            >
              <p class="library-columns-menu-title">{{ t("library.columnsMenuTitle") }}</p>
              <label
                v-for="column in LIBRARY_COLUMNS"
                :key="column.key"
                class="library-columns-option"
                role="menuitemcheckbox"
                :aria-checked="visibleColumnSet.has(column.key)"
              >
                <input
                  type="checkbox"
                  :checked="visibleColumnSet.has(column.key)"
                  @change="toggleColumn(column.key)"
                >
                <span>{{ t(column.labelKey) }}</span>
              </label>
              <div class="library-columns-menu-foot">
                <button type="button" class="text-btn" @click="resetColumns">{{ t("library.columnsReset") }}</button>
              </div>
            </div>
          </div>
        </div>

        <div v-if="dropQueue" class="library-drop-progress" role="status" aria-live="polite">
          <span class="icon-svg is-spinning" aria-hidden="true" v-html="iconSvg('loader-circle')"></span>
          <span>{{ t("library.droppingProgress", { current: dropQueue.current, total: dropQueue.total }) }}</span>
        </div>

        <div
          v-if="library.activeCollection || library.activeTag || library.query.trim()"
          class="library-active-filters"
          role="status"
          aria-live="polite"
        >
          <span v-if="library.activeCollection" class="filter-chip-group">
            <strong class="keyword-filter-chip">{{ library.activeCollection.name }}</strong>
            <button type="button" class="text-btn keyword-filter-clear" @click="library.setCollection(null)">{{ t("common.clear") }}</button>
          </span>
          <span v-if="library.activeTag" class="filter-chip-group">
            <strong class="keyword-filter-chip">#{{ library.activeTag.name }}</strong>
            <button type="button" class="text-btn keyword-filter-clear" @click="library.setTag(null)">{{ t("common.clear") }}</button>
          </span>
          <span v-if="library.query.trim()" class="filter-chip-group">
            <strong class="keyword-filter-chip">“{{ library.query }}”</strong>
            <button type="button" class="text-btn keyword-filter-clear" @click="library.setQuery('')">{{ t("common.clear") }}</button>
          </span>
          <span class="keyword-filter-count">{{ t("library.resultCount", { shown: library.total, total: library.allCount }) }}</span>
        </div>

        <p v-if="library.error" class="settings-status settings-error" role="alert">
          {{ t("library.loadFailed", { error: library.error }) }}
        </p>

        <div class="library-table-shell">
          <div v-if="library.visibleItems.length" id="library-list" ref="tableScrollRef" class="library-table-scroll">
            <table
              ref="tableRef"
              class="library-table is-fixed-columns"
              :style="{ width: `${effectiveTableWidth}px` }"
              :aria-label="t('library.aria')"
            >
              <colgroup>
                <col
                  class="library-col-title"
                  :style="{ width: `${effectiveWidths.title ?? DEFAULT_COLUMN_WIDTHS.title}px` }"
                >
                <col
                  v-for="column in visibleColumnDefs"
                  :key="column.key"
                  :class="`library-col-${column.key}`"
                  :style="{ width: `${effectiveWidths[column.key] ?? DEFAULT_COLUMN_WIDTHS[column.key]}px` }"
                >
              </colgroup>
              <thead>
                <tr>
                  <th
                    scope="col"
                    class="library-th library-th-title"
                    :class="{ 'is-resizing': resizingColumn === 'title' }"
                    data-column="title"
                    :aria-sort="ariaSort('title')"
                  >
                    <button
                      type="button"
                      class="library-sort-btn"
                      :aria-label="t('library.sortBy', { column: t('library.columnTitle') })"
                      @click="toggleSort('title')"
                    >
                      <span>{{ t("library.columnTitle") }}</span>
                      <span
                        class="library-sort-arrow"
                        :class="{ 'is-active': sortState.field === 'title' }"
                        aria-hidden="true"
                      >
                        <span class="icon-svg" v-html="iconSvg(sortIcon('title'))"></span>
                      </span>
                    </button>
                    <span
                      class="library-col-resizer"
                      role="separator"
                      aria-orientation="vertical"
                      :aria-label="t('library.resizeColumn', { column: t('library.columnTitle') })"
                      :title="t('library.resizeColumnHint')"
                      @pointerdown="startColumnResize('title', $event)"
                      @dblclick="autoFitColumn('title', $event)"
                      @click.stop
                    ></span>
                  </th>
                  <th
                    v-for="column in visibleColumnDefs"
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
                        <span class="icon-svg" v-html="iconSvg(sortIcon(column.sortField))"></span>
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
                  @click="onRowClick(paper)"
                  @contextmenu.prevent="openRowMenu(paper, $event)"
                  @keydown.enter.prevent="selectPaper(paper)"
                  @keydown.space.prevent="selectPaper(paper)"
                >
                  <td class="library-td library-td-title" data-column="title">
                    <span class="library-row-title">{{ paper.title }}</span>
                  </td>
                  <template v-for="column in visibleColumnDefs" :key="column.key">
                    <td v-if="column.key === 'authors'" class="library-td library-td-authors" data-column="authors">
                      <span>{{ authorsText(paper) || "—" }}</span>
                    </td>
                    <td v-else-if="column.key === 'journal'" class="library-td library-td-journal" data-column="journal">
                      <span>{{ journalText(paper) || "—" }}</span>
                    </td>
                    <td v-else-if="column.key === 'published'" class="library-td library-td-published" data-column="published">
                      <span>{{ paper.published || "—" }}</span>
                    </td>
                    <td v-else-if="column.key === 'added'" class="library-td library-td-added" data-column="added">
                      <span>{{ addedDate(paper) || "—" }}</span>
                    </td>
                    <td v-else-if="column.key === 'doi'" class="library-td library-td-doi" data-column="doi">
                      <a
                        v-if="displayDoi(paper)"
                        class="library-row-doi"
                        :href="doiUrl(paper)"
                        target="_blank"
                        rel="noopener"
                        @click.stop
                      >{{ displayDoi(paper) }}</a>
                      <span v-else class="library-cell-empty">—</span>
                    </td>
                    <td v-else-if="column.key === 'tags'" class="library-td library-td-tags" data-column="tags">
                      <template v-if="paper.userTags?.length">
                        <span
                          v-for="tag in paper.userTags.slice(0, 2)"
                          :key="tag.id"
                          class="library-row-tag"
                        >#{{ tag.name }}</span>
                        <span v-if="paper.userTags.length > 2" class="library-row-more">+{{ paper.userTags.length - 2 }}</span>
                      </template>
                      <span v-else class="library-cell-empty">—</span>
                    </td>
                    <td v-else-if="column.key === 'attachments'" class="library-td library-td-attachments" data-column="attachments">
                      <button
                        v-if="paper.attachments?.length"
                        type="button"
                        class="library-row-pdf-btn"
                        :aria-label="paper.attachments.length > 1
                          ? t('library.openPdfCount', { count: paper.attachments.length })
                          : t('library.rowPdfAria', { title: paper.title })"
                        @click.stop="openFirstAttachment(paper)"
                        @dblclick.stop
                      >
                        <span class="icon-svg" aria-hidden="true" v-html="iconSvg('file-pdf')"></span>
                        <span>{{ paper.attachments.length }}</span>
                      </button>
                      <span v-else class="library-cell-empty">—</span>
                    </td>
                    <td v-else-if="column.key === 'rating'" class="library-td library-td-rating" data-column="rating">
                      <span v-if="paperRating(paper)" class="library-row-rating">
                        <FlowerIcon class="rate-flower is-filled library-row-flower" />
                        <span>{{ paperRating(paper) }}</span>
                      </span>
                      <span v-else class="library-cell-empty">—</span>
                    </td>
                  </template>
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
              <button type="button" class="text-btn" @click="resetAll">{{ t("library.resetFilters") }}</button>
            </template>
          </div>
          <div v-else-if="library.loading && !library.visibleItems.length" class="library-loading" role="status">
            <span class="icon-svg is-spinning" aria-hidden="true" v-html="iconSvg('loader-circle')"></span>
            {{ t("library.loading") }}
          </div>
        </div>

        <div v-if="library.total > 0" class="pagination-bar library-pagination" id="library-pagination" :aria-label="t('library.paginationAria')">
          <label class="pagination-size" for="library-page-size">{{ t("pager.perPage") }}</label>
          <AppSelect
            id="library-page-size"
            class="is-page-size is-compact"
            :model-value="ui.pageSize"
            :options="pageSizeOptions"
            :aria-label="t('pager.perPageAria')"
            @update:model-value="onPageSizeChange"
          />
          <span class="pagination-info">{{ t("pager.info", { page: library.page, totalPages: library.totalPages, total: library.total }) }}</span>
          <button
            type="button"
            class="text-btn"
            data-action="prev-page"
            :disabled="!library.hasPrev"
            @click="library.setPage(library.page - 1)"
          >{{ t("pager.prev") }}</button>
          <button
            type="button"
            class="text-btn"
            data-action="next-page"
            :disabled="!library.hasNext"
            @click="library.setPage(library.page + 1)"
          >{{ t("pager.next") }}</button>
        </div>
      </div>

      <LibraryDetailsPanel
        v-if="selectedPaper"
        :key="selectedPaper.id"
        :paper="selectedPaper"
        :collections="library.collections"
        :deleting-ids="deletingIds"
        :adding-pdf="library.importingFor === selectedPaper.id"
        @close="closeDetails"
        @open-attachment="openAttachment"
        @delete-attachment="deleteAttachment"
        @add-pdf="addPdfToPaper"
        @create-collection="createCollectionForPaper"
        @add-collection="addCollection"
        @remove-collection="removeCollectionFromPaper"
        @add-tags="addTags"
        @remove-tag="removeTagFromPaper"
      />
    </div>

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
          <span class="icon-svg library-pdf-icon" aria-hidden="true" v-html="iconSvg('file-pdf')"></span>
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
            <span class="icon-svg" aria-hidden="true" v-html="iconSvg('folder')"></span>
            <span class="library-row-menu-text">{{ collection.name }}</span>
            <span
              v-if="rowMenuPaper.collectionIds?.includes(collection.id)"
              class="icon-svg library-row-menu-check"
              aria-hidden="true"
              v-html="iconSvg('check')"
            ></span>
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
          <span class="icon-svg" aria-hidden="true" v-html="iconSvg('tag')"></span>
          <span>{{ t("library.contextAddTags") }}</span>
        </button>
        <button
          type="button"
          class="library-row-menu-item"
          role="menuitem"
          @click="addRowMenuPdf(rowMenuPaper)"
        >
          <span class="icon-svg" aria-hidden="true" v-html="iconSvg('paperclip')"></span>
          <span>{{ t("library.contextAddPdf") }}</span>
        </button>
      </template>
      <form v-else class="library-row-menu-tag-form" @submit.prevent="submitRowMenuTags">
        <label class="library-row-menu-label" for="library-row-menu-tag-input">
          {{ t("library.contextAddTags") }}
        </label>
        <div class="library-row-menu-tag-row">
          <span class="icon-svg" aria-hidden="true" v-html="iconSvg('tag')"></span>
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
      </form>
      </template>
    </ContextMenu>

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
        <span class="icon-svg" aria-hidden="true" v-html="iconSvg('upload')"></span>
        <strong>{{ t("library.dropTitle") }}</strong>
        <span>{{ t("library.dropHint") }}</span>
      </div>
    </div>
  </section>
</template>
