import type {
  AiFeatures,
  AiProvider,
  AppConfig,
  BootstrapData,
  CollectorStatus,
  Favorite,
  FavoritesPageResponse,
  LibraryCollection,
  LibraryPageResponse,
  LibraryPaperItem,
  LibraryTag,
  Paper,
  PoolPageResponse,
  PreferencesResponse,
  RecommendationInfo,
  RecommendationPageResponse,
  SetupStatusResponse,
} from "../../src/types/api";

export function samplePaper(overrides: Partial<Paper> = {}): Paper {
  return {
    id: "paper-1",
    title: "A Practical Study of Testable Interfaces",
    shortTitle: "Testable Interfaces",
    published: "2026-05-01",
    journal: "Journal of Testing",
    doi: "10.1000/test.1",
    method: "We evaluated interface-level regression tests.",
    contribution: "We show that page tests catch broken layout contracts.",
    dataCode: "https://example.com/data",
    links: [{ label: "PDF", url: "https://example.com/paper.pdf" }],
    tags: ["machine learning", "testing"],
    abstract: "A short abstract used by page-level Vitest tests.",
    authors: ["Alice Example", "Bob Sample"],
    attachments: [],
    userTags: [],
    collectionIds: [],
    ...overrides,
  };
}

export function sampleLibraryPaper(overrides: Partial<LibraryPaperItem> = {}): LibraryPaperItem {
  return {
    ...samplePaper(),
    id: "lib-paper-1",
    title: "Library Paper One",
    authors: ["Alice Example", "Bob Sample"],
    attachments: [
      {
        id: "att-1",
        kind: "pdf",
        displayName: "library-paper-one.pdf",
        sizeBytes: 2048,
        pageCount: 12,
      },
    ],
    userTags: [{ id: "tag-1", name: "reading", paperCount: 1 }],
    collectionIds: ["col-1"],
    ...overrides,
  };
}

export function emptyRecommendationInfo(): RecommendationInfo {
  return {
    hasSignal: false,
    stats: { rated: 0, positive: 0, negative: 0, neutral: 0 },
    scores: {},
    positiveTags: [],
    negativeTags: [],
    signals: { ratings: false, intent: false, ai: false },
  };
}

export function aiFeatures(overrides: Partial<AiFeatures> = {}): AiFeatures {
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

export function bootstrapFixture(overrides: Partial<BootstrapData> = {}): BootstrapData {
  return {
    aiConfigured: true,
    aiFeatures: aiFeatures(),
    summary: { paperCount: 12, favoriteCount: 3, latestRun: "2026-06-01" },
    signature: "sig-1",
    ...overrides,
  };
}

export function appConfigFixture(overrides: Partial<AppConfig> = {}): AppConfig {
  return {
    general: { language: "zh-CN", minimizeToTray: false, launchAtStartup: false },
    appearance: {
      theme: "light",
      fontFamily: "system",
      fontSize: 15,
      sidebarCollapsedByDefault: false,
    },
    collector: {
      concurrency: 16,
      maxPerSource: 25,
      sources: {
        europepmc: true,
        pubmed: true,
        biorxiv: true,
        arxiv: true,
        openalex: true,
        frontiers: true,
        mdpi: true,
      },
    },
    ...overrides,
  };
}

export function collectorStatusFixture(overrides: Partial<CollectorStatus> = {}): CollectorStatus {
  return {
    ok: true,
    enabled: true,
    running: false,
    scheduledHour: 6,
    schedule: { enabled: true, times: ["06:00"], nextRunAt: null },
    nextRunAt: null,
    lastReport: null,
    lastError: null,
    progress: null,
    ...overrides,
  };
}

export function setupStatusFixture(overrides: Partial<SetupStatusResponse> = {}): SetupStatusResponse {
  return {
    ok: true,
    firstRun: false,
    dataDir: "/home/user/DailyPaper/data",
    ...overrides,
  };
}

export function recommendationResponseFixture(
  overrides: Partial<RecommendationPageResponse> = {},
): RecommendationPageResponse {
  const paper = samplePaper();
  return {
    ok: true,
    page: 1,
    pageSize: 10,
    total: 1,
    totalPages: 1,
    date: "2026-06-01",
    records: [
      { date: "2026-06-01", poolCount: 5, visibleCount: 5 },
      { date: "2026-05-31", poolCount: 4, visibleCount: 4 },
    ],
    record: {
      date: "2026-06-01",
      recommendedIds: [paper.id],
      completed: true,
    },
    complete: true,
    hasRecommended: true,
    hasGroups: true,
    showEmpty: false,
    emptyKind: "",
    sections: [{ key: "today", title: "", items: [paper] }],
    hiddenRecommended: 0,
    hiddenAll: 0,
    ratings: {},
    ratingsLabels: {},
    recommendation: emptyRecommendationInfo(),
    favorites: [],
    localPdfs: {},
    ...overrides,
  };
}

export function poolResponseFixture(overrides: Partial<PoolPageResponse> = {}): PoolPageResponse {
  const paper = samplePaper({ id: "pool-paper-1", title: "Pool Paper One" });
  return {
    ok: true,
    page: 1,
    pageSize: 10,
    total: 1,
    totalPages: 1,
    date: null,
    query: "",
    tokens: [],
    keywords: [],
    keyword: "",
    journal: "all",
    published: "",
    sort: "published",
    baseTotal: 1,
    dateOptions: [
      { value: "", label: "all", count: 1 },
      { value: "2026-06-01", label: "2026-06-01", count: 1 },
    ],
    journalOptions: [
      { value: "all", label: "all" },
      { value: "Journal of Testing", label: "Journal of Testing（1）" },
    ],
    items: [paper],
    ratings: {},
    ratingsLabels: {},
    recommendation: emptyRecommendationInfo(),
    favorites: [],
    localPdfs: {},
    ...overrides,
  };
}

export function favoriteRecord(paperId: string, note = "remember this"): Favorite {
  return { paperId, note };
}

export function favoritesResponseFixture(
  overrides: Partial<FavoritesPageResponse> = {},
): FavoritesPageResponse {
  const paper = samplePaper({ id: "fav-paper-1", title: "Favorite Paper One" });
  return {
    ok: true,
    page: 1,
    pageSize: 10,
    total: 1,
    totalPages: 1,
    items: [paper],
    ratings: {},
    ratingsLabels: {},
    favorites: [favoriteRecord(paper.id)],
    localPdfs: {},
    totalFavorites: 1,
    hiddenCount: 0,
    ...overrides,
  };
}

export function libraryCollectionsFixture(): LibraryCollection[] {
  return [
    { id: "col-1", name: "Deep Learning", icon: "star", paperCount: 2 },
    { id: "col-2", name: "Methods", icon: "folder", paperCount: 1 },
  ];
}

export function libraryTagsFixture(): LibraryTag[] {
  return [
    { id: "tag-1", name: "reading", paperCount: 1 },
    { id: "tag-2", name: "important", paperCount: 1 },
  ];
}

export function libraryResponseFixture(
  overrides: Partial<LibraryPageResponse> = {},
): LibraryPageResponse {
  const item = sampleLibraryPaper();
  return {
    ok: true,
    page: 1,
    pageSize: 10,
    total: 1,
    totalPages: 1,
    items: [item],
    collections: libraryCollectionsFixture(),
    tags: libraryTagsFixture(),
    allCount: 1,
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

export function providerFixture(overrides: Partial<AiProvider> = {}): AiProvider {
  return {
    id: "provider-1",
    name: "OpenAI Compatible",
    providerType: "openai-compatible",
    baseUrl: "https://api.openai.com/v1",
    model: "gpt-4o-mini",
    apiKeyHint: "sk-...abcd",
    configured: true,
    isDefault: true,
    ...overrides,
  };
}

export function preferencesResponseFixture(
  overrides: Partial<PreferencesResponse> = {},
): PreferencesResponse {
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
    aiConfigured: true,
    aiFeatures: aiFeatures(),
    ...overrides,
  };
}
