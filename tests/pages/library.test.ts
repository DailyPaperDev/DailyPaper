import "./setup-mocks";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { enableAutoUnmount } from "@vue/test-utils";
import LibraryPage from "../../src/pages/LibraryPage.vue";
import { translate as t } from "../../src/i18n";
import { useConfirmStore } from "../../src/stores/confirm";
import { useUiStore } from "../../src/stores/ui";
import type { LibraryPageResponse, LibrarySort } from "../../src/types/api";
import {
  libraryCollectionsFixture,
  libraryResponseFixture,
  libraryTagsFixture,
  sampleLibraryPaper,
} from "./fixtures";
import {
  mountPage,
  resetPageTestState,
  settle,
} from "./helpers";
import {
  invocationsOf,
  mockState,
  setInvokeHandler,
  setInvokeHandlers,
} from "./mocks";

enableAutoUnmount(afterEach);

function defaultItems() {
  return [
    sampleLibraryPaper(),
    sampleLibraryPaper({
      id: "lib-paper-2",
      title: "Library Paper Two",
      doi: "10.1000/test.2",
      journal: "Journal of Testing",
      attachments: [],
      userTags: [],
      collectionIds: [],
    }),
  ];
}

function echoLibraryResponse(
  args: Record<string, unknown>,
  overrides: Partial<LibraryPageResponse> = {},
): LibraryPageResponse {
  const page = Number(args.page ?? 1);
  const pageSize = Number(args.pageSize ?? 50);
  return libraryResponseFixture({
    page,
    pageSize,
    total: 25,
    totalPages: 3,
    items: defaultItems(),
    collections: libraryCollectionsFixture(),
    tags: libraryTagsFixture(),
    allCount: 25,
    query: String(args.query ?? ""),
    collectionId: (args.collectionId as string | null) ?? null,
    tagId: (args.tagId as string | null) ?? null,
    sort: (args.sort as LibrarySort) ?? "added",
    ...overrides,
  });
}

function setupLibraryHandlers(
  pageHandler: (args: Record<string, unknown>) => unknown = echoLibraryResponse,
): void {
  setInvokeHandlers({
    library_get_page: pageHandler,
    library_create_collection: (args: Record<string, unknown>) => ({
      ok: true,
      collection: { id: "col-new", name: args.name, paperCount: 0 },
    }),
    library_rename_collection: (args: Record<string, unknown>) => ({
      ok: true,
      collection: { id: args.collectionId, name: args.name, paperCount: 1 },
    }),
    library_set_collection_icon: (args: Record<string, unknown>) => ({
      ok: true,
      collection: { id: args.collectionId, name: "Deep Learning", icon: args.icon, paperCount: 1 },
    }),
    library_delete_collection: () => ({ ok: true }),
    library_rename_tag: (args: Record<string, unknown>) => ({
      ok: true,
      tag: { id: args.tagId, name: args.name, paperCount: 1 },
    }),
    library_delete_tag: () => ({ ok: true }),
    library_set_paper_collections: () => ({ ok: true }),
    library_set_paper_tags: () => ({ ok: true }),
    library_delete_attachment: () => ({ ok: true }),
    library_delete_paper: () => ({ ok: true }),
    library_restore_paper: () => ({ ok: true }),
    library_purge_paper: () => ({ ok: true }),
    library_get_trash: () => ({ ok: true, items: [] }),
    library_refresh_metadata: (args: Record<string, unknown>) => ({
      ok: true,
      paperId: args.paperId,
      updated: true,
    }),
    library_download_pdf: (args: Record<string, unknown>) => ({
      ok: true,
      paperId: args.paperId,
      attachment: {
        id: "att-downloaded",
        kind: "downloaded",
        displayName: "downloaded-paper.pdf",
        sizeBytes: 1024,
        pageCount: 8,
      },
    }),
    library_pdf_sources: (args: Record<string, unknown>) => ({
      ok: true,
      paperId: args.paperId,
      sources: [],
    }),
    library_add_by_doi: () => ({
      ok: true,
      paperId: "doi-1",
      attachment: {
        id: "att-doi",
        kind: "pdf",
        displayName: "doi-paper.pdf",
        sizeBytes: 1024,
        pageCount: 8,
      },
      downloadError: null,
    }),
  });
}

beforeEach(() => {
  resetPageTestState();
  setupLibraryHandlers();
});

describe("LibraryPage", () => {
  it("renders the three-column library structure, sidebar lists, table and hides pagination up to 50 papers", async () => {
    const { wrapper } = await mountPage(LibraryPage, {
      route: { name: "library" },
      settleRounds: 6,
    });

    expect(wrapper.find("#library-view.tab-view.library-view").exists()).toBe(true);
    expect(wrapper.find("#library-view").attributes("aria-label")).toBe(t("library.aria"));
    const layout = wrapper.find(".library-layout");
    expect(layout.exists()).toBe(true);
    expect(layout.classes()).not.toContain("has-details");

    // Sidebar: all papers, collections, tags.
    const sidebar = wrapper.find("aside.library-sidebar");
    expect(sidebar.exists()).toBe(true);
    expect(sidebar.attributes("aria-label")).toBe(t("library.sidebarLabel"));
    expect(sidebar.find(".library-sidebar-title").text()).toBe(t("library.title"));
    expect(sidebar.find(".library-sidebar-total").exists()).toBe(false);
    expect(sidebar.find(".library-all-item").classes()).toContain("is-active");
    expect(sidebar.findAll(".library-sidebar-row:not(.library-tag-row) .library-sidebar-item-label").map((label) => label.text()))
      .toEqual(["Deep Learning", "Methods"]);
    expect(sidebar.findAll(".library-tag-row").map((row) => row.find(".library-sidebar-item-label").text()))
      .toEqual(["reading", "important"]);
    expect(sidebar.findAll(".library-tag-row")).toHaveLength(2);
    expect(sidebar.findAll(".library-sidebar-more-btn")).toHaveLength(0);
    expect(sidebar.find(".library-trash-item .library-sidebar-item-label").text()).toBe(t("library.trash"));
    expect(sidebar.find(".library-trash-item .library-sidebar-item-count").text()).toBe("0");

    // Main column header, actions and toolbar.
    const main = wrapper.find(".library-main");
    expect(main.exists()).toBe(true);
    expect(main.find("#library-title").text()).toBe(t("library.allPapers"));
    expect(main.find(".library-stats").exists()).toBe(false);
    expect(main.find("#library-add-btn").exists()).toBe(true);
    expect(main.find("#library-add-btn").attributes("aria-haspopup")).toBe("menu");
    expect(main.find("#library-add-btn").attributes("aria-expanded")).toBe("false");
    expect(main.find("#library-search-input").exists()).toBe(true);
    expect(main.find(".library-toolbar").exists()).toBe(false);
    expect(main.find(".library-refresh-btn").exists()).toBe(false);
    expect(main.find(".library-columns").exists()).toBe(false);
    expect(main.find(".library-doi-form").exists()).toBe(false);

    // Table structure and default visible columns.
    const table = main.find("#library-list .library-table");
    expect(table.exists()).toBe(true);
    expect(table.classes()).toContain("is-fixed-columns");
    expect(table.attributes("aria-label")).toBe(t("library.aria"));
    expect(table.attributes("style")).toContain("width:");
    const headers = table.findAll("thead th");
    expect(headers.map((header) => header.attributes("data-column"))).toEqual([
      "title",
      "authors",
      "published",
      "added",
      "attachments",
    ]);
    expect(table.findAll("colgroup col").map((col) => col.attributes("class"))).toEqual([
      "library-col-title",
      "library-col-authors",
      "library-col-published",
      "library-col-added",
      "library-col-attachments",
    ]);
    expect(headers[0].find(".library-sort-btn").exists()).toBe(true);
    expect(headers[0].find(".library-col-resizer").attributes("role")).toBe("separator");
    const rows = table.findAll("tbody tr.library-row");
    expect(rows.map((row) => row.attributes("data-paper-id"))).toEqual(["lib-paper-1", "lib-paper-2"]);
    expect(rows[0].find(".library-row-title").text()).toBe("Library Paper One");
    expect(rows[0].find(".library-row-pdf-btn").text()).toContain("1");
    expect(rows[1].find(".library-td-attachments .library-cell-empty").text()).toBe("—");

    expect(main.find("#library-pagination").exists()).toBe(false);
    expect(main.find(".library-details").exists()).toBe(false);
    expect(main.find("#library-empty").exists()).toBe(false);
    expect(invocationsOf("library_get_page").at(-1)?.args).toMatchObject({
      query: "",
      page: 1,
      pageSize: 50,
    });
  });

  it("hydrates search, collection, tag, sort and page from the URL and ignores legacy pageSize", async () => {
    const { wrapper, pinia, router } = await mountPage(LibraryPage, {
      route: {
        name: "library",
        query: {
          q: "protein",
          collection: "col-1",
          tag: "tag-1",
          sort: "title",
          page: "2",
          pageSize: "20",
        },
      },
      settleRounds: 6,
    });

    expect(invocationsOf("library_get_page").at(-1)?.args).toMatchObject({
      query: "protein",
      collectionId: "col-1",
      tagId: "tag-1",
      sort: "title",
      page: 2,
      pageSize: 50,
    });
    expect(useUiStore(pinia).pageSize).toBe(10);
    expect((wrapper.find("#library-search-input").element as HTMLInputElement).value).toBe("protein");
    expect(wrapper.find(".library-sidebar-row:not(.library-tag-row) .library-sidebar-item").classes()).toContain("is-active");
    expect(wrapper.find(".library-tag-row .library-sidebar-item").classes()).toContain("is-active");
    expect(wrapper.find("#library-title").text()).toBe("Deep Learning #reading");
    const chips = wrapper.findAll(".library-active-filters .keyword-filter-chip").map((chip) => chip.text());
    expect(chips).toEqual(["“protein”"]);
    expect(wrapper.find(".library-active-filters .keyword-filter-count").exists()).toBe(false);
    expect(wrapper.find('th.library-th-title').attributes("aria-sort")).toBe("ascending");
    expect(wrapper.find("#library-pagination").exists()).toBe(false);
    expect(router.currentRoute.value.query).toMatchObject({
      q: "protein",
      collection: "col-1",
      tag: "tag-1",
      sort: "title",
      page: "2",
    });
    expect(router.currentRoute.value.query.pageSize).toBeUndefined();

    // Clearing the query chip refreshes the list; collection/tag remain via the title without clear chips.
    const clearButtons = wrapper.findAll(".library-active-filters .keyword-filter-clear");
    expect(clearButtons).toHaveLength(1);
    await clearButtons[0].trigger("click");
    await new Promise((resolve) => window.setTimeout(resolve, 240));
    await settle(6);
    expect(invocationsOf("library_get_page").at(-1)?.args).toMatchObject({
      query: "",
      collectionId: "col-1",
      tagId: "tag-1",
    });
    expect(router.currentRoute.value.query.q).toBeUndefined();
    expect(wrapper.find(".library-active-filters").exists()).toBe(false);
    expect(wrapper.find("#library-title").text()).toBe("Deep Learning #reading");
  });

  it("uses selected collection or tag name as the title without clear chips", async () => {
    const { wrapper } = await mountPage(LibraryPage, {
      route: { name: "library" },
      settleRounds: 6,
    });

    expect(wrapper.find("#library-title").text()).toBe(t("library.allPapers"));
    expect(wrapper.find(".library-active-filters").exists()).toBe(false);

    const collectionItem = wrapper.find(".library-sidebar-row:not(.library-tag-row) .library-sidebar-item");
    await collectionItem.trigger("click");
    await settle(6);
    expect(wrapper.find("#library-title").text()).toBe("Deep Learning");
    expect(wrapper.find(".library-active-filters").exists()).toBe(false);
    expect(wrapper.find(".keyword-filter-clear").exists()).toBe(false);

    await collectionItem.trigger("click");
    await settle(6);
    expect(wrapper.find("#library-title").text()).toBe(t("library.allPapers"));

    const tagItem = wrapper.find(".library-tag-row .library-sidebar-item");
    await tagItem.trigger("click");
    await settle(6);
    expect(wrapper.find("#library-title").text()).toBe(`${t("library.allPapers")} #reading`);
    expect(wrapper.find(".library-active-filters").exists()).toBe(false);
    expect(wrapper.find(".keyword-filter-clear").exists()).toBe(false);

    await collectionItem.trigger("click");
    await settle(6);
    expect(wrapper.find("#library-title").text()).toBe("Deep Learning #reading");

    await tagItem.trigger("click");
    await settle(6);
    expect(wrapper.find("#library-title").text()).toBe("Deep Learning");

    await collectionItem.trigger("click");
    await settle(6);
    expect(wrapper.find("#library-title").text()).toBe(t("library.allPapers"));
  });

  it("updates query, filters and sort from toolbar interactions and syncs the URL", async () => {
    setInvokeHandler("library_get_page", (args: Record<string, unknown>) => (
      echoLibraryResponse(args, { total: 60, allCount: 60, totalPages: 2 })
    ));
    const { wrapper, router } = await mountPage(LibraryPage, {
      route: { name: "library" },
      settleRounds: 6,
    });

    await wrapper.find("#library-search-input").setValue("cancer");
    await new Promise((resolve) => window.setTimeout(resolve, 240));
    await settle(6);
    expect(invocationsOf("library_get_page").at(-1)?.args).toMatchObject({
      query: "cancer",
      page: 1,
    });
    expect(router.currentRoute.value.query.q).toBe("cancer");

    await wrapper.find(".library-sidebar-row:not(.library-tag-row) .library-sidebar-item").trigger("click");
    await settle(6);
    expect(invocationsOf("library_get_page").at(-1)?.args).toMatchObject({
      query: "cancer",
      collectionId: "col-1",
    });
    expect(router.currentRoute.value.query.collection).toBe("col-1");
    expect(wrapper.find(".library-sidebar-row:not(.library-tag-row) .library-sidebar-item").classes()).toContain("is-active");

    await wrapper.find(".library-tag-row .library-sidebar-item").trigger("click");
    await settle(6);
    expect(invocationsOf("library_get_page").at(-1)?.args).toMatchObject({
      collectionId: "col-1",
      tagId: "tag-1",
    });
    expect(router.currentRoute.value.query.tag).toBe("tag-1");
    expect(wrapper.find(".library-tag-row .library-sidebar-item").classes()).toContain("is-active");

    await wrapper.find('th[data-column="title"] .library-sort-btn').trigger("click");
    await settle(6);
    expect(invocationsOf("library_get_page").at(-1)?.args).toMatchObject({ sort: "title" });
    expect(router.currentRoute.value.query.sort).toBe("title");
    expect(wrapper.find('th[data-column="title"]').attributes("aria-sort")).toBe("ascending");

    expect(wrapper.find("#library-pagination").exists()).toBe(true);
    await wrapper.find('#library-pagination [data-action="next-page"]').trigger("click");
    await settle(6);
    expect(invocationsOf("library_get_page").at(-1)?.args).toMatchObject({ page: 2 });
    expect(router.currentRoute.value.query.page).toBe("2");
  });

  it("resizes, collapses and reveals the library sidebar by dragging", async () => {
    const { wrapper } = await mountPage(LibraryPage, {
      route: { name: "library" },
      settleRounds: 6,
    });
    const layout = wrapper.find(".library-layout");
    const layoutEl = layout.element as HTMLElement;
    const resizer = wrapper.find(".library-sidebar-resizer");
    expect(resizer.exists()).toBe(true);
    expect(resizer.attributes("role")).toBe("separator");

    await resizer.trigger("pointerdown", { button: 0, clientX: 214 });
    window.dispatchEvent(new MouseEvent("pointermove", { clientX: 260 }));
    await settle();
    expect(layoutEl.style.getPropertyValue("--library-sidebar-width")).toBe("260px");
    expect(document.documentElement.classList.contains("library-sidebar-resizing")).toBe(true);
    window.dispatchEvent(new MouseEvent("pointerup"));
    await settle();
    expect(document.documentElement.classList.contains("library-sidebar-resizing")).toBe(false);
    expect(window.localStorage.getItem("dailypaper.librarySidebarWidth")).toBe("260");

    // Shrinking below the old 140px minimum keeps following the pointer; the
    // sidebar only fully collapses at the small collapse threshold.
    await resizer.trigger("pointerdown", { button: 0, clientX: 260 });
    window.dispatchEvent(new MouseEvent("pointermove", { clientX: 80 }));
    await settle();
    expect(layout.classes()).not.toContain("is-sidebar-hidden");
    expect(layoutEl.style.getPropertyValue("--library-sidebar-width")).toBe("80px");
    window.dispatchEvent(new MouseEvent("pointermove", { clientX: 20 }));
    await settle();
    expect(layout.classes()).toContain("is-sidebar-hidden");
    expect(wrapper.find(".library-sidebar").attributes("style")).toContain("display: none");
    const reveal = wrapper.find("#library-sidebar-reveal");
    expect(reveal.exists()).toBe(true);
    expect(reveal.attributes("aria-label")).toBe(t("library.sidebarRevealAria"));
    window.dispatchEvent(new MouseEvent("pointerup"));
    await settle();

    // Double-clicking the reveal handle restores the sidebar and saved width.
    await reveal.trigger("dblclick");
    await settle();
    expect(layout.classes()).not.toContain("is-sidebar-hidden");
    expect(wrapper.find("#library-sidebar-reveal").exists()).toBe(false);
    expect(layoutEl.style.getPropertyValue("--library-sidebar-width")).toBe("260px");

    // Collapse again, then drag the reveal handle out: the sidebar grows
    // smoothly with the pointer instead of jumping to the full width at once.
    await resizer.trigger("pointerdown", { button: 0, clientX: 260 });
    window.dispatchEvent(new MouseEvent("pointermove", { clientX: 20 }));
    window.dispatchEvent(new MouseEvent("pointerup"));
    await settle();
    const revealAgain = wrapper.find("#library-sidebar-reveal");
    expect(revealAgain.exists()).toBe(true);
    await revealAgain.trigger("pointerdown", { button: 0, clientX: 0 });
    window.dispatchEvent(new MouseEvent("pointermove", { clientX: 80 }));
    await settle();
    expect(layout.classes()).not.toContain("is-sidebar-hidden");
    expect(layoutEl.style.getPropertyValue("--library-sidebar-width")).toBe("80px");
    window.dispatchEvent(new MouseEvent("pointermove", { clientX: 240 }));
    await settle();
    expect(layoutEl.style.getPropertyValue("--library-sidebar-width")).toBe("240px");
    window.dispatchEvent(new MouseEvent("pointerup"));
    await settle();
    expect(window.localStorage.getItem("dailypaper.librarySidebarWidth")).toBe("240");

    // Double-clicking the resizer resets to the responsive CSS default and clears storage.
    await wrapper.find(".library-sidebar-resizer").trigger("dblclick");
    await settle();
    expect(layoutEl.style.getPropertyValue("--library-sidebar-width")).toBe("");
    expect(window.localStorage.getItem("dailypaper.librarySidebarWidth")).toBeNull();
  });

  it("resizes the details panel by dragging its boundary and persists the width", async () => {
    const { wrapper } = await mountPage(LibraryPage, {
      route: { name: "library" },
      settleRounds: 6,
    });
    const layout = wrapper.find(".library-layout");
    const layoutEl = layout.element as HTMLElement;
    layoutEl.getBoundingClientRect = () => ({
      x: 0,
      y: 0,
      left: 0,
      top: 0,
      right: 1000,
      bottom: 800,
      width: 1000,
      height: 800,
      toJSON: () => ({}),
    }) as DOMRect;

    expect(wrapper.find(".library-details-resizer").exists()).toBe(false);
    await wrapper.find('.library-row[data-paper-id="lib-paper-1"]').trigger("click");
    await settle();

    const resizer = wrapper.find(".library-details-resizer");
    expect(resizer.exists()).toBe(true);
    expect(resizer.attributes("role")).toBe("separator");
    expect(resizer.attributes("aria-orientation")).toBe("vertical");
    expect(resizer.attributes("aria-label")).toBe(t("library.detailsResizeAria"));

    await resizer.trigger("pointerdown", { button: 0, clientX: 664 });
    window.dispatchEvent(new MouseEvent("pointermove", { clientX: 600 }));
    await settle();
    expect(wrapper.find(".library-details").exists()).toBe(true);
    expect(layoutEl.style.getPropertyValue("--library-details-width")).toBe("400px");
    expect(document.documentElement.classList.contains("library-details-resizing")).toBe(true);
    window.dispatchEvent(new MouseEvent("pointerup"));
    await settle();
    expect(document.documentElement.classList.contains("library-details-resizing")).toBe(false);
    expect(window.localStorage.getItem("dailypaper.libraryDetailsWidth")).toBe("400");

    // Width is clamped to the supported range.
    await resizer.trigger("pointerdown", { button: 0, clientX: 664 });
    window.dispatchEvent(new MouseEvent("pointermove", { clientX: 900 }));
    await settle();
    expect(layoutEl.style.getPropertyValue("--library-details-width")).toBe("260px");
    window.dispatchEvent(new MouseEvent("pointermove", { clientX: 0 }));
    await settle();
    expect(layoutEl.style.getPropertyValue("--library-details-width")).toBe("640px");
    window.dispatchEvent(new MouseEvent("pointerup"));
    await settle();
    expect(window.localStorage.getItem("dailypaper.libraryDetailsWidth")).toBe("640");

    // Double-clicking the resizer resets to the responsive CSS default and clears storage.
    await resizer.trigger("dblclick");
    await settle();
    expect(layoutEl.style.getPropertyValue("--library-details-width")).toBe("");
    expect(window.localStorage.getItem("dailypaper.libraryDetailsWidth")).toBeNull();

    await wrapper.find(".library-details-close").trigger("click");
    await settle();
    expect(wrapper.find(".library-details-resizer").exists()).toBe(false);
  });

  it("toggles table columns from the header context menu and resets defaults", async () => {
    const { wrapper } = await mountPage(LibraryPage, {
      route: { name: "library" },
      settleRounds: 6,
    });

    await wrapper.find("#library-list .library-table thead").trigger("contextmenu", {
      clientX: 120,
      clientY: 160,
    });
    await settle();
    const menu = document.body.querySelector<HTMLElement>(".context-menu");
    expect(menu).not.toBeNull();
    expect(menu?.getAttribute("role")).toBe("menu");
    expect(menu?.querySelector(".library-columns-menu-title")?.textContent).toBe(
      t("library.columnsMenuTitle"),
    );
    const options = [...menu!.querySelectorAll<HTMLButtonElement>(".library-header-column-item")];
    expect(options).toHaveLength(8);
    expect(options.map((option) => option.getAttribute("aria-checked"))).toEqual([
      "true",
      "false",
      "true",
      "true",
      "false",
      "false",
      "true",
      "false",
    ]);

    options[1].click();
    await settle();
    expect(wrapper.find('th[data-column="journal"]').exists()).toBe(true);
    expect(document.body.querySelector(".context-menu")).not.toBeNull();
    expect(
      document.body.querySelectorAll<HTMLButtonElement>(".library-header-column-item")[1]
        .getAttribute("aria-checked"),
    ).toBe("true");
    expect(window.localStorage.getItem("dailypaper.library.columns.v1")).toContain("journal");

    const resetButton = [...document.body.querySelectorAll<HTMLButtonElement>(".context-menu .library-row-menu-item")]
      .find((button) => button.textContent?.includes(t("library.columnsReset")));
    expect(resetButton).toBeDefined();
    resetButton!.click();
    await settle();
    expect(wrapper.find('th[data-column="journal"]').exists()).toBe(false);
    expect(window.localStorage.getItem("dailypaper.library.columns.v1")).toContain("authors");

    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    await settle();
    expect(document.body.querySelector(".context-menu")).toBeNull();
  });

  it("opens the details panel on row selection and opens attachments in the PDF viewer", async () => {
    const { wrapper, pinia } = await mountPage(LibraryPage, {
      route: { name: "library" },
      settleRounds: 6,
    });
    const ui = useUiStore(pinia);

    const row = wrapper.find('.library-row[data-paper-id="lib-paper-1"]');
    await row.trigger("click");
    await settle();

    expect(wrapper.find(".library-layout").classes()).toContain("has-details");
    const details = wrapper.find("aside.library-details");
    expect(details.exists()).toBe(true);
    expect(details.attributes("aria-label")).toBe(t("library.detailsAria"));
    expect(details.find(".library-details-heading").text()).toBe(t("library.details"));
    expect(details.find(".library-details-title").text()).toBe("Library Paper One");
    expect(details.text()).toContain("Alice Example");
    expect(details.find(".library-details-close").exists()).toBe(true);

    await wrapper.find('.library-row[data-paper-id="lib-paper-1"] .library-row-pdf-btn').trigger("click");
    await settle();
    expect(ui.pdfViewerId).toBe("lib-paper-1");
    expect(ui.pdfViewerVisible).toBe(true);
    expect(ui.pdfAttachmentFor("lib-paper-1")).toBe("att-1");

    await details.find(".library-details-close").trigger("click");
    await settle();
    expect(wrapper.find(".library-layout").classes()).not.toContain("has-details");
    expect(wrapper.find(".library-details").exists()).toBe(false);
  });

  it("opens the row context menu to add collections and tags", async () => {
    const { wrapper } = await mountPage(LibraryPage, {
      route: { name: "library" },
      settleRounds: 6,
    });

    await wrapper.find('.library-row[data-paper-id="lib-paper-1"]').trigger("contextmenu", {
      clientX: 40,
      clientY: 60,
    });
    await settle();

    const menu = document.body.querySelector<HTMLElement>(".context-menu[role='menu']");
    expect(menu).not.toBeNull();
    expect(menu?.getAttribute("aria-label")).toBe(t("library.contextMenuAria"));
    expect(menu?.textContent).toContain(t("library.contextOpenPdf"));
    expect(menu?.textContent).toContain(t("library.contextAddToCollection"));
    expect(menu?.textContent).toContain("Methods");

    const collectionButton = [...(menu?.querySelectorAll<HTMLButtonElement>(".library-row-menu-item") ?? [])]
      .find((button) => button.textContent?.includes("Methods"));
    collectionButton?.click();
    await settle(6);

    expect(invocationsOf("library_set_paper_collections").at(-1)?.args).toMatchObject({
      paperId: "lib-paper-1",
      collectionIds: ["col-1", "col-2"],
    });
    expect(document.body.querySelector(".context-menu")).toBeNull();

    await wrapper.find('.library-row[data-paper-id="lib-paper-1"]').trigger("contextmenu", {
      clientX: 40,
      clientY: 60,
    });
    await settle();
    const addTagsButton = [...document.querySelectorAll<HTMLButtonElement>(".library-row-menu-item")]
      .find((button) => button.textContent?.includes(t("library.contextAddTags")));
    addTagsButton?.click();
    await settle();
    const tagInput = document.body.querySelector<HTMLInputElement>("#library-row-menu-tag-input");
    expect(tagInput).not.toBeNull();
    tagInput!.value = "newtag, second";
    tagInput!.dispatchEvent(new Event("input", { bubbles: true }));
    await settle();
    const tagForm = document.body.querySelector<HTMLFormElement>(".library-row-menu-tag-form");
    tagForm?.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
    await settle(6);

    expect(invocationsOf("library_set_paper_tags").at(-1)?.args).toMatchObject({
      paperId: "lib-paper-1",
      tags: ["reading", "newtag", "second"],
    });
  });

  it("shows existing tags in the row tag picker and adds a selected suggestion", async () => {
    const { wrapper } = await mountPage(LibraryPage, {
      route: { name: "library" },
      settleRounds: 6,
    });

    await wrapper.find('.library-row[data-paper-id="lib-paper-2"]').trigger("contextmenu", {
      clientX: 40,
      clientY: 60,
    });
    await settle();
    const addTagsButton = [...document.querySelectorAll<HTMLButtonElement>(".library-row-menu-item")]
      .find((button) => button.textContent?.includes(t("library.contextAddTags")));
    addTagsButton?.click();
    await settle();

    const suggestions = [...document.querySelectorAll<HTMLButtonElement>(".library-tag-suggestion")];
    expect(suggestions.map((button) => button.textContent?.trim())).toEqual(["#reading", "#important"]);
    suggestions[1]?.click();
    await settle(6);

    expect(invocationsOf("library_set_paper_tags").at(-1)?.args).toMatchObject({
      paperId: "lib-paper-2",
      tags: ["important"],
    });
    expect(document.body.querySelector(".context-menu")).toBeNull();
  });

  it("changes a collection icon from the sidebar context menu picker", async () => {
    const { wrapper, pinia } = await mountPage(LibraryPage, {
      route: { name: "library" },
      settleRounds: 6,
    });
    const row = wrapper.find(".library-sidebar-row:not(.library-tag-row)");
    expect(row.find(".library-sidebar-item .icon-svg").attributes("style")).toContain("color:");

    await row.find(".library-sidebar-item").trigger("contextmenu", {
      clientX: 80,
      clientY: 120,
    });
    await settle();
    const menu = document.body.querySelector<HTMLElement>(".context-menu[role='menu']");
    expect(menu).not.toBeNull();
    const iconButton = menu?.querySelector<HTMLButtonElement>(".library-sidebar-menu-icon");
    expect(iconButton?.textContent).toContain(t("library.collectionIcon"));
    iconButton!.click();
    await settle();

    const dialog = document.body.querySelector<HTMLElement>(".collection-icon-dialog");
    expect(dialog).not.toBeNull();
    expect(dialog?.querySelector("h2")?.textContent).toBe(t("library.collectionIconTitle"));
    expect(dialog?.querySelector(".collection-icon-hint")).toBeNull();
    const options = [...(dialog?.querySelectorAll<HTMLButtonElement>(".collection-icon-option") ?? [])];
    expect(options).toHaveLength(20);
    const atom = options.find((option) => option.getAttribute("aria-label") === t("library.iconAtom"));
    expect(atom).not.toBeNull();
    atom!.click();
    await settle(6);

    expect(invocationsOf("library_set_collection_icon").at(-1)?.args).toMatchObject({
      collectionId: "col-1",
      icon: "atom",
    });
    expect(document.body.querySelector(".collection-icon-dialog")).toBeNull();
    expect(useUiStore(pinia).toast).toMatchObject({
      message: t("library.collectionIconUpdated"),
      isError: false,
    });
  });

  it("creates and renames collections, and deletes tags through confirmations", async () => {
    const { wrapper, pinia } = await mountPage(LibraryPage, {
      route: { name: "library" },
      settleRounds: 6,
    });
    const confirm = useConfirmStore(pinia);

    const newCollectionButton = wrapper.find(
      `.library-sidebar-section-head button[aria-label="${t("library.newCollection")}"]`,
    );
    expect(newCollectionButton.exists()).toBe(true);
    await newCollectionButton.trigger("click");
    const newForm = wrapper.find(".library-new-collection-form");
    expect(newForm.exists()).toBe(true);
    await newForm.find(".library-new-collection-input").setValue("New Collection");
    await newForm.trigger("submit");
    await settle(6);
    expect(invocationsOf("library_create_collection").at(-1)?.args).toMatchObject({ name: "New Collection" });
    expect(wrapper.find(".library-new-collection-form").exists()).toBe(false);

    await wrapper.find(".library-sidebar-row:not(.library-tag-row) .library-sidebar-item").trigger("contextmenu", {
      clientX: 80,
      clientY: 120,
    });
    await settle();
    const collectionMenu = document.body.querySelector<HTMLElement>(".context-menu[role='menu']");
    expect(collectionMenu).not.toBeNull();
    expect(collectionMenu?.getAttribute("aria-label")).toBe(t("library.collectionActions"));
    expect(collectionMenu?.querySelector(".library-sidebar-menu-create")).toBeNull();
    expect(collectionMenu?.querySelector(".library-sidebar-menu-rename")).not.toBeNull();
    expect(collectionMenu?.querySelector(".library-sidebar-menu-delete")).not.toBeNull();
    collectionMenu?.querySelector<HTMLButtonElement>(".library-sidebar-menu-rename")?.click();
    await settle();
    const renameForm = wrapper.find(".library-rename-collection-form");
    expect(renameForm.exists()).toBe(true);
    await renameForm.find(".library-edit-collection-input").setValue("Renamed Collection");
    await renameForm.trigger("submit");
    await settle(6);
    expect(invocationsOf("library_rename_collection").at(-1)?.args).toMatchObject({
      collectionId: "col-1",
      name: "Renamed Collection",
    });

    await wrapper.find(".library-tag-row .library-sidebar-item").trigger("contextmenu", {
      clientX: 80,
      clientY: 160,
    });
    await settle();
    const tagMenu = document.body.querySelector<HTMLElement>(".context-menu[role='menu']");
    expect(tagMenu).not.toBeNull();
    expect(tagMenu?.getAttribute("aria-label")).toBe(t("library.tagActions"));
    tagMenu?.querySelector<HTMLButtonElement>(".library-sidebar-menu-delete")?.click();
    await settle();
    expect(confirm.current?.message).toBe(t("library.confirmDeleteTag", { name: "reading" }));
    expect(confirm.current?.danger).toBe(true);
    confirm.accept();
    await settle(6);
    expect(invocationsOf("library_delete_tag").at(-1)?.args).toMatchObject({ tagId: "tag-1" });
  });

  it("shows pagination only when the library list contains more than 50 papers", async () => {
    setupLibraryHandlers((args) => echoLibraryResponse(args, {
      total: 50,
      allCount: 50,
      totalPages: 1,
    }));
    const { wrapper: atLimit } = await mountPage(LibraryPage, {
      route: { name: "library" },
      settleRounds: 6,
    });
    expect(atLimit.find("#library-pagination").exists()).toBe(false);

    setupLibraryHandlers((args) => echoLibraryResponse(args, {
      total: 51,
      allCount: 51,
      totalPages: 2,
    }));
    const { wrapper: overLimit } = await mountPage(LibraryPage, {
      route: { name: "library" },
      settleRounds: 6,
    });
    const pagination = overLimit.find("#library-pagination");
    expect(pagination.exists()).toBe(true);
    expect(pagination.find("#library-page-size").exists()).toBe(false);
    expect(pagination.find(".pagination-info").text()).toBe(
      t("pager.info", { page: 1, totalPages: 2, total: 51 }),
    );
    expect(invocationsOf("library_get_page").at(-1)?.args).toMatchObject({ pageSize: 50 });
  });

  it("adds a paper by DOI from the add menu with loading feedback", async () => {
    let resolveDoi: ((value: Record<string, unknown>) => void) | undefined;
    setInvokeHandler("library_add_by_doi", () => new Promise((resolve) => {
      resolveDoi = resolve;
    }));
    const { wrapper, pinia } = await mountPage(LibraryPage, {
      route: { name: "library" },
      settleRounds: 6,
    });

    await wrapper.find("#library-add-btn").trigger("click");
    await settle();
    expect(wrapper.find("#library-add-btn").attributes("aria-expanded")).toBe("true");
    expect(wrapper.find("#library-add-pdf-option").exists()).toBe(true);
    expect(wrapper.find("#library-add-doi-option").exists()).toBe(true);

    await wrapper.find("#library-add-doi-option").trigger("click");
    await settle();
    const input = wrapper.find("#library-doi-input");
    const submit = wrapper.find(".library-doi-submit");
    expect(input.exists()).toBe(true);
    expect(submit.attributes("disabled")).toBeDefined();
    await input.setValue("10.1000/abc");
    expect(submit.attributes("disabled")).toBeUndefined();

    await wrapper.find(".library-doi-form").trigger("submit");
    await settle();
    expect(wrapper.find(".library-doi-status").text()).toBe(t("library.doiAdding"));
    expect(wrapper.find(".library-doi-submit .icon-svg").classes()).toContain("is-spinning");
    expect(wrapper.find("#library-doi-input").attributes("disabled")).toBeDefined();

    resolveDoi!({
      ok: true,
      paperId: "doi-1",
      attachment: {
        id: "att-doi",
        kind: "pdf",
        displayName: "doi-paper.pdf",
        sizeBytes: 1024,
        pageCount: 8,
      },
      downloadError: null,
    });
    await settle(8);

    expect(invocationsOf("library_add_by_doi").at(-1)?.args).toMatchObject({
      doi: "10.1000/abc",
      autoDownloadPdf: true,
    });
    expect(wrapper.find(".library-add-popover").exists()).toBe(false);
    expect(wrapper.find("#library-add-btn").attributes("aria-expanded")).toBe("false");
    expect(useUiStore(pinia).toast).toMatchObject({
      message: t("library.doiAddedDownloaded"),
      visible: true,
      isError: false,
    });
  });

  it("opens the duplicate dialog during PDF import and commits the chosen decision", async () => {
    mockState.dialogResults.push("/tmp/incoming.pdf");
    setInvokeHandler("library_import_pdf", (args: Record<string, unknown>) => {
      if (args.decision) {
        return {
          ok: true,
          paperId: "lib-paper-1",
          metadataMatched: true,
          attachment: null,
          needsConfirmation: false,
          metadata: null,
          duplicateCandidates: [],
        };
      }
      return {
        ok: true,
        paperId: "",
        metadataMatched: false,
        attachment: null,
        needsConfirmation: true,
        metadata: {
          doi: "10.1000/test.1",
          title: "Incoming Paper",
          authors: ["Incoming Author"],
          journal: "Journal of Testing",
          published: "2026-01-01",
          keywords: [],
        },
        duplicateCandidates: [{
          paper: sampleLibraryPaper({ id: "lib-paper-1", title: "Library Paper One" }),
          matchReasons: ["doi"],
        }],
      };
    });

    const { wrapper, pinia } = await mountPage(LibraryPage, {
      route: { name: "library" },
      settleRounds: 6,
    });

    await wrapper.find("#library-add-btn").trigger("click");
    await settle();
    await wrapper.find("#library-add-pdf-option").trigger("click");
    await settle(8);

    expect(mockState.dialogCalls.at(-1)).toMatchObject({ directory: false, multiple: false });
    const dialog = document.body.querySelector(".duplicate-dialog");
    expect(dialog).not.toBeNull();
    expect(dialog?.textContent).toContain(t("library.duplicateTitle"));
    expect(dialog?.textContent).toContain("Incoming Paper");
    expect(dialog?.textContent).toContain("Library Paper One");
    expect(dialog?.querySelector(".duplicate-match-badge")?.textContent).toBe(t("library.duplicateMatchDoi"));
    expect(dialog?.querySelector(".duplicate-jump-btn")).not.toBeNull();

    const confirmButton = dialog?.querySelector<HTMLButtonElement>(".duplicate-confirm-btn");
    expect(confirmButton?.disabled).toBe(false);
    confirmButton?.click();
    await settle(8);

    const calls = invocationsOf("library_import_pdf");
    expect(calls).toHaveLength(2);
    expect(calls[0].args).toMatchObject({
      filePath: "/tmp/incoming.pdf",
      paperId: null,
      decision: null,
    });
    expect(calls[1].args).toMatchObject({
      filePath: "/tmp/incoming.pdf",
      decision: {
        action: "replaceAttachment",
        paperId: "lib-paper-1",
        attachmentId: "att-1",
      },
    });
    expect(document.body.querySelector(".duplicate-dialog")).toBeNull();
    expect(useUiStore(pinia).toast.message).toBe(t("library.pdfReplacedExisting"));
  });

  it("shows the drag overlay for dragged PDFs and clears it on leave", async () => {
    const { wrapper } = await mountPage(LibraryPage, {
      route: { name: "library" },
      settleRounds: 6,
    });
    expect(mockState.dragDropHandlers.length).toBeGreaterThan(0);
    const handler = mockState.dragDropHandlers.at(-1)!;

    handler({ payload: { type: "enter", paths: ["/tmp/dropped.pdf"] } });
    await settle();
    expect(wrapper.find(".library-drop-overlay").exists()).toBe(true);
    expect(wrapper.find(".library-drop-card strong").text()).toBe(t("library.dropTitle"));

    handler({ payload: { type: "leave", paths: [] } });
    await settle();
    expect(wrapper.find(".library-drop-overlay").exists()).toBe(false);
  });

  it("renders empty library, filtered empty and error states", async () => {
    setupLibraryHandlers((args) => echoLibraryResponse(args, {
      items: [],
      collections: [],
      tags: [],
      allCount: 0,
      total: 0,
      totalPages: 1,
    }));
    const emptyMount = await mountPage(LibraryPage, {
      route: { name: "library" },
      settleRounds: 6,
    });
    const empty = emptyMount.wrapper.find("#library-empty.library-empty");
    expect(empty.exists()).toBe(true);
    expect(empty.find(".empty-title").text()).toBe(t("library.emptyTitle"));
    expect(empty.find(".empty-hint").text()).toBe(t("library.emptyHint"));
    expect(emptyMount.wrapper.find(".library-sidebar-empty").exists()).toBe(true);
    expect(emptyMount.wrapper.findAll(".library-sidebar-empty")).toHaveLength(2);
    expect(emptyMount.wrapper.find(".library-table").exists()).toBe(false);
    emptyMount.wrapper.unmount();

    resetPageTestState();
    setupLibraryHandlers((args) => {
      if (!args.query) {
        return echoLibraryResponse(args, { items: defaultItems(), total: 25, totalPages: 3 });
      }
      return echoLibraryResponse(args, {
        items: [],
        allCount: 5,
        total: 0,
        totalPages: 1,
        query: String(args.query ?? ""),
      });
    });
    const filteredMount = await mountPage(LibraryPage, {
      route: { name: "library", query: { q: "missing" } },
      settleRounds: 6,
    });
    const filteredEmpty = filteredMount.wrapper.find("#library-empty.library-empty");
    expect(filteredEmpty.exists()).toBe(true);
    expect(filteredEmpty.find(".empty-title").text()).toBe(t("library.emptyFiltered"));
    const resetButton = filteredEmpty.find(".text-btn");
    expect(resetButton.text()).toBe(t("library.resetFilters"));
    await resetButton.trigger("click");
    await settle(6);
    expect(invocationsOf("library_get_page").at(-1)?.args).toMatchObject({ query: "" });
    expect(filteredMount.wrapper.find("#library-list .paper-entry, #library-list tbody tr").exists()).toBe(true);
    filteredMount.wrapper.unmount();

    resetPageTestState();
    setInvokeHandler("library_get_page", () => {
      throw new Error("library offline");
    });
    const errorMount = await mountPage(LibraryPage, {
      route: { name: "library" },
      settleRounds: 6,
    });
    const alert = errorMount.wrapper.find('.settings-status.settings-error[role="alert"]');
    expect(alert.exists()).toBe(true);
    expect(alert.text()).toContain("library offline");
    expect(errorMount.wrapper.find("#library-empty").exists()).toBe(false);
  });

  it("opens details only on left click and collapses details when clicking blank space", async () => {
    const { wrapper } = await mountPage(LibraryPage, {
      route: { name: "library" },
      settleRounds: 6,
      attachTo: document.body,
    });
    const row = wrapper.find('.library-row[data-paper-id="lib-paper-1"]');

    await row.trigger("contextmenu", { clientX: 20, clientY: 30 });
    await settle();
    expect(wrapper.find(".library-details").exists()).toBe(false);
    document.body.querySelector<HTMLElement>(".context-menu")?.dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
    await settle();

    await row.trigger("click", { button: 1 });
    await settle();
    expect(wrapper.find(".library-details").exists()).toBe(false);

    await row.trigger("click", { button: 0 });
    await settle();
    expect(wrapper.find(".library-details").exists()).toBe(true);

    // Clicking inside details keeps it open.
    await wrapper.find(".library-details-title").trigger("pointerdown", { button: 0 });
    await settle();
    expect(wrapper.find(".library-details").exists()).toBe(true);

    // Clicking blank area in the main pane collapses details.
    await wrapper.find(".library-main-head").trigger("pointerdown", { button: 0 });
    await settle();
    expect(wrapper.find(".library-details").exists()).toBe(false);
  });

  it("renames a tag from its right-click context menu", async () => {
    const { wrapper } = await mountPage(LibraryPage, {
      route: { name: "library" },
      settleRounds: 6,
    });

    const tagRow = wrapper.find(".library-tag-row");
    await tagRow.find(".library-sidebar-item").trigger("contextmenu", {
      clientX: 60,
      clientY: 140,
    });
    await settle();
    const menu = document.body.querySelector<HTMLElement>(".context-menu[role='menu']");
    expect(menu).not.toBeNull();
    menu?.querySelector<HTMLButtonElement>(".library-sidebar-menu-rename")?.click();
    await settle();

    const renameForm = tagRow.find(".library-rename-tag-form");
    expect(renameForm.exists()).toBe(true);
    await renameForm.find(".library-edit-tag-input").setValue("renamed");
    await renameForm.trigger("submit");
    await settle(6);
    expect(invocationsOf("library_rename_tag").at(-1)?.args).toMatchObject({
      tagId: "tag-1",
      name: "renamed",
    });
  });

  it("updates metadata from the row context menu", async () => {
    const { wrapper, pinia } = await mountPage(LibraryPage, {
      route: { name: "library" },
      settleRounds: 6,
    });

    await wrapper.find('.library-row[data-paper-id="lib-paper-1"]').trigger("contextmenu", {
      clientX: 40,
      clientY: 60,
    });
    await settle();
    const refreshButton = [...document.querySelectorAll<HTMLButtonElement>(".library-row-menu-item")]
      .find((button) => button.textContent?.includes(t("library.contextRefreshMetadata")));
    expect(refreshButton).toBeDefined();
    refreshButton!.click();
    await settle(8);

    expect(invocationsOf("library_refresh_metadata").at(-1)?.args).toMatchObject({
      paperId: "lib-paper-1",
    });
    expect(useUiStore(pinia).toast).toMatchObject({
      message: t("library.metadataUpdated"),
      isError: false,
    });
  });

  it("shows the PDF download action only for rows without attachments", async () => {
    const { wrapper } = await mountPage(LibraryPage, {
      route: { name: "library" },
      settleRounds: 6,
    });

    await wrapper.find('.library-row[data-paper-id="lib-paper-1"]').trigger("contextmenu", {
      clientX: 40,
      clientY: 60,
    });
    await settle();
    let labels = [...document.querySelectorAll<HTMLButtonElement>(".library-row-menu-item")]
      .map((button) => button.textContent?.trim());
    expect(labels).toContain(t("library.contextOpenPdf"));
    expect(labels).not.toContain(t("library.contextDownloadPdf"));

    await wrapper.find('.library-row[data-paper-id="lib-paper-2"]').trigger("contextmenu", {
      clientX: 40,
      clientY: 60,
    });
    await settle();
    labels = [...document.querySelectorAll<HTMLButtonElement>(".library-row-menu-item")]
      .map((button) => button.textContent?.trim());
    expect(labels).not.toContain(t("library.contextOpenPdf"));
    expect(labels).toContain(t("library.contextDownloadPdf"));
  });

  it("downloads a missing PDF from the row context menu", async () => {
    const { wrapper, pinia } = await mountPage(LibraryPage, {
      route: { name: "library" },
      settleRounds: 6,
    });

    await wrapper.find('.library-row[data-paper-id="lib-paper-2"]').trigger("contextmenu", {
      clientX: 40,
      clientY: 60,
    });
    await settle();
    const downloadButton = [...document.querySelectorAll<HTMLButtonElement>(".library-row-menu-item")]
      .find((button) => button.textContent?.includes(t("library.contextDownloadPdf")));
    expect(downloadButton).toBeDefined();
    downloadButton!.click();
    await settle(8);

    expect(invocationsOf("library_download_pdf").at(-1)?.args).toMatchObject({
      paperId: "lib-paper-2",
      sourceUrl: null,
    });
    expect(useUiStore(pinia).toast).toMatchObject({
      message: t("library.pdfDownloaded"),
      isError: false,
    });
  });

  it("reports a missing-PDF download failure from the row context menu", async () => {
    setInvokeHandler("library_download_pdf", () => Promise.reject(new Error("no OA PDF")));
    const { wrapper, pinia } = await mountPage(LibraryPage, {
      route: { name: "library" },
      settleRounds: 6,
    });

    await wrapper.find('.library-row[data-paper-id="lib-paper-2"]').trigger("contextmenu", {
      clientX: 40,
      clientY: 60,
    });
    await settle();
    const downloadButton = [...document.querySelectorAll<HTMLButtonElement>(".library-row-menu-item")]
      .find((button) => button.textContent?.includes(t("library.contextDownloadPdf")));
    expect(downloadButton).toBeDefined();
    downloadButton!.click();
    await settle(8);

    expect(useUiStore(pinia).toast).toMatchObject({
      message: t("library.pdfDownloadFailed", { error: "no OA PDF" }),
      isError: true,
    });
  });

  it("lists PDF sources in details and downloads the selected source", async () => {
    const preprintUrl = "https://www.biorxiv.org/content/10.1101/2026.01.01.1.full.pdf";
    setInvokeHandler("library_pdf_sources", (args: Record<string, unknown>) => ({
      ok: true,
      paperId: args.paperId,
      sources: [
        {
          url: "https://www.nature.com/articles/s41586-026-0001-1.pdf",
          label: "Nature",
          kind: "publisher",
          isPreprint: false,
          version: "publishedVersion",
        },
        {
          url: preprintUrl,
          label: "bioRxiv",
          kind: "preprint",
          isPreprint: true,
          version: "submittedVersion",
        },
      ],
    }));
    const { wrapper, pinia } = await mountPage(LibraryPage, {
      route: { name: "library" },
      settleRounds: 6,
    });

    await wrapper.find('.library-row[data-paper-id="lib-paper-2"]').trigger("click");
    await settle(6);

    expect(invocationsOf("library_pdf_sources").at(-1)?.args).toMatchObject({
      paperId: "lib-paper-2",
    });
    const details = wrapper.find("aside.library-details");
    expect(details.find(".library-pdf-sources").exists()).toBe(false);
    await details.find(".library-details-info-btn").trigger("click");
    await settle();

    const items = details.findAll(".library-pdf-source-item");
    expect(items).toHaveLength(2);
    expect(items[0].classes()).toContain("is-selected");
    expect(items[0].text()).toContain("Nature");
    expect(items[1].text()).toContain("bioRxiv");

    await details.findAll<HTMLInputElement>(".library-pdf-source-radio")[1].setValue(true);
    await settle();
    await details.find(".library-pdf-source-download").trigger("click");
    await settle(8);

    expect(invocationsOf("library_download_pdf").at(-1)?.args).toMatchObject({
      paperId: "lib-paper-2",
      sourceUrl: preprintUrl,
    });
    expect(useUiStore(pinia).toast).toMatchObject({
      message: t("library.pdfDownloaded"),
      isError: false,
    });
  });

  it("moves deleted rows to trash and restores them quickly", async () => {
    let trashItems: Array<ReturnType<typeof sampleLibraryPaper> & { deletedAt: string }> = [];
    setInvokeHandlers({
      library_get_trash: () => ({ ok: true, items: trashItems }),
      library_delete_paper: (args: Record<string, unknown>) => {
        const source = defaultItems().find((item) => item.id === args.paperId);
        if (source) trashItems = [{ ...source, deletedAt: "2026-06-02T10:00:00Z" }];
        return { ok: true };
      },
      library_restore_paper: (args: Record<string, unknown>) => {
        trashItems = trashItems.filter((item) => item.id !== args.paperId);
        return { ok: true };
      },
      library_get_page: (args: Record<string, unknown>) => {
        const active = trashItems.some((item) => item.id === "lib-paper-1")
          ? defaultItems().filter((item) => item.id !== "lib-paper-1")
          : defaultItems();
        return echoLibraryResponse(args, { items: active });
      },
    });
    const { wrapper, pinia } = await mountPage(LibraryPage, {
      route: { name: "library" },
      settleRounds: 6,
    });

    await wrapper.find('.library-row[data-paper-id="lib-paper-1"]').trigger("contextmenu", {
      clientX: 40,
      clientY: 60,
    });
    await settle();
    const deleteButton = [...document.querySelectorAll<HTMLButtonElement>(".library-row-menu-item")]
      .find((button) => button.textContent?.includes(t("library.contextDeletePaper")));
    expect(deleteButton).toBeDefined();
    deleteButton!.click();
    await settle();
    const confirm = useConfirmStore(pinia);
    expect(confirm.current?.message).toBe(t("library.confirmDeletePaper", { title: "Library Paper One" }));
    expect(confirm.current?.danger).toBe(true);
    confirm.accept();
    await settle(8);

    expect(invocationsOf("library_delete_paper").at(-1)?.args).toMatchObject({ paperId: "lib-paper-1" });
    expect(useUiStore(pinia).toast).toMatchObject({ message: t("library.paperDeleted"), isError: false });
    expect(wrapper.find('.library-row[data-paper-id="lib-paper-1"]').exists()).toBe(false);
    expect(wrapper.find(".library-trash-item .library-sidebar-item-count").text()).toBe("1");

    await wrapper.find(".library-trash-item").trigger("click");
    await settle(8);
    expect(wrapper.find("#library-trash").exists()).toBe(true);
    expect(wrapper.find("#library-title").text()).toBe(t("library.trash"));
    const trashRow = wrapper.find('.library-trash-row[data-paper-id="lib-paper-1"]');
    expect(trashRow.exists()).toBe(true);
    expect(trashRow.find(".library-trash-title").text()).toBe("Library Paper One");
    expect(trashRow.find(".library-trash-meta").text()).toContain(t("library.deletedAt"));
    expect(trashRow.find(".library-trash-meta").text()).toContain("2026-06-02");

    await trashRow.find(".library-trash-restore").trigger("click");
    await settle(8);
    expect(invocationsOf("library_restore_paper").at(-1)?.args).toMatchObject({ paperId: "lib-paper-1" });
    expect(useUiStore(pinia).toast).toMatchObject({ message: t("library.paperRestored"), isError: false });
    expect(wrapper.find("#library-trash-empty").exists()).toBe(true);

    await wrapper.find(".library-all-item").trigger("click");
    await settle(8);
    expect(wrapper.find("#library-trash").exists()).toBe(false);
    expect(wrapper.find('.library-row[data-paper-id="lib-paper-1"]').exists()).toBe(true);
  });

  it("permanently deletes a trashed record after confirmation", async () => {
    let trashItems: Array<ReturnType<typeof sampleLibraryPaper> & { deletedAt: string }> = [
      { ...sampleLibraryPaper({ id: "lib-paper-1" }), deletedAt: "2026-06-02T10:00:00Z" },
    ];
    setInvokeHandlers({
      library_get_trash: () => ({ ok: true, items: trashItems }),
      library_purge_paper: (args: Record<string, unknown>) => {
        trashItems = trashItems.filter((item) => item.id !== args.paperId);
        return { ok: true };
      },
    });
    const { wrapper, pinia } = await mountPage(LibraryPage, {
      route: { name: "library" },
      settleRounds: 6,
    });

    await wrapper.find(".library-trash-item").trigger("click");
    await settle(8);
    const trashRow = wrapper.find('.library-trash-row[data-paper-id="lib-paper-1"]');
    expect(trashRow.exists()).toBe(true);
    const purgeButton = trashRow.find(".library-trash-purge");
    expect(purgeButton.text()).toBe(t("library.purgePaper"));
    await purgeButton.trigger("click");
    await settle();

    const confirm = useConfirmStore(pinia);
    expect(confirm.current?.message).toBe(
      t("library.confirmPurgePaper", { title: "Library Paper One" }),
    );
    expect(confirm.current?.danger).toBe(true);
    confirm.accept();
    await settle(8);

    expect(invocationsOf("library_purge_paper").at(-1)?.args).toMatchObject({
      paperId: "lib-paper-1",
    });
    expect(useUiStore(pinia).toast).toMatchObject({
      message: t("library.paperPurged"),
      isError: false,
    });
    expect(wrapper.find("#library-trash-empty").exists()).toBe(true);
    expect(wrapper.find(".library-trash-item .library-sidebar-item-count").text()).toBe("0");
  });
});
