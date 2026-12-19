import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { parseQuery } from "../domain";
import { fetchPoolPageApi } from "../services/archive";
import type { ArchiveScope, ArchiveSort, Paper, PoolDateOption, PoolPageResponse, Run } from "../types/api";
import { useContentStore } from "./content";
import { useUiStore } from "./ui";

export const useArchiveStore = defineStore("archive", () => {
  const content = useContentStore();
  const ui = useUiStore();

  const date = ref<string | null>(null);
  const scope = computed<ArchiveScope>(() => (date.value ? "day" : "all"));
  const query = ref("");
  const journal = ref("all");
  const availability = ref("all");
  const sort = ref<ArchiveSort>("published");
  const tokens = ref<string[]>([]);
  const page = ref(1);
  const total = ref(0);
  const totalPages = ref(1);
  const baseTotal = ref(0);
  const eligibleTotal = ref(0);
  const poolTotal = ref(0);
  const hiddenScope = ref(0);
  const dateOptions = ref<PoolDateOption[]>([{ value: "", label: "全部日期（0）", count: 0 }]);
  const journalOptions = ref<Array<{ value: string; label: string }>>([{ value: "all", label: "全部期刊（0）" }]);
  const runLine = ref("");
  const runs = ref<Run[]>([]);
  const pagePaperIds = ref<string[]>([]);
  const loaded = ref(false);
  const loading = ref(false);
  const error = ref("");
  let requestSeq = 0;
  let queryTimer: number | undefined;

  // The pool is complete: even 1-star ("不感兴趣") papers stay visible in place.
  const visiblePapers = computed<Paper[]>(() => {
    const papers: Paper[] = [];
    for (const id of pagePaperIds.value) {
      const paper = content.paperById(id);
      if (paper) papers.push(paper);
    }
    return papers;
  });
  const pageSize = computed<number>(() => ui.pageSize);
  const hasPrev = computed<boolean>(() => page.value > 1);
  const hasNext = computed<boolean>(() => page.value < totalPages.value);

  function applyResponse(response: PoolPageResponse): void {
    date.value = response.date;
    query.value = response.query;
    journal.value = response.journal;
    availability.value = response.availability;
    sort.value = response.sort;
    tokens.value = response.tokens;
    content.applyPage(response);
    runs.value = response.runs;
    if (content.bootstrap) content.bootstrap.runs = response.runs;
    dateOptions.value = response.dateOptions;
    journalOptions.value = response.journalOptions;
    runLine.value = response.runLine;
    baseTotal.value = response.baseTotal;
    eligibleTotal.value = response.eligibleTotal;
    poolTotal.value = response.poolTotal;
    hiddenScope.value = response.hiddenScope;
    total.value = response.total;
    totalPages.value = response.totalPages;
    page.value = response.page;
    pagePaperIds.value = response.items.map((paper) => paper.id);
  }

  async function load(): Promise<void> {
    const seq = ++requestSeq;
    loading.value = true;
    error.value = "";
    try {
      const response = await fetchPoolPageApi({
        date: date.value,
        q: query.value,
        journal: journal.value,
        availability: availability.value,
        sort: sort.value,
        page: page.value,
        pageSize: ui.pageSize,
      });
      if (seq !== requestSeq) return;
      if (response.total > 0 && response.page > response.totalPages) {
        page.value = response.totalPages;
        await load();
        return;
      }
      applyResponse(response);
      loaded.value = true;
    } catch (cause) {
      if (seq !== requestSeq) return;
      error.value = cause instanceof Error ? cause.message : String(cause);
    } finally {
      if (seq === requestSeq) loading.value = false;
    }
  }

  function ensureDefaults(): void {
    if (!loaded.value) void load();
  }

  function setDate(value: string | null): void {
    date.value = value && value.trim() ? value : null;
    page.value = 1;
    void load();
  }

  function setQuery(value: string): void {
    query.value = value;
    tokens.value = parseQuery(value);
    page.value = 1;
    if (queryTimer) window.clearTimeout(queryTimer);
    queryTimer = window.setTimeout(() => {
      queryTimer = undefined;
      void load();
    }, 180);
  }

  function setJournal(value: string): void {
    journal.value = value;
    page.value = 1;
    void load();
  }

  function setSort(value: ArchiveSort): void {
    sort.value = value;
    page.value = 1;
    void load();
  }

  function resetFilters(): void {
    if (queryTimer) {
      window.clearTimeout(queryTimer);
      queryTimer = undefined;
    }
    query.value = "";
    tokens.value = [];
    journal.value = "all";
    availability.value = "all";
    sort.value = "published";
    page.value = 1;
    void load();
  }

  function setPage(value: number): void {
    const next = Math.max(1, Math.min(totalPages.value, value));
    if (next === page.value) return;
    page.value = next;
    void load();
  }

  function setPageSize(value: number): void {
    if (value === ui.pageSize) return;
    ui.setPageSize(value);
    page.value = 1;
    void load();
  }

  function reload(): void {
    if (loaded.value) void load();
  }

  function rebuild(): void {
    // Server keeps ordering/filtering authoritative; reload when visible.
    reload();
  }

  return {
    date,
    scope,
    query,
    journal,
    availability,
    sort,
    tokens,
    page,
    pageSize,
    total,
    totalPages,
    baseTotal,
    eligibleTotal,
    poolTotal,
    hiddenScope,
    dateOptions,
    journalOptions,
    runLine,
    runs,
    loaded,
    loading,
    error,
    visiblePapers,
    hasPrev,
    hasNext,
    ensureDefaults,
    setDate,
    setQuery,
    setJournal,
    setSort,
    setPage,
    setPageSize,
    resetFilters,
    reload,
    rebuild,
  };
});
