import { errorMessage } from "../domain";
import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { parseQuery } from "../domain";
import { normalizePoolKeywords, type PoolRouteState } from "../domain/urlState";
import { usePagedRequest } from "../composables/usePagedRequest";
import { fetchPoolPageApi } from "../services/pool";
import type { Paper, PoolDateOption, PoolPageResponse, PoolSort } from "../types/api";
import { useContentStore } from "./content";
import { translate as t } from "../i18n";

export const usePoolStore = defineStore("pool", () => {
  const content = useContentStore();

  const date = ref<string | null>(null);
  const query = ref("");
  const keywords = ref<string[]>([]);
  const keyword = computed(() => keywords.value[0] ?? "");
  const journal = ref("all");
  const published = ref("");
  const sort = ref<PoolSort>("published");
  const tokens = ref<string[]>([]);
  const baseTotal = ref(0);
  const dateOptions = ref<PoolDateOption[]>([{ value: "", label: "", count: 0 }]);
  const journalOptions = ref<Array<{ value: string; label: string }>>([{ value: "all", label: "" }]);
  const localizedDateOptions = computed(() => dateOptions.value.map((option) => ({
    ...option,
    label: option.value
      ? t("pool.dateOption", { date: option.value, count: option.count })
      : t("pool.allDates", { count: option.count }),
  })));
  const localizedJournalOptions = computed(() => journalOptions.value.map((option) => {
    if (option.value === "all") {
      return { ...option, label: t("pool.allJournals", { count: baseTotal.value }) };
    }
    const match = /（(\d+)）$/.exec(option.label);
    const count = match ? Number.parseInt(match[1], 10) : 0;
    return { ...option, label: t("pool.journalOption", { journal: option.value, count }) };
  }));
  const pagePaperIds = ref<string[]>([]);
  const error = ref("");
  let queryTimer: number | undefined;

  // The pool is complete: even 1-star ("不感兴趣") papers stay visible in place.
  const visiblePapers = computed<Paper[]>(() => pagePaperIds.value
    .map((id) => content.paperById(id))
    .filter((paper): paper is Paper => Boolean(paper)));

  function applyResponse(response: PoolPageResponse): void {
    date.value = response.date;
    query.value = response.query;
    keywords.value = normalizePoolKeywords(
      response.keywords?.length ? response.keywords : (response.keyword ? [response.keyword] : []),
    );
    journal.value = response.journal;
    published.value = response.published || "";
    sort.value = response.sort;
    tokens.value = response.tokens;
    content.applyPage(response);
    dateOptions.value = response.dateOptions;
    journalOptions.value = response.journalOptions;
    baseTotal.value = response.baseTotal;
    pagePaperIds.value = response.items.map((paper) => paper.id);
  }

  const pager = usePagedRequest<PoolPageResponse>({
    fetchPage: (page, pageSize) => {
      error.value = "";
      const activeKeywords = keywords.value;
      return fetchPoolPageApi({
        date: date.value,
        q: query.value,
        keyword: activeKeywords.length === 1 ? activeKeywords[0] : "",
        ...(activeKeywords.length > 1 ? { keywords: [...activeKeywords] } : {}),
        journal: journal.value,
        published: published.value,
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
  const {
    page, total, totalPages, loading, loaded, hasPrev, hasNext, load, cancelPending, resetPage,
    setPage, setPageSize,
  } = pager;

  function setDate(value: string | null): void {
    date.value = value && value.trim() ? value : null;
    resetPage();
    void load();
  }

  function applyRouteState(next: PoolRouteState): void {
    if (queryTimer) {
      window.clearTimeout(queryTimer);
      queryTimer = undefined;
    }
    date.value = next.date;
    query.value = next.query;
    keywords.value = normalizePoolKeywords(
      next.keywords?.length ? next.keywords : (next.keyword ? [next.keyword] : []),
    );
    journal.value = next.journal;
    published.value = next.published;
    sort.value = next.sort;
    tokens.value = parseQuery(next.query);
    page.value = Math.max(1, next.page);
    void load();
  }

  function setKeyword(value: string): void {
    setKeywords(value ? [value] : []);
  }

  function setKeywords(values: string[]): void {
    keywords.value = normalizePoolKeywords(values);
    resetPage();
    void load();
  }

  function addKeyword(value: string): boolean {
    const next = normalizePoolKeywords([...keywords.value, value]);
    if (next.length === keywords.value.length) return false;
    keywords.value = next;
    resetPage();
    void load();
    return true;
  }

  function removeKeyword(value: string): void {
    const target = normalizePoolKeywords([value])[0]?.toLocaleLowerCase();
    if (!target) return;
    const next = keywords.value.filter((item) => item.toLocaleLowerCase() !== target);
    if (next.length === keywords.value.length) return;
    keywords.value = next;
    resetPage();
    void load();
  }

  function clearKeywords(): void {
    if (!keywords.value.length) return;
    keywords.value = [];
    resetPage();
    void load();
  }

  function setQuery(value: string): void {
    query.value = value;
    tokens.value = parseQuery(value);
    resetPage();
    if (queryTimer) window.clearTimeout(queryTimer);
    // Ignore a response for the previous query before the debounced load starts.
    cancelPending();
    queryTimer = window.setTimeout(() => {
      queryTimer = undefined;
      void load();
    }, 180);
  }

  function setJournal(value: string): void {
    journal.value = value;
    resetPage();
    void load();
  }

  function setPublished(value: string): void {
    published.value = value.trim();
    resetPage();
    void load();
  }

  function setSort(value: PoolSort): void {
    sort.value = value;
    resetPage();
    void load();
  }

  function resetFilters(): void {
    if (queryTimer) {
      window.clearTimeout(queryTimer);
      queryTimer = undefined;
    }
    query.value = "";
    keywords.value = [];
    tokens.value = [];
    journal.value = "all";
    published.value = "";
    sort.value = "published";
    resetPage();
    void load();
  }

  async function reload(): Promise<void> {
    if (loaded.value) await load();
  }

  return {
    date,
    query,
    keyword,
    keywords,
    journal,
    published,
    sort,
    tokens,
    page,
    total,
    totalPages,
    baseTotal,
    localizedDateOptions,
    localizedJournalOptions,
    loaded,
    loading,
    error,
    visiblePapers,
    hasPrev,
    hasNext,
    setDate,
    setKeyword,
    setKeywords,
    addKeyword,
    removeKeyword,
    clearKeywords,
    applyRouteState,
    setQuery,
    setJournal,
    setPublished,
    setSort,
    setPage,
    setPageSize,
    resetFilters,
    reload,
  };
});
