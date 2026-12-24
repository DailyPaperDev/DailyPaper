import { flushPromises } from "@vue/test-utils";
import { createPinia, setActivePinia } from "pinia";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { usePagedRequest } from "../../../src/composables/usePagedRequest";
import { useUiStore } from "../../../src/stores/ui";
import type { PageInfo } from "../../../src/types/api";
import { deferred } from "../helpers";

interface TestPage extends PageInfo {
  label: string;
}

function pageResponse(overrides: Partial<TestPage> = {}): TestPage {
  return {
    page: 1,
    pageSize: 10,
    total: 25,
    totalPages: 3,
    label: "page-1",
    ...overrides,
  };
}

function setup(initial: Partial<TestPage> = {}) {
  const fetchPage = vi.fn<(page: number, pageSize: number) => Promise<TestPage>>();
  const applyPage = vi.fn();
  const onError = vi.fn();
  fetchPage.mockResolvedValue(pageResponse(initial));
  const pager = usePagedRequest<TestPage>({ fetchPage, applyPage, onError });
  return { pager, fetchPage, applyPage, onError };
}

beforeEach(() => {
  window.localStorage.clear();
  setActivePinia(createPinia());
});

describe("usePagedRequest", () => {
  it("starts with empty pagination state", () => {
    const { pager } = setup();
    expect(pager.page.value).toBe(1);
    expect(pager.total.value).toBe(0);
    expect(pager.totalPages.value).toBe(1);
    expect(pager.loading.value).toBe(false);
    expect(pager.loaded.value).toBe(false);
    expect(pager.hasPrev.value).toBe(false);
    expect(pager.hasNext.value).toBe(false);
  });

  it("loads a page, applies it and updates derived navigation flags", async () => {
    const { pager, fetchPage, applyPage } = setup({ page: 2, total: 25, totalPages: 3, label: "p2" });
    const pending = pager.load();
    expect(pager.loading.value).toBe(true);

    const response = await pending;
    expect(response).toBe(true);
    expect(fetchPage).toHaveBeenCalledWith(1, 10);
    expect(applyPage).toHaveBeenCalledWith(expect.objectContaining({ label: "p2", page: 2 }));
    expect(pager.page.value).toBe(2);
    expect(pager.total.value).toBe(25);
    expect(pager.totalPages.value).toBe(3);
    expect(pager.loaded.value).toBe(true);
    expect(pager.loading.value).toBe(false);
    expect(pager.hasPrev.value).toBe(true);
    expect(pager.hasNext.value).toBe(true);
  });

  it("reports errors and leaves state untouched", async () => {
    const { pager, fetchPage, applyPage, onError } = setup();
    const failure = new Error("network");
    fetchPage.mockRejectedValueOnce(failure);

    await expect(pager.load()).resolves.toBe(false);
    expect(onError).toHaveBeenCalledWith(failure);
    expect(applyPage).not.toHaveBeenCalled();
    expect(pager.loaded.value).toBe(false);
    expect(pager.loading.value).toBe(false);
  });

  it("ignores stale responses from older requests", async () => {
    const { pager, fetchPage, applyPage, onError } = setup();
    const first = deferred<TestPage>();
    const second = deferred<TestPage>();
    fetchPage.mockReturnValueOnce(first.promise).mockReturnValueOnce(second.promise);

    const firstLoad = pager.load();
    const secondLoad = pager.load();

    second.resolve(pageResponse({ page: 2, total: 20, totalPages: 2, label: "new" }));
    await expect(secondLoad).resolves.toBe(true);
    expect(pager.page.value).toBe(2);
    expect(applyPage).toHaveBeenCalledTimes(1);

    first.resolve(pageResponse({ page: 1, label: "old" }));
    await expect(firstLoad).resolves.toBe(false);
    expect(applyPage).toHaveBeenCalledTimes(1);
    expect(pager.page.value).toBe(2);
    expect(pager.loading.value).toBe(false);

    // Stale errors are also ignored.
    const third = deferred<TestPage>();
    const fourth = deferred<TestPage>();
    fetchPage.mockReturnValueOnce(third.promise).mockReturnValueOnce(fourth.promise);
    const thirdLoad = pager.load();
    const fourthLoad = pager.load();
    third.reject(new Error("stale failure"));
    await expect(thirdLoad).resolves.toBe(false);
    expect(onError).not.toHaveBeenCalled();
    fourth.resolve(pageResponse({ page: 2, label: "fresh" }));
    await expect(fourthLoad).resolves.toBe(true);
    expect(pager.loading.value).toBe(false);
  });

  it("converges to the last page when the server returns an out-of-range page", async () => {
    const { pager, fetchPage, applyPage } = setup();
    fetchPage
      .mockResolvedValueOnce(pageResponse({ page: 5, total: 30, totalPages: 3, label: "out-of-range" }))
      .mockResolvedValueOnce(pageResponse({ page: 3, total: 30, totalPages: 3, label: "last" }));

    await expect(pager.load()).resolves.toBe(true);
    expect(fetchPage).toHaveBeenNthCalledWith(1, 1, 10);
    expect(fetchPage).toHaveBeenNthCalledWith(2, 3, 10);
    expect(applyPage).toHaveBeenCalledTimes(1);
    expect(applyPage).toHaveBeenCalledWith(expect.objectContaining({ label: "last" }));
    expect(pager.page.value).toBe(3);
    expect(pager.loading.value).toBe(false);
  });

  it("does not treat an empty result as out-of-range", async () => {
    const { pager, fetchPage } = setup();
    fetchPage.mockResolvedValueOnce(pageResponse({ page: 1, total: 0, totalPages: 1 }));
    await expect(pager.load()).resolves.toBe(true);
    expect(fetchPage).toHaveBeenCalledTimes(1);
  });

  it("cancelPending invalidates the in-flight request and clears loading", async () => {
    const { pager, fetchPage, applyPage } = setup();
    const pending = deferred<TestPage>();
    fetchPage.mockReturnValueOnce(pending.promise);

    const loadPromise = pager.load();
    expect(pager.loading.value).toBe(true);
    pager.cancelPending();
    expect(pager.loading.value).toBe(false);

    pending.resolve(pageResponse({ label: "cancelled" }));
    await expect(loadPromise).resolves.toBe(false);
    expect(applyPage).not.toHaveBeenCalled();
    expect(pager.loading.value).toBe(false);

    fetchPage.mockResolvedValueOnce(pageResponse({ label: "fresh" }));
    await expect(pager.load()).resolves.toBe(true);
    expect(pager.loaded.value).toBe(true);
  });

  it("clamps setPage within [1, totalPages], skips unchanged pages and loads changes", async () => {
    const { pager, fetchPage } = setup();
    fetchPage.mockResolvedValueOnce(pageResponse({ page: 1, total: 30, totalPages: 3 }));
    await pager.load();
    fetchPage.mockClear();

    pager.setPage(1);
    expect(fetchPage).not.toHaveBeenCalled();

    fetchPage.mockResolvedValueOnce(pageResponse({ page: 2, total: 30, totalPages: 3 }));
    pager.setPage(2);
    await flushPromises();
    expect(fetchPage).toHaveBeenCalledWith(2, 10);
    expect(pager.page.value).toBe(2);

    fetchPage.mockResolvedValueOnce(pageResponse({ page: 1, total: 30, totalPages: 3 }));
    pager.setPage(-5);
    await flushPromises();
    expect(fetchPage).toHaveBeenLastCalledWith(1, 10);
    expect(pager.page.value).toBe(1);

    fetchPage.mockResolvedValueOnce(pageResponse({ page: 3, total: 30, totalPages: 3 }));
    pager.setPage(99);
    await flushPromises();
    expect(fetchPage).toHaveBeenLastCalledWith(3, 10);
    expect(pager.page.value).toBe(3);
  });

  it("resets the page without fetching", () => {
    const { pager, fetchPage } = setup();
    pager.page.value = 4;
    pager.resetPage();
    expect(pager.page.value).toBe(1);
    expect(fetchPage).not.toHaveBeenCalled();
  });

  it("updates page size through the ui store, resets page and reloads", async () => {
    const ui = useUiStore();
    const { pager, fetchPage } = setup();
    fetchPage.mockResolvedValueOnce(pageResponse({ page: 3, total: 40, totalPages: 4 }));
    await pager.load();
    expect(pager.page.value).toBe(3);
    fetchPage.mockClear();

    fetchPage.mockResolvedValueOnce(pageResponse({ page: 1, pageSize: 20, total: 40, totalPages: 2 }));
    pager.setPageSize(20);
    await flushPromises();
    expect(ui.pageSize).toBe(20);
    expect(window.localStorage.getItem("dailypaper.pageSize")).toBe("20");
    expect(fetchPage).toHaveBeenCalledWith(1, 20);
    expect(pager.page.value).toBe(1);

    fetchPage.mockClear();
    pager.setPageSize(20);
    expect(fetchPage).not.toHaveBeenCalled();
  });

  it("leaves the ui page size unchanged for unsupported values", async () => {
    const ui = useUiStore();
    const { pager, fetchPage } = setup();
    pager.setPageSize(99);
    await flushPromises();
    expect(ui.pageSize).toBe(10);
    expect(window.localStorage.getItem("dailypaper.pageSize")).toBeNull();
    expect(fetchPage).toHaveBeenCalledWith(1, 10);
  });
});

describe("usePagedRequest error handling during refresh", () => {
  it("keeps previous data loaded when a subsequent load fails", async () => {
    const { pager, fetchPage, onError } = setup();
    await pager.load();
    fetchPage.mockRejectedValueOnce(new Error("offline"));
    await expect(pager.load()).resolves.toBe(false);
    expect(onError).toHaveBeenCalledWith(expect.any(Error));
    expect(pager.loaded.value).toBe(true);
    expect(pager.total.value).toBe(25);
  });
});
