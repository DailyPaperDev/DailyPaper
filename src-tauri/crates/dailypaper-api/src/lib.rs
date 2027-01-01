//! Typed Tauri IPC commands exposed to the Vue frontend.
//!
//! Commands in this crate are thin adapters: they validate/serialize inputs,
//! call the stable runtime/storage/feature APIs and map errors to safe strings.

mod agent;
mod ai;
mod browser;
mod collector;
mod config;
mod favorite_pdf;
mod favorites;
mod feedback;
mod ga;
mod library;
mod pages;
mod paths;
mod pdf;
mod pdf_source;
mod pdf_window;
mod recommendation;
mod runtime;
mod setup;
mod storage;
mod validation;

pub use agent::{
    AgentCompactConversationResponse, AgentContextStatusResponse, AgentConversationResponse,
    AgentConversationUserMessagesResponse, AgentConversationsResponse,
    AgentDeleteConversationResponse, AgentDeleteMemoryResponse, AgentFollowUpQuestionsResponse,
    AgentListMemoriesResponse, AgentResetMemoriesResponse, AgentResolveAnnotationsResponse,
    AgentSearchMemoriesResponse, AgentSearchResponse, cancel_agent_run, compact_agent_conversation,
    delete_agent_conversation, delete_agent_memory, generate_agent_follow_up_questions,
    get_agent_context_status, get_agent_conversation, list_agent_conversation_user_messages,
    list_agent_conversations, list_agent_memories, rename_agent_conversation, reset_agent_memories,
    resolve_agent_annotations, search_agent_conversations, search_agent_memories, start_agent_run,
    submit_agent_snapshot,
};
pub use ai::{
    AiOperationLocks, DiscoverAiModelsRequest, create_ai_provider, delete_ai_provider,
    discover_ai_models, get_ai_features, get_ai_providers, interpret_paper, save_ai_features,
    save_ai_settings, set_default_ai_provider, test_ai_provider, translate_paper,
    update_ai_provider,
};
pub use browser::{
    BrowserLiteratureSearch, BrowserPageBridge, BrowserPageResponse, BrowserPageSource,
    BrowserPublisherInfo, BrowserRuntimeState, browser_extract_page, get_browser_publishers,
};
pub use collector::{
    get_collector_arxiv_categories, get_collector_biorxiv_categories, get_collector_journals,
    get_collector_status, save_collector_arxiv_categories, save_collector_biorxiv_categories,
    save_collector_journals, trigger_collect, update_collector_schedule,
};
pub use config::{APP_CONFIG_PATH, get_app_config, load_app_config, save_app_config};
pub use favorite_pdf::{
    FAVORITE_PDF_EVENT, FavoritePdfJobs, ResumeFavoritePdfResponse, resume_favorite_pdf_downloads,
    start_favorite_pdf_job_if_needed,
};
pub use favorites::{
    FavoriteNoteResponse, FavoriteToggleResponse, FavoritesPageResponse, get_favorites_page,
    save_favorite_note, set_favorite,
};
pub use feedback::{
    FeedbackArchiveDeleteResponse, FeedbackArchiveResponse, FeedbackRestoreResponse,
    FeedbackSaveResponse, archive_feedback, delete_feedback_archive, restore_feedback_archive,
    save_feedback,
};
pub use ga::{
    DEFAULT_GA_MEASUREMENT_ID, GA_DEBUG_ENV, GA_MEASUREMENT_ID_ENV, GaRuntimeState,
    GaTrackResponse, ga_track_events,
};
pub use library::{
    LibraryCollectionResponse, LibraryDoiResponse, LibraryOkResponse, LibraryPageResponse,
    LibraryPaperRelationsResponse, LibraryPdfDownloadResponse, LibraryPdfImportDecision,
    LibraryPdfImportResponse, LibraryPdfSource, LibraryPdfSourcesResponse,
    LibraryRefreshMetadataResponse, LibrarySendResponse, LibraryTagResponse, LibraryTrashItem,
    LibraryTrashResponse, import_library_pdf_with_service,
    import_library_pdf_with_service_and_lookup, library_add_by_doi,
    library_add_by_doi_with_service_and_lookup, library_attachment_metadata,
    library_create_collection, library_delete_attachment, library_delete_collection,
    library_delete_paper, library_delete_tag, library_download_pdf,
    library_download_pdf_source_with_service_and_lookup,
    library_download_pdf_with_service_and_lookup, library_get_page, library_get_trash,
    library_import_pdf, library_pdf_sources, library_pdf_sources_with_service_and_lookup,
    library_purge_paper, library_read_attachment, library_refresh_metadata,
    library_rename_collection, library_rename_tag, library_restore_paper, library_send_paper,
    library_send_paper_with_service_and_lookup, library_set_collection_icon,
    library_set_paper_collections, library_set_paper_tags, purge_library_paper_with_service,
    refresh_library_paper_metadata_with_lookup, resolve_pdf_metadata_with_lookup,
};
pub use pages::{
    ensure_daily_recommendation, get_pool_page, get_preferences, get_recommendations_page,
    rebuild_daily_recommendation,
};
pub use paths::{
    DataMigrationState, DesktopPathState, MigrationProgress, PathMigrationStartResponse,
    PathMigrationStatusResponse, PathsResponse, get_local_paths, get_path_migration_status,
    migrate_data_dir,
};
pub use pdf::{
    PdfMetadataResponse, create_annotation, create_annotation_with_service, delete_annotation,
    download_paper_pdf, find_favorite_pdf, get_pdf_metadata, get_pdf_settings, list_annotations,
    list_annotations_with_service, read_local_pdf, save_pdf_settings, update_annotation,
};
pub use pdf_source::{PdfSourceServer, PdfSourceUrlResponse, resolve_pdf_source_url};
pub use pdf_window::{
    PDF_RESTORE_EVENT, PdfRestorePayload, PdfWindowResponse, PdfWindowView, build_pdf_window_route,
    clean_pdf_window_title, open_pdf_window, pdf_window_label, restore_pdf_window,
};
pub use recommendation::{
    RecommendationAiStatus, RecommendationProfileResponseWithAi, save_recommendation_profile,
};
pub use runtime::{
    OpenExternalUrlResponse, SaveAgentArtifactResponse, get_runtime_info, open_external_url,
    save_agent_artifact,
};
pub use setup::{
    ChangeSetupDataDirResponse, SetupStatusResponse, change_setup_data_dir, complete_onboarding,
    get_setup_status,
};
pub use storage::{export_favorites_markdown, get_bootstrap};
