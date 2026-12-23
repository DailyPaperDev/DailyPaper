import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AiFeatures,
  AppConfig,
  AiFeaturesResponse,
  AiProvidersResponse,
  AiSettingsResponse,
  BootstrapData,
  CollectRangeRequest,
  CollectorJournalsResponse,
  CollectorProgress,
  CollectorScheduleResponse,
  CollectorStatus,
  DailyMutationResponse,
  FavoriteMutationResponse,
  FavoritePdfResponse,
  FavoritesPageResponse,
  FeedbackMutationResponse,
  InsightField,
  InsightResponse,
  LocalPdfsResponse,
  PdfAnnotationCreate,
  PdfAnnotationDeleteResponse,
  PdfAnnotationMutationResponse,
  PdfAnnotationsResponse,
  PathMigrationStartResponse,
  PathMigrationStatusResponse,
  PathsResponse,
  PdfDownloadResponse,
  PdfMetadataResponse,
  PdfSettingsResponse,
  PdfWindowResponse,
  PdfWindowViewState,
  PoolPageResponse,
  PoolSort,
  PreferencesResponse,
  ProfileSaveResponse,
  RecommendationPageResponse,
  ResumeFavoritePdfResponse,
  SetupStatusResponse,
  ProviderTestResult,
  TranslationResponse,
} from "../types/api";

export interface DesktopRuntimeInfo {
  version: string;
  dataDir: string;
  databasePath: string;
  pdfDir: string;
  configPath: string;
}

export interface DesktopCollectorTriggerResult {
  ok: boolean;
  running: boolean;
  message?: string;
}

export interface DesktopAiProviderInput {
  name?: string;
  providerType?: string;
  baseUrl?: string;
  model?: string;
  apiKey?: string;
  isDefault?: boolean;
  clearApiKey?: boolean;
}

export interface DesktopCollectorHistory {
  ok: boolean;
  runs: unknown[];
  lastRunAt: string | null;
}

export interface LegacyDataSummary {
  tables: Record<string, number>;
  paperCount: number;
  ratingCount: number;
  favoriteCount: number;
  annotationCount: number;
  pdfFileCount: number;
  pdfBytes: number;
  configFiles: string[];
  skippedEntries: string[];
}

export interface LegacyImportRequest {
  sourceDir: string;
  targetDir: string;
}

export type LegacyImportStage = "validate" | "database" | "pdfs" | "config" | "finalize";

export interface LegacyImportProgress {
  stage: LegacyImportStage;
  percent: number;
  completed: number;
  total: number;
}

export interface LegacyImportReport {
  sourceDir: string;
  targetDir: string;
  tables: Record<string, number>;
  paperCount: number;
  addedTables: string[];
  pdfFileCount: number;
  pdfBytes: number;
  copiedConfigFiles: string[];
  skippedEntries: string[];
  verified: boolean;
  sourcePreserved: boolean;
}

export const LEGACY_IMPORT_PROGRESS_EVENT = "legacy-import-progress";
export const COLLECTOR_PROGRESS_EVENT = "collector-progress";
export const PDF_RESTORE_EVENT = "pdf-restore-to-main";

export function getDesktopRuntimeInfo(): Promise<DesktopRuntimeInfo> {
  return invoke<DesktopRuntimeInfo>("get_runtime_info");
}

export function openDesktopExternalUrl(url: string): Promise<void> {
  return invoke<{ ok: boolean }>("open_external_url", { url }).then(() => undefined);
}

export function listDesktopLocalPdfs(): Promise<LocalPdfsResponse> {
  return invoke<LocalPdfsResponse>("list_local_pdfs");
}

export function getDesktopFavoritesPage(
  page: number,
  pageSize: number,
  showHidden: boolean,
): Promise<FavoritesPageResponse> {
  return invoke<FavoritesPageResponse>("get_favorites_page", { page, pageSize, showHidden });
}

export function getDesktopBootstrap(): Promise<BootstrapData> {
  return invoke<BootstrapData>("get_bootstrap");
}

export function exportDesktopFavoritesMarkdown(): Promise<string> {
  return invoke<string>("export_favorites_markdown");
}

export interface DesktopPoolPageQuery {
  date?: string | null;
  q?: string;
  keyword?: string;
  journal?: string;
  published?: string;
  sort?: PoolSort;
  page: number;
  pageSize: number;
}

export function getDesktopPoolPage(query: DesktopPoolPageQuery): Promise<PoolPageResponse> {
  return invoke<PoolPageResponse>("get_pool_page", {
    date: query.date ?? null,
    query: query.q ?? "",
    keyword: query.keyword ?? "",
    journal: query.journal ?? "all",
    published: query.published ?? "",
    sort: query.sort ?? "published",
    page: query.page,
    pageSize: query.pageSize,
  });
}

export interface DesktopRecommendationPageQuery {
  date?: string | null;
  page: number;
  pageSize: number;
  showHidden: boolean;
}

export function getDesktopRecommendationsPage(
  options: DesktopRecommendationPageQuery,
): Promise<RecommendationPageResponse> {
  return invoke<RecommendationPageResponse>("get_recommendations_page", {
    date: options.date ?? null,
    page: options.page,
    pageSize: options.pageSize,
    showHidden: options.showHidden,
  });
}

export function getDesktopPreferences(): Promise<PreferencesResponse> {
  return invoke<PreferencesResponse>("get_preferences");
}

export function ensureDesktopDailyRecommendation(date: string): Promise<DailyMutationResponse> {
  return invoke<DailyMutationResponse>("ensure_daily_recommendation", { date, size: null });
}

export function rebuildDesktopDailyRecommendation(date: string): Promise<DailyMutationResponse> {
  return invoke<DailyMutationResponse>("rebuild_daily_recommendation", { date, size: null });
}

export function inspectLegacyData(sourceDir: string): Promise<LegacyDataSummary> {
  return invoke<LegacyDataSummary>("inspect_legacy_data", { sourceDir });
}

export function importLegacyData(request: LegacyImportRequest): Promise<LegacyImportReport> {
  return invoke<LegacyImportReport>("import_legacy_data", { request });
}

export function onLegacyImportProgress(
  handler: (progress: LegacyImportProgress) => void,
): Promise<UnlistenFn> {
  return listen<LegacyImportProgress>(LEGACY_IMPORT_PROGRESS_EVENT, (event) => {
    handler(event.payload);
  });
}

export function onDesktopCollectorProgress(
  handler: (progress: CollectorProgress) => void,
): Promise<UnlistenFn> {
  return listen<CollectorProgress>(COLLECTOR_PROGRESS_EVENT, (event) => {
    handler(event.payload);
  });
}

export function getDesktopCollectorStatus(): Promise<CollectorStatus> {
  return invoke<CollectorStatus>("get_collector_status");
}

export function getDesktopCollectorSchedule(): Promise<CollectorScheduleResponse> {
  return invoke<CollectorScheduleResponse>("get_collector_schedule");
}

export function saveDesktopCollectorSchedule(
  times: string[],
  enabled: boolean | null,
): Promise<CollectorScheduleResponse> {
  return invoke<CollectorScheduleResponse>("update_collector_schedule", { times, enabled });
}

export function triggerDesktopCollect(
  apply: boolean,
  source: string | null = null,
  range: CollectRangeRequest | null = null,
): Promise<DesktopCollectorTriggerResult> {
  return invoke<DesktopCollectorTriggerResult>("trigger_collect", { apply, source, range });
}

export function getDesktopCollectorJournals(): Promise<CollectorJournalsResponse> {
  return invoke<CollectorJournalsResponse>("get_collector_journals");
}

export function saveDesktopCollectorJournals(
  journals: string[],
): Promise<CollectorJournalsResponse> {
  return invoke<CollectorJournalsResponse>("save_collector_journals", { journals });
}

export function getDesktopCollectorHistory(): Promise<DesktopCollectorHistory> {
  return invoke<DesktopCollectorHistory>("get_collector_history");
}

export function getDesktopAiFeatures(): Promise<AiFeaturesResponse> {
  return invoke<AiFeaturesResponse>("get_ai_features");
}

export function saveDesktopAiFeatures(
  features: Partial<AiFeatures>,
): Promise<AiFeaturesResponse> {
  return invoke<AiFeaturesResponse>("save_ai_features", { features });
}

export function getDesktopAiSettings(): Promise<AiSettingsResponse> {
  return invoke<AiSettingsResponse>("get_ai_settings");
}

export function saveDesktopAiSettings(
  apiKey: string | null,
  clear: boolean,
): Promise<AiSettingsResponse> {
  return invoke<AiSettingsResponse>("save_ai_settings", { apiKey, clear });
}

export function getDesktopAiProviders(): Promise<AiProvidersResponse> {
  return invoke<AiProvidersResponse>("get_ai_providers");
}

export function createDesktopAiProvider(
  input: DesktopAiProviderInput,
): Promise<AiProvidersResponse> {
  return invoke<AiProvidersResponse>("create_ai_provider", { input });
}

export function updateDesktopAiProvider(
  providerId: string,
  input: DesktopAiProviderInput,
): Promise<AiProvidersResponse> {
  return invoke<AiProvidersResponse>("update_ai_provider", { providerId, input });
}

export function deleteDesktopAiProvider(providerId: string): Promise<AiProvidersResponse> {
  return invoke<AiProvidersResponse>("delete_ai_provider", { providerId });
}

export function setDefaultDesktopAiProvider(providerId: string): Promise<AiProvidersResponse> {
  return invoke<AiProvidersResponse>("set_default_ai_provider", { providerId });
}

export function testDesktopAiProvider(providerId: string): Promise<ProviderTestResult> {
  return invoke<ProviderTestResult>("test_ai_provider", { providerId });
}

export function translateDesktopPaper(
  paperId: string,
  field: string,
): Promise<TranslationResponse> {
  return invoke<TranslationResponse>("translate_paper", { paperId, field });
}

export function getDesktopPdfSettings(): Promise<PdfSettingsResponse> {
  return invoke<PdfSettingsResponse>("get_pdf_settings");
}

export function saveDesktopPdfSettings(autoDownload: boolean): Promise<PdfSettingsResponse> {
  return invoke<PdfSettingsResponse>("save_pdf_settings", { autoDownload });
}

export function downloadDesktopPaperPdf(
  paperId: string,
  url: string | null = null,
): Promise<PdfDownloadResponse> {
  return invoke<PdfDownloadResponse>("download_paper_pdf", { paperId, url });
}

export const FAVORITE_PDF_EVENT = "favorite-pdf-progress";

export function findDesktopFavoritePdf(paperId: string): Promise<FavoritePdfResponse> {
  return invoke<FavoritePdfResponse>("find_favorite_pdf", { paperId });
}

export function resumeDesktopFavoritePdfDownloads(): Promise<ResumeFavoritePdfResponse> {
  return invoke<ResumeFavoritePdfResponse>("resume_favorite_pdf_downloads");
}

export function setDesktopFavorite(
  paperId: string,
  favorite: boolean,
): Promise<FavoriteMutationResponse> {
  return invoke<FavoriteMutationResponse>("set_favorite", { paperId, favorite });
}

export function saveDesktopFavoriteNote(
  paperId: string,
  note: string,
): Promise<FavoriteMutationResponse> {
  return invoke<FavoriteMutationResponse>("save_favorite_note", { paperId, note });
}

export function saveDesktopFeedback(
  paperId: string,
  rating: number | null,
): Promise<FeedbackMutationResponse> {
  return invoke<FeedbackMutationResponse>("save_feedback", { paperId, rating });
}

export function archiveDesktopFeedback(label?: string): Promise<FeedbackMutationResponse> {
  return invoke<FeedbackMutationResponse>("archive_feedback", { label: label ?? null });
}

export function restoreDesktopFeedbackArchive(
  archiveId: string,
): Promise<FeedbackMutationResponse> {
  return invoke<FeedbackMutationResponse>("restore_feedback_archive", { archiveId });
}

export function deleteDesktopFeedbackArchive(
  archiveId: string,
): Promise<FeedbackMutationResponse> {
  return invoke<FeedbackMutationResponse>("delete_feedback_archive", { archiveId });
}

export function readDesktopLocalPdf(paperId: string): Promise<ArrayBuffer> {
  return invoke<ArrayBuffer>("read_local_pdf", { paperId });
}

export function getDesktopPdfMetadata(paperId: string): Promise<PdfMetadataResponse> {
  return invoke<PdfMetadataResponse>("get_pdf_metadata", { paperId });
}

export function openDesktopPdfWindow(
  paperId: string,
  title: string,
  view: PdfWindowViewState,
): Promise<PdfWindowResponse> {
  return invoke<PdfWindowResponse>("open_pdf_window", { paperId, title, view });
}

export function restoreDesktopPdfWindow(
  paperId: string,
  view: PdfWindowViewState,
): Promise<void> {
  return invoke<void>("restore_pdf_window", { paperId, view });
}

export function getDesktopSetupStatus(): Promise<SetupStatusResponse> {
  return invoke<SetupStatusResponse>("get_setup_status");
}

export function changeDesktopSetupDataDir(
  dataDir: string,
): Promise<SetupStatusResponse & { changed: boolean }> {
  return invoke<SetupStatusResponse & { changed: boolean }>("change_setup_data_dir", {
    dataDir,
  });
}

export function completeDesktopOnboarding(skipped = false): Promise<SetupStatusResponse> {
  return invoke<SetupStatusResponse>("complete_onboarding", { skipped });
}

export function getDesktopAppConfig(): Promise<AppConfig> {
  return invoke<AppConfig>("get_app_config");
}

export function saveDesktopAppConfig(config: AppConfig): Promise<AppConfig> {
  return invoke<AppConfig>("save_app_config", { config });
}

export function setDesktopMinimizeToTray(enabled: boolean): Promise<boolean> {
  return invoke<boolean>("set_minimize_to_tray", { enabled });
}

export function openDesktopOnboardingWindow(): Promise<void> {
  return invoke<null>("open_onboarding_window").then(() => undefined);
}

export function finishDesktopOnboardingWindow(): Promise<void> {
  return invoke<null>("finish_onboarding_window").then(() => undefined);
}

export function getDesktopLocalPaths(): Promise<PathsResponse> {
  return invoke<PathsResponse>("get_local_paths");
}

export function startDesktopDataMigration(
  dataDir: string,
): Promise<PathMigrationStartResponse> {
  return invoke<PathMigrationStartResponse>("migrate_data_dir", { dataDir });
}

export function getDesktopPathMigrationStatus(): Promise<PathMigrationStatusResponse> {
  return invoke<PathMigrationStatusResponse>("get_path_migration_status");
}

export function listDesktopAnnotations(paperId: string): Promise<PdfAnnotationsResponse> {
  return invoke<PdfAnnotationsResponse>("list_annotations", { paperId });
}

export function createDesktopAnnotation(
  paperId: string,
  payload: PdfAnnotationCreate,
): Promise<PdfAnnotationMutationResponse> {
  return invoke<PdfAnnotationMutationResponse>("create_annotation", { paperId, payload });
}

export function updateDesktopAnnotation(
  paperId: string,
  annotationId: string,
  payload: { note?: string; color?: string },
): Promise<PdfAnnotationMutationResponse> {
  return invoke<PdfAnnotationMutationResponse>("update_annotation", {
    paperId,
    annotationId,
    payload,
  });
}

export function deleteDesktopAnnotation(
  paperId: string,
  annotationId: string,
): Promise<PdfAnnotationDeleteResponse> {
  return invoke<PdfAnnotationDeleteResponse>("delete_annotation", { paperId, annotationId });
}

export function interpretDesktopPaper(
  paperId: string,
  field: InsightField,
): Promise<InsightResponse> {
  return invoke<InsightResponse>("interpret_paper", { paperId, field });
}

export function saveDesktopRecommendationProfile(
  keywords: string[],
  description: string,
  aiEnabled: boolean,
): Promise<ProfileSaveResponse> {
  return invoke<ProfileSaveResponse>("save_recommendation_profile", {
    keywords,
    description,
    aiEnabled,
  });
}
