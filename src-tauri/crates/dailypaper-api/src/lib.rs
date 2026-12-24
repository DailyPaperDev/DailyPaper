//! Typed Tauri IPC commands exposed to the Vue frontend.
//!
//! Commands in this crate are thin adapters: they validate/serialize inputs,
//! call the stable runtime/storage/feature APIs and map errors to safe strings.

mod ai;
mod collector;
mod config;
mod favorite_pdf;
mod favorites;
mod feedback;
mod import;
mod library;
mod pages;
mod paths;
mod pdf;
mod pdf_window;
mod recommendation;
mod runtime;
mod setup;
mod storage;
mod validation;

pub use ai::{
    AiOperationLocks, create_ai_provider, delete_ai_provider, get_ai_features, get_ai_providers,
    get_ai_settings, interpret_paper, save_ai_features, save_ai_settings, set_default_ai_provider,
    test_ai_provider, translate_paper, update_ai_provider,
};
pub use collector::{
    get_collector_history, get_collector_journals, get_collector_schedule, get_collector_status,
    save_collector_journals, trigger_collect, update_collector_schedule,
};
pub use config::{APP_CONFIG_PATH, get_app_config, load_app_config, save_app_config};
pub use favorite_pdf::{
    FAVORITE_PDF_EVENT, FavoritePdfJobs, ResumeFavoritePdfResponse, resume_favorite_pdf_downloads,
    start_favorite_pdf_job_if_needed,
};
pub use favorites::{
    FavoriteNoteResponse, FavoriteToggleResponse, FavoritesListResponse, FavoritesPageResponse,
    get_favorites_page, list_favorites, save_favorite_note, set_favorite,
};
pub use feedback::{
    FeedbackArchiveDeleteResponse, FeedbackArchiveResponse, FeedbackArchivesResponse,
    FeedbackBulkResponse, FeedbackClearResponse, FeedbackRestoreResponse, FeedbackSaveResponse,
    archive_feedback, delete_feedback_archive, list_feedback_archives, reset_feedback,
    restore_feedback_archive, save_feedback, save_feedback_bulk,
};
pub use import::{import_legacy_data, inspect_legacy_data};
pub use library::{
    LibraryAttachmentResponse, LibraryCollectionResponse, LibraryDoiResponse, LibraryOkResponse,
    LibraryPageResponse, LibraryPaperRelationsResponse, LibraryPdfImportDecision,
    LibraryPdfImportResponse, LibrarySendResponse, import_library_pdf_with_service,
    library_add_by_doi, library_attachment_metadata, library_create_collection,
    library_delete_attachment, library_delete_collection, library_delete_tag, library_get_page,
    library_import_pdf, library_lookup_metadata, library_read_attachment,
    library_rename_collection, library_send_paper, library_set_paper_collections,
    library_set_paper_tags,
};
pub use pages::{
    ensure_daily_recommendation, get_pool_page, get_preferences, get_recommendations_page,
    rebuild_daily_recommendation,
};
pub use paths::{
    DataMigrationState, DesktopPathState, MigrationProgress, PathMigrationResult,
    PathMigrationStartResponse, PathMigrationStatusResponse, PathsResponse, get_local_paths,
    get_path_migration_status, migrate_data_dir,
};
pub use pdf::{
    LocalPdfsResponse, PdfMetadataResponse, create_annotation, delete_annotation,
    download_paper_pdf, find_favorite_pdf, get_pdf_metadata, get_pdf_settings, list_annotations,
    list_local_pdfs, read_local_pdf, save_pdf_settings, update_annotation,
};
pub use pdf_window::{
    PDF_RESTORE_EVENT, PdfRestorePayload, PdfWindowResponse, PdfWindowView, build_pdf_window_route,
    clean_pdf_window_title, open_pdf_window, pdf_window_label, restore_pdf_window,
};
pub use recommendation::{
    RecommendationAiStatus, RecommendationProfileResponse, RecommendationProfileResponseWithAi,
    get_recommendation_profile, save_recommendation_profile,
};
pub use runtime::{OpenExternalUrlResponse, get_runtime_info, open_external_url};
pub use setup::{
    ChangeSetupDataDirResponse, SetupJournals, SetupStatusResponse, change_setup_data_dir,
    complete_onboarding, get_setup_status,
};
pub use storage::{KeywordsResponse, export_favorites_markdown, get_bootstrap, get_keywords};
