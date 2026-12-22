import { appScroller, errorMessage } from "../domain";
import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { usePagedRequest } from "../composables/usePagedRequest";
import { fetchRecommendationPageApi } from "../services/recommendation";
import { ensureDailyRecommendationApi } from "../services/daily";
import type {
  DailyRecommendation,
  Paper,
  RecommendationPageResponse,
  RecommendationRecordSummary,
  RecommendationSection,
} from "../types/api";
import { useContentStore } from "./content";
import { useUiStore } from "./ui";

export const useRecommendationStore = defineStore("recommendation", () => {
  const content = useContentStore();
  const ui = useUiStore();

  const dailyDate = ref<string | null>(null);
  const recommendMessage = ref("");
  const dailyLoading = ref(false);
  const records = ref<RecommendationRecordSummary[]>([]);
  const record = ref<DailyRecommendation | null>(null);
  const hasRecommended = ref(false);
  const hasGroups = ref(false);
  const showEmpty = ref(true);
  const emptyKind = ref("no-papers");
  const meta = ref("论文池 0 篇");
  const hiddenRecommended = ref(0);
  const hiddenAll = ref(0);
  const pageSections = ref<RecommendationSection[]>([]);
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

  function applyResponse(response: RecommendationPageResponse): void {
    content.applyPage(response);
    dailyDate.value = response.date;
    records.value = response.records;
    record.value = response.record;
    hasRecommended.value = response.hasRecommended;
    hasGroups.value = response.hasGroups;
    showEmpty.value = response.showEmpty;
    emptyKind.value = response.emptyKind;
    meta.value = response.meta;
    hiddenRecommended.value = response.hiddenRecommended;
    hiddenAll.value = response.hiddenAll;
    pageSections.value = response.sections;
  }

  const pager = usePagedRequest<RecommendationPageResponse>({
    fetchPage: (page, pageSize) => fetchRecommendationPageApi({
      date: dailyDate.value,
      page,
      pageSize,
      showHidden: ui.showHidden,
    }),
    applyPage: applyResponse,
    onError: (cause) => {
      recommendMessage.value = `读取每日推荐失败：${errorMessage(cause)}`;
    },
  });
  const { page, total, totalPages, loaded, hasPrev, hasNext, load, resetPage, setPage, setPageSize } = pager;

  async function ensureCurrentRecord(): Promise<boolean> {
    if (dailyLoading.value || ensureInFlight) return false;
    if (!record.value || !record.value.date) return false;
    if (Array.isArray(record.value.recommendedIds) && record.value.completed) return false;
    ensureInFlight = true;
    dailyLoading.value = true;
    try {
      const result = await ensureDailyRecommendationApi(record.value.date);
      recommendMessage.value = "";
      await load();
      return Boolean(result.recommendedIds);
    } catch (error) {
      recommendMessage.value = `生成每日推荐失败：${errorMessage(error)}`;
      return false;
    } finally {
      ensureInFlight = false;
      dailyLoading.value = false;
    }
  }

  async function ensureDailyRecommendation(): Promise<boolean> {
    if (dailyLoading.value || ensureInFlight) return false;
    const fetched = await load();
    if (!fetched) return false;
    return ensureCurrentRecord();
  }

  async function applyRouteState(date: string | null, pageNumber: number): Promise<void> {
    dailyDate.value = date && date.trim() ? date.trim() : null;
    page.value = Math.max(1, pageNumber || 1);
    const fetched = await load();
    if (!fetched) return;
    await ensureCurrentRecord();
  }

  async function reload(): Promise<void> {
    if (!loaded.value) return;
    await load();
  }

  async function setDailyDate(value: string): Promise<void> {
    dailyDate.value = value;
    resetPage();
    await load();
    if (record.value
      && (record.value.recommendedIds === null || !record.value.completed)) {
      await ensureCurrentRecord();
    }
    appScroller().scrollTo({ top: 0, behavior: "instant" });
  }

  return {
    dailyDate,
    recommendMessage,
    loaded,
    page,
    total,
    totalPages,
    records,
    record,
    hasRecommended,
    hasGroups,
    showEmpty,
    emptyKind,
    meta,
    hiddenRecommended,
    hiddenAll,
    sections,
    title,
    hasPrev,
    hasNext,
    ensureDailyRecommendation,
    applyRouteState,
    setDailyDate,
    setPage,
    setPageSize,
    reload,
  };
});
