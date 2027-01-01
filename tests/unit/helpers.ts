import type {
  AiFeatures,
  BootstrapData,
  CollectRangeRequest,
  CollectorArxivCategoriesResponse,
  CollectorBiorxivCategoriesResponse,
  CollectorJournalsResponse,
  CollectorStatus,
  Favorite,
  FavoriteMutationResponse,
  FavoritePdfResponse,
  FavoritesPageResponse,
  LibraryCollection,
  LibraryPageResponse,
  LibraryPaperItem,
  LibraryPdfImportResponse,
  LibraryTag,
  LocalPdf,
  Paper,
  PoolPageResponse,
  PreferencesResponse,
  RecommendationInfo,
  RecommendationPageResponse,
  SetupStatusResponse,
} from "../../src/types/api";

export function deferred<T>() {
  let resolve!: (value: T | PromiseLike<T>) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

export function makePaper(overrides: Partial<Paper> = {}): Paper {
  return {
    id: "p1",
    title: "Paper One",
    published: "2026-01-02",
    journal: "Nature",
    doi: "10.1000/test",
    method: "Method text",
    contribution: "Contribution text",
    dataCode: "GEO:GSE1",
    links: [],
    tags: ["genomics"],
    ...overrides,
  };
}

export function makeRecommendationInfo(overrides: Partial<RecommendationInfo> = {}): RecommendationInfo {
  return {
    hasSignal: false,
    stats: { rated: 0, positive: 0, negative: 0, neutral: 0 },
    scores: {},
    positiveTags: [],
    negativeTags: [],
    signals: { ratings: false, intent: false, ai: false },
    ...overrides,
  };
}

export function makeBootstrap(overrides: Partial<BootstrapData> = {}): BootstrapData {
  return {
    aiConfigured: false,
    aiFeatures: {
      translation: true,
      insights: true,
      recommendation: true,
      agentFollowUps: true,
      agentMemory: true,
      agentAutoCompact: true,
    },
    summary: { paperCount: 12, favoriteCount: 2, latestRun: "2026-02-01" },
    signature: "sig-1",
    ...overrides,
  };
}

export function makePoolPageResponse(
  items: Paper[] = [makePaper()],
  overrides: Partial<PoolPageResponse> = {},
): PoolPageResponse {
  return {
    ok: true,
    page: 1,
    pageSize: 10,
    total: items.length,
    totalPages: 1,
    date: null,
    query: "",
    tokens: [],
    keywords: [],
    keyword: "",
    journal: "all",
    published: "",
    sort: "published",
    baseTotal: items.length,
    dateOptions: [{ value: "", label: "", count: items.length }],
    journalOptions: [{ value: "all", label: "" }],
    items,
    ratings: {},
    ratingsLabels: {},
    recommendation: makeRecommendationInfo(),
    favorites: [],
    localPdfs: {},
    ...overrides,
  };
}

export function makeFavoritesPageResponse(
  items: Paper[] = [makePaper()],
  overrides: Partial<FavoritesPageResponse> = {},
): FavoritesPageResponse {
  return {
    ok: true,
    page: 1,
    pageSize: 10,
    total: items.length,
    totalPages: 1,
    items,
    ratings: {},
    ratingsLabels: {},
    recommendation: makeRecommendationInfo(),
    favorites: items.map((paper) => ({ paperId: paper.id, note: "" })),
    localPdfs: {},
    pdfStates: {},
    totalFavorites: items.length,
    hiddenCount: 0,
    ...overrides,
  };
}

export function makeRecommendationPageResponse(
  items: Paper[] = [makePaper()],
  overrides: Partial<RecommendationPageResponse> = {},
): RecommendationPageResponse {
  return {
    ok: true,
    page: 1,
    pageSize: 10,
    total: items.length,
    totalPages: 1,
    date: "2026-02-01",
    records: [{ date: "2026-02-01", poolCount: items.length }],
    record: { date: "2026-02-01", recommendedIds: items.map((paper) => paper.id), completed: true },
    complete: true,
    hasRecommended: items.length > 0,
    hasGroups: items.length > 0,
    showEmpty: items.length === 0,
    emptyKind: "",
    sections: items.length ? [{ key: "top", title: "Top", items }] : [],
    hiddenRecommended: 0,
    hiddenAll: 0,
    ratings: {},
    ratingsLabels: {},
    recommendation: makeRecommendationInfo(),
    favorites: [],
    localPdfs: {},
    ...overrides,
  };
}

export function makeLibraryPaper(overrides: Partial<LibraryPaperItem> = {}): LibraryPaperItem {
  return {
    ...makePaper(),
    authors: ["Alice", "Bob"],
    attachments: [],
    userTags: [],
    collectionIds: [],
    ...overrides,
  };
}

export function makeLibraryPageResponse(
  items: LibraryPaperItem[] = [makeLibraryPaper()],
  overrides: Partial<LibraryPageResponse> = {},
): LibraryPageResponse {
  const collections: LibraryCollection[] = [{ id: "c1", name: "Reading", paperCount: items.length }];
  const tags: LibraryTag[] = [{ id: "t1", name: "review", paperCount: 1 }];
  return {
    ok: true,
    page: 1,
    pageSize: 10,
    total: items.length,
    totalPages: 1,
    items,
    collections,
    tags,
    allCount: items.length,
    query: "",
    collectionId: null,
    tagId: null,
    sort: "added",
    ratings: {},
    ratingsLabels: {},
    favorites: [],
    localPdfs: {},
    ...overrides,
  };
}

export function makePreferencesResponse(overrides: Partial<PreferencesResponse> = {}): PreferencesResponse {
  return {
    ok: true,
    recommendation: {
      hasSignal: false,
      stats: { rated: 0, positive: 0, negative: 0, neutral: 0 },
      positiveTags: [],
      negativeTags: [],
    },
    hiddenCount: 0,
    recommendationProfile: {
      keywords: [],
      description: "",
      aiEnabled: false,
      aiError: null,
      updatedAt: null,
    },
    archives: [],
    aiConfigured: false,
    aiFeatures: {
      translation: true,
      insights: true,
      recommendation: true,
      agentFollowUps: true,
      agentMemory: true,
      agentAutoCompact: true,
    },
    ...overrides,
  };
}

export function makeFavoriteMutation(
  overrides: Partial<FavoriteMutationResponse> = {},
): FavoriteMutationResponse {
  return { ok: true, paperId: "p1", favorite: true, favoriteRecord: { paperId: "p1", note: "" }, ...overrides };
}

export function makeFavoritePdfResponse(
  overrides: Partial<FavoritePdfResponse> = {},
): FavoritePdfResponse {
  return {
    ok: true,
    cached: false,
    paperId: "p1",
    pdfUrl: "https://example.org/paper.pdf",
    oaUrl: "https://example.org/paper",
    pdfCheckedAt: "2026-02-01T00:00:00Z",
    message: "",
    downloadError: null,
    localPdf: { paperId: "p1", fileName: "p1.pdf", sizeBytes: 1024, status: "ready" },
    attempts: 1,
    maxAttempts: 3,
    autoExhausted: false,
    lastError: null,
    lastAttemptAt: "2026-02-01T00:00:00Z",
    ...overrides,
  };
}

export function makeCollectorStatus(overrides: Partial<CollectorStatus> = {}): CollectorStatus {
  return {
    ok: true,
    enabled: true,
    running: false,
    scheduledHour: 6,
    schedule: { enabled: true, times: ["06:00"], scheduledHour: 6, nextRunAt: null },
    nextRunAt: null,
    lastReport: null,
    lastError: null,
    progress: null,
    ...overrides,
  };
}

export function makeCollectorJournals(
  overrides: Partial<CollectorJournalsResponse> = {},
): CollectorJournalsResponse {
  return {
    ok: true,
    available: ["Nature", "Science", "Cell"],
    groups: { core: ["Nature", "Science"], extended: ["Cell"] },
    selected: ["Nature"],
    ...overrides,
  };
}

export function makeCollectorArxivCategories(
  overrides: Partial<CollectorArxivCategoriesResponse> = {},
): CollectorArxivCategoriesResponse {
  const groups = [
    { id: "cs", categories: ["cs.LG", "cs.CV"] },
    { id: "stat", categories: ["stat.ML"] },
    { id: "q-bio", categories: ["q-bio.GN"] },
  ];
  const available = groups.flatMap((group) => group.categories);
  return {
    ok: true,
    available,
    groups,
    defaults: ["cs.LG", "q-bio.GN"],
    selected: ["cs.LG", "q-bio.GN"],
    maxSelected: 20,
    modified: false,
    ...overrides,
  };
}

export function makeCollectorBiorxivCategories(
  overrides: Partial<CollectorBiorxivCategoriesResponse> = {},
): CollectorBiorxivCategoriesResponse {
  const categories = [
    "Bioinformatics",
    "Genomics",
    "Genetics",
    "Molecular Biology",
    "Cell Biology",
  ];
  const groups = [{ id: "all", categories }];
  return {
    ok: true,
    available: categories,
    groups,
    defaults: categories,
    selected: categories,
    maxSelected: 27,
    modified: false,
    ...overrides,
  };
}

export function makeSetupStatus(overrides: Partial<SetupStatusResponse> = {}): SetupStatusResponse {
  return { ok: true, firstRun: false, dataDir: "/data", ...overrides };
}

export function makeLibraryPdfImport(
  overrides: Partial<LibraryPdfImportResponse> = {},
): LibraryPdfImportResponse {
  return {
    ok: true,
    paperId: "p1",
    metadataMatched: false,
    attachment: null,
    needsConfirmation: false,
    metadata: null,
    duplicateCandidates: [],
    ...overrides,
  };
}

export function makeRangeRequest(overrides: Partial<CollectRangeRequest> = {}): CollectRangeRequest {
  return { ...overrides };
}

export function makeLocalPdf(overrides: Partial<LocalPdf> = {}): LocalPdf {
  return { paperId: "p1", fileName: "p1.pdf", sizeBytes: 1024, status: "ready", ...overrides };
}

export function makeFavorite(overrides: Partial<Favorite> = {}): Favorite {
  return { paperId: "p1", note: "my note", ...overrides };
}

export function makeAiFeatures(overrides: Partial<AiFeatures> = {}): AiFeatures {
  return {
    translation: true,
    insights: true,
    recommendation: true,
    agentFollowUps: true,
    agentMemory: true,
    agentAutoCompact: true,
    ...overrides,
  };
}
