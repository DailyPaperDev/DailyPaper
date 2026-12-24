import { flushPromises, mount } from "@vue/test-utils";
import { defineComponent, h, nextTick } from "vue";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const hoisted = vi.hoisted(() => ({
  library: null as any,
  setSortCalls: [] as string[],
}));

vi.mock("../../../src/stores/library", async () => {
  const { reactive } = await import("vue");
  const library = reactive({
    sort: "added",
    setSort: (value: string) => {
      hoisted.setSortCalls.push(value);
      library.sort = value;
    },
  });
  hoisted.library = library;
  return { useLibraryStore: () => library };
});

import {
  useLibraryColumns,
  type LibraryColumnKey,
} from "../../../src/composables/useLibraryColumns";

const COLUMNS_KEY = "dailypaper.library.columns.v1";
const WIDTHS_KEY = "dailypaper.library.columnWidths.v1";

function mountColumns() {
  let state!: ReturnType<typeof useLibraryColumns>;
  const Wrapper = defineComponent({
    setup() {
      state = useLibraryColumns();
      return () => h("div");
    },
  });
  return { wrapper: mount(Wrapper), state };
}

function pointerLike(overrides: Record<string, unknown> = {}): PointerEvent {
  return {
    pointerType: "mouse",
    button: 0,
    clientX: 0,
    preventDefault: vi.fn(),
    stopPropagation: vi.fn(),
    ...overrides,
  } as unknown as PointerEvent;
}

beforeEach(() => {
  window.localStorage.clear();
  hoisted.library.sort = "added";
  hoisted.setSortCalls.length = 0;
  document.body.className = "";
});

afterEach(() => {
  vi.restoreAllMocks();
});

describe("useLibraryColumns visibility", () => {
  it("starts with the default visible columns and headers", () => {
    const { wrapper, state } = mountColumns();
    expect(state.LIBRARY_COLUMNS.map((column) => column.key)).toEqual([
      "authors",
      "journal",
      "published",
      "added",
      "doi",
      "tags",
      "attachments",
      "rating",
    ]);
    expect(state.visibleColumnDefs.value.map((column) => column.key)).toEqual([
      "authors",
      "published",
      "added",
      "attachments",
    ]);
    expect(state.headerColumns.value.map((column) => column.key)).toEqual([
      "title",
      "authors",
      "published",
      "added",
      "attachments",
    ]);
    expect(state.columnsMenuOpen.value).toBe(false);
    wrapper.unmount();
  });

  it("toggles columns in canonical order and persists the selection", () => {
    const { wrapper, state } = mountColumns();
    state.toggleColumn("journal");
    expect(state.visibleColumnDefs.value.map((column) => column.key)).toEqual([
      "authors",
      "journal",
      "published",
      "added",
      "attachments",
    ]);
    expect(JSON.parse(window.localStorage.getItem(COLUMNS_KEY) || "[]")).toEqual([
      "authors",
      "journal",
      "published",
      "added",
      "attachments",
    ]);

    state.toggleColumn("authors");
    expect(state.headerColumns.value.map((column) => column.key)).toEqual([
      "title",
      "journal",
      "published",
      "added",
      "attachments",
    ]);

    state.toggleColumn("rating");
    state.toggleColumn("doi");
    expect(state.visibleColumnDefs.value.map((column) => column.key)).toEqual([
      "journal",
      "published",
      "added",
      "doi",
      "attachments",
      "rating",
    ]);

    state.resetColumns();
    expect(state.visibleColumnDefs.value.map((column) => column.key)).toEqual([
      "authors",
      "published",
      "added",
      "attachments",
    ]);
    expect(JSON.parse(window.localStorage.getItem(COLUMNS_KEY) || "[]")).toEqual([
      "authors",
      "published",
      "added",
      "attachments",
    ]);
    wrapper.unmount();
  });

  it("restores persisted columns, filtering unknown and duplicate keys", () => {
    window.localStorage.setItem(COLUMNS_KEY, JSON.stringify(["rating", "bogus", "doi", "doi", 42]));
    const { wrapper, state } = mountColumns();
    expect(state.visibleColumnDefs.value.map((column) => column.key)).toEqual(["doi", "rating"]);
    wrapper.unmount();
  });

  it("falls back to defaults for malformed storage", () => {
    window.localStorage.setItem(COLUMNS_KEY, "{not json");
    const malformed = mountColumns();
    expect(malformed.state.visibleColumnDefs.value.map((column) => column.key)).toEqual([
      "authors",
      "published",
      "added",
      "attachments",
    ]);
    malformed.wrapper.unmount();

    window.localStorage.setItem(COLUMNS_KEY, JSON.stringify({ authors: true }));
    const objectValue = mountColumns();
    expect(objectValue.state.visibleColumnDefs.value.map((column) => column.key)).toEqual([
      "authors",
      "published",
      "added",
      "attachments",
    ]);
    objectValue.wrapper.unmount();

    window.localStorage.setItem(COLUMNS_KEY, JSON.stringify(["unknown"]));
    const empty = mountColumns();
    expect(empty.state.visibleColumnDefs.value).toEqual([]);
    expect(empty.state.headerColumns.value.map((column) => column.key)).toEqual(["title"]);
    empty.wrapper.unmount();
  });

  it("toggles the columns menu and closes it on outside pointerdown", () => {
    const { wrapper, state } = mountColumns();
    state.toggleColumnsMenu();
    expect(state.columnsMenuOpen.value).toBe(true);
    state.toggleColumnsMenu();
    expect(state.columnsMenuOpen.value).toBe(false);

    state.toggleColumnsMenu();
    document.body.dispatchEvent(new Event("pointerdown", { bubbles: true }));
    expect(state.columnsMenuOpen.value).toBe(false);
    wrapper.unmount();
  });

  it("keeps the columns menu open when pointerdown is inside the menu wrapper", () => {
    const { wrapper, state } = mountColumns();
    const wrap = document.createElement("div");
    const child = document.createElement("button");
    wrap.appendChild(child);
    document.body.appendChild(wrap);
    state.columnsWrapRef.value = wrap;
    state.toggleColumnsMenu();
    child.dispatchEvent(new Event("pointerdown", { bubbles: true }));
    expect(state.columnsMenuOpen.value).toBe(true);
    wrapper.unmount();
  });

  it("closes the columns menu on Escape and restores focus to the trigger", async () => {
    const { wrapper, state } = mountColumns();
    const button = document.createElement("button");
    document.body.appendChild(button);
    state.columnsButtonRef.value = button;
    state.toggleColumnsMenu();

    const enter = new KeyboardEvent("keydown", { key: "Enter", bubbles: true });
    document.dispatchEvent(enter);
    expect(state.columnsMenuOpen.value).toBe(true);

    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    expect(state.columnsMenuOpen.value).toBe(false);
    await nextTick();
    expect(document.activeElement).toBe(button);
    wrapper.unmount();
  });

  it("removes document listeners on unmount", () => {
    const { wrapper, state } = mountColumns();
    state.toggleColumnsMenu();
    wrapper.unmount();
    expect(state.columnsMenuOpen.value).toBe(true);
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    expect(state.columnsMenuOpen.value).toBe(true);
  });
});

describe("useLibraryColumns sorting", () => {
  it("derives sort state, icons and aria attributes", () => {
    const { wrapper, state } = mountColumns();
    expect(state.sortState.value).toEqual({ field: "added", desc: true });
    expect(state.sortIcon("added")).toBe("chevron-down");
    expect(state.sortIcon("title")).toBe("chevron-up");
    expect(state.ariaSort("added")).toBe("descending");
    expect(state.ariaSort("title")).toBe("none");

    hoisted.library.sort = "title";
    expect(state.sortState.value).toEqual({ field: "title", desc: false });
    expect(state.sortIcon("title")).toBe("chevron-up");
    expect(state.sortIcon("added")).toBe("chevron-up");
    expect(state.ariaSort("title")).toBe("ascending");

    hoisted.library.sort = "bogus_asc";
    expect(state.sortState.value).toEqual({ field: "added", desc: false });
    wrapper.unmount();
  });

  it("toggles sort direction and calls library.setSort with canonical values", () => {
    const { wrapper, state } = mountColumns();

    state.toggleSort("title");
    expect(hoisted.setSortCalls).toEqual(["title"]);
    expect(hoisted.library.sort).toBe("title");

    state.toggleSort("title");
    expect(hoisted.setSortCalls).toEqual(["title", "title_desc"]);

    state.toggleSort("rating");
    expect(hoisted.setSortCalls).toEqual(["title", "title_desc", "rating"]);

    hoisted.library.sort = "rating";
    state.toggleSort("rating");
    expect(hoisted.setSortCalls).toEqual(["title", "title_desc", "rating", "rating_asc"]);

    hoisted.library.sort = "authors_desc";
    state.toggleSort("authors");
    expect(hoisted.setSortCalls.at(-1)).toBe("authors");
    wrapper.unmount();
  });
});

describe("useLibraryColumns widths", () => {
  it("loads persisted widths and clamps them to per-column limits", () => {
    window.localStorage.setItem(WIDTHS_KEY, JSON.stringify({
      title: 2000,
      authors: 10,
      journal: "bad",
      published: 84,
    }));
    const { wrapper, state } = mountColumns();
    expect(state.effectiveWidths.value.title).toBe(620);
    expect(state.effectiveWidths.value.authors).toBe(64);
    expect(state.effectiveWidths.value.published).toBe(84);
    expect(state.effectiveWidths.value.added).toBe(84);
    expect(state.effectiveWidths.value.attachments).toBe(56);
    expect(state.effectiveTableWidth.value).toBe(620 + 64 + 84 + 84 + 56);
    wrapper.unmount();
  });

  it("falls back to default widths for malformed or empty persisted values", () => {
    window.localStorage.setItem(WIDTHS_KEY, JSON.stringify([1, 2]));
    const array = mountColumns();
    expect(array.state.effectiveWidths.value.title).toBe(380);
    array.wrapper.unmount();

    window.localStorage.setItem(WIDTHS_KEY, JSON.stringify({ title: "wide", authors: null }));
    const invalid = mountColumns();
    expect(invalid.state.effectiveWidths.value.title).toBe(380);
    invalid.wrapper.unmount();

    window.localStorage.setItem(WIDTHS_KEY, "not-json");
    const malformed = mountColumns();
    expect(malformed.state.effectiveWidths.value.authors).toBe(160);
    malformed.wrapper.unmount();
  });

  it("scales visible columns to fill the available viewport width", async () => {
    const { wrapper, state } = mountColumns();
    const scroll = document.createElement("div");
    Object.defineProperty(scroll, "clientWidth", { value: 1000, configurable: true });
    state.tableScrollRef.value = scroll;
    await nextTick();
    await flushPromises();

    expect(state.effectiveTableWidth.value).toBe(999);
    expect(state.effectiveWidths.value.title).toBeGreaterThan(380);
    expect(state.effectiveWidths.value.authors).toBeGreaterThan(160);
    wrapper.unmount();
  });

  it("keeps the title column fixed after auto-fit while other columns flex", async () => {
    const { wrapper, state } = mountColumns();
    const table = document.createElement("table");
    const header = document.createElement("th");
    header.dataset.column = "title";
    table.appendChild(header);
    state.tableRef.value = table;

    const event = pointerLike();
    state.autoFitColumn("title", event as unknown as MouseEvent);
    expect(event.preventDefault).toHaveBeenCalled();
    expect(event.stopPropagation).toHaveBeenCalled();
    // Happy DOM reports zero natural width, so the title clamps to its minimum.
    expect(state.effectiveWidths.value.title).toBe(120);
    expect(JSON.parse(window.localStorage.getItem(WIDTHS_KEY) || "{}").title).toBe(120);

    const scroll = document.createElement("div");
    Object.defineProperty(scroll, "clientWidth", { value: 1000, configurable: true });
    state.tableScrollRef.value = scroll;
    await nextTick();
    await flushPromises();
    expect(state.effectiveWidths.value.title).toBe(120);
    expect(state.effectiveTableWidth.value).toBe(999);

    // Toggling auto-fit again restores the previous width.
    state.autoFitColumn("title", pointerLike() as unknown as MouseEvent);
    expect(state.effectiveWidths.value.title).toBeGreaterThan(380);
    expect(JSON.parse(window.localStorage.getItem(WIDTHS_KEY) || "{}").title).toBe(380);
    wrapper.unmount();
  });

  it("resizes a column and its right neighbour with clamping and persists on pointerup", () => {
    const { wrapper, state } = mountColumns();
    const start = pointerLike({ clientX: 100 });
    state.startColumnResize("title", start);
    expect(state.resizingColumn.value).toBe("title");
    expect(document.body.classList.contains("is-col-resizing")).toBe(true);

    window.dispatchEvent(new MouseEvent("pointermove", { clientX: 150 }));
    expect(state.effectiveWidths.value.title).toBe(430);
    expect(state.effectiveWidths.value.authors).toBe(110);

    window.dispatchEvent(new MouseEvent("pointermove", { clientX: 1100 }));
    expect(state.effectiveWidths.value.title).toBe(620);
    expect(state.effectiveWidths.value.authors).toBe(64);

    window.dispatchEvent(new MouseEvent("pointerup"));
    expect(state.resizingColumn.value).toBeNull();
    expect(document.body.classList.contains("is-col-resizing")).toBe(false);
    expect(JSON.parse(window.localStorage.getItem(WIDTHS_KEY) || "{}")).toMatchObject({
      title: 620,
      authors: 64,
    });

    window.dispatchEvent(new MouseEvent("pointermove", { clientX: 500 }));
    expect(state.resizingColumn.value).toBeNull();
    wrapper.unmount();
  });

  it("shrinks a column and expands its right neighbour", () => {
    const { wrapper, state } = mountColumns();
    state.startColumnResize("title", pointerLike({ clientX: 500 }));
    window.dispatchEvent(new MouseEvent("pointermove", { clientX: 300 }));
    expect(state.effectiveWidths.value.title).toBe(180);
    expect(state.effectiveWidths.value.authors).toBe(360);

    window.dispatchEvent(new MouseEvent("pointermove", { clientX: 0 }));
    expect(state.effectiveWidths.value.title).toBe(120);
    expect(state.effectiveWidths.value.authors).toBe(380);

    window.dispatchEvent(new MouseEvent("pointercancel"));
    expect(state.resizingColumn.value).toBeNull();
    wrapper.unmount();
  });

  it("ignores non-primary mouse buttons and only resizes visible columns", () => {
    const { wrapper, state } = mountColumns();
    state.startColumnResize("title", pointerLike({ button: 2 }));
    expect(state.resizingColumn.value).toBeNull();

    state.startColumnResize("doi", pointerLike({ clientX: 100 }));
    expect(state.resizingColumn.value).toBe("doi");
    window.dispatchEvent(new MouseEvent("pointermove", { clientX: 200 }));
    // Last visible width column has no right neighbour to compensate.
    expect(state.effectiveWidths.value.doi).toBeUndefined();
    expect(state.effectiveWidths.value.title).toBe(380);
    window.dispatchEvent(new MouseEvent("pointercancel"));
    wrapper.unmount();
  });

  it("resizes the last visible column without a right neighbour and then adjusts the previous column", () => {
    const { wrapper, state } = mountColumns();
    state.toggleColumn("doi");
    state.startColumnResize("attachments", pointerLike({ clientX: 100 }));
    window.dispatchEvent(new MouseEvent("pointermove", { clientX: 120 }));
    expect(state.effectiveWidths.value.attachments).toBe(76);
    expect(state.effectiveWidths.value.doi).toBe(150);
    window.dispatchEvent(new MouseEvent("pointerup"));
    expect(JSON.parse(window.localStorage.getItem(WIDTHS_KEY) || "{}").attachments).toBe(76);

    state.startColumnResize("doi", pointerLike({ clientX: 100 }));
    window.dispatchEvent(new MouseEvent("pointermove", { clientX: 140 }));
    expect(state.effectiveWidths.value.doi).toBe(190);
    // The right neighbour shrinks by the same delta, clamped at its minimum.
    expect(state.effectiveWidths.value.attachments).toBe(50);
    window.dispatchEvent(new MouseEvent("pointerup"));
    const stored = JSON.parse(window.localStorage.getItem(WIDTHS_KEY) || "{}");
    expect(stored.doi).toBe(190);
    expect(stored.attachments).toBe(50);
    wrapper.unmount();
  });
});

describe("useLibraryColumns lifecycle cleanup", () => {
  it("ends an active resize when unmounted", () => {
    const { wrapper, state } = mountColumns();
    state.startColumnResize("title", pointerLike({ clientX: 100 }));
    window.dispatchEvent(new MouseEvent("pointermove", { clientX: 150 }));
    wrapper.unmount();
    expect(document.body.classList.contains("is-col-resizing")).toBe(false);
    expect(JSON.parse(window.localStorage.getItem(WIDTHS_KEY) || "{}").title).toBe(430);
  });
});
