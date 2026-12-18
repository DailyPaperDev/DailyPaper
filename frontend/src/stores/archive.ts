import { defineStore } from "pinia";
import { computed, ref } from "vue";
import {
  allJournals,
  hiddenCountIn,
  parseQuery,
  runRecordCount,
  sortedAndFiltered,
} from "../domain";
import type { ArchiveScope, ArchiveSort, Paper, Run } from "../types/api";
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
  const dailyOrderIds = ref<string[]>([]);

  const runs = computed<Run[]>(() => content.runs);
  const basePapers = computed<Paper[]>(() => {
    if (!content.data) return [];
    const daily = content.papers.filter((paper) => !paper.poolOnly);
    if (scope.value === "all") return daily;
    return daily.filter((paper) => paper.runDate === date.value);
  });
  const eligiblePapers = computed<Paper[]>(() => {
    const ratings = content.feedback?.ratings || {};
    if (ui.showHidden) return basePapers.value;
    return basePapers.value.filter((paper) => ratings[paper.id] !== 1);
  });
  const tokens = computed<string[]>(() => parseQuery(query.value));
  const visiblePapers = computed<Paper[]>(() => {
    const ratings = content.feedback?.ratings || {};
    return dailyOrderIds.value
      .map((paperId) => content.paperById(paperId))
      .filter((paper): paper is Paper => Boolean(paper))
      .filter((paper) => ui.showHidden || ratings[paper.id] !== 1);
  });
  const journalCounts = computed<Map<string, number>>(() => {
    const counts = new Map<string, number>();
    for (const paper of eligiblePapers.value) counts.set(paper.journal, (counts.get(paper.journal) || 0) + 1);
    return counts;
  });
  const journalOptions = computed<Array<{ value: string; label: string }>>(() => {
    const known = allJournals(content.data);
    const ordered = known.filter((name) => journalCounts.value.has(name))
      .concat([...journalCounts.value.keys()].filter((name) => !known.includes(name)).sort());
    return [
      { value: "all", label: `全部期刊（${eligiblePapers.value.length}）` },
      ...ordered.map((name) => ({ value: name, label: `${name}（${journalCounts.value.get(name) || 0}）` })),
    ];
  });
  const runLine = computed<string>(() => {
    if (!content.data) return "";
    if (scope.value === "all") {
      return `全部历史 · ${content.data.runs.length} 期 · ${content.data.papers.length} 篇`;
    }
    const run: Run | undefined = content.data.runs.find((item) => item.date === date.value) || content.data.runs[0];
    return `${date.value} ${run?.label || ""} · 核查 ${run?.checkedJournals?.length || 0} 本期刊 / ${runRecordCount(run)} 条记录`;
  });
  const hiddenScope = computed<number>(() => hiddenCountIn(basePapers.value, content.feedback?.ratings || {}));

  function normalize(): void {
    if (!content.data) return;
    if (!content.data.runs.some((run) => run.date === date.value)) {
      date.value = content.data.meta.latestRun || content.data.runs[0]?.date || null;
    }
    const names = new Set(eligiblePapers.value.map((paper) => paper.journal));
    if (journal.value !== "all" && !names.has(journal.value)) journal.value = "all";
  }

  function rebuild(): void {
    if (!content.data) return;
    normalize();
    const context = content.rankingContext;
    if (!context) return;
    const filtered = sortedAndFiltered(eligiblePapers.value, tokens.value, {
      journal: journal.value,
      availability: availability.value,
      sort: sort.value,
      context,
    });
    dailyOrderIds.value = filtered.map((paper) => paper.id);
  }

  function ensureDefaults(): void {
    if (!content.data) return;
    if (!date.value) date.value = content.data.meta.latestRun || content.data.runs[0]?.date || null;
    rebuild();
  }

  function setDate(value: string): void {
    date.value = value;
    scope.value = "day";
    rebuild();
  }

  function setScope(value: ArchiveScope): void {
    scope.value = value;
    rebuild();
  }

  function setQuery(value: string): void {
    query.value = value;
    rebuild();
  }

  function setJournal(value: string): void {
    journal.value = value;
    rebuild();
  }

  function setSort(value: ArchiveSort): void {
    sort.value = value;
    rebuild();
  }

  function resetFilters(): void {
    query.value = "";
    journal.value = "all";
    availability.value = "all";
    sort.value = "interest";
    rebuild();
  }

  function showAllHistory(): void {
    scope.value = "all";
    rebuild();
  }

  return {
    date,
    scope,
    query,
    journal,
    availability,
    sort,
    dailyOrderIds,
    runs,
    basePapers,
    eligiblePapers,
    tokens,
    visiblePapers,
    journalOptions,
    runLine,
    hiddenScope,
    rebuild,
    ensureDefaults,
    setDate,
    setScope,
    setQuery,
    setJournal,
    setSort,
    resetFilters,
    showAllHistory,
  };
});
