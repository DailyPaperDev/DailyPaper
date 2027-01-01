import { defineStore } from "pinia";
import { computed, reactive, ref } from "vue";
import type {
  AiFeatures,
  BootstrapData,
  FavoritesPageResponse,
  Favorite,
  FavoriteMutationResponse,
  FavoritePdfResponse,
  LibraryPageResponse,
  LocalPdf,
  Paper,
  PoolPageResponse,
  PreferencesResponse,
  RecommendationInfo,
  RecommendationPageResponse,
  RecommendationProfile,
  RatingArchive,
} from "../types/api";

function emptyRecommendation(): RecommendationInfo {
  return {
    hasSignal: false,
    stats: { rated: 0, positive: 0, negative: 0, neutral: 0 },
    scores: {},
    positiveTags: [],
    negativeTags: [],
    signals: { ratings: false, intent: false, ai: false },
  };
}

const DEFAULT_AI_FEATURES: AiFeatures = {
  translation: true,
  insights: true,
  recommendation: true,
  agentFollowUps: true,
  agentMemory: true,
  agentAutoCompact: true,
};

export const useContentStore = defineStore("content", () => {
  const bootstrap = ref<BootstrapData | null>(null);
  const papersById = reactive<Record<string, Paper>>({});
  const paperTitlesById = reactive<Record<string, string>>({});
  const favoritesById = reactive<Record<string, Favorite>>({});
  const localPdfsById = reactive<Record<string, LocalPdf>>({});
  const ratings = reactive<Record<string, number>>({});
  const ratingsLabels = ref<Record<string, string>>({});
  const recommendation = reactive<RecommendationInfo>(emptyRecommendation());
  const recommendationProfile = ref<RecommendationProfile | null>(null);
  const archives = ref<RatingArchive[]>([]);
  const favoriteCount = ref(0);

  const aiConfigured = computed<boolean>(() => Boolean(bootstrap.value?.aiConfigured));
  const aiFeatures = computed<AiFeatures>(() => ({
    ...DEFAULT_AI_FEATURES,
    ...(bootstrap.value?.aiFeatures || {}),
  }));
  const summary = computed(() => bootstrap.value?.summary || null);
  const signature = computed<string>(() => bootstrap.value?.signature || "");
  const ready = computed<boolean>(() => bootstrap.value !== null);

  function applyBootstrap(data: BootstrapData): void {
    bootstrap.value = data;
    favoriteCount.value = data.summary.favoriteCount;
  }

  function setAiFeatures(features: Partial<AiFeatures>): void {
    if (!bootstrap.value) return;
    bootstrap.value.aiFeatures = {
      ...DEFAULT_AI_FEATURES,
      ...(bootstrap.value.aiFeatures || {}),
      ...features,
    };
  }

  function setAiConfigured(value: boolean): void {
    if (bootstrap.value) bootstrap.value.aiConfigured = value;
  }

  function rememberPaper(paper: Paper): Paper {
    const existing = papersById[paper.id];
    if (existing) {
      const libraryMember = Boolean(existing.libraryMember) || Boolean(paper.libraryMember);
      Object.assign(existing, paper);
      if (libraryMember) existing.libraryMember = true;
      return existing;
    }
    papersById[paper.id] = paper;
    return papersById[paper.id];
  }

  function markLibraryMember(paperId: string): void {
    const paper = papersById[paperId];
    if (paper) paper.libraryMember = true;
  }

  function paperById(paperId: string): Paper | null {
    return papersById[paperId] || null;
  }

  function rememberPaperTitle(paperId: string, title: string): void {
    const cleaned = title.trim();
    if (paperId && cleaned) paperTitlesById[paperId] = cleaned;
  }

  function paperTitle(paperId: string): string {
    return papersById[paperId]?.title?.trim() || paperTitlesById[paperId] || "";
  }

  function favoriteRecord(paperId: string): Favorite | null {
    return favoritesById[paperId] || null;
  }

  function localPdf(paperId: string): LocalPdf | null {
    return localPdfsById[paperId] || null;
  }

  function ratingOf(paperId: string): number | null {
    return ratings[paperId] ?? null;
  }

  function setRating(paperId: string, rating: number | null): void {
    if (rating === null || rating === undefined) delete ratings[paperId];
    else ratings[paperId] = rating;
  }

  function setFavoriteRecord(record: Favorite | null, paperId?: string): void {
    const id = record?.paperId || paperId;
    if (!id) return;
    if (record) favoritesById[id] = record;
    else delete favoritesById[id];
  }

  function syncRecordMap<T>(
    target: Record<string, T>,
    paperIds: string[],
    lookup: (paperId: string) => T | undefined,
  ): void {
    const idSet = new Set(paperIds);
    for (const id of Object.keys(target)) {
      if (idSet.has(id)) delete target[id];
    }
    for (const id of idSet) {
      const item = lookup(id);
      if (item) target[id] = item;
    }
  }

  function syncFavoriteRecords(paperIds: string[], records: Favorite[]): void {
    const byId = new Map(records.map((item) => [item.paperId, item]));
    syncRecordMap(favoritesById, paperIds, (id) => byId.get(id));
  }

  function syncLocalPdfs(paperIds: string[], payload: Record<string, LocalPdf>): void {
    syncRecordMap(localPdfsById, paperIds, (id) => payload[id]);
  }

  function applyPage(
    payload: PoolPageResponse | RecommendationPageResponse | FavoritesPageResponse | LibraryPageResponse,
  ): void {
    const rawItems = "items" in payload
      ? payload.items
      : payload.sections.flatMap((section) => section.items);
    const ids = rawItems.map((paper) => rememberPaper(paper).id);
    const idSet = new Set(ids);
    syncFavoriteRecords(ids, payload.favorites || []);
    syncLocalPdfs(ids, payload.localPdfs || {});
    for (const id of ids) {
      if (payload.ratings && id in payload.ratings) ratings[id] = payload.ratings[id];
      else delete ratings[id];
    }
    if (payload.ratingsLabels) ratingsLabels.value = payload.ratingsLabels;
    const info = "recommendation" in payload ? payload.recommendation : undefined;
    if (info) {
      recommendation.hasSignal = Boolean(info.hasSignal);
      recommendation.stats = info.stats || recommendation.stats;
      recommendation.positiveTags = info.positiveTags || [];
      recommendation.negativeTags = info.negativeTags || [];
      recommendation.signals = info.signals || recommendation.signals;
      for (const id of idSet) delete recommendation.scores[id];
      if (info.scores) {
        for (const [id, score] of Object.entries(info.scores)) {
          if (idSet.has(id)) recommendation.scores[id] = score;
        }
      }
    }
  }

  function applyPreferences(prefs: PreferencesResponse): void {
    recommendationProfile.value = prefs.recommendationProfile;
    archives.value = prefs.archives;
    recommendation.hasSignal = prefs.recommendation.hasSignal;
    recommendation.stats = prefs.recommendation.stats;
    recommendation.positiveTags = prefs.recommendation.positiveTags;
    recommendation.negativeTags = prefs.recommendation.negativeTags;
    if (bootstrap.value) {
      bootstrap.value.aiConfigured = prefs.aiConfigured;
      if (prefs.aiFeatures) {
        bootstrap.value.aiFeatures = { ...DEFAULT_AI_FEATURES, ...prefs.aiFeatures };
      }
    }
  }

  function applyFavoriteMutation(result: FavoriteMutationResponse): void {
    setFavoriteRecord(result.favoriteRecord || null, result.paperId);
  }

  function applyFavoritePdf(result: FavoritePdfResponse): void {
    const paper = papersById[result.paperId];
    if (paper) {
      paper.pdfUrl = result.pdfUrl;
      paper.oaUrl = result.oaUrl;
      if (result.pdfCheckedAt) paper.pdfCheckedAt = result.pdfCheckedAt;
    }
    if (result.localPdf) localPdfsById[result.paperId] = result.localPdf;
    else if (!result.downloadError) delete localPdfsById[result.paperId];
  }

  function setLocalPdf(paperId: string, pdf: LocalPdf | null): void {
    if (pdf) localPdfsById[paperId] = pdf;
    else delete localPdfsById[paperId];
  }

  function clearRatings(): void {
    for (const id of Object.keys(ratings)) delete ratings[id];
  }

  function replaceRatings(next: Record<string, number>): void {
    clearRatings();
    for (const [id, rating] of Object.entries(next || {})) ratings[id] = rating;
  }

  function setProfile(profile: RecommendationProfile): void {
    recommendationProfile.value = profile;
  }

  function setFavoriteCount(count: number): void {
    favoriteCount.value = Math.max(0, count);
  }

  function adjustFavoriteCount(delta: number): void {
    favoriteCount.value = Math.max(0, favoriteCount.value + delta);
  }

  return {
    aiConfigured,
    aiFeatures,
    summary,
    signature,
    ready,
    papersById,
    ratingsLabels,
    recommendation,
    recommendationProfile,
    archives,
    favoriteCount,
    applyBootstrap,
    applyPage,
    applyPreferences,
    applyFavoriteMutation,
    applyFavoritePdf,
    rememberPaper,
    markLibraryMember,
    paperById,
    rememberPaperTitle,
    paperTitle,
    favoriteRecord,
    localPdf,
    ratingOf,
    setRating,
    setLocalPdf,
    clearRatings,
    replaceRatings,
    setProfile,
    setFavoriteCount,
    adjustFavoriteCount,
    setAiConfigured,
    setAiFeatures,
  };
});
