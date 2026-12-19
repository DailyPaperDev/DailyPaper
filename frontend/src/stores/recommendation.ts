import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { fetchRecommendationPageApi } from "../services/recommendation";
import { ensureDailyRecommendationApi } from "../services/daily";
import type { DailyRecommendation, Paper, RecommendationRecordSummary, RecommendationSection } from "../types/api";
import { useContentStore } from "./content";
import { useUiStore } from "./ui";

export const useRecommendationStore = defineStore("recommendation", () => {
  const content = useContentStore();
  const ui = useUiStore();

  const dailyDate = ref<string | null>(null);
  const recommendMessage = ref("");
  const dailyLoading = ref(false);
  const loading = ref(false);
  const loaded = ref(false);
  const page = ref(1);
  const pageSize = computed<number>(() => ui.pageSize);
  const total = ref(0);
  const totalPages = ref(1);
  const records = ref<RecommendationRecordSummary[]>([]);
  const record = ref<DailyRecommendation | null>(null);
  const complete = ref(false);
  const hasRecommended = ref(false);
  const hasGroups = ref(false);
  const showEmpty = ref(true);
  const emptyKind = ref("no-papers");
  const meta = ref("论文池 0 篇");
  const paperCount = ref(0);
  const hiddenRecommended = ref(0);
  const hiddenAll = ref(0);
  const todayVisible = ref(0);
  const othersVisible = ref(0);
  const recommendedVisible = ref(0);
  const pageSections = ref<RecommendationSection[]>([]);
  const pagePaperIds = ref<string[]>([]);
  let requestSeq = 0;
  let ensureInFlight = false;

  const sections = computed<RecommendationSection[]>(() => (
    pageSections.value.map((section) => ({
      ...section,
      items: section.items
        .map((paper) => content.paperById(paper.id) || content.rememberPaper(paper))
        .filter((paper): paper is Paper => Boolean(paper)),
    }))
  ));
  const title = computed<string>(() => (record.value ? `每日推荐 · ${record.value.date}` : "每日推荐"));
  const hasPrev = computed<boolean>(() => page.value > 1);
  const hasNext = computed<boolean>(() => page.value < totalPages.value);

  async function fetchPage(): Promise<boolean> {
    const seq = ++requestSeq;
    loading.value = true;
    try {
      const response = await fetchRecommendationPageApi({
        date: dailyDate.value,
        page: page.value,
        pageSize: ui.pageSize,
        showHidden: ui.showHidden,
      });
      if (seq !== requestSeq) return false;
      if (response.total > 0 && response.page > response.totalPages) {
        page.value = response.totalPages;
        return await fetchPage();
      }
      content.applyPage(response);
      dailyDate.value = response.date;
      records.value = response.records;
      record.value = response.record;
      complete.value = response.complete;
      hasRecommended.value = response.hasRecommended;
      hasGroups.value = response.hasGroups;
      showEmpty.value = response.showEmpty;
      emptyKind.value = response.emptyKind;
      meta.value = response.meta;
      paperCount.value = response.paperCount;
      hiddenRecommended.value = response.hiddenRecommended;
      hiddenAll.value = response.hiddenAll;
      todayVisible.value = response.todayVisible;
      othersVisible.value = response.othersVisible;
      recommendedVisible.value = response.recommendedVisible;
      total.value = response.total;
      totalPages.value = response.totalPages;
      page.value = response.page;
      pageSections.value = response.sections;
      pagePaperIds.value = response.sections.flatMap((section) => section.items.map((paper) => paper.id));
      loaded.value = true;
      return true;
    } catch (cause) {
      if (seq !== requestSeq) return false;
      recommendMessage.value = `读取每日推荐失败：${cause instanceof Error ? cause.message : String(cause)}`;
      return false;
    } finally {
      if (seq === requestSeq) loading.value = false;
    }
  }

  async function ensureDailyRecommendation(): Promise<boolean> {
    if (dailyLoading.value || ensureInFlight) return false;
    const fetched = await fetchPage();
    if (!fetched) return false;
    if (record.value && Array.isArray(record.value.recommendedIds)) return false;
    if (!record.value || !record.value.date) return false;
    ensureInFlight = true;
    dailyLoading.value = true;
    try {
      const result = await ensureDailyRecommendationApi(record.value.date);
      recommendMessage.value = "";
      await fetchPage();
      return Boolean(result.recommendedIds);
    } catch (error) {
      recommendMessage.value = `生成每日推荐失败：${error instanceof Error ? error.message : String(error)}`;
      return false;
    } finally {
      ensureInFlight = false;
      dailyLoading.value = false;
    }
  }

  async function reload(): Promise<void> {
    if (!loaded.value) return;
    await fetchPage();
  }

  async function setDailyDate(value: string): Promise<void> {
    dailyDate.value = value;
    page.value = 1;
    await fetchPage();
    if (record.value && record.value.recommendedIds === null) {
      await ensureDailyRecommendation();
    }
    window.scrollTo({ top: 0, behavior: "instant" });
  }

  function setPage(value: number): void {
    const next = Math.max(1, Math.min(totalPages.value, value));
    if (next === page.value) return;
    page.value = next;
    void fetchPage();
  }

  function setPageSize(value: number): void {
    if (value === ui.pageSize) return;
    ui.setPageSize(value);
    page.value = 1;
    void fetchPage();
  }

  function rebuildOrder(): void {
    // Server computes and freezes groups/order; reload only when needed by callers.
  }

  return {
    dailyDate,
    recommendMessage,
    dailyLoading,
    loading,
    loaded,
    page,
    pageSize,
    total,
    totalPages,
    records,
    record,
    complete,
    hasRecommended,
    hasGroups,
    showEmpty,
    emptyKind,
    meta,
    paperCount,
    hiddenRecommended,
    hiddenAll,
    todayVisible,
    othersVisible,
    recommendedVisible,
    sections,
    title,
    hasPrev,
    hasNext,
    ensureDailyRecommendation,
    setDailyDate,
    setPage,
    setPageSize,
    reload,
    rebuildOrder,
  };
});
