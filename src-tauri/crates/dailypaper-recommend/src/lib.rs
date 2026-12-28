//! Local recommendation engine and page read models.

mod engine;
mod pages;
mod pool;
mod profile;

pub use engine::{
    RecommendationDimension, RecommendationModel, RecommendationResult, RecommendationScore,
    RecommendationSignals, RecommendationSource, RecommendationStats,
};
pub use pages::{
    DEFAULT_PAGE_SIZE, DailyMutationResponse, DailyRecommendationPageRecord, PagePayload,
    PoolDateOption, PoolJournalOption, PoolPageResponse, PreferencesRecommendation,
    PreferencesResponse, RecommendError, RecommendationPageResponse, RecommendationRecordSummary,
    RecommendationSection, ensure_daily_recommendation, get_pool_page, get_pool_page_with_keywords,
    get_pool_page_with_published, get_preferences, get_recommendations_page, rating_labels,
    rebuild_daily_recommendation,
};
pub use pool::{
    DEFAULT_POOL_SORT, POOL_SORTS, group_ids_by_day, list_days, matches_tokens, paper_text,
    papers_for_day, parse_query, pool_day, sort_papers,
};
pub use profile::{
    IntentProfile, MAX_DESCRIPTION_LENGTH, MAX_KEYWORD_LENGTH, MAX_PROFILE_KEYWORDS,
    clean_profile_keywords, normalize,
};
