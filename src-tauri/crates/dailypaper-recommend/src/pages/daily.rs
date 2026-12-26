//! Daily recommendation snapshot creation and rebuild operations.

use std::collections::{BTreeMap, HashMap};

use dailypaper_storage::{DailyRecommendationRecord, PaperRecord, Storage};

use crate::engine::RecommendationModel;
use crate::pool::papers_for_day;
use crate::profile::IntentProfile;

use super::{
    DEFAULT_DAILY_SIZE, RecommendError, invalid, validate_daily_date, validate_daily_size,
};

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DailyMutationResponse {
    pub ok: bool,
    pub created: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rebuilt: Option<bool>,
    pub date: String,
    pub recommended_ids: Vec<String>,
    pub completed: bool,
}

fn select_daily_ids(
    papers: &[PaperRecord],
    pool: &[&PaperRecord],
    ratings: &BTreeMap<String, i64>,
    profile: &IntentProfile,
    size: usize,
) -> Vec<String> {
    let result = RecommendationModel::new(papers).recommend(ratings, profile);
    let order: HashMap<&str, usize> = papers
        .iter()
        .enumerate()
        .map(|(index, paper)| (paper.id.as_str(), index))
        .collect();
    if !result.has_signal {
        return select_diverse_ids(pool, &order, size);
    }
    let mut selected: Vec<&PaperRecord> = pool.to_vec();
    selected.sort_by(|left, right| {
        let left_score = result
            .scores
            .get(&left.id)
            .map(|score| score.score)
            .unwrap_or(0.0);
        let right_score = result
            .scores
            .get(&right.id)
            .map(|score| score.score)
            .unwrap_or(0.0);
        right_score
            .total_cmp(&left_score)
            .then_with(|| order[left.id.as_str()].cmp(&order[right.id.as_str()]))
    });
    selected
        .into_iter()
        .take(size)
        .map(|paper| paper.id.clone())
        .collect()
}

fn compare_published_desc(left: &PaperRecord, right: &PaperRecord) -> std::cmp::Ordering {
    let left_empty = left.published.trim().is_empty();
    let right_empty = right.published.trim().is_empty();
    left_empty
        .cmp(&right_empty)
        .then_with(|| right.published.cmp(&left.published))
}

/// Without ratings or a custom intent profile every paper has the same score.
/// Allocate snapshot slots proportionally across journals (D'Hondt) and take
/// each journal's newest papers first, so no single insertion-order cohort or
/// source (such as bioRxiv preprints) is systematically excluded.
fn select_diverse_ids(
    pool: &[&PaperRecord],
    order: &HashMap<&str, usize>,
    size: usize,
) -> Vec<String> {
    if size == 0 || pool.is_empty() {
        return Vec::new();
    }
    let mut queues: BTreeMap<String, Vec<&PaperRecord>> = BTreeMap::new();
    for paper in pool {
        queues
            .entry(paper.journal.clone())
            .or_default()
            .push(*paper);
    }
    for items in queues.values_mut() {
        items.sort_by(|left, right| {
            compare_published_desc(left, right)
                .then_with(|| order[left.id.as_str()].cmp(&order[right.id.as_str()]))
        });
    }
    let mut taken: BTreeMap<&str, usize> = BTreeMap::new();
    let mut selected = Vec::with_capacity(size.min(pool.len()));
    while selected.len() < size && selected.len() < pool.len() {
        let mut best: Option<(&str, f64)> = None;
        for (journal, items) in &queues {
            let count = taken.get(journal.as_str()).copied().unwrap_or(0);
            if count >= items.len() {
                continue;
            }
            let priority = items.len() as f64 / (count as f64 + 1.0);
            if best.is_none_or(|(_, current)| priority > current) {
                best = Some((journal.as_str(), priority));
            }
        }
        let Some((journal, _)) = best else {
            break;
        };
        let index = taken.get(journal).copied().unwrap_or(0);
        let paper = queues[journal][index];
        selected.push(paper.id.clone());
        *taken.entry(journal).or_insert(0) += 1;
    }
    selected
}

fn existing_completed(record: &DailyRecommendationRecord, ratings: &BTreeMap<String, i64>) -> bool {
    !record.recommended_ids.is_empty()
        && record
            .recommended_ids
            .iter()
            .all(|paper_id| ratings.contains_key(paper_id))
}

pub async fn ensure_daily_recommendation(
    storage: &Storage,
    date: &str,
    size: Option<i64>,
) -> Result<DailyMutationResponse, RecommendError> {
    let date = validate_daily_date(date)?;
    let size = validate_daily_size(size.unwrap_or(DEFAULT_DAILY_SIZE))?;
    let papers = storage.list_pool_papers().await?;
    let pool = papers_for_day(&papers, date);
    if pool.is_empty() {
        return Err(invalid("该日期没有采集到论文"));
    }
    let daily_saved = storage.list_daily_recommendations().await?;
    if let Some(existing) = daily_saved.get(date) {
        let ratings = storage.load_ratings().await?;
        let completed = existing_completed(existing, &ratings);
        if completed || existing.pool_count == pool.len() {
            return Ok(DailyMutationResponse {
                ok: true,
                created: false,
                rebuilt: None,
                date: date.to_owned(),
                recommended_ids: existing.recommended_ids.clone(),
                completed,
            });
        }
        let profile = storage.recommendation_profile().await?;
        let features = storage.ai_features().await?;
        let effective = IntentProfile::from_storage(&profile, features.recommendation);
        let selected_ids = select_daily_ids(&papers, &pool, &ratings, &effective, size);
        let record = storage
            .replace_daily_recommendation(date, pool.len(), selected_ids.len(), &selected_ids)
            .await?;
        let completed = !record.recommended_ids.is_empty()
            && record
                .recommended_ids
                .iter()
                .all(|paper_id| ratings.contains_key(paper_id));
        return Ok(DailyMutationResponse {
            ok: true,
            created: false,
            rebuilt: Some(true),
            date: date.to_owned(),
            recommended_ids: record.recommended_ids,
            completed,
        });
    }
    let ratings = storage.load_ratings().await?;
    let profile = storage.recommendation_profile().await?;
    let features = storage.ai_features().await?;
    let effective = IntentProfile::from_storage(&profile, features.recommendation);
    let selected_ids = select_daily_ids(&papers, &pool, &ratings, &effective, size);
    let (record, created) = storage
        .insert_daily_recommendation_if_absent(date, pool.len(), selected_ids.len(), &selected_ids)
        .await?;
    let completed = if created {
        false
    } else {
        existing_completed(&record, &ratings)
    };
    Ok(DailyMutationResponse {
        ok: true,
        created,
        rebuilt: None,
        date: date.to_owned(),
        recommended_ids: record.recommended_ids,
        completed,
    })
}

pub async fn rebuild_daily_recommendation(
    storage: &Storage,
    date: &str,
    size: Option<i64>,
) -> Result<DailyMutationResponse, RecommendError> {
    let date = validate_daily_date(date)?;
    let size = validate_daily_size(size.unwrap_or(DEFAULT_DAILY_SIZE))?;
    let papers = storage.list_pool_papers().await?;
    let pool = papers_for_day(&papers, date);
    if pool.is_empty() {
        return Err(invalid("该日期没有采集到论文"));
    }
    let ratings = storage.load_ratings().await?;
    let daily_saved = storage.list_daily_recommendations().await?;
    if let Some(existing) = daily_saved.get(date)
        && existing_completed(existing, &ratings)
    {
        return Ok(DailyMutationResponse {
            ok: true,
            created: false,
            rebuilt: Some(false),
            date: date.to_owned(),
            recommended_ids: existing.recommended_ids.clone(),
            completed: true,
        });
    }
    let profile = storage.recommendation_profile().await?;
    let features = storage.ai_features().await?;
    let effective = IntentProfile::from_storage(&profile, features.recommendation);
    let selected_ids = select_daily_ids(&papers, &pool, &ratings, &effective, size);
    let record = storage
        .replace_daily_recommendation(date, pool.len(), selected_ids.len(), &selected_ids)
        .await?;
    Ok(DailyMutationResponse {
        ok: true,
        created: true,
        rebuilt: Some(true),
        date: date.to_owned(),
        recommended_ids: record.recommended_ids,
        completed: false,
    })
}
