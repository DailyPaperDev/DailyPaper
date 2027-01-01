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
  published: string;
  journal: string;
  title: string;
  titleZh?: string;
  titleTranslatedAt?: string;
  titleTranslationModel?: string;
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
  libraryMember?: boolean;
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




export interface DailyRecommendation {
  date: string;
  recommendedIds: string[] | null;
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

interface RecommendationSource {
  paperId: string;
  rating: number;
  title?: string;
  shortTitle?: string;
}

interface RecommendationDimension {
  key: string;
  label: string;
  percent: number;
  tone: string;
  note?: string;
}

interface RecommendationScore {
  id?: string;
  match: number;
  tone: string;
  signal?: boolean;
  dimensions?: RecommendationDimension[];
  reasons?: string[];
  reason?: string;
  topPositive?: RecommendationSource | null;
  topNegative?: RecommendationSource | null;
}

interface RecommendationStats {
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
  aiError: string | null;
  updatedAt: string | null;
}

interface RecommendationAiStatus {
  applied: boolean;
  fallback?: boolean;
}

export interface Favorite {
  paperId: string;
  note: string;
}

export interface LocalPdf {
  paperId: string;
  fileName: string;
  sizeBytes: number;
  status: string;
  error?: string;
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
}


export type DataMigrationResponse = PathsResponse;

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

export type AiProviderType =
  | "openai-compatible"
  | "openai-completions"
  | "anthropic"
  | "gemini";

export interface AiProviderModelSpec {
  id: string;
  contextWindow?: number;
  maxOutputTokens?: number;
}

export interface AiProvider {
  id: string;
  name: string;
  providerType: AiProviderType;
  baseUrl: string;
  model: string;
  models?: string[];
  modelSpecs?: AiProviderModelSpec[];
  apiKeyHint: string;
  configured: boolean;
  isDefault: boolean;
}

export interface AiProviderInput {
  name?: string;
  providerType?: string;
  baseUrl?: string;
  model?: string;
  models?: string[];
  modelSpecs?: AiProviderModelSpec[];
  apiKey?: string;
  isDefault?: boolean;
  clearApiKey?: boolean;
}

export interface AiDiscoveredModel {
  id: string;
  name?: string;
  contextWindow?: number;
  maxOutputTokens?: number;
  kind?: string;
}

export interface AiModelDiscoveryInput {
  providerId?: string;
  providerType?: AiProviderType;
  baseUrl?: string;
  apiKey?: string;
}

export interface AiModelDiscoveryResponse {
  models: AiDiscoveredModel[];
  truncated: boolean;
  total: number;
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

interface CollectorSourceStatus {
  source: string;
  ok: boolean;
  error: string | null;
}

export interface CollectorProgressSource {
  source: string;
  status: "pending" | "running" | "done" | "failed";
  message: string;
}

export interface CollectorProgress {
  active: boolean;
  message: string;
  percent: number;
  sources: CollectorProgressSource[];
}

interface CollectorReport {
  sources: CollectorSourceStatus[];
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
  scheduledHour: number;
  schedule?: CollectorSchedule;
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
}

export interface CollectorCategoryGroup {
  id: string;
  categories: string[];
}

export interface CollectorCategorySelectionResponse {
  ok: boolean;
  available: string[];
  groups: CollectorCategoryGroup[];
  defaults: string[];
  selected: string[];
  maxSelected: number;
  modified: boolean;
}

export type CollectorArxivCategoryGroup = CollectorCategoryGroup;
export type CollectorArxivCategoriesResponse = CollectorCategorySelectionResponse;
export type CollectorBiorxivCategoriesResponse = CollectorCategorySelectionResponse;

export interface SetupStatusResponse {
  ok: boolean;
  firstRun: boolean;
  dataDir: string;
}


interface BootstrapSummary {
  paperCount: number;
  favoriteCount: number;
  latestRun: string | null;
}

export type AiFeatureKey =
  | "translation"
  | "insights"
  | "recommendation"
  | "agentFollowUps"
  | "agentMemory"
  | "agentAutoCompact";

export interface AiFeatures {
  translation: boolean;
  insights: boolean;
  recommendation: boolean;
  agentFollowUps: boolean;
  agentMemory: boolean;
  agentAutoCompact: boolean;
}

export interface AiFeaturesResponse {
  ok: boolean;
  features: AiFeatures;
}

export interface BootstrapData {
  aiConfigured: boolean;
  aiFeatures: AiFeatures;
  summary: BootstrapSummary;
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
  /** Number of papers the recommendation page would currently show for this date. */
  visibleCount?: number;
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
  sections: RecommendationSection[];
  hiddenRecommended: number;
  hiddenAll: number;
  ratings: Record<string, number>;
  ratingsLabels: Record<string, string>;
  recommendation: RecommendationInfo;
  favorites: Favorite[];
  localPdfs: Record<string, LocalPdf>;
}

export interface PoolPageResponse extends PageInfo {
  ok: boolean;
  date: string | null;
  query: string;
  tokens: string[];
  /** Canonical display names of all active keyword filters (AND semantics). */
  keywords: string[];
  /** Legacy single-keyword field; mirrors the first item in keywords. */
  keyword: string;
  journal: string;
  published: string;
  sort: PoolSort;
  baseTotal: number;
  dateOptions: PoolDateOption[];
  journalOptions: Array<{ value: string; label: string }>;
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
  icon?: string;
  paperCount: number;
}

export interface LibraryTag {
  id: string;
  name: string;
  paperCount: number;
}

export interface LibraryAttachment {
  id: string;
  kind: string;
  displayName: string;
  sizeBytes: number;
  pageCount: number | null;
}

export interface LibraryAuthorLink {
  name: string;
  url: string;
}

export interface LibraryReference {
  key: string;
  doi: string;
  title: string;
  unstructured: string;
  author: string;
  journal: string;
  year: string;
  volume: string;
  issue: string;
  pages: string;
  url: string;
}

export interface LibraryPaperItem extends Paper {
  authors: string[];
  attachments: LibraryAttachment[];
  userTags: LibraryTag[];
  collectionIds: string[];
  issn?: string;
  publisher?: string;
  articleType?: string;
  language?: string;
  publishedOnline?: string;
  publishedPrint?: string;
  authorLinks?: LibraryAuthorLink[];
  references?: LibraryReference[];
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
  issn?: string;
  publisher?: string;
  articleType?: string;
  language?: string;
  publishedOnline?: string;
  publishedPrint?: string;
  authorLinks?: LibraryAuthorLink[];
  references?: LibraryReference[];
}

export interface LibraryDuplicateCandidate {
  paper: LibraryPaperItem;
  matchReasons: Array<"doi" | "title" | "similarTitle" | string>;
}

export type LibraryPdfImportAction = "new" | "addToPaper" | "replaceAttachment";

export interface LibraryPdfImportDecision {
  action: LibraryPdfImportAction;
  paperId?: string | null;
  attachmentId?: string | null;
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

export interface LibraryTrashItem extends LibraryPaperItem {
  deletedAt: string;
}

export interface LibraryTrashResponse {
  ok: boolean;
  items: LibraryTrashItem[];
}

export interface LibraryTagResponse {
  ok: boolean;
  tag: LibraryTag;
}

export interface LibraryRefreshMetadataResponse {
  ok: boolean;
  paperId: string;
  updated: boolean;
}

export interface LibraryPdfImportResponse {
  ok: boolean;
  paperId: string;
  metadataMatched: boolean;
  attachment: LibraryAttachment | null;
  needsConfirmation: boolean;
  metadata: LibraryPaperMetadata | null;
  duplicateCandidates: LibraryDuplicateCandidate[];
}

export interface LibraryDoiResponse {
  ok: boolean;
  paperId: string;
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

export interface LibraryPdfDownloadResponse {
  ok: boolean;
  paperId: string;
  attachment: LibraryAttachment;
}

export interface LibraryPdfSource {
  url: string;
  label: string;
  kind: string;
  isPreprint: boolean;
  landingPageUrl?: string | null;
  version?: string | null;
}

export interface LibraryPdfSourcesResponse {
  ok: boolean;
  paperId: string;
  sources: LibraryPdfSource[];
  error?: string | null;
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
  rating?: number | null;
  archive?: RatingArchive | null;
  restoredArchive?: RatingArchive;
  archivedCurrent?: RatingArchive | null;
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
export type PdfAnnotationSource = "user" | "agent";
export type PdfAnnotationStatus = "pending" | "confirmed" | "discarded";

export interface PdfAnnotationPage {
  pageIndex: number;
  quads: number[][];
}

export interface PdfAnnotation {
  id: string;
  paperId: string;
  attachmentId?: string | null;
  pageIndex: number;
  kind: PdfAnnotationKind;
  color: string;
  quads: number[][];
  pages: PdfAnnotationPage[];
  quote: string;
  note: string;
  createdAt: string;
  source?: PdfAnnotationSource;
  status?: PdfAnnotationStatus;
  conversationId?: string | null;
  runId?: string | null;
  toolCallId?: string | null;
}

export interface PdfAnnotationCreate {
  attachmentId?: string | null;
  pageIndex?: number;
  kind: PdfAnnotationKind;
  color: string;
  quads?: number[][];
  pages?: PdfAnnotationPage[];
  quote?: string;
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

export interface AnalyticsEvent {
  name: string;
  params?: Record<string, unknown>;
}

export interface AnalyticsTrackRequest {
  events: AnalyticsEvent[];
}

export interface AnalyticsTrackResponse {
  ok: boolean;
  status: string;
}

export type AppLanguage = "zh-CN" | "en-US";
type AppFontFamily = "system" | "sans" | "serif" | "mono";

interface GeneralConfig {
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

interface CollectorPreferences {
  concurrency: number;
  maxPerSource: number;
  sources: Record<string, boolean>;
}

export interface AppConfig {
  general: GeneralConfig;
  appearance: AppearanceConfig;
  collector: CollectorPreferences;
}
