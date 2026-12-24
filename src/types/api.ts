export type JournalGroup = "core" | "extended";
export type PoolSort = "published" | "published_asc" | "collected" | "interest" | "curated" | "journal";

export interface PoolDateOption {
  value: string;
  label: string;
  count: number;
}

export interface LinkItem {
  label: string;
  url: string;
}

export interface Paper {
  id: string;
  shortTitle?: string;
  runDate: string;
  published: string;
  journal: string;
  journalGroup: JournalGroup;
  title: string;
  doi: string;
  method: string;
  contribution: string;
  dataCode: string;
  links: LinkItem[];
  tags: string[];
  abstract?: string;
  poolOnly?: boolean;
  poolAddedAt?: string;
  collectedDate?: string;
  pdfUrl?: string | null;
  oaUrl?: string | null;
  pdfCheckedAt?: string | null;
  abstractZh?: string;
  translatedAt?: string;
  translationModel?: string;
  methodGeneratedAt?: string;
  contributionGeneratedAt?: string;
  insightModel?: string;
  supplementaryUrl?: string;
  authors?: string[];
  attachments?: LibraryAttachment[];
  userTags?: LibraryTag[];
  collectionIds?: string[];
  volume?: string;
  issue?: string;
  pages?: string;
}

export type InsightField = "method" | "contribution";

export interface InsightResponse {
  ok: boolean;
  paperId: string;
  field: InsightField;
  text: string;
  cached: boolean;
  model: string;
  generatedAt?: string;
  localPdf?: LocalPdf | null;
  source?: string;
}

export interface CheckedJournal {
  name: string;
  group: string;
  records: number;
  new: number;
}

export interface RunWindow {
  start: string;
  end: string;
  label: string;
}

export interface Run {
  date: string;
  label: string;
  runAt: string;
  window: RunWindow;
  summary: string;
  conclusion: string;
  sourcesNote: string;
  checkedJournals: CheckedJournal[];
}

export interface DailyRecommendation {
  date: string;
  poolCount: number;
  poolIds: string[];
  recommendedIds: string[] | null;
  createdAt: string | null;
  completed: boolean;
}

export interface RatingArchive {
  id: string;
  label: string;
  source: string;
  createdAt: string;
  count: number;
  stats: {
    positive: number;
    negative: number;
    neutral: number;
  };
  ratings: Record<string, number>;
}

export interface RecommendationSource {
  paperId: string;
  rating: number;
  title?: string;
  shortTitle?: string;
}

export interface RecommendationDimension {
  key: string;
  label: string;
  percent: number;
  tone: string;
  note?: string;
}

export interface RecommendationScore {
  id?: string;
  score: number;
  match: number;
  tone: string;
  signal?: boolean;
  dimensions?: RecommendationDimension[];
  reasons?: string[];
  reason?: string;
  topPositive?: RecommendationSource | null;
  topNegative?: RecommendationSource | null;
}

export interface RecommendationStats {
  rated: number;
  positive: number;
  negative: number;
  neutral: number;
}

export interface RecommendationInfo {
  hasSignal: boolean;
  stats: RecommendationStats;
  scores: Record<string, RecommendationScore>;
  positiveTags: string[];
  negativeTags: string[];
  signals?: {
    ratings: boolean;
    intent: boolean;
    ai: boolean;
  };
}

export interface RecommendationProfile {
  keywords: string[];
  description: string;
  aiEnabled: boolean;
  aiKeywords: string[];
  aiSummary: string;
  aiModel: string | null;
  aiUpdatedAt: string | null;
  aiError: string | null;
  hasIntent: boolean;
  mode: "ai" | "keyword" | "off" | string;
  updatedAt: string | null;
}

export interface RecommendationAiStatus {
  applied: boolean;
  fallback?: boolean;
  keywordCount?: number;
  summary?: string;
  error?: string;
}

export interface Favorite {
  paperId: string;
  folder: string;
  note: string;
  createdAt: string;
  updatedAt: string;
}

export interface LocalPdf {
  paperId: string;
  fileName: string;
  sourceUrl: string;
  downloadedAt: string;
  sizeBytes: number;
  status: string;
  error?: string;
}

export interface DbInfo {
  path: string;
  engine: string;
  papers: number;
  dailyPapers: number;
  poolOnly: number;
  runs: number;
  feedback: number;
  favorites: number;
}

export interface PdfSettingsResponse {
  ok: boolean;
  autoDownload: boolean;
  dir: string;
}

export interface PdfMetadataResponse {
  ok: boolean;
  paperId: string;
  fileName: string;
  sourceUrl: string;
  downloadedAt: string;
  fileSize: number;
  pageCount: number;
  title: string | null;
  author: string | null;
  subject: string | null;
  keywords: string | null;
  creator: string | null;
  producer: string | null;
  creationDate: string | null;
  modificationDate: string | null;
}

export interface PathsResponse {
  ok: boolean;
  dataDir: string;
  dbPath: string;
  pdfDir: string;
  dbSource: string;
  pdfSource: string;
  configPath: string;
  configExists: boolean;
  hint: string;
}

export interface DataMigrationReport {
  ok?: boolean;
  changed?: boolean;
  fromDataDir: string;
  dataDir: string;
  dbPath: string;
  pdfDir: string;
  configPath: string;
  copied: string[];
  verified: boolean;
  rollback: string;
  db?: { from: string; to: string; tables: number; verified: boolean; backupKept: boolean };
  pdfs?: { from: string; to: string; files: number; bytes: number; verified: boolean; backupKept: boolean };
}

export interface DataMigrationResponse extends PathsResponse {
  changed: boolean;
  report?: DataMigrationReport;
}

export interface MigrationProgress {
  active: boolean;
  stage: string;
  percent: number;
  message: string;
  startedAt: string | null;
  updatedAt: string | null;
}

export interface PathMigrationStartResponse {
  ok: boolean;
  running: boolean;
  progress: MigrationProgress;
}

export interface PathMigrationStatusResponse {
  ok: boolean;
  running: boolean;
  progress: MigrationProgress;
  result: DataMigrationResponse | null;
  error: string | null;
}

export interface AiProvider {
  id: string;
  name: string;
  providerType: "openai-compatible" | "anthropic" | "gemini";
  baseUrl: string;
  model: string;
  apiKeyHint: string;
  configured: boolean;
  isDefault: boolean;
  createdAt: string;
  updatedAt: string;
}

export interface AiSettingsResponse {
  ok: boolean;
  configured: boolean;
  apiKeyHint: string;
  baseUrl: string;
  model: string;
  providers?: AiProvider[];
  defaultId?: string | null;
}

export interface AiProvidersResponse {
  ok: boolean;
  providers: AiProvider[];
  defaultId: string | null;
  configured: boolean;
}

export interface ProviderTestResult {
  ok: boolean;
  message?: string;
  category?: string;
  error?: string;
}

export interface TranslationResponse {
  ok: boolean;
  paperId: string;
  field?: string;
  text: string;
  cached: boolean;
  model: string;
}

export interface FitDimension {
  key: string;
  label: string;
  percent: number;
  tone: string;
  note?: string;
}

export interface FitInfo {
  tone: string;
  match: number;
  reason: string;
  reasons: string[];
  dimensions: FitDimension[];
}

export interface ToastState {
  message: string;
  isError: boolean;
  visible: boolean;
}

export interface CollectRangeRequest {
  since?: string;
  until?: string;
  days?: number;
}

export interface CollectorSourceStatus {
  source: string;
  ok: boolean;
  requests: number;
  rawHits: number;
  newCandidates: number;
  error: string | null;
}

export interface CollectorProgressSource {
  source: string;
  status: "pending" | "running" | "done" | "failed";
  percent: number;
  message: string;
  rawHits: number;
  candidates: number;
  error: string | null;
}

export interface CollectorProgress {
  active: boolean;
  stage: "starting" | "collecting" | "deduplicating" | "saving" | "done" | "failed" | string;
  message: string;
  percent: number;
  startedAt: string;
  sources: CollectorProgressSource[];
}

export interface CollectorReport {
  dryRun: boolean;
  since: string;
  until: string;
  collectedDate: string;
  startedAt: string;
  sources: CollectorSourceStatus[];
  rawHits: number;
  deduplicated: number;
  skippedLate: number;
  newCount: number;
  applied: number;
  stagingPath: string;
}

export interface CollectorSchedule {
  enabled: boolean;
  times: string[];
  scheduledHour?: number;
  nextRunAt: string | null;
}

export interface CollectorScheduleResponse extends CollectorSchedule {
  ok: boolean;
}

export interface CollectorStatus {
  ok: boolean;
  enabled: boolean;
  running: boolean;
  hasPapers: boolean;
  paperCount: number;
  scheduledHour: number;
  schedule?: CollectorSchedule;
  lastRunAt: string | null;
  nextRunAt: string | null;
  lastReport: CollectorReport | null;
  lastError: string | null;
  progress?: CollectorProgress | null;
}

export interface CollectorJournalGroups {
  core: string[];
  extended: string[];
}

export interface CollectorJournalsResponse {
  ok: boolean;
  available: string[];
  groups?: CollectorJournalGroups;
  selected: string[];
  modified: boolean;
}

export interface SetupStatusResponse {
  ok: boolean;
  firstRun: boolean;
  onboardingCompleted: boolean;
  onboardingSkipped: boolean;
  hasPapers: boolean;
  paperCount: number;
  dataDir: string;
  defaultDataDir: string;
  dbPath: string;
  pdfDir: string;
  journals: {
    available: string[];
    groups: CollectorJournalGroups;
    selected: string[];
    configured: boolean;
  };
  aiConfigured: boolean;
  providerCount: number;
}


export interface BootstrapSummary {
  paperCount: number;
  dailyCount: number;
  poolOnlyCount: number;
  favoriteCount: number;
  ratingCount: number;
  runCount: number;
  latestRun: string | null;
}

export type AiFeatureKey = "translation" | "insights" | "recommendation";

export interface AiFeatures {
  translation: boolean;
  insights: boolean;
  recommendation: boolean;
}

export interface AiFeaturesResponse {
  ok: boolean;
  features: AiFeatures;
}

export interface BootstrapData {
  meta: Record<string, string>;
  journals: { core: string[]; extended: string[]; flagship: string[] };
  runs: Run[];
  aiConfigured: boolean;
  aiFeatures: AiFeatures;
  summary: BootstrapSummary;
  db: DbInfo;
  signature: string;
}

export interface PageInfo {
  page: number;
  pageSize: number;
  total: number;
  totalPages: number;
}

export interface RecommendationRecordSummary {
  date: string;
  poolCount: number;
  recommendedIds: string[] | null;
  createdAt: string | null;
  completed: boolean;
}

export interface RecommendationSection {
  key: string;
  title: string;
  items: Paper[];
}

export interface RecommendationPageResponse extends PageInfo {
  ok: boolean;
  date: string | null;
  records: RecommendationRecordSummary[];
  record: DailyRecommendation | null;
  complete: boolean;
  hasRecommended: boolean;
  hasGroups: boolean;
  showEmpty: boolean;
  emptyKind: string;
  meta: string;
  sections: RecommendationSection[];
  todayVisible: number;
  othersVisible: number;
  recommendedVisible: number;
  hiddenRecommended: number;
  hiddenAll: number;
  paperCount: number;
  poolCount: number;
  showHidden: boolean;
  ratings: Record<string, number>;
  ratingsLabels: Record<string, string>;
  recommendation: RecommendationInfo;
  favorites: Favorite[];
  localPdfs: Record<string, LocalPdf>;
}

export interface KeywordCount {
  name: string;
  normalized: string;
  count: number;
}

export interface KeywordsResponse {
  ok: boolean;
  keywords: KeywordCount[];
}

export interface PoolPageResponse extends PageInfo {
  ok: boolean;
  date: string | null;
  query: string;
  tokens: string[];
  keyword: string;
  journal: string;
  published: string;
  sort: PoolSort;
  baseTotal: number;
  poolTotal: number;
  dateOptions: PoolDateOption[];
  journalOptions: Array<{ value: string; label: string }>;
  runLine: string;
  items: Paper[];
  ratings: Record<string, number>;
  ratingsLabels: Record<string, string>;
  recommendation: RecommendationInfo;
  favorites: Favorite[];
  localPdfs: Record<string, LocalPdf>;
}

export type LibrarySort =
  | "added"
  | "published"
  | "title"
  | "rating"
  | "authors"
  | "journal"
  | "added_asc"
  | "published_asc"
  | "title_desc"
  | "rating_asc"
  | "authors_desc"
  | "journal_desc";

export interface LibraryCollection {
  id: string;
  name: string;
  paperCount: number;
  createdAt: string;
  updatedAt: string;
}

export interface LibraryTag {
  id: string;
  name: string;
  paperCount: number;
  createdAt: string;
}

export interface LibraryAttachment {
  id: string;
  paperId: string;
  kind: string;
  displayName: string;
  sourceUrl: string;
  sizeBytes: number;
  pageCount: number | null;
  addedAt: string;
}

export interface LibraryPaperItem extends Paper {
  authors: string[];
  attachments: LibraryAttachment[];
  userTags: LibraryTag[];
  collectionIds: string[];
}

export interface LibraryPaperMetadata {
  doi: string;
  title: string;
  authors: string[];
  journal: string;
  published: string;
  abstract?: string | null;
  url?: string | null;
  keywords: string[];
  volume?: string;
  issue?: string;
  pages?: string;
}

export interface LibraryDuplicateCandidate {
  paper: LibraryPaperItem;
  matchReasons: Array<"doi" | "title" | "similarTitle" | string>;
  matchedDoi: string | null;
  matchedTitle: string | null;
}

export type LibraryPdfImportAction = "new" | "addToPaper" | "replaceAttachment";

export interface LibraryPdfImportDecision {
  action: LibraryPdfImportAction;
  paperId?: string | null;
  attachmentId?: string | null;
}

export interface MetadataLookup {
  ok: boolean;
  found: boolean;
  metadata: LibraryPaperMetadata | null;
  source?: string | null;
  error?: string | null;
}

export interface LibraryPageResponse extends PageInfo {
  ok: boolean;
  items: LibraryPaperItem[];
  collections: LibraryCollection[];
  tags: LibraryTag[];
  allCount: number;
  query: string;
  collectionId: string | null;
  tagId: string | null;
  sort: LibrarySort;
  ratings: Record<string, number>;
  ratingsLabels: Record<string, string>;
  favorites: Favorite[];
  localPdfs: Record<string, LocalPdf>;
}

export interface LibraryCollectionResponse {
  ok: boolean;
  collection: LibraryCollection;
}

export interface LibraryOkResponse {
  ok: boolean;
}

export interface LibraryPdfImportResponse {
  ok: boolean;
  paperId: string;
  created: boolean;
  metadataMatched: boolean;
  attachment: LibraryAttachment | null;
  needsConfirmation: boolean;
  metadata: LibraryPaperMetadata | null;
  duplicateCandidates: LibraryDuplicateCandidate[];
  replacedAttachmentId: string | null;
}

export interface LibraryDoiResponse {
  ok: boolean;
  paperId: string;
  created: boolean;
  attachment: LibraryAttachment | null;
  downloadError: string | null;
}

export interface LibrarySendResponse {
  ok: boolean;
  paperId: string;
  collectionId: string | null;
  attachment: LibraryAttachment | null;
  attachmentError: string | null;
}

export interface LocalPdfsResponse {
  ok: boolean;
  localPdfs: Record<string, LocalPdf>;
}

export interface FavoritesListResponse {
  ok: boolean;
  favorites: Favorite[];
}

export interface FavoritesPageResponse extends PageInfo {
  ok: boolean;
  items: Paper[];
  ratings: Record<string, number>;
  ratingsLabels: Record<string, string>;
  recommendation?: RecommendationInfo;
  favorites: Favorite[];
  localPdfs: Record<string, LocalPdf>;
  pdfStates?: Record<string, FavoritePdfAttemptState>;
  totalFavorites: number;
  hiddenCount: number;
  showHidden: boolean;
}

export interface FavoritePdfAttemptState {
  paperId: string;
  attempts: number;
  maxAttempts: number;
  autoExhausted: boolean;
  lastError: string | null;
  lastAttemptAt?: string | null;
}

export interface PreferencesResponse {
  ok: boolean;
  recommendation: {
    hasSignal: boolean;
    stats: RecommendationStats;
    positiveTags: string[];
    negativeTags: string[];
  };
  hiddenCount: number;
  recommendationProfile: RecommendationProfile;
  archives: RatingArchive[];
  aiConfigured: boolean;
  aiFeatures: AiFeatures;
}

export interface FeedbackMutationResponse {
  ok: boolean;
  paperId?: string;
  rating?: number | null;
  updated?: number;
  archive?: RatingArchive | null;
  restoredArchive?: RatingArchive;
  archivedCurrent?: RatingArchive | null;
  deletedId?: string;
}

export interface FavoriteMutationResponse {
  ok: boolean;
  paperId: string;
  favorite?: boolean;
  favoriteRecord?: Favorite | null;
  pdfAutoStarted?: boolean;
}

export interface FavoritePdfResponse {
  ok: boolean;
  found: boolean;
  cached: boolean;
  paperId: string;
  pdfUrl: string | null;
  oaUrl: string | null;
  pdfCheckedAt?: string | null;
  message: string;
  downloadError: string | null;
  localPdf: LocalPdf | null;
  attempts: number;
  maxAttempts: number;
  autoExhausted: boolean;
  lastError: string | null;
  lastAttemptAt?: string | null;
}

export interface FavoritePdfProgress {
  paperId: string;
  phase: "started" | "attempting" | "retrying" | "ready" | "failed" | "cancelled" | string;
  attempt: number;
  maxAttempts: number;
  message: string;
  response: FavoritePdfResponse | null;
  state: FavoritePdfAttemptState;
}

export interface ResumeFavoritePdfResponse {
  ok: boolean;
  started: number;
}

export interface PdfDownloadResponse {
  ok: boolean;
  cached: boolean;
  paperId: string;
  localPdf: LocalPdf | null;
}

export interface DailyMutationResponse {
  ok: boolean;
  created: boolean;
  rebuilt?: boolean;
  date: string;
  recommendedIds: string[];
  completed: boolean;
}

export interface ProfileSaveResponse {
  ok: boolean;
  aiStatus: RecommendationAiStatus | null;
  profile: RecommendationProfile;
}

export type PdfAnnotationKind = "highlight" | "underline" | "strikeout";

export interface PdfAnnotationPage {
  pageIndex: number;
  quads: number[][];
}

export interface PdfAnnotation {
  id: string;
  paperId: string;
  pageIndex: number;
  kind: PdfAnnotationKind;
  color: string;
  quads: number[][];
  pages: PdfAnnotationPage[];
  quote: string;
  prefix: string;
  suffix: string;
  note: string;
  createdAt: string;
  updatedAt: string;
}

export interface PdfAnnotationCreate {
  pageIndex?: number;
  kind: PdfAnnotationKind;
  color: string;
  quads?: number[][];
  pages?: PdfAnnotationPage[];
  quote?: string;
  prefix?: string;
  suffix?: string;
  note?: string;
}

export interface PdfAnnotationsResponse {
  ok: boolean;
  paperId: string;
  annotations: PdfAnnotation[];
}

export interface PdfAnnotationMutationResponse {
  ok: boolean;
  annotation: PdfAnnotation;
}

export interface PdfAnnotationDeleteResponse {
  ok: boolean;
  annotationId: string;
}

export interface PdfWindowViewState {
  page?: number;
  zoomPercent?: number;
  fitWidth?: boolean;
  notesOpen?: boolean;
  annotationId?: string | null;
  anchorX?: number | null;
  anchorY?: number | null;
  attachmentId?: string | null;
}

export interface PdfWindowResponse {
  ok: boolean;
  label: string;
}

export type AppLanguage = "zh-CN" | "en-US";
export type AppFontFamily = "system" | "sans" | "serif" | "mono";

export interface GeneralConfig {
  language: AppLanguage;
  minimizeToTray: boolean;
  launchAtStartup: boolean;
}

export interface AppearanceConfig {
  theme: "system" | "light" | "dark";
  fontFamily: AppFontFamily;
  fontSize: number;
  sidebarCollapsedByDefault: boolean;
}

export interface CollectorPreferences {
  concurrency: number;
  maxPerSource: number;
  sources: Record<string, boolean>;
}

export interface AppConfig {
  general: GeneralConfig;
  appearance: AppearanceConfig;
  collector: CollectorPreferences;
}
