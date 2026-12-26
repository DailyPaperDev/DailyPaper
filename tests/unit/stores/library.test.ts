import { flushPromises } from "@vue/test-utils";
import { createPinia, setActivePinia } from "pinia";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const hoisted = vi.hoisted(() => ({
  addByDoi: null as any,
  createCollection: null as any,
  deleteAttachment: null as any,
  deleteCollection: null as any,
  deletePaper: null as any,
  deleteTag: null as any,
  downloadPdf: null as any,
  fetchPage: null as any,
  getPdfSources: null as any,
  getTrash: null as any,
  importPdf: null as any,
  refreshMetadata: null as any,
  purgePaper: null as any,
  renameCollection: null as any,
  renameTag: null as any,
  setCollectionIcon: null as any,
  restorePaper: null as any,
  sendPaper: null as any,
  setCollections: null as any,
  setTags: null as any,
}));

vi.mock("../../../src/services/library", () => ({
  addLibraryByDoiApi: (...args: unknown[]) => hoisted.addByDoi(...args),
  createLibraryCollectionApi: (...args: unknown[]) => hoisted.createCollection(...args),
  deleteLibraryAttachmentApi: (...args: unknown[]) => hoisted.deleteAttachment(...args),
  deleteLibraryCollectionApi: (...args: unknown[]) => hoisted.deleteCollection(...args),
  deleteLibraryPaperApi: (...args: unknown[]) => hoisted.deletePaper(...args),
  deleteLibraryTagApi: (...args: unknown[]) => hoisted.deleteTag(...args),
  downloadLibraryPdfApi: (...args: unknown[]) => hoisted.downloadPdf(...args),
  fetchLibraryPageApi: (...args: unknown[]) => hoisted.fetchPage(...args),
  getLibraryPdfSourcesApi: (...args: unknown[]) => hoisted.getPdfSources(...args),
  getLibraryTrashApi: (...args: unknown[]) => hoisted.getTrash(...args),
  importLibraryPdfApi: (...args: unknown[]) => hoisted.importPdf(...args),
  purgeLibraryPaperApi: (...args: unknown[]) => hoisted.purgePaper(...args),
  refreshLibraryMetadataApi: (...args: unknown[]) => hoisted.refreshMetadata(...args),
  renameLibraryCollectionApi: (...args: unknown[]) => hoisted.renameCollection(...args),
  renameLibraryTagApi: (...args: unknown[]) => hoisted.renameTag(...args),
  restoreLibraryPaperApi: (...args: unknown[]) => hoisted.restorePaper(...args),
  setLibraryCollectionIconApi: (...args: unknown[]) => hoisted.setCollectionIcon(...args),
  sendLibraryPaperApi: (...args: unknown[]) => hoisted.sendPaper(...args),
  setLibraryPaperCollectionsApi: (...args: unknown[]) => hoisted.setCollections(...args),
  setLibraryPaperTagsApi: (...args: unknown[]) => hoisted.setTags(...args),
}));

import { useContentStore } from "../../../src/stores/content";
import { useLibraryStore } from "../../../src/stores/library";
import { useUiStore } from "../../../src/stores/ui";
import {
  deferred,
  makeLibraryPageResponse,
  makeLibraryPaper,
  makeLibraryPdfImport,
  makeLocalPdf,
} from "../helpers";

function setup() {
  const content = useContentStore();
  const ui = useUiStore();
  const library = useLibraryStore();
  return { content, ui, library };
}

function routeState(overrides: Record<string, unknown> = {}) {
  return {
    query: "",
    collectionId: null,
    tagId: null,
    sort: "added" as const,
    page: 1,
    pageSize: 50,
    ...overrides,
  };
}

beforeEach(() => {
  window.localStorage.clear();
  setActivePinia(createPinia());
  hoisted.addByDoi = vi.fn();
  hoisted.createCollection = vi.fn();
  hoisted.deleteAttachment = vi.fn();
  hoisted.deleteCollection = vi.fn();
  hoisted.deletePaper = vi.fn().mockResolvedValue({ ok: true });
  hoisted.deleteTag = vi.fn();
  hoisted.downloadPdf = vi.fn();
  hoisted.fetchPage = vi.fn().mockResolvedValue(makeLibraryPageResponse());
  hoisted.getPdfSources = vi.fn().mockResolvedValue({ ok: true, paperId: "p1", sources: [] });
  hoisted.getTrash = vi.fn().mockResolvedValue({ ok: true, items: [] });
  hoisted.importPdf = vi.fn();
  hoisted.purgePaper = vi.fn().mockResolvedValue({ ok: true });
  hoisted.refreshMetadata = vi.fn().mockResolvedValue({ ok: true, paperId: "p1", updated: true });
  hoisted.renameCollection = vi.fn();
  hoisted.setCollectionIcon = vi.fn();
  hoisted.renameTag = vi.fn();
  hoisted.restorePaper = vi.fn().mockResolvedValue({ ok: true });
  hoisted.sendPaper = vi.fn();
  hoisted.setCollections = vi.fn();
  hoisted.setTags = vi.fn();
});

afterEach(() => {
  vi.useRealTimers();
});

describe("useLibraryStore page loading", () => {
  it("loads route state with filters and applies the response read model", async () => {
    const paper = makeLibraryPaper({ id: "p1", title: "Loaded Paper" });
    hoisted.fetchPage.mockResolvedValueOnce(makeLibraryPageResponse([paper], {
      query: "cancer",
      collectionId: "c1",
      tagId: "t1",
      sort: "title",
      collections: [
        { id: "c1", name: "Reading", paperCount: 2 },
        { id: "c2", name: "Other", paperCount: 1 },
      ],
      tags: [
        { id: "t1", name: "review", paperCount: 1 },
        { id: "t2", name: "methods", paperCount: 3 },
      ],
      allCount: 9,
      page: 2,
      pageSize: 50,
      total: 15,
      totalPages: 2,
      ratings: { p1: 4 },
      localPdfs: { p1: makeLocalPdf({ paperId: "p1", fileName: "p1.pdf" }) },
    }));
    const { library, content } = setup();

    library.applyRouteState(routeState({
      query: "cancer",
      collectionId: "c1",
      tagId: "t1",
      sort: "title",
      page: 2,
    }));
    await flushPromises();

    expect(hoisted.fetchPage).toHaveBeenCalledWith({
      query: "cancer",
      collectionId: "c1",
      tagId: "t1",
      sort: "title",
      page: 2,
      pageSize: 50,
    });
    expect(library.query).toBe("cancer");
    expect(library.collectionId).toBe("c1");
    expect(library.tagId).toBe("t1");
    expect(library.sort).toBe("title");
    expect(library.collections.map((item) => item.id)).toEqual(["c1", "c2"]);
    expect(library.tags.map((item) => item.id)).toEqual(["t1", "t2"]);
    expect(library.allCount).toBe(9);
    expect(library.activeCollection).toEqual({ id: "c1", name: "Reading", paperCount: 2 });
    expect(library.activeTag).toEqual({ id: "t1", name: "review", paperCount: 1 });
    expect(library.visibleItems.map((item) => item.id)).toEqual(["p1"]);
    expect(library.page).toBe(2);
    expect(library.total).toBe(15);
    expect(library.totalPages).toBe(2);
    expect(library.hasPrev).toBe(true);
    expect(library.hasNext).toBe(false);
    expect(library.loaded).toBe(true);
    expect(content.ratingOf("p1")).toBe(4);
    expect(content.localPdf("p1")?.fileName).toBe("p1.pdf");
  });

  it("clamps route page numbers, clears stale query timers and reports errors", async () => {
    const { library } = setup();
    hoisted.fetchPage.mockRejectedValueOnce(new Error("library offline"));
    library.applyRouteState(routeState({ page: 0 }));
    await flushPromises();
    expect(hoisted.fetchPage).toHaveBeenCalledWith(expect.objectContaining({ page: 1 }));
    expect(library.error).toBe("library offline");
    expect(library.loaded).toBe(false);

    hoisted.fetchPage.mockResolvedValueOnce(makeLibraryPageResponse([], { total: 0, totalPages: 1 }));
    await library.refresh();
    expect(library.error).toBe("");
    expect(library.loaded).toBe(true);
  });

  it("returns null for active collection/tag when they are not present", async () => {
    const { library } = setup();
    hoisted.fetchPage.mockResolvedValueOnce(makeLibraryPageResponse([], {
      collectionId: "missing",
      tagId: "missing-tag",
      collections: [],
      tags: [],
    }));
    library.applyRouteState(routeState({ collectionId: "missing", tagId: "missing-tag" }));
    await flushPromises();
    expect(library.activeCollection).toBeNull();
    expect(library.activeTag).toBeNull();
  });

  it("ensures collections are loaded once and reloads on refresh", async () => {
    const { library } = setup();
    const first = await library.ensureCollections();
    expect(hoisted.fetchPage).toHaveBeenCalledTimes(1);
    expect(first).toHaveLength(1);

    await library.ensureCollections();
    expect(hoisted.fetchPage).toHaveBeenCalledTimes(1);

    await library.refresh();
    expect(hoisted.fetchPage).toHaveBeenCalledTimes(2);
  });

  it("paginates with a fixed library page size of 50", async () => {
    const { library } = setup();
    hoisted.fetchPage.mockResolvedValueOnce(makeLibraryPageResponse([], {
      page: 1,
      total: 60,
      totalPages: 2,
    }));
    await library.refresh();
    expect(hoisted.fetchPage).toHaveBeenLastCalledWith(expect.objectContaining({
      page: 1,
      pageSize: 50,
    }));
    hoisted.fetchPage.mockClear();

    hoisted.fetchPage.mockResolvedValueOnce(makeLibraryPageResponse([], { page: 2, total: 60, totalPages: 2 }));
    library.setPage(2);
    await flushPromises();
    expect(hoisted.fetchPage).toHaveBeenLastCalledWith(expect.objectContaining({
      page: 2,
      pageSize: 50,
    }));

    // Library page size is fixed, so changing it is ignored.
    hoisted.fetchPage.mockClear();
    library.setPageSize(20);
    await flushPromises();
    expect(hoisted.fetchPage).not.toHaveBeenCalled();
  });
});

describe("useLibraryStore query debounce and filters", () => {
  it("debounces queries and cancels in-flight responses", async () => {
    vi.useFakeTimers();
    const pending = deferred<ReturnType<typeof makeLibraryPageResponse>>();
    hoisted.fetchPage
      .mockReturnValueOnce(pending.promise)
      .mockResolvedValueOnce(makeLibraryPageResponse([], { query: "next" }));
    const { library } = setup();

    library.applyRouteState(routeState({ query: "old", page: 3 }));
    library.setQuery("next");
    expect(library.query).toBe("next");

    pending.resolve(makeLibraryPageResponse([makeLibraryPaper({ id: "old" })], { query: "old", page: 3 }));
    for (let index = 0; index < 6; index += 1) await Promise.resolve();
    expect(library.visibleItems).toEqual([]);
    expect(library.query).toBe("next");

    await vi.advanceTimersByTimeAsync(179);
    expect(hoisted.fetchPage).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(1);
    for (let index = 0; index < 6; index += 1) await Promise.resolve();
    expect(hoisted.fetchPage).toHaveBeenCalledTimes(2);
    expect(hoisted.fetchPage).toHaveBeenLastCalledWith(expect.objectContaining({ query: "next", page: 1 }));
    expect(library.query).toBe("next");
  });

  it("updates collection, tag and sort filters immediately", async () => {
    const { library } = setup();
    hoisted.fetchPage.mockImplementation(async (query: Record<string, any>) => makeLibraryPageResponse([], {
      query: query.query,
      collectionId: query.collectionId,
      tagId: query.tagId,
      sort: query.sort,
      page: query.page,
      pageSize: query.pageSize,
      collections: [],
      tags: [],
    }));

    library.applyRouteState(routeState({ page: 2 }));
    await flushPromises();
    hoisted.fetchPage.mockClear();

    library.setCollection("  c1  ");
    await flushPromises();
    expect(library.collectionId).toBe("c1");
    expect(hoisted.fetchPage).toHaveBeenLastCalledWith(expect.objectContaining({ collectionId: "c1", page: 1 }));

    library.setCollection("   ");
    await flushPromises();
    expect(library.collectionId).toBeNull();

    library.setTag("t2");
    await flushPromises();
    expect(hoisted.fetchPage).toHaveBeenLastCalledWith(expect.objectContaining({ tagId: "t2" }));

    library.setTag(null);
    await flushPromises();
    expect(library.tagId).toBeNull();

    library.setSort("journal_desc");
    await flushPromises();
    expect(hoisted.fetchPage).toHaveBeenLastCalledWith(expect.objectContaining({ sort: "journal_desc" }));
  });

  it("resets filters and cancels pending debounced queries", async () => {
    vi.useFakeTimers();
    hoisted.fetchPage.mockResolvedValue(makeLibraryPageResponse());
    const { library } = setup();
    library.setQuery("pending");
    library.setCollection("c1");
    library.setTag("t1");
    library.setSort("rating");
    for (let index = 0; index < 6; index += 1) await Promise.resolve();
    library.setQuery("pending again");
    hoisted.fetchPage.mockClear();

    library.resetFilters();
    for (let index = 0; index < 6; index += 1) await Promise.resolve();
    expect(library.query).toBe("");
    expect(library.collectionId).toBeNull();
    expect(library.tagId).toBeNull();
    expect(library.sort).toBe("added");
    expect(library.page).toBe(1);
    expect(hoisted.fetchPage).toHaveBeenCalledTimes(1);
    expect(hoisted.fetchPage).toHaveBeenCalledWith(expect.objectContaining({
      query: "",
      collectionId: null,
      tagId: null,
      sort: "added",
      page: 1,
    }));

    await vi.advanceTimersByTimeAsync(500);
    expect(hoisted.fetchPage).toHaveBeenCalledTimes(1);
  });
});

describe("useLibraryStore collections, tags and attachments", () => {
  it("creates, renames and deletes collections", async () => {
    const { library } = setup();
    const created = { id: "c1", name: "Reading", paperCount: 0 };
    hoisted.createCollection.mockResolvedValueOnce({ ok: true, collection: created });
    await expect(library.createCollection("Reading")).resolves.toEqual(created);
    expect(hoisted.createCollection).toHaveBeenCalledWith("Reading");
    expect(hoisted.fetchPage).toHaveBeenCalledTimes(1);

    const renamed = { id: "c1", name: "Renamed", paperCount: 0 };
    hoisted.renameCollection.mockResolvedValueOnce({ ok: true, collection: renamed });
    await expect(library.renameCollection("c1", "Renamed")).resolves.toEqual(renamed);
    expect(hoisted.fetchPage).toHaveBeenCalledTimes(2);

    // Deleting the active collection clears the filter before reloading.
    hoisted.fetchPage.mockResolvedValueOnce(makeLibraryPageResponse([], { collectionId: "c1" }));
    library.applyRouteState(routeState({ collectionId: "c1" }));
    await flushPromises();
    expect(library.collectionId).toBe("c1");

    hoisted.fetchPage.mockResolvedValue(makeLibraryPageResponse([], { collectionId: null }));
    hoisted.deleteCollection.mockResolvedValueOnce({ ok: true });
    await library.deleteCollection("c1");
    expect(hoisted.deleteCollection).toHaveBeenCalledWith("c1");
    expect(hoisted.fetchPage).toHaveBeenLastCalledWith(expect.objectContaining({ collectionId: null }));

    hoisted.fetchPage.mockResolvedValue(makeLibraryPageResponse([], { collectionId: "c2" }));
    library.collectionId = "c2";
    await library.deleteCollection("other");
    expect(library.collectionId).toBe("c2");
  });

  it("updates a collection icon and reloads", async () => {
    const { library } = setup();
    const updated = { id: "c1", name: "Reading", icon: "atom", paperCount: 1 };
    hoisted.setCollectionIcon.mockResolvedValueOnce({ ok: true, collection: updated });
    await expect(library.updateCollectionIcon("c1", "atom")).resolves.toEqual(updated);
    expect(hoisted.setCollectionIcon).toHaveBeenCalledWith("c1", "atom");
    expect(hoisted.fetchPage).toHaveBeenCalledTimes(1);
  });

  it("updates collection and tag relationships and deletes tags", async () => {
    const { library } = setup();
    hoisted.setCollections.mockResolvedValueOnce({ ok: true });
    await library.setPaperCollections("p1", ["c1", "c2"]);
    expect(hoisted.setCollections).toHaveBeenCalledWith("p1", ["c1", "c2"]);
    expect(hoisted.fetchPage).toHaveBeenCalledTimes(1);

    hoisted.setTags.mockResolvedValueOnce({ ok: true });
    await library.setPaperTags("p1", ["review"]);
    expect(hoisted.setTags).toHaveBeenCalledWith("p1", ["review"]);
    expect(hoisted.fetchPage).toHaveBeenCalledTimes(2);

    hoisted.fetchPage.mockResolvedValueOnce(makeLibraryPageResponse([], { tagId: "t1" }));
    library.applyRouteState(routeState({ tagId: "t1" }));
    await flushPromises();
    expect(library.tagId).toBe("t1");
    hoisted.fetchPage.mockResolvedValue(makeLibraryPageResponse([], { tagId: null }));
    hoisted.deleteTag.mockResolvedValueOnce({ ok: true });
    await library.deleteTag("t1");
    expect(library.tagId).toBeNull();
    expect(hoisted.fetchPage).toHaveBeenLastCalledWith(expect.objectContaining({ tagId: null }));

    hoisted.fetchPage.mockResolvedValue(makeLibraryPageResponse([], { tagId: "t2" }));
    library.tagId = "t2";
    await library.deleteTag("other");
    expect(library.tagId).toBe("t2");
  });

  it("deletes attachments and reloads", async () => {
    const { library } = setup();
    hoisted.deleteAttachment.mockResolvedValueOnce({ ok: true });
    await library.deleteAttachment("att-1");
    expect(hoisted.deleteAttachment).toHaveBeenCalledWith("att-1");
    expect(hoisted.fetchPage).toHaveBeenCalledTimes(1);
  });
});

describe("useLibraryStore PDF import, locate, send and DOI add", () => {
  it("tracks importing state and reloads after a non-confirmation import", async () => {
    const pending = deferred<ReturnType<typeof makeLibraryPdfImport>>();
    hoisted.importPdf.mockReturnValueOnce(pending.promise);
    const { library } = setup();
    const options = { decision: { action: "new" as const } };

    const promise = library.importPdf("/tmp/a.pdf", "p1", "c1", options as never);
    expect(library.importing).toBe(true);
    expect(library.importingFor).toBe("p1");
    expect(hoisted.importPdf).toHaveBeenCalledWith("/tmp/a.pdf", "p1", "c1", options);

    const result = makeLibraryPdfImport({ paperId: "p1", needsConfirmation: false });
    pending.resolve(result);
    await expect(promise).resolves.toBe(result);
    expect(library.importing).toBe(false);
    expect(library.importingFor).toBeNull();
    expect(hoisted.fetchPage).toHaveBeenCalledTimes(1);
  });

  it("uses the 'new' importing marker and skips reload when confirmation is needed", async () => {
    const { library } = setup();
    const inspection = makeLibraryPdfImport({ needsConfirmation: true });
    const pending = deferred<ReturnType<typeof makeLibraryPdfImport>>();
    hoisted.importPdf.mockReturnValueOnce(pending.promise);

    const promise = library.importPdf("/tmp/a.pdf", null, null);
    expect(library.importingFor).toBe("new");
    pending.resolve(inspection);
    await expect(promise).resolves.toBe(inspection);
    expect(hoisted.fetchPage).not.toHaveBeenCalled();
    expect(library.importing).toBe(false);
  });

  it("clears importing state when an import fails", async () => {
    hoisted.importPdf.mockRejectedValueOnce(new Error("bad pdf"));
    const { library } = setup();
    await expect(library.importPdf("/tmp/bad.pdf")).rejects.toThrow("bad pdf");
    expect(library.importing).toBe(false);
    expect(library.importingFor).toBeNull();
  });

  it("locates a paper by title with filters cleared", async () => {
    const { library } = setup();
    library.applyRouteState(routeState({
      query: "old",
      collectionId: "c1",
      tagId: "t1",
      sort: "title",
      page: 3,
    }));
    await flushPromises();
    hoisted.fetchPage.mockClear();

    const shortPaper = makeLibraryPaper({ id: "p1", title: "  Located Title  " });
    await library.locatePaper(shortPaper);
    expect(hoisted.fetchPage).toHaveBeenLastCalledWith(expect.objectContaining({
      query: "Located Title",
      collectionId: null,
      tagId: null,
      page: 1,
    }));

    const longPaper = makeLibraryPaper({ id: "p2", title: "x".repeat(600) });
    await library.locatePaper(longPaper);
    expect(hoisted.fetchPage).toHaveBeenLastCalledWith(expect.objectContaining({
      query: "x".repeat(500),
    }));
  });

  it("sends papers to the library and reloads only when already loaded", async () => {
    const { library } = setup();
    const result = { ok: true, paperId: "p1", collectionId: "c1", attachment: null, attachmentError: null };
    hoisted.sendPaper.mockResolvedValueOnce(result);

    await expect(library.sendPaper("p1", "c1")).resolves.toEqual(result);
    expect(hoisted.sendPaper).toHaveBeenCalledWith("p1", "c1");
    expect(hoisted.fetchPage).not.toHaveBeenCalled();

    await library.refresh();
    hoisted.fetchPage.mockClear();
    hoisted.sendPaper.mockResolvedValueOnce(result);
    await library.sendPaper("p1", null);
    expect(hoisted.fetchPage).toHaveBeenCalledTimes(1);
  });

  it("adds papers by DOI with a busy flag and reloads", async () => {
    const pending = deferred<{ ok: boolean; paperId: string; attachment: null; downloadError: null }>();
    hoisted.addByDoi.mockReturnValueOnce(pending.promise);
    const { library } = setup();

    const promise = library.addByDoi("10.1000/abc");
    expect(library.addingDoi).toBe(true);
    expect(hoisted.addByDoi).toHaveBeenCalledWith("10.1000/abc", true);

    const response = { ok: true, paperId: "p1", attachment: null, downloadError: null };
    pending.resolve(response);
    await expect(promise).resolves.toEqual(response);
    expect(library.addingDoi).toBe(false);
    expect(hoisted.fetchPage).toHaveBeenCalledTimes(1);
  });

  it("resets the DOI busy flag on errors", async () => {
    hoisted.addByDoi.mockRejectedValueOnce(new Error("bad doi"));
    const { library } = setup();
    await expect(library.addByDoi("bad")).rejects.toThrow("bad doi");
    expect(library.addingDoi).toBe(false);
  });

describe("useLibraryStore trash, tags and metadata refresh", () => {
  it("loads trash items and guards concurrent trash requests", async () => {
    const { library } = setup();
    const pending = deferred<{ ok: boolean; items: any[] }>();
    hoisted.getTrash.mockReturnValueOnce(pending.promise);
    const first = library.loadTrash();
    const second = library.loadTrash();
    expect(hoisted.getTrash).toHaveBeenCalledTimes(1);
    pending.resolve({ ok: true, items: [{ ...makeLibraryPaper({ id: "trash-1" }), deletedAt: "2026-06-01T00:00:00Z" }] });
    await Promise.all([first, second]);
    expect(library.trashLoaded).toBe(true);
    expect(library.trashLoading).toBe(false);
    expect(library.trashItems).toHaveLength(1);
    expect(library.trashItems[0].id).toBe("trash-1");
  });

  it("soft deletes, restores and refreshes metadata while reloading lists", async () => {
    const { library } = setup();
    await library.deletePaper("p1");
    expect(hoisted.deletePaper).toHaveBeenCalledWith("p1");
    expect(hoisted.fetchPage).toHaveBeenCalledTimes(1);
    expect(hoisted.getTrash).toHaveBeenCalledTimes(1);

    await library.restorePaper("p1");
    expect(hoisted.restorePaper).toHaveBeenCalledWith("p1");
    expect(hoisted.getTrash).toHaveBeenCalledTimes(2);
    expect(hoisted.fetchPage).toHaveBeenCalledTimes(2);

    await library.purgePaper("p1");
    expect(hoisted.purgePaper).toHaveBeenCalledWith("p1");
    expect(hoisted.getTrash).toHaveBeenCalledTimes(3);
    expect(hoisted.fetchPage).toHaveBeenCalledTimes(2);

    await expect(library.refreshMetadata("p1")).resolves.toBe(true);
    expect(hoisted.refreshMetadata).toHaveBeenCalledWith("p1");
    expect(hoisted.fetchPage).toHaveBeenCalledTimes(3);
    expect(library.metadataRefreshingIds.has("p1")).toBe(false);
  });

  it("renames tags and reloads the page", async () => {
    const { library } = setup();
    const tag = { id: "t1", name: "Renamed", paperCount: 1 };
    hoisted.renameTag.mockResolvedValueOnce({ ok: true, tag });
    await expect(library.renameTag("t1", "Renamed")).resolves.toEqual(tag);
    expect(hoisted.renameTag).toHaveBeenCalledWith("t1", "Renamed");
    expect(hoisted.fetchPage).toHaveBeenCalledTimes(1);
  });

  it("downloads a missing PDF with a reentry guard and reloads", async () => {
    const response = {
      ok: true,
      paperId: "p2",
      attachment: {
        id: "att-downloaded",
        kind: "downloaded",
        displayName: "paper.pdf",
        sizeBytes: 1024,
        pageCount: 8,
      },
    };
    const pending = deferred<typeof response>();
    hoisted.downloadPdf.mockReturnValueOnce(pending.promise);
    const { library } = setup();
    await library.refresh();
    hoisted.fetchPage.mockClear();
    hoisted.downloadPdf.mockClear();

    const first = library.downloadPdf("p2");
    expect(library.pdfDownloadingIds.has("p2")).toBe(true);
    await expect(library.downloadPdf("p2")).resolves.toBeNull();
    expect(hoisted.downloadPdf).toHaveBeenCalledTimes(1);

    pending.resolve(response);
    await expect(first).resolves.toEqual(response);
    expect(library.pdfDownloadingIds.has("p2")).toBe(false);
    expect(hoisted.fetchPage).toHaveBeenCalledTimes(1);
  });

  it("clears the PDF downloading guard when the request fails", async () => {
    hoisted.downloadPdf.mockRejectedValueOnce(new Error("no open access PDF"));
    const { library } = setup();
    await expect(library.downloadPdf("p2")).rejects.toThrow("no open access PDF");
    expect(library.pdfDownloadingIds.has("p2")).toBe(false);
    expect(hoisted.fetchPage).not.toHaveBeenCalled();
  });
});
});

describe("useLibraryStore PDF sources", () => {
  const sources = [
    {
      url: "https://www.nature.com/articles/s41586-026-0001-1.pdf",
      label: "Nature",
      kind: "publisher",
      isPreprint: false,
    },
    {
      url: "https://www.biorxiv.org/content/10.1101/2026.01.01.1.full.pdf",
      label: "bioRxiv",
      kind: "preprint",
      isPreprint: true,
    },
  ];

  it("loads PDF sources once, guards concurrent requests and caches results", async () => {
    const pending = deferred<{ ok: boolean; paperId: string; sources: typeof sources }>();
    hoisted.getPdfSources.mockReturnValueOnce(pending.promise);
    const { library } = setup();

    const first = library.loadPdfSources("p1");
    expect(library.pdfSourcesLoadingIds.has("p1")).toBe(true);
    await expect(library.loadPdfSources("p1")).resolves.toEqual([]);
    expect(hoisted.getPdfSources).toHaveBeenCalledTimes(1);
    expect(hoisted.getPdfSources).toHaveBeenCalledWith("p1");

    pending.resolve({ ok: true, paperId: "p1", sources });
    await expect(first).resolves.toEqual(sources);
    expect(library.pdfSourcesByPaper.p1).toEqual(sources);
    expect(library.pdfSourcesLoadedIds.has("p1")).toBe(true);
    expect(library.pdfSourcesLoadingIds.has("p1")).toBe(false);

    await expect(library.loadPdfSources("p1")).resolves.toEqual(sources);
    expect(hoisted.getPdfSources).toHaveBeenCalledTimes(1);
  });

  it("exposes lookup errors and invalidates cached PDF sources", async () => {
    const { library } = setup();
    hoisted.getPdfSources.mockResolvedValueOnce({
      ok: true,
      paperId: "p1",
      sources: [],
      error: "OA lookup down",
    });
    await library.loadPdfSources("p1");
    expect(library.pdfSourcesErrors.p1).toBe("OA lookup down");
    expect(library.pdfSourcesByPaper.p1).toEqual([]);

    hoisted.getPdfSources.mockRejectedValueOnce(new Error("network down"));
    await expect(library.loadPdfSources("p1", true)).rejects.toThrow("network down");
    expect(library.pdfSourcesErrors.p1).toBe("network down");
    expect(library.pdfSourcesLoadingIds.has("p1")).toBe(false);

    hoisted.getPdfSources.mockResolvedValueOnce({ ok: true, paperId: "p1", sources });
    await library.loadPdfSources("p1", true);
    expect(library.pdfSourcesErrors.p1).toBeUndefined();
    expect(library.pdfSourcesByPaper.p1).toEqual(sources);

    library.invalidatePdfSources("p1");
    expect(library.pdfSourcesByPaper.p1).toBeUndefined();
    expect(library.pdfSourcesLoadedIds.has("p1")).toBe(false);
  });

  it("forwards an explicit PDF source URL when downloading", async () => {
    const response = {
      ok: true,
      paperId: "p2",
      attachment: {
        id: "att-source",
        kind: "downloaded",
        displayName: "paper.pdf",
        sizeBytes: 1024,
        pageCount: 8,
      },
    };
    hoisted.downloadPdf.mockResolvedValueOnce(response);
    const { library } = setup();
    const sourceUrl = sources[1].url;

    await expect(library.downloadPdf("p2", sourceUrl)).resolves.toEqual(response);
    expect(hoisted.downloadPdf).toHaveBeenCalledWith("p2", sourceUrl);
  });
});
