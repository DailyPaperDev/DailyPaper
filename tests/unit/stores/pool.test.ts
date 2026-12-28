import { flushPromises } from "@vue/test-utils";
import { createPinia, setActivePinia } from "pinia";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const hoisted = vi.hoisted(() => ({
  fetchPoolPage: null as any,
}));

vi.mock("../../../src/services/pool", () => ({
  fetchPoolPageApi: (...args: unknown[]) => hoisted.fetchPoolPage(...args),
}));

import { translate as t } from "../../../src/i18n";
import { usePoolStore } from "../../../src/stores/pool";
import { useUiStore } from "../../../src/stores/ui";
import { deferred, makePaper, makePoolPageResponse } from "../helpers";

beforeEach(() => {
  window.localStorage.clear();
  setActivePinia(createPinia());
  hoisted.fetchPoolPage = vi.fn().mockResolvedValue(makePoolPageResponse());
});

afterEach(() => {
  vi.useRealTimers();
});

async function flushMicro(): Promise<void> {
  for (let index = 0; index < 8; index += 1) await Promise.resolve();
}

describe("usePoolStore defaults and response application", () => {
  it("starts with default filters and localized option lists", () => {
    const store = usePoolStore();
    expect(store.date).toBeNull();
    expect(store.query).toBe("");
    expect(store.keyword).toBe("");
    expect(store.journal).toBe("all");
    expect(store.published).toBe("");
    expect(store.sort).toBe("published");
    expect(store.tokens).toEqual([]);
    expect(store.page).toBe(1);
    expect(store.loaded).toBe(false);
    expect(store.visiblePapers).toEqual([]);
    expect(store.localizedDateOptions).toEqual([
      { value: "", label: t("pool.allDates", { count: 0 }), count: 0 },
    ]);
    expect(store.localizedJournalOptions).toEqual([
      { value: "all", label: t("pool.allJournals", { count: 0 }) },
    ]);
  });

  it("applies page responses to filters, options, content and visible papers", async () => {
    const items = [
      makePaper({ id: "p1", title: "First" }),
      makePaper({ id: "p2", title: "Second" }),
    ];
    hoisted.fetchPoolPage.mockResolvedValueOnce(makePoolPageResponse(items, {
      date: "2026-02-01",
      query: "genome",
      tokens: ["genome"],
      keyword: "assembly",
      journal: "Nature",
      published: "2026-01-10",
      sort: "interest",
      baseTotal: 12,
      dateOptions: [
        { value: "", label: "全部", count: 12 },
        { value: "2026-02-01", label: "2026-02-01（5）", count: 5 },
      ],
      journalOptions: [
        { value: "all", label: "全部" },
        { value: "Nature", label: "Nature（3）" },
        { value: "Science", label: "Science" },
      ],
    }));

    const store = usePoolStore();
    store.setDate("2026-02-01");
    await flushPromises();

    expect(hoisted.fetchPoolPage).toHaveBeenCalledWith({
      date: "2026-02-01",
      q: "",
      keyword: "",
      journal: "all",
      published: "",
      sort: "published",
      page: 1,
      pageSize: 10,
    });
    expect(store.date).toBe("2026-02-01");
    expect(store.query).toBe("genome");
    expect(store.tokens).toEqual(["genome"]);
    expect(store.keyword).toBe("assembly");
    expect(store.journal).toBe("Nature");
    expect(store.published).toBe("2026-01-10");
    expect(store.sort).toBe("interest");
    expect(store.baseTotal).toBe(12);
    expect(store.loaded).toBe(true);
    expect(store.visiblePapers.map((paper) => paper.title)).toEqual(["First", "Second"]);
    expect(store.localizedDateOptions).toEqual([
      { value: "", label: t("pool.allDates", { count: 12 }), count: 12 },
      { value: "2026-02-01", label: t("pool.dateOption", { date: "2026-02-01", count: 5 }), count: 5 },
    ]);
    expect(store.localizedJournalOptions).toEqual([
      { value: "all", label: t("pool.allJournals", { count: 12 }) },
      { value: "Nature", label: t("pool.journalOption", { journal: "Nature", count: 3 }) },
      { value: "Science", label: t("pool.journalOption", { journal: "Science", count: 0 }) },
    ]);
  });

  it("treats blank dates as null and reports load errors", async () => {
    hoisted.fetchPoolPage.mockRejectedValueOnce(new Error("pool offline"));
    const store = usePoolStore();
    store.setDate("   ");
    await flushPromises();
    expect(store.date).toBeNull();
    expect(store.error).toBe("pool offline");
    expect(store.loaded).toBe(false);

    hoisted.fetchPoolPage.mockResolvedValueOnce(makePoolPageResponse([], { total: 0, totalPages: 1 }));
    store.setDate("2026-01-01");
    await flushPromises();
    expect(store.error).toBe("");
    expect(store.loaded).toBe(true);
  });
});

describe("usePoolStore filter setters", () => {
  it("applies route state including tokens and clamped page", async () => {
    const store = usePoolStore();
    store.applyRouteState({
      date: "2026-02-01",
      query: '"genome wide" assembly',
      keyword: "cancer",
      keywords: ["cancer"],
      journal: "Science",
      published: "2025-12-31",
      sort: "journal",
      page: 0,
      pageSize: 20,
    });
    expect(hoisted.fetchPoolPage).toHaveBeenCalledWith(expect.objectContaining({
      date: "2026-02-01",
      q: '"genome wide" assembly',
      keyword: "cancer",
      journal: "Science",
      published: "2025-12-31",
      sort: "journal",
      page: 1,
    }));
    expect(store.tokens).toEqual(["genome wide", "assembly"]);
    await flushPromises();
  });

  it("resets the page when keyword, journal, published or sort changes", async () => {
    hoisted.fetchPoolPage.mockResolvedValueOnce(makePoolPageResponse([], {
      page: 2,
      total: 30,
      totalPages: 3,
    }));
    const store = usePoolStore();
    store.applyRouteState({
      date: null,
      query: "",
      keyword: "",
      keywords: [],
      journal: "all",
      published: "",
      sort: "published",
      page: 2,
      pageSize: 10,
    });
    await flushPromises();
    expect(store.page).toBe(2);
    hoisted.fetchPoolPage.mockClear();

    hoisted.fetchPoolPage.mockResolvedValue(makePoolPageResponse([], { total: 0, totalPages: 1 }));
    store.setKeyword("  assembly ");
    await flushPromises();
    expect(store.page).toBe(1);
    expect(hoisted.fetchPoolPage).toHaveBeenLastCalledWith(expect.objectContaining({ keyword: "assembly", page: 1 }));

    store.setJournal("Nature");
    await flushPromises();
    expect(hoisted.fetchPoolPage).toHaveBeenLastCalledWith(expect.objectContaining({ journal: "Nature", page: 1 }));

    store.setPublished(" 2026-01-15 ");
    await flushPromises();
    expect(hoisted.fetchPoolPage).toHaveBeenLastCalledWith(expect.objectContaining({ published: "2026-01-15", page: 1 }));

    store.setSort("curated");
    await flushPromises();
    expect(hoisted.fetchPoolPage).toHaveBeenLastCalledWith(expect.objectContaining({ sort: "curated", page: 1 }));
  });

  it("debounces query updates and cancels in-flight responses", async () => {
    vi.useFakeTimers();
    const pending = deferred<ReturnType<typeof makePoolPageResponse>>();
    hoisted.fetchPoolPage
      .mockReturnValueOnce(pending.promise)
      .mockResolvedValueOnce(makePoolPageResponse([makePaper({ id: "p2" })], { query: "next" }));

    const store = usePoolStore();
    const firstLoad = store.setDate("2026-02-01");
    // setDate returns void; the load is in flight.
    expect(hoisted.fetchPoolPage).toHaveBeenCalledTimes(1);

    store.setQuery("next");
    expect(store.query).toBe("next");
    expect(store.tokens).toEqual(["next"]);

    await vi.advanceTimersByTimeAsync(179);
    expect(hoisted.fetchPoolPage).toHaveBeenCalledTimes(1);

    pending.resolve(makePoolPageResponse([makePaper({ id: "old" })], { query: "old" }));
    await flushMicro();
    expect(store.query).toBe("next");
    expect(store.visiblePapers).toEqual([]);

    await vi.advanceTimersByTimeAsync(1);
    await flushMicro();
    expect(hoisted.fetchPoolPage).toHaveBeenCalledTimes(2);
    expect(hoisted.fetchPoolPage).toHaveBeenLastCalledWith(expect.objectContaining({ q: "next", page: 1 }));
    expect(store.query).toBe("next");
    expect(store.visiblePapers.map((paper) => paper.id)).toEqual(["p2"]);
    expect(await Promise.resolve(firstLoad)).toBeUndefined();
  });

  it("adds, deduplicates, removes and clears multiple custom keywords", async () => {
    hoisted.fetchPoolPage.mockImplementation(async (query: Record<string, unknown>) => makePoolPageResponse([], {
      keyword: typeof query.keyword === "string" ? query.keyword : "",
      keywords: Array.isArray(query.keywords)
        ? [...query.keywords]
        : (typeof query.keyword === "string" && query.keyword ? [query.keyword] : []),
    }));
    const store = usePoolStore();

    expect(store.addKeyword("  Long   Read ")).toBe(true);
    await flushPromises();
    expect(store.keywords).toEqual(["Long Read"]);
    expect(store.keyword).toBe("Long Read");
    expect(hoisted.fetchPoolPage).toHaveBeenLastCalledWith(expect.objectContaining({ keyword: "Long Read" }));
    expect(hoisted.fetchPoolPage.mock.calls.at(-1)?.[0]).not.toHaveProperty("keywords");

    expect(store.addKeyword("long read")).toBe(false);
    expect(hoisted.fetchPoolPage).toHaveBeenCalledTimes(1);
    expect(store.addKeyword(" 基因组组装 ")).toBe(true);
    await flushPromises();
    expect(store.keywords).toEqual(["Long Read", "基因组组装"]);
    expect(hoisted.fetchPoolPage).toHaveBeenLastCalledWith(expect.objectContaining({
      keyword: "",
      keywords: ["Long Read", "基因组组装"],
      page: 1,
    }));

    store.removeKeyword("long read");
    await flushPromises();
    expect(store.keywords).toEqual(["基因组组装"]);
    expect(hoisted.fetchPoolPage).toHaveBeenLastCalledWith(expect.objectContaining({ keyword: "基因组组装" }));
    expect(hoisted.fetchPoolPage.mock.calls.at(-1)?.[0]).not.toHaveProperty("keywords");

    store.clearKeywords();
    await flushPromises();
    expect(store.keywords).toEqual([]);
    expect(store.keyword).toBe("");
    expect(hoisted.fetchPoolPage).toHaveBeenLastCalledWith(expect.objectContaining({ keyword: "" }));
  });

  it("hydrates canonical keyword arrays from the response and enforces the limit", async () => {
    hoisted.fetchPoolPage.mockResolvedValueOnce(makePoolPageResponse([], {
      keywords: ["Long Read", "cancer"],
      keyword: "Long Read",
    }));
    const store = usePoolStore();
    store.setDate("2026-02-01");
    await flushPromises();
    expect(store.keywords).toEqual(["Long Read", "cancer"]);
    expect(store.keyword).toBe("Long Read");

    hoisted.fetchPoolPage.mockImplementation(async (query: Record<string, unknown>) => makePoolPageResponse([], {
      keyword: typeof query.keyword === "string" ? query.keyword : "",
      keywords: Array.isArray(query.keywords) ? [...query.keywords] : [],
    }));
    const full = Array.from({ length: 20 }, (_, index) => `topic-${index}`);
    store.setKeywords(full);
    await flushPromises();
    expect(store.keywords).toHaveLength(20);
    expect(store.addKeyword("overflow")).toBe(false);
    expect(hoisted.fetchPoolPage).toHaveBeenLastCalledWith(expect.objectContaining({ keywords: full }));
  });

  it("restarts the query debounce on rapid typing", async () => {
    vi.useFakeTimers();
    hoisted.fetchPoolPage.mockResolvedValue(makePoolPageResponse());
    const store = usePoolStore();

    store.setQuery("a");
    await vi.advanceTimersByTimeAsync(100);
    store.setQuery("ab");
    await vi.advanceTimersByTimeAsync(100);
    expect(hoisted.fetchPoolPage).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(80);
    await flushMicro();
    expect(hoisted.fetchPoolPage).toHaveBeenCalledTimes(1);
    expect(hoisted.fetchPoolPage).toHaveBeenCalledWith(expect.objectContaining({ q: "ab" }));
  });

  it("resets filters and clears pending debounced queries", async () => {
    vi.useFakeTimers();
    hoisted.fetchPoolPage.mockResolvedValue(makePoolPageResponse());
    const store = usePoolStore();
    store.setQuery("pending");
    store.setKeyword("kw");
    await flushMicro();
    store.setQuery("pending again");
    hoisted.fetchPoolPage.mockClear();

    store.resetFilters();
    await flushMicro();
    expect(store.query).toBe("");
    expect(store.keyword).toBe("");
    expect(store.journal).toBe("all");
    expect(store.published).toBe("");
    expect(store.sort).toBe("published");
    expect(store.tokens).toEqual([]);
    expect(store.page).toBe(1);
    expect(hoisted.fetchPoolPage).toHaveBeenCalledTimes(1);
    expect(hoisted.fetchPoolPage).toHaveBeenCalledWith(expect.objectContaining({
      q: "",
      keyword: "",
      journal: "all",
      published: "",
      sort: "published",
      page: 1,
    }));

    await vi.advanceTimersByTimeAsync(1000);
    expect(hoisted.fetchPoolPage).toHaveBeenCalledTimes(1);
  });

  it("reloads only after the first successful load", async () => {
    const store = usePoolStore();
    await store.reload();
    expect(hoisted.fetchPoolPage).not.toHaveBeenCalled();

    store.applyRouteState({
      date: null,
      query: "",
      keyword: "",
      keywords: [],
      journal: "all",
      published: "",
      sort: "published",
      page: 1,
      pageSize: 10,
    });
    await flushPromises();
    expect(hoisted.fetchPoolPage).toHaveBeenCalledTimes(1);

    await store.reload();
    expect(hoisted.fetchPoolPage).toHaveBeenCalledTimes(2);
  });

  it("exposes pagination state and page size changes", async () => {
    hoisted.fetchPoolPage.mockResolvedValueOnce(makePoolPageResponse([], {
      page: 2,
      total: 35,
      totalPages: 4,
      pageSize: 10,
    }));
    const store = usePoolStore();
    store.applyRouteState({
      date: null,
      query: "",
      keyword: "",
      keywords: [],
      journal: "all",
      published: "",
      sort: "published",
      page: 2,
      pageSize: 10,
    });
    await flushPromises();
    expect(store.page).toBe(2);
    expect(store.total).toBe(35);
    expect(store.totalPages).toBe(4);
    expect(store.hasPrev).toBe(true);
    expect(store.hasNext).toBe(true);

    hoisted.fetchPoolPage.mockResolvedValueOnce(makePoolPageResponse([], {
      page: 1,
      total: 35,
      totalPages: 2,
      pageSize: 20,
    }));
    store.setPageSize(20);
    await flushPromises();
    expect(useUiStore().pageSize).toBe(20);
    expect(store.page).toBe(1);
    expect(hoisted.fetchPoolPage).toHaveBeenLastCalledWith(expect.objectContaining({ page: 1, pageSize: 20 }));
  });
});
