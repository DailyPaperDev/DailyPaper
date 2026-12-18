import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { hiddenCountIn, sortByInterest } from "../domain";
import { ensureDailyRecommendationApi } from "../services/daily";
import type { DailyRecommendation, Paper, RecommendationOrder } from "../types/api";
import { useContentStore } from "./content";
import { useUiStore } from "./ui";

export const useRecommendationStore = defineStore("recommendation", () => {
  const content = useContentStore();
  const ui = useUiStore();

  const dailyDate = ref<string | null>(null);
  const recommendMessage = ref("");
  const dailyLoading = ref(false);
  const recommendOrder = ref<RecommendationOrder | null>(null);

  const records = computed<DailyRecommendation[]>(() => content.dailyRecommendations);
  const record = computed<DailyRecommendation | null>(() => content.selectedDailyRecord(dailyDate.value));
  const complete = computed<boolean>(() => content.isDailyComplete(record.value));
  const recommended = computed<Paper[]>(() => {
    if (!record.value || !Array.isArray(record.value.recommendedIds)) return [];
    return record.value.recommendedIds
      .map((paperId) => content.paperById(paperId))
      .filter((paper): paper is Paper => Boolean(paper));
  });
  const incompleteShown = computed<Paper[]>(() => {
    const ratings = content.feedback?.ratings || {};
    return ui.showHidden ? recommended.value : recommended.value.filter((paper) => ratings[paper.id] !== 1);
  });
  const order = computed<RecommendationOrder | null>(() => {
    if (!record.value || !complete.value) return null;
    if (recommendOrder.value?.date === record.value.date) return recommendOrder.value;
    return buildOrder(record.value);
  });
  const recommendedShown = computed<Paper[]>(() => {
    if (!complete.value || !order.value) return [];
    const ratings = content.feedback?.ratings || {};
    return order.value.todayIds
      .map((paperId) => content.paperById(paperId))
      .filter((paper): paper is Paper => Boolean(paper))
      .filter((paper) => ui.showHidden || ratings[paper.id] !== 1);
  });
  const others = computed<Paper[]>(() => {
    if (!complete.value || !order.value) return [];
    const ratings = content.feedback?.ratings || {};
    return order.value.otherIds
      .map((paperId) => content.paperById(paperId))
      .filter((paper): paper is Paper => Boolean(paper))
      .filter((paper) => ui.showHidden || ratings[paper.id] !== 1);
  });
  const title = computed<string>(() => record.value ? `每日推荐 · ${record.value.date}` : "每日推荐");
  const meta = computed<string>(() => {
    if (!record.value) return `论文池 ${content.papers.length} 篇`;
    if (!Array.isArray(record.value.recommendedIds)) return `当日收集 ${record.value.poolCount} 篇`;
    if (!complete.value) return `今日推荐 ${incompleteShown.value.length} 篇 · 当日收集 ${record.value.poolCount} 篇`;
    return `当日收集 ${record.value.poolCount} 篇 · 今日推荐 ${recommendedShown.value.length} 篇 · 其他 ${others.value.length} 篇`;
  });
  const hasGroups = computed<boolean>(() => {
    if (!record.value || !Array.isArray(record.value.recommendedIds)) return false;
    return complete.value ? (recommendedShown.value.length > 0 || others.value.length > 0) : incompleteShown.value.length > 0;
  });
  const showEmpty = computed<boolean>(() => !hasGroups.value);
  const hiddenRecommended = computed<number>(() => hiddenCountIn(recommended.value, content.feedback?.ratings || {}));
  const hiddenAll = computed<number>(() => hiddenCountIn(content.papers, content.feedback?.ratings || {}));

  function buildOrder(source: DailyRecommendation): RecommendationOrder {
    const context = content.rankingContext;
    if (!context || !source.recommendedIds) return { date: source.date, todayIds: [], otherIds: [] };
    const ratings = context.ratings;
    const recommendedPapers = source.recommendedIds
      .map((paperId) => content.paperById(paperId))
      .filter((paper): paper is Paper => Boolean(paper));
    const recommendedShownPapers = sortByInterest(
      ui.showHidden ? recommendedPapers : recommendedPapers.filter((paper) => ratings[paper.id] !== 1),
      context,
    );
    const recommendedSet = new Set(source.recommendedIds);
    const otherPapers = sortByInterest(
      content.papers.filter((paper) => (
        !recommendedSet.has(paper.id) && (ui.showHidden || ratings[paper.id] !== 1)
      )),
      context,
    );
    return {
      date: source.date,
      todayIds: recommendedShownPapers.map((paper) => paper.id),
      otherIds: otherPapers.map((paper) => paper.id),
    };
  }

  function rebuildOrder(): void {
    if (!record.value || !complete.value) {
      recommendOrder.value = null;
      return;
    }
    recommendOrder.value = buildOrder(record.value);
  }

  async function ensureDailyRecommendation(): Promise<boolean> {
    if (!record.value || Array.isArray(record.value.recommendedIds) || dailyLoading.value) return false;
    dailyLoading.value = true;
    try {
      const result = await ensureDailyRecommendationApi(record.value.date);
      content.applyData(result);
      recommendMessage.value = "";
      return true;
    } catch (error) {
      recommendMessage.value = `生成每日推荐失败：${error instanceof Error ? error.message : String(error)}`;
      return false;
    } finally {
      dailyLoading.value = false;
    }
  }

  async function setDailyDate(value: string): Promise<void> {
    dailyDate.value = value;
    await ensureDailyRecommendation();
    rebuildOrder();
    window.scrollTo({ top: 0, behavior: "instant" });
  }

  return {
    dailyDate,
    recommendMessage,
    dailyLoading,
    recommendOrder,
    records,
    record,
    complete,
    recommended,
    incompleteShown,
    recommendedShown,
    others,
    title,
    meta,
    hasGroups,
    showEmpty,
    hiddenRecommended,
    hiddenAll,
    rebuildOrder,
    ensureDailyRecommendation,
    setDailyDate,
  };
});
