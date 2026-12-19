import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { parseQuery } from "../domain";
import { fetchArchivePageApi } from "../services/archive";
import type { ArchivePageResponse, ArchiveScope, ArchiveSort, Paper, Run } from "../types/api";
import { useContentStore } from "./content";
import { useUiStore } from "./ui";

export const useArchiveStore = defineStore("archive", () => {
  const content = useContentStore();
  const ui = useUiStore();

  const date = ref<string | null>(null);
  const scope = ref<ArchiveScope>("day");
  const query = ref("");
  const journal = ref("all");
  const availability = ref("all");
  const sort = ref<ArchiveSort>("interest");
  const tokens = ref<string[]>([]);
  const page = ref(1);
  const total = ref(0);
  const totalPages = ref(1);
  const baseTotal = ref(0);
  const eligibleTotal = ref(0);
  const hiddenScope = ref(0);
  const journalOptions = ref<Array<{ value: string; label: string }>>([{ value: "all", label: "全部期刊（0）" }]);
  const runLine = ref("");
  const runs = ref<Run[]>([]);
  const pagePaperIds = ref<string[]>([]);
  const loaded = ref(false);
  const loading = ref(false);
  const error = ref("");
  let requestSeq = 0;
  let queryTimer: number | undefined;

  const visiblePapers = computed<Paper[]>(() => {
    const papers: Paper[] = [];
    for (const id of pagePaperIds.value) {
      const paper = content.paperById(id);
      if (!paper) continue;
      if (!ui.showHidden && content.ratingOf(id) === 1) continue;
      papers.push(paper);
    }
    return papers;
  });
  const pageSize = computed<number>(() => ui.pageSize);
  const hasPrev = computed<boolean>(() => page.value > 1);
  const hasNext = computed<boolean>(() => page.value < totalPages.value);

  function applyResponse(response: ArchivePageResponse): void {
    scope.value = response.scope;
    date.value = response.date;
    query.value = response.query;
    journal.value = response.journal;
    availability.value = response.availability;
    sort.value = response.sort;
    tokens.value = response.tokens;
    content.applyPage(response);
    runs.value = response.runs;
    if (content.bootstrap) content.bootstrap.runs = response.runs;
    journalOptions.value = response.journalOptions;
    runLine.value = response.runLine;
    baseTotal.value = response.baseTotal;
    eligibleTotal.value = response.eligibleTotal;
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
      const response = await fetchArchivePageApi({
        scope: scope.value,
        date: date.value,
        q: query.value,
        journal: journal.value,
        availability: availability.value,
        sort: sort.value,
        page: page.value,
        pageSize: ui.pageSize,
        showHidden: ui.showHidden,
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
    if (date.value) {
      void load();
      return;
    }
    const latest = content.meta.latestRun || content.runs[0]?.date || null;
    date.value = latest;
    void load();
  }

  function setDate(value: string): void {
    date.value = value;
    scope.value = "day";
    page.value = 1;
    void load();
  }

  function setScope(value: ArchiveScope): void {
    scope.value = value;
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
    sort.value = "interest";
    page.value = 1;
    void load();
  }

  function showAllHistory(): void {
    scope.value = "all";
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

  function markHiddenLocally(): void {
    if (total.value > 0) total.value -= 1;
    if (eligibleTotal.value > 0) eligibleTotal.value -= 1;
    hiddenScope.value += 1;
    totalPages.value = total.value > 0 ? Math.max(1, Math.ceil(total.value / ui.pageSize)) : 1;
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
    hiddenScope,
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
    setScope,
    setQuery,
    setJournal,
    setSort,
    setPage,
    setPageSize,
    resetFilters,
    showAllHistory,
    markHiddenLocally,
    reload,
    rebuild,
  };
});
