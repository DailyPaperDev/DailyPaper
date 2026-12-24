import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { readStorage, writeStorage } from "../domain";
import { useLibraryStore } from "../stores/library";
import type { LibrarySort } from "../types/api";

export type LibraryColumnKey =
  | "authors"
  | "journal"
  | "published"
  | "added"
  | "doi"
  | "tags"
  | "attachments"
  | "rating";
type LibraryWidthKey = "title" | LibraryColumnKey;
type SortableLibraryField = "title" | "authors" | "journal" | "published" | "added" | "rating";

interface LibraryColumnDef {
  key: LibraryColumnKey;
  labelKey: string;
  sortField?: SortableLibraryField;
}

interface LibraryHeaderDef {
  key: LibraryWidthKey;
  labelKey: string;
  sortField?: SortableLibraryField;
}

const LIBRARY_COLUMNS: readonly LibraryColumnDef[] = [
  { key: "authors", labelKey: "library.columnAuthors", sortField: "authors" },
  { key: "journal", labelKey: "library.columnJournal", sortField: "journal" },
  { key: "published", labelKey: "library.columnPublished", sortField: "published" },
  { key: "added", labelKey: "library.columnAdded", sortField: "added" },
  { key: "doi", labelKey: "library.columnDoi" },
  { key: "tags", labelKey: "library.columnTags" },
  { key: "attachments", labelKey: "library.columnAttachments" },
  { key: "rating", labelKey: "library.columnRating", sortField: "rating" },
];

const TITLE_COLUMN: LibraryHeaderDef = {
  key: "title",
  labelKey: "library.columnTitle",
  sortField: "title",
};
const DEFAULT_COLUMNS: readonly LibraryColumnKey[] = ["authors", "published", "added", "attachments"];
const COLUMNS_STORAGE_KEY = "dailypaper.library.columns.v1";
const COLUMN_WIDTHS_STORAGE_KEY = "dailypaper.library.columnWidths.v1";
const COLUMN_LIMITS: Record<LibraryWidthKey, readonly [number, number, number]> = {
  title: [380, 120, 620],
  authors: [160, 64, 380],
  journal: [130, 64, 340],
  published: [84, 76, 140],
  added: [84, 76, 140],
  doi: [150, 72, 340],
  tags: [120, 64, 300],
  attachments: [56, 50, 100],
  rating: [76, 58, 110],
};
const DEFAULT_COLUMN_WIDTHS = Object.fromEntries(
  Object.entries(COLUMN_LIMITS).map(([key, [width]]) => [key, width]),
) as Record<LibraryWidthKey, number>;
const SORTABLE_FIELDS: readonly SortableLibraryField[] = [
  "title",
  ...LIBRARY_COLUMNS.flatMap((column) => (column.sortField ? [column.sortField] : [])),
];

function clampColumnWidth(key: LibraryWidthKey, width: number): number {
  const [, min, max] = COLUMN_LIMITS[key];
  return Math.round(Math.max(min, Math.min(max, width)));
}

function loadColumnWidths(): Record<LibraryWidthKey, number> | null {
  const raw = readStorage(COLUMN_WIDTHS_STORAGE_KEY);
  if (raw === null) return null;
  try {
    const parsed: unknown = JSON.parse(raw);
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) return null;
    const record = parsed as Record<string, unknown>;
    const keys = (Object.keys(DEFAULT_COLUMN_WIDTHS) as LibraryWidthKey[]).filter((key) => {
      const value = record[key];
      return typeof value === "number" && Number.isFinite(value);
    });
    if (!keys.length) return null;
    return Object.fromEntries(keys.map((key) => [
      key,
      clampColumnWidth(key, record[key] as number),
    ])) as Record<LibraryWidthKey, number>;
  } catch {
    return null;
  }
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

export function useLibraryColumns() {
  const library = useLibraryStore();
  const tableRef = ref<HTMLTableElement | null>(null);
  const tableScrollRef = ref<HTMLDivElement | null>(null);
  const columnsWrapRef = ref<HTMLElement | null>(null);
  const columnsButtonRef = ref<HTMLButtonElement | null>(null);
  const columnsMenuOpen = ref(false);
  const visibleColumns = ref<LibraryColumnKey[]>(loadVisibleColumns());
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

  const visibleColumnSet = computed(() => new Set(visibleColumns.value));
  const visibleColumnDefs = computed(() => LIBRARY_COLUMNS.filter((column) => (
    visibleColumnSet.value.has(column.key)
  )));
  const headerColumns = computed<LibraryHeaderDef[]>(() => (
    [TITLE_COLUMN, ...visibleColumnDefs.value]
  ));
  const visibleWidthKeys = computed<LibraryWidthKey[]>(() => (
    headerColumns.value.map((column) => column.key)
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
        for (const key of keys) {
          const fixed = !flexKeys.includes(key);
          result[key] = fixed
            ? baseWidth(key)
            : flexDesiredTotal > 0
              ? Math.floor(baseWidth(key) * (flexAvailable / flexDesiredTotal))
              : Math.floor(flexAvailable / flexKeys.length);
        }
        const used = keys.reduce((sum, key) => sum + result[key], 0);
        result[flexKeys[0]] += Math.max(0, fillAvailable - used);
        return result;
      }
      const scale = fillAvailable / totalDesired;
      for (const key of keys) result[key] = Math.floor(baseWidth(key) * scale);
      const used = keys.reduce((sum, key) => sum + result[key], 0);
      result.title += Math.max(0, fillAvailable - used);
      return result;
    }
    for (const key of keys) result[key] = baseWidth(key);
    return result;
  });
  const effectiveTableWidth = computed<number>(() => (
    visibleWidthKeys.value.reduce((sum, key) => sum + (effectiveWidths.value[key] ?? 0), 0)
  ));
  const sortState = computed(() => parseSort(library.sort));

  function persistColumnWidths(): void {
    writeStorage(COLUMN_WIDTHS_STORAGE_KEY, JSON.stringify(desiredColumnWidths.value));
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
        next[key] = Math.max(1, rendered);
        changed = true;
      }
    }
    if (changed) desiredColumnWidths.value = next;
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
    resizeSession = { key, startX: event.clientX, initialWidths: { ...desiredColumnWidths.value } };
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
    const startWidth = initialWidths[key] ?? DEFAULT_COLUMN_WIDTHS[key];
    const nextWidth = clampColumnWidth(key, startWidth + event.clientX - startX);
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
    Object.assign(clone.style, {
      position: "absolute",
      left: "-99999px",
      top: "0",
      width: "auto",
      minWidth: "0",
      maxWidth: "none",
      height: "auto",
      zIndex: "-1",
      display: "inline-block",
      visibility: "hidden",
      pointerEvents: "none",
      overflow: "visible",
      textOverflow: "clip",
      whiteSpace: "nowrap",
    });
    if (element.tagName === "TH") {
      clone.querySelectorAll<HTMLElement>(".library-sort-btn").forEach((node) => {
        node.style.width = "auto";
      });
      clone.querySelectorAll<HTMLElement>(".library-sort-btn > span:first-child, .library-th-label")
        .forEach((node) => {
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
    autoFitOrigins.value = {
      ...autoFitOrigins.value,
      [key]: current,
    };
    desiredColumnWidths.value = {
      ...desiredColumnWidths.value,
      [key]: clampColumnWidth(key, measureOptimalWidth(key)),
    };
    persistColumnWidths();
  }

  function onDocumentPointerDown(event: PointerEvent): void {
    if (!columnsMenuOpen.value) return;
    const target = event.target as Node | null;
    if (!columnsWrapRef.value?.contains(target)) columnsMenuOpen.value = false;
  }

  function onDocumentKeydown(event: KeyboardEvent): void {
    if (event.key !== "Escape" || !columnsMenuOpen.value) return;
    columnsMenuOpen.value = false;
    columnsButtonRef.value?.focus();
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
    document.addEventListener("pointerdown", onDocumentPointerDown);
    document.addEventListener("keydown", onDocumentKeydown);
  });

  onBeforeUnmount(() => {
    endColumnResize();
    tableResizeObserver?.disconnect();
    tableResizeObserver = undefined;
    document.body.classList.remove("is-col-resizing");
    document.removeEventListener("pointerdown", onDocumentPointerDown);
    document.removeEventListener("keydown", onDocumentKeydown);
  });

  return {
    LIBRARY_COLUMNS,
    tableRef,
    tableScrollRef,
    columnsWrapRef,
    columnsButtonRef,
    columnsMenuOpen,
    visibleColumnSet,
    visibleColumnDefs,
    headerColumns,
    effectiveWidths,
    effectiveTableWidth,
    resizingColumn,
    sortState,
    toggleColumnsMenu,
    toggleColumn,
    resetColumns,
    sortIcon,
    ariaSort,
    toggleSort,
    startColumnResize,
    autoFitColumn,
  };
}
