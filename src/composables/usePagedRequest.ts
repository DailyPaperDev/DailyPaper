import { computed, ref } from "vue";
import type { PageInfo } from "../types/api";
import { useUiStore } from "../stores/ui";

interface PagedRequestOptions<TPage extends PageInfo> {
  fetchPage: (page: number, pageSize: number) => Promise<TPage>;
  applyPage: (response: TPage) => void;
  onError: (cause: unknown) => void;
  pageSize?: number;
}

/**
 * Shared server-side pagination state and request sequencing for list pages.
 * Stale responses are ignored, out-of-range pages converge to the last page,
 * and page-size changes are persisted through the ui store.
 */
export function usePagedRequest<TPage extends PageInfo>(options: PagedRequestOptions<TPage>) {
  const ui = useUiStore();
  const page = ref(1);
  const total = ref(0);
  const totalPages = ref(1);
  const loading = ref(false);
  const loaded = ref(false);
  let requestSeq = 0;

  const hasPrev = computed<boolean>(() => page.value > 1);
  const hasNext = computed<boolean>(() => page.value < totalPages.value);

  async function load(): Promise<boolean> {
    const seq = ++requestSeq;
    loading.value = true;
    try {
      const pageSize = options.pageSize ?? ui.pageSize;
      const response = await options.fetchPage(page.value, pageSize);
      if (seq !== requestSeq) return false;
      if (response.total > 0 && response.page > response.totalPages) {
        page.value = response.totalPages;
        return await load();
      }
      options.applyPage(response);
      total.value = response.total;
      totalPages.value = response.totalPages;
      page.value = response.page;
      loaded.value = true;
      return true;
    } catch (cause) {
      if (seq !== requestSeq) return false;
      options.onError(cause);
      return false;
    } finally {
      if (seq === requestSeq) loading.value = false;
    }
  }

  function resetPage(): void {
    page.value = 1;
  }

  /** Ignore an in-flight response, e.g. while a debounced query is typing. */
  function cancelPending(): void {
    requestSeq += 1;
    loading.value = false;
  }

  function setPage(value: number): void {
    const next = Math.max(1, Math.min(totalPages.value, value));
    if (next === page.value) return;
    page.value = next;
    void load();
  }

  function setPageSize(value: number): void {
    if (options.pageSize !== undefined) return;
    if (value === ui.pageSize) return;
    ui.setPageSize(value);
    page.value = 1;
    void load();
  }

  return {
    page,
    total,
    totalPages,
    loading,
    loaded,
    hasPrev,
    hasNext,
    load,
    cancelPending,
    resetPage,
    setPage,
    setPageSize,
  };
}
