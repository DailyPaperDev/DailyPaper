//! Page-scoped read models for the paper pool, daily recommendations and preferences.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use dailypaper_storage::{FavoriteRecord, LocalPdfRecord, PaperRecord, Storage, StorageError};

use crate::engine::{
    RecommendationModel, RecommendationResult, RecommendationScore, RecommendationSignals,
    RecommendationStats,
};
use crate::profile::IntentProfile;

mod daily;
mod pool;
mod preferences;
mod recommendations;

pub use daily::{DailyMutationResponse, ensure_daily_recommendation, rebuild_daily_recommendation};
pub use pool::{
    PoolDateOption, PoolJournalOption, PoolPageResponse, get_pool_page,
    get_pool_page_with_keywords, get_pool_page_with_published,
};
pub use preferences::{PreferencesRecommendation, PreferencesResponse, get_preferences};
pub use recommendations::{
    DailyRecommendationPageRecord, RecommendationPageResponse, RecommendationRecordSummary,
    RecommendationSection, get_recommendations_page,
};

pub const DEFAULT_PAGE_SIZE: usize = 10;
pub const MAX_PAGE_SIZE: usize = 100;
pub(super) const DEFAULT_DAILY_SIZE: i64 = 20;

#[derive(Debug, thiserror::Error)]
pub enum RecommendError {
    #[error("{0}")]
    InvalidInput(String),
    #[error(transparent)]
    Storage(#[from] StorageError),
}

pub(super) fn invalid(message: impl Into<String>) -> RecommendError {
    RecommendError::InvalidInput(message.into())
}

pub fn rating_labels() -> BTreeMap<String, String> {
    [
        ("1", "不感兴趣"),
        ("2", "较少关注"),
        ("3", "一般"),
        ("4", "感兴趣"),
        ("5", "非常感兴趣"),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_owned(), value.to_owned()))
    .collect()
}

fn is_iso_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 10
        && bytes[..4].iter().all(u8::is_ascii_digit)
        && bytes[4] == b'-'
        && bytes[5..7].iter().all(u8::is_ascii_digit)
        && bytes[7] == b'-'
        && bytes[8..].iter().all(u8::is_ascii_digit)
}

pub(super) fn clean_date(value: Option<&str>) -> Result<Option<String>, RecommendError> {
    let Some(raw) = value else {
        return Ok(None);
    };
    let text = raw.trim();
    if text.is_empty() {
        return Ok(None);
    }
    if !is_iso_date(text) {
        return Err(invalid("日期必须为 YYYY-MM-DD"));
    }
    Ok(Some(text.to_owned()))
}

pub(super) fn clean_optional_str(
    value: &str,
    name: &str,
    max_len: usize,
) -> Result<String, RecommendError> {
    let text = value.trim();
    if text.chars().count() > max_len {
        return Err(invalid(format!("{name} 过长")));
    }
    Ok(text.to_owned())
}

pub(super) fn parse_page(page: i64, page_size: i64) -> Result<(usize, usize), RecommendError> {
    if page < 1 {
        return Err(invalid("page 必须是正整数"));
    }
    if !(1..=MAX_PAGE_SIZE as i64).contains(&page_size) {
        return Err(invalid("pageSize 必须是 1–100 的整数"));
    }
    Ok((page as usize, page_size as usize))
}

pub(super) fn validate_daily_date(date: &str) -> Result<&str, RecommendError> {
    if !is_iso_date(date) {
        return Err(invalid("推荐日期必须为 YYYY-MM-DD"));
    }
    Ok(date)
}

pub(super) fn validate_daily_size(size: i64) -> Result<usize, RecommendError> {
    if !(1..=100).contains(&size) {
        return Err(invalid("每日推荐数量必须是 1–100 的整数"));
    }
    Ok(size as usize)
}

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RecommendationInfo {
    pub has_signal: bool,
    pub stats: RecommendationStats,
    pub scores: BTreeMap<String, RecommendationScore>,
    pub positive_tags: Vec<String>,
    pub negative_tags: Vec<String>,
    pub signals: RecommendationSignals,
}

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PagePayload {
    pub ratings: BTreeMap<String, i64>,
    pub ratings_labels: BTreeMap<String, String>,
    pub recommendation: RecommendationInfo,
    pub favorites: Vec<FavoriteRecord>,
    pub local_pdfs: BTreeMap<String, LocalPdfRecord>,
    pub page: usize,
    pub page_size: usize,
    pub total: usize,
    pub total_pages: usize,
}

fn short_title_source(paper: &PaperRecord) -> String {
    match paper.short_title.as_deref() {
        Some(value) if !value.is_empty() => value.to_owned(),
        _ => paper.title.chars().take(30).collect(),
    }
}

fn slim_recommendation(
    result: &RecommendationResult,
    wanted_ids: &[&str],
    papers: &[PaperRecord],
    by_id: &HashMap<&str, usize>,
) -> RecommendationInfo {
    let mut scores = BTreeMap::new();
    for paper_id in wanted_ids {
        let Some(raw) = result.scores.get(*paper_id) else {
            continue;
        };
        let mut item = raw.clone();
        for source in [&mut item.top_positive, &mut item.top_negative] {
            if let Some(source) = source
                && let Some(index) = by_id.get(source.paper_id.as_str())
            {
                let source_paper = &papers[*index];
                source.title = Some(source_paper.title.clone());
                source.short_title = Some(short_title_source(source_paper));
            }
        }
        scores.insert((*paper_id).to_owned(), item);
    }
    RecommendationInfo {
        has_signal: result.has_signal,
        stats: result.stats.clone(),
        scores,
        positive_tags: result.positive_tags.clone(),
        negative_tags: result.negative_tags.clone(),
        signals: result.signals.clone(),
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn page_payload(
    page_items: &[&PaperRecord],
    ratings_all: &BTreeMap<String, i64>,
    recommendation_full: &RecommendationResult,
    papers: &[PaperRecord],
    by_id: &HashMap<&str, usize>,
    favorites: &[FavoriteRecord],
    local_pdfs: &BTreeMap<String, LocalPdfRecord>,
    page: usize,
    page_size: usize,
    total: usize,
) -> PagePayload {
    let ids: Vec<&str> = page_items.iter().map(|paper| paper.id.as_str()).collect();
    let id_set: HashSet<&str> = ids.iter().copied().collect();
    let ratings = ids
        .iter()
        .filter_map(|id| {
            ratings_all
                .get(*id)
                .map(|rating| ((*id).to_owned(), *rating))
        })
        .collect();
    let favorites = favorites
        .iter()
        .filter(|favorite| id_set.contains(favorite.paper_id.as_str()))
        .cloned()
        .collect();
    let local_pdfs = ids
        .iter()
        .filter_map(|id| {
            local_pdfs
                .get(*id)
                .map(|record| ((*id).to_owned(), record.clone()))
        })
        .collect();
    let total_pages = if total == 0 {
        1
    } else {
        total.div_ceil(page_size).max(1)
    };
    PagePayload {
        ratings,
        ratings_labels: rating_labels(),
        recommendation: slim_recommendation(recommendation_full, &ids, papers, by_id),
        favorites,
        local_pdfs,
        page,
        page_size,
        total,
        total_pages,
    }
}

pub(super) struct LoadedPapers {
    pub(super) papers: Vec<PaperRecord>,
    pub(super) ratings: BTreeMap<String, i64>,
    pub(super) recommendation: RecommendationResult,
}

pub(super) async fn load_recommendation_context(
    storage: &Storage,
) -> Result<LoadedPapers, RecommendError> {
    let papers = storage.list_pool_papers().await?;
    let ratings = storage.load_ratings().await?;
    let profile = storage.recommendation_profile().await?;
    let features = storage.ai_features().await?;
    let effective_profile = IntentProfile::from_storage(&profile, features.recommendation);
    let recommendation = RecommendationModel::new(&papers).recommend(&ratings, &effective_profile);
    Ok(LoadedPapers {
        papers,
        ratings,
        recommendation,
    })
}

fn all_journals(groups: &dailypaper_storage::JournalGroups) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut ordered = Vec::new();
    for name in groups
        .core
        .iter()
        .chain(groups.extended.iter())
        .chain(groups.flagship.iter())
    {
        if seen.insert(name.clone()) {
            ordered.push(name.clone());
        }
    }
    ordered
}
