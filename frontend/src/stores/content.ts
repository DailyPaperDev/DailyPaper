import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { contentSignature } from "../domain/signature";
import type {
  AppData,
  DailyRecommendation,
  Favorite,
  FeedbackState,
  Paper,
  RankingContext,
  RecommendationInfo,
  RecommendationProfile,
  Run,
  StateResponse,
} from "../types/api";

export const useContentStore = defineStore("content", () => {
  const data = ref<AppData | null>(null);
  const dataSignature = ref("");

  const papers = computed<Paper[]>(() => data.value?.papers || []);
  const runs = computed<Run[]>(() => data.value?.runs || []);
  const feedback = computed<FeedbackState | null>(() => data.value?.feedback || null);
  const recommendation = computed<RecommendationInfo | null>(() => data.value?.recommendation || null);
  const recommendationProfile = computed<RecommendationProfile | null>(() => data.value?.recommendationProfile || null);
  const dailyRecommendations = computed<DailyRecommendation[]>(() => data.value?.dailyRecommendations || []);
  const favorites = computed<Favorite[]>(() => data.value?.favorites || []);
  const rankingContext = computed<RankingContext | null>(() => {
    if (!data.value) return null;
    return {
      ratings: data.value.feedback.ratings,
      recommendation: data.value.recommendation,
    };
  });

  function applyData(next: AppData | StateResponse): void {
    data.value = next;
    dataSignature.value = contentSignature(next);
  }

  function paperById(paperId: string): Paper | null {
    return data.value?.papers.find((paper) => paper.id === paperId) || null;
  }

  function favoriteRecord(paperId: string): Favorite | null {
    return (data.value?.favorites || []).find((item) => item.paperId === paperId) || null;
  }

  const favoritePapers = computed<Paper[]>(() => (
    favorites.value.map((item) => paperById(item.paperId)).filter((paper): paper is Paper => Boolean(paper))
  ));

  function selectedDailyRecord(dailyDate: string | null): DailyRecommendation | null {
    const records = dailyRecommendations.value;
    if (!records.length) return null;
    if (dailyDate) {
      const requested = records.find((record) => record.date === dailyDate);
      if (requested) return requested;
    }
    return records[0];
  }

  function isDailyComplete(record: DailyRecommendation | null): boolean {
    const ratings = data.value?.feedback.ratings;
    return Boolean(
      record
      && ratings
      && Array.isArray(record.recommendedIds)
      && record.recommendedIds.every((paperId) => ratings[paperId] !== undefined),
    );
  }

  return {
    data,
    dataSignature,
    papers,
    runs,
    feedback,
    recommendation,
    recommendationProfile,
    dailyRecommendations,
    favorites,
    rankingContext,
    favoritePapers,
    applyData,
    paperById,
    favoriteRecord,
    selectedDailyRecord,
    isDailyComplete,
  };
});
