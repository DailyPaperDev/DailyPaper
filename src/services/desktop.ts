import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AiModelDiscoveryInput,
  AiModelDiscoveryResponse,
  AiFeatures,
  AppConfig,
  AiFeaturesResponse,
  AiProviderInput,
  AiProvidersResponse,
  AiSettingsResponse,
  AnalyticsTrackRequest,
  AnalyticsTrackResponse,
  BootstrapData,
  CollectRangeRequest,
  CollectorArxivCategoriesResponse,
  CollectorBiorxivCategoriesResponse,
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
  LibraryCollectionResponse,
  LibraryDoiResponse,
  LibraryOkResponse,
  LibraryPageResponse,
  LibraryPdfDownloadResponse,
  LibraryPdfImportDecision,
  LibraryPdfImportResponse,
  LibraryPdfSourcesResponse,
  LibraryPaperMetadata,
  LibrarySendResponse,
  LibrarySort,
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
  LibraryTagResponse,
  LibraryTrashResponse,
  LibraryRefreshMetadataResponse,
} from "../types/api";

interface DesktopCollectorTriggerResult {
  running: boolean;
}

const COLLECTOR_PROGRESS_EVENT = "collector-progress";
export const PDF_RESTORE_EVENT = "pdf-restore-to-main";

export function getDesktopRuntimeInfo(): Promise<unknown> {
  return invoke<unknown>("get_runtime_info");
}

export function trackDesktopAnalytics(request: AnalyticsTrackRequest): Promise<AnalyticsTrackResponse> {
  return invoke<AnalyticsTrackResponse>("ga_track_events", { request });
}

export function openDesktopExternalUrl(url: string): Promise<void> {
  return invoke<{ ok: boolean }>("open_external_url", { url }).then(() => undefined);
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

interface DesktopPoolPageQuery {
  date?: string | null;
  q?: string;
  keyword?: string;
  keywords?: string[];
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
    ...(query.keywords?.length ? { keywords: query.keywords } : {}),
    journal: query.journal ?? "all",
    published: query.published ?? "",
    sort: query.sort ?? "published",
    page: query.page,
    pageSize: query.pageSize,
  });
}

interface DesktopRecommendationPageQuery {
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

export function getDesktopCollectorArxivCategories(): Promise<CollectorArxivCategoriesResponse> {
  return invoke<CollectorArxivCategoriesResponse>("get_collector_arxiv_categories");
}

export function saveDesktopCollectorArxivCategories(
  categories: string[],
): Promise<CollectorArxivCategoriesResponse> {
  return invoke<CollectorArxivCategoriesResponse>("save_collector_arxiv_categories", { categories });
}

export function getDesktopCollectorBiorxivCategories(): Promise<CollectorBiorxivCategoriesResponse> {
  return invoke<CollectorBiorxivCategoriesResponse>("get_collector_biorxiv_categories");
}

export function saveDesktopCollectorBiorxivCategories(
  categories: string[],
): Promise<CollectorBiorxivCategoriesResponse> {
  return invoke<CollectorBiorxivCategoriesResponse>("save_collector_biorxiv_categories", { categories });
}

export function getDesktopAiFeatures(): Promise<AiFeaturesResponse> {
  return invoke<AiFeaturesResponse>("get_ai_features");
}

export function saveDesktopAiFeatures(
  features: Partial<AiFeatures>,
): Promise<AiFeaturesResponse> {
  return invoke<AiFeaturesResponse>("save_ai_features", { features });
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
  input: AiProviderInput,
): Promise<AiProvidersResponse> {
  return invoke<AiProvidersResponse>("create_ai_provider", { input });
}

export function updateDesktopAiProvider(
  providerId: string,
  input: AiProviderInput,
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

export function discoverDesktopAiModels(
  input: AiModelDiscoveryInput,
): Promise<AiModelDiscoveryResponse> {
  return invoke<AiModelDiscoveryResponse>("discover_ai_models", { input });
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

interface DesktopPdfSourceUrlResponse {
  ok: boolean;
  url: string;
}

export async function getDesktopPdfSourceUrl(
  paperId: string,
  attachmentId?: string | null,
): Promise<string> {
  const response = await invoke<DesktopPdfSourceUrlResponse>("resolve_pdf_source_url", {
    paperId,
    attachmentId: attachmentId ?? null,
  });
  if (!response.url) throw new Error("无法解析 PDF 地址");
  return response.url;
}

export function getDesktopPdfMetadata(paperId: string): Promise<PdfMetadataResponse> {
  return invoke<PdfMetadataResponse>("get_pdf_metadata", { paperId });
}

interface DesktopLibraryPageQuery {
  query?: string;
  collectionId?: string | null;
  tagId?: string | null;
  sort?: LibrarySort;
  page: number;
  pageSize: number;
}

export function getDesktopLibraryPage(query: DesktopLibraryPageQuery): Promise<LibraryPageResponse> {
  return invoke<LibraryPageResponse>("library_get_page", {
    query: query.query ?? "",
    collectionId: query.collectionId ?? null,
    tagId: query.tagId ?? null,
    sort: query.sort ?? "added",
    page: query.page,
    pageSize: query.pageSize,
  });
}

export function createDesktopLibraryCollection(name: string): Promise<LibraryCollectionResponse> {
  return invoke<LibraryCollectionResponse>("library_create_collection", { name });
}

export function renameDesktopLibraryCollection(
  collectionId: string,
  name: string,
): Promise<LibraryCollectionResponse> {
  return invoke<LibraryCollectionResponse>("library_rename_collection", { collectionId, name });
}

export function setDesktopLibraryCollectionIcon(
  collectionId: string,
  icon: string,
): Promise<LibraryCollectionResponse> {
  return invoke<LibraryCollectionResponse>("library_set_collection_icon", { collectionId, icon });
}

export function deleteDesktopLibraryCollection(collectionId: string): Promise<LibraryOkResponse> {
  return invoke<LibraryOkResponse>("library_delete_collection", { collectionId });
}

export function setDesktopLibraryPaperCollections(
  paperId: string,
  collectionIds: string[],
): Promise<unknown> {
  return invoke("library_set_paper_collections", { paperId, collectionIds });
}

export function setDesktopLibraryPaperTags(paperId: string, tags: string[]): Promise<unknown> {
  return invoke("library_set_paper_tags", { paperId, tags });
}

export function deleteDesktopLibraryTag(tagId: string): Promise<LibraryOkResponse> {
  return invoke<LibraryOkResponse>("library_delete_tag", { tagId });
}

export function renameDesktopLibraryTag(tagId: string, name: string): Promise<LibraryTagResponse> {
  return invoke<LibraryTagResponse>("library_rename_tag", { tagId, name });
}

export function deleteDesktopLibraryPaper(paperId: string): Promise<LibraryOkResponse> {
  return invoke<LibraryOkResponse>("library_delete_paper", { paperId });
}

export function restoreDesktopLibraryPaper(paperId: string): Promise<LibraryOkResponse> {
  return invoke<LibraryOkResponse>("library_restore_paper", { paperId });
}

export function purgeDesktopLibraryPaper(paperId: string): Promise<LibraryOkResponse> {
  return invoke<LibraryOkResponse>("library_purge_paper", { paperId });
}

export function getDesktopLibraryTrash(): Promise<LibraryTrashResponse> {
  return invoke<LibraryTrashResponse>("library_get_trash");
}

export function refreshDesktopLibraryMetadata(paperId: string): Promise<LibraryRefreshMetadataResponse> {
  return invoke<LibraryRefreshMetadataResponse>("library_refresh_metadata", { paperId });
}

export interface DesktopLibraryImportPdfOptions {
  decision?: LibraryPdfImportDecision | null;
  metadata?: LibraryPaperMetadata | null;
  metadataMatched?: boolean | null;
}

export function importDesktopLibraryPdf(
  filePath: string,
  paperId: string | null = null,
  collectionId: string | null = null,
  options?: DesktopLibraryImportPdfOptions,
): Promise<LibraryPdfImportResponse> {
  return invoke<LibraryPdfImportResponse>("library_import_pdf", {
    filePath,
    paperId,
    collectionId,
    decision: options?.decision ?? null,
    metadata: options?.metadata ?? null,
    metadataMatched: options?.metadataMatched ?? null,
  });
}

export function sendDesktopLibraryPaper(
  paperId: string,
  collectionId: string | null = null,
): Promise<LibrarySendResponse> {
  return invoke<LibrarySendResponse>("library_send_paper", { paperId, collectionId });
}

export function downloadDesktopLibraryPdf(
  paperId: string,
  sourceUrl: string | null = null,
): Promise<LibraryPdfDownloadResponse> {
  return invoke<LibraryPdfDownloadResponse>("library_download_pdf", { paperId, sourceUrl });
}

export function getDesktopLibraryPdfSources(
  paperId: string,
): Promise<LibraryPdfSourcesResponse> {
  return invoke<LibraryPdfSourcesResponse>("library_pdf_sources", { paperId });
}

export function addDesktopLibraryByDoi(
  doi: string,
  autoDownloadPdf = true,
): Promise<LibraryDoiResponse> {
  return invoke<LibraryDoiResponse>("library_add_by_doi", { doi, autoDownloadPdf });
}

export function getDesktopLibraryAttachmentMetadata(attachmentId: string): Promise<PdfMetadataResponse> {
  return invoke<PdfMetadataResponse>("library_attachment_metadata", { attachmentId });
}

export function deleteDesktopLibraryAttachment(attachmentId: string): Promise<LibraryOkResponse> {
  return invoke<LibraryOkResponse>("library_delete_attachment", { attachmentId });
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

export function listDesktopAnnotations(
  paperId: string,
  attachmentId?: string | null,
): Promise<PdfAnnotationsResponse> {
  const args: Record<string, unknown> = { paperId };
  if (attachmentId) args.attachmentId = attachmentId;
  return invoke<PdfAnnotationsResponse>("list_annotations", args);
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
