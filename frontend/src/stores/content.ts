import { defineStore } from "pinia";
import { computed, reactive, ref } from "vue";
import type {
  ArchivePageResponse,
  AiFeatureKey,
  AiFeatures,
  BootstrapData,
  FavoritesPageResponse,
  RecommendationPageResponse,
  Favorite,
  FavoriteMutationResponse,
  FavoritePdfResponse,
  LocalPdf,
  Paper,
  PreferencesResponse,
  RankingContext,
  RecommendationInfo,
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

export const DEFAULT_AI_FEATURES: AiFeatures = {
  translation: true,
  insights: true,
  recommendation: true,
};

export const useContentStore = defineStore("content", () => {
  const bootstrap = ref<BootstrapData | null>(null);
  const papersById = reactive<Record<string, Paper>>({});
  const favoritesById = reactive<Record<string, Favorite>>({});
  const localPdfsById = reactive<Record<string, LocalPdf>>({});
  const ratings = reactive<Record<string, number>>({});
  const ratingsLabels = ref<Record<string, string>>({});
  const recommendation = reactive<RecommendationInfo>(emptyRecommendation());
  const recommendationProfile = ref<RecommendationProfile | null>(null);
  const archives = ref<RatingArchive[]>([]);
  const favoriteCount = ref(0);
  const loadingPage = ref(false);

  const meta = computed<Record<string, string>>(() => bootstrap.value?.meta || {});
  const journals = computed(() => bootstrap.value?.journals || { core: [], extended: [], flagship: [] });
  const runs = computed(() => bootstrap.value?.runs || []);
  const aiConfigured = computed<boolean>(() => Boolean(bootstrap.value?.aiConfigured));
  const aiFeatures = computed<AiFeatures>(() => ({
    ...DEFAULT_AI_FEATURES,
    ...(bootstrap.value?.aiFeatures || {}),
  }));
  const summary = computed(() => bootstrap.value?.summary || null);
  const signature = computed<string>(() => bootstrap.value?.signature || "");
  const ready = computed<boolean>(() => bootstrap.value !== null);
  const rankingContext = computed<RankingContext>(() => ({
    ratings: { ...ratings },
    recommendation: recommendation as RecommendationInfo,
  }));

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

  function aiFeatureEnabled(key: AiFeatureKey): boolean {
    return aiFeatures.value[key];
  }

  function setAiConfigured(value: boolean): void {
    if (bootstrap.value) {
      bootstrap.value.aiConfigured = value;
      if (bootstrap.value.summary) {
        // summary remains structural counts only; signature is not changed locally.
      }
    }
  }

  function rememberPaper(paper: Paper): Paper {
    const existing = papersById[paper.id];
    if (existing) {
      Object.assign(existing, paper);
      return existing;
    }
    papersById[paper.id] = paper;
    return papersById[paper.id];
  }

  function rememberPapers(papers: Paper[]): Paper[] {
    return papers.map((paper) => rememberPaper(paper));
  }

  function paperById(paperId: string): Paper | null {
    return papersById[paperId] || null;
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

  function syncFavoriteRecords(paperIds: string[], records: Favorite[]): void {
    const idSet = new Set(paperIds);
    const byId = new Map(records.map((item) => [item.paperId, item]));
    for (const id of Object.keys(favoritesById)) {
      if (idSet.has(id)) delete favoritesById[id];
    }
    for (const id of idSet) {
      const record = byId.get(id);
      if (record) favoritesById[id] = record;
    }
  }

  function syncLocalPdfs(paperIds: string[], payload: Record<string, LocalPdf>): void {
    const idSet = new Set(paperIds);
    for (const id of Object.keys(localPdfsById)) {
      if (idSet.has(id)) delete localPdfsById[id];
    }
    for (const id of idSet) {
      const item = payload[id];
      if (item) localPdfsById[id] = item;
    }
  }

  function applyPage(payload: ArchivePageResponse | RecommendationPageResponse | FavoritesPageResponse): void {
    const rawItems = payload.items
      || ("sections" in payload ? payload.sections.flatMap((section) => section.items) : []);
    const papers = rememberPapers(rawItems);
    const ids = papers.map((paper) => paper.id);
    const idSet = new Set(ids);
    syncFavoriteRecords(ids, payload.favorites || []);
    syncLocalPdfs(ids, payload.localPdfs || {});
    for (const id of ids) {
      if (payload.ratings && id in payload.ratings) ratings[id] = payload.ratings[id];
      else delete ratings[id];
    }
    if (payload.ratingsLabels) ratingsLabels.value = payload.ratingsLabels;
    const info = payload.recommendation;
    recommendation.hasSignal = Boolean(info?.hasSignal);
    recommendation.stats = info?.stats || recommendation.stats;
    recommendation.positiveTags = info?.positiveTags || [];
    recommendation.negativeTags = info?.negativeTags || [];
    recommendation.signals = info?.signals || recommendation.signals;
    for (const id of idSet) delete recommendation.scores[id];
    if (info?.scores) {
      for (const [id, score] of Object.entries(info.scores)) {
        if (idSet.has(id)) recommendation.scores[id] = score;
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

  function clearPageScores(): void {
    for (const key of Object.keys(recommendation.scores)) delete recommendation.scores[key];
  }

  return {
    bootstrap,
    meta,
    journals,
    runs,
    aiConfigured,
    aiFeatures,
    summary,
    signature,
    ready,
    papersById,
    favoritesById,
    localPdfsById,
    ratings,
    ratingsLabels,
    recommendation,
    recommendationProfile,
    archives,
    favoriteCount,
    loadingPage,
    rankingContext,
    applyBootstrap,
    applyPage,
    applyPreferences,
    applyFavoriteMutation,
    applyFavoritePdf,
    rememberPaper,
    rememberPapers,
    paperById,
    favoriteRecord,
    localPdf,
    ratingOf,
    setRating,
    setFavoriteRecord,
    syncFavoriteRecords,
    syncLocalPdfs,
    setLocalPdf,
    clearRatings,
    replaceRatings,
    setProfile,
    setFavoriteCount,
    adjustFavoriteCount,
    setAiConfigured,
    setAiFeatures,
    aiFeatureEnabled,
    clearPageScores,
  };
});
