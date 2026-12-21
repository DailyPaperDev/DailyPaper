//! Page-scoped read models for the paper pool, daily recommendations and preferences.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use dailypaper_storage::{
    AiFeatures, DailyRecommendationRecord, FavoriteRecord, LocalPdfRecord, PaperRecord,
    RatingArchive, RecommendationProfile, Storage, StorageError, normalize_keyword,
};

use crate::engine::{
    RecommendationModel, RecommendationResult, RecommendationScore, RecommendationSignals,
    RecommendationStats,
};
use crate::pool::{
    DEFAULT_POOL_SORT, POOL_SORTS, group_ids_by_day, list_days, matches_tokens, paper_text,
    papers_for_day, parse_query, pool_day, sort_papers,
};
use crate::profile::IntentProfile;

pub const DEFAULT_PAGE_SIZE: usize = 10;
pub const MAX_PAGE_SIZE: usize = 100;
const DEFAULT_DAILY_SIZE: i64 = 20;

#[derive(Debug, thiserror::Error)]
pub enum RecommendError {
    #[error("{0}")]
    InvalidInput(String),
    #[error(transparent)]
    Storage(#[from] StorageError),
}

fn invalid(message: impl Into<String>) -> RecommendError {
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

fn clean_date(value: Option<&str>) -> Result<Option<String>, RecommendError> {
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

fn clean_optional_str(value: &str, name: &str, max_len: usize) -> Result<String, RecommendError> {
    let text = value.trim();
    if text.chars().count() > max_len {
        return Err(invalid(format!("{name} 过长")));
    }
    Ok(text.to_owned())
}

fn parse_page(page: i64, page_size: i64) -> Result<(usize, usize), RecommendError> {
    if page < 1 {
        return Err(invalid("page 必须是正整数"));
    }
    if !(1..=MAX_PAGE_SIZE as i64).contains(&page_size) {
        return Err(invalid("pageSize 必须是 1–100 的整数"));
    }
    Ok((page as usize, page_size as usize))
}

fn validate_daily_date(date: &str) -> Result<&str, RecommendError> {
    if !is_iso_date(date) {
        return Err(invalid("推荐日期必须为 YYYY-MM-DD"));
    }
    Ok(date)
}

fn validate_daily_size(size: i64) -> Result<usize, RecommendError> {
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
fn page_payload(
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

struct LoadedPapers {
    papers: Vec<PaperRecord>,
    ratings: BTreeMap<String, i64>,
    recommendation: RecommendationResult,
}

async fn load_recommendation_context(storage: &Storage) -> Result<LoadedPapers, RecommendError> {
    let papers = storage.list_papers().await?;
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

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PoolDateOption {
    pub value: String,
    pub label: String,
    pub count: usize,
}

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PoolJournalOption {
    pub value: String,
    pub label: String,
}

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PoolPageResponse {
    pub ok: bool,
    pub date: Option<String>,
    pub query: String,
    pub tokens: Vec<String>,
    pub keyword: String,
    pub journal: String,
    pub sort: String,
    pub base_total: usize,
    pub pool_total: usize,
    pub date_options: Vec<PoolDateOption>,
    pub journal_options: Vec<PoolJournalOption>,
    pub run_line: String,
    pub items: Vec<PaperRecord>,
    #[serde(flatten)]
    pub payload: PagePayload,
}

#[allow(clippy::too_many_arguments)]
pub async fn get_pool_page(
    storage: &Storage,
    local_pdfs: &BTreeMap<String, LocalPdfRecord>,
    date: Option<String>,
    query: &str,
    keyword: &str,
    journal: &str,
    sort: &str,
    page: i64,
    page_size: i64,
) -> Result<PoolPageResponse, RecommendError> {
    let (page_num, size) = parse_page(page, page_size)?;
    let sort_value = if POOL_SORTS.contains(&sort) {
        sort.to_owned()
    } else {
        DEFAULT_POOL_SORT.to_owned()
    };
    let date_value = clean_date(date.as_deref())?;
    let query_value = clean_optional_str(query, "query", 500)?;
    let keyword_text = clean_optional_str(keyword, "keyword", 200)?;
    let keyword_norm = normalize_keyword(&keyword_text);
    let journal_text = clean_optional_str(journal, "journal", 200)?;
    let journal_input = if journal_text.is_empty() {
        "all".to_owned()
    } else {
        journal_text
    };
    let tokens = parse_query(&query_value);

    let papers = storage.list_papers().await?;
    let ratings_all = storage.load_ratings().await?;
    let profile = storage.recommendation_profile().await?;
    let features = storage.ai_features().await?;
    let effective_profile = IntentProfile::from_storage(&profile, features.recommendation);
    let runs = storage.run_summaries().await?;
    let journals = storage.journal_groups().await?;
    let favorites = storage.list_favorites().await?;
    let recommendation_full =
        RecommendationModel::new(&papers).recommend(&ratings_all, &effective_profile);

    let mut keyword_value = String::new();
    let mut keyword_paper_ids: Option<BTreeSet<String>> = None;
    if !keyword_norm.is_empty() {
        match storage.keyword_lookup(&keyword_norm).await? {
            Some(lookup) => {
                keyword_value = lookup.name;
                keyword_paper_ids = Some(lookup.paper_ids);
            }
            None => {
                keyword_value = keyword_text
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                keyword_paper_ids = Some(BTreeSet::new());
            }
        }
    }

    let all_dates = list_days(&papers);
    let mut day_counts: HashMap<String, usize> = HashMap::new();
    for paper in &papers {
        let day = pool_day(paper);
        if !day.is_empty() {
            *day_counts.entry(day.to_owned()).or_insert(0) += 1;
        }
    }
    let mut date_options = Vec::with_capacity(all_dates.len() + 1);
    date_options.push(PoolDateOption {
        value: String::new(),
        label: format!("全部日期（{}）", papers.len()),
        count: papers.len(),
    });
    for day in &all_dates {
        let count = day_counts.get(day).copied().unwrap_or(0);
        date_options.push(PoolDateOption {
            value: day.clone(),
            label: format!("{day}（{count}）"),
            count,
        });
    }

    let mut base_pairs: Vec<(usize, &PaperRecord)> = Vec::new();
    for (index, paper) in papers.iter().enumerate() {
        if let Some(selected) = date_value.as_deref()
            && pool_day(paper) != selected
        {
            continue;
        }
        base_pairs.push((index, paper));
    }
    let base_total = base_pairs.len();

    let mut journal_value = journal_input;
    if journal_value != "all"
        && !base_pairs
            .iter()
            .any(|(_, paper)| paper.journal == journal_value)
    {
        journal_value = "all".to_owned();
    }

    let mut counts: HashMap<String, usize> = HashMap::new();
    for (_, paper) in &base_pairs {
        *counts.entry(paper.journal.clone()).or_insert(0) += 1;
    }
    let known = all_journals(&journals);
    let known_set: HashSet<&str> = known.iter().map(String::as_str).collect();
    let mut ordered_names: Vec<String> = known
        .iter()
        .filter(|name| counts.contains_key(*name))
        .cloned()
        .collect();
    let mut unknown: Vec<String> = counts
        .keys()
        .filter(|name| !known_set.contains(name.as_str()))
        .cloned()
        .collect();
    unknown.sort();
    ordered_names.extend(unknown);
    let mut journal_options = Vec::with_capacity(ordered_names.len() + 1);
    journal_options.push(PoolJournalOption {
        value: "all".to_owned(),
        label: format!("全部期刊（{base_total}）"),
    });
    for name in &ordered_names {
        let count = counts.get(name).copied().unwrap_or(0);
        journal_options.push(PoolJournalOption {
            value: name.clone(),
            label: format!("{name}（{count}）"),
        });
    }

    let filtered: Vec<(usize, &PaperRecord)> = base_pairs
        .into_iter()
        .filter(|(_, paper)| {
            if let Some(allowed) = &keyword_paper_ids
                && !allowed.contains(&paper.id)
            {
                return false;
            }
            if journal_value != "all" && paper.journal != journal_value {
                return false;
            }
            matches_tokens(&tokens, &paper_text(paper))
        })
        .collect();

    let ordered = sort_papers(filtered, &sort_value, &ratings_all, &recommendation_full);
    let total = ordered.len();
    let start = (page_num - 1).saturating_mul(size);
    let page_refs: Vec<&PaperRecord> = ordered.into_iter().skip(start).take(size).collect();
    let items: Vec<PaperRecord> = page_refs.iter().map(|paper| (*paper).clone()).collect();
    let by_id: HashMap<&str, usize> = papers
        .iter()
        .enumerate()
        .map(|(index, paper)| (paper.id.as_str(), index))
        .collect();
    let payload = page_payload(
        &page_refs,
        &ratings_all,
        &recommendation_full,
        &papers,
        &by_id,
        &favorites,
        local_pdfs,
        page_num,
        size,
        total,
    );

    let run_line = if let Some(selected) = date_value.as_deref() {
        if let Some(run) = runs.iter().find(|run| run.date == selected) {
            format!("{selected} {} · 论文池 {base_total} 篇", run.label)
        } else {
            format!("{selected} · 论文池 {base_total} 篇")
        }
    } else if papers.is_empty() {
        "论文池为空".to_owned()
    } else {
        format!(
            "全部论文池 · {} 篇 · {} 个采集日",
            papers.len(),
            all_dates.len()
        )
    };

    Ok(PoolPageResponse {
        ok: true,
        date: date_value,
        query: query_value,
        tokens,
        keyword: keyword_value,
        journal: journal_value,
        sort: sort_value,
        base_total,
        pool_total: papers.len(),
        date_options,
        journal_options,
        run_line,
        items,
        payload,
    })
}

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RecommendationRecordSummary {
    pub date: String,
    pub pool_count: usize,
    pub recommended_ids: Option<Vec<String>>,
    pub created_at: Option<String>,
    pub completed: bool,
}

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DailyRecommendationPageRecord {
    pub date: String,
    pub pool_count: usize,
    pub pool_ids: Vec<String>,
    pub recommended_ids: Option<Vec<String>>,
    pub created_at: Option<String>,
    pub completed: bool,
}

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RecommendationSection {
    pub key: String,
    pub title: String,
    pub items: Vec<PaperRecord>,
}

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RecommendationPageResponse {
    pub ok: bool,
    pub date: Option<String>,
    pub records: Vec<RecommendationRecordSummary>,
    pub record: Option<DailyRecommendationPageRecord>,
    pub complete: bool,
    pub has_recommended: bool,
    pub has_groups: bool,
    pub show_empty: bool,
    pub empty_kind: String,
    pub meta: String,
    pub sections: Vec<RecommendationSection>,
    pub today_visible: usize,
    pub others_visible: usize,
    pub recommended_visible: usize,
    pub hidden_recommended: usize,
    pub hidden_all: usize,
    pub paper_count: usize,
    pub pool_count: usize,
    pub show_hidden: bool,
    #[serde(flatten)]
    pub payload: PagePayload,
}

pub async fn get_recommendations_page(
    storage: &Storage,
    local_pdfs: &BTreeMap<String, LocalPdfRecord>,
    date: Option<String>,
    page: i64,
    page_size: i64,
    show_hidden: bool,
) -> Result<RecommendationPageResponse, RecommendError> {
    let (page_num, size) = parse_page(page, page_size)?;
    let requested_date = clean_date(date.as_deref())?;

    let loaded = load_recommendation_context(storage).await?;
    let papers = loaded.papers;
    let ratings_all = loaded.ratings;
    let recommendation_full = loaded.recommendation;
    let daily_saved = storage.list_daily_recommendations().await?;
    let favorites = storage.list_favorites().await?;
    let pool_ids = group_ids_by_day(&papers);

    let mut dates: Vec<String> = pool_ids.keys().cloned().collect();
    dates.sort_by(|left, right| right.cmp(left));
    let mut records = Vec::with_capacity(dates.len());
    let mut daily_lookup: BTreeMap<String, DailyRecommendationPageRecord> = BTreeMap::new();
    for day in &dates {
        let saved = daily_saved.get(day);
        let recommended_ids = saved.map(|record| record.recommended_ids.clone());
        let created_at = saved.map(|record| record.created_at.clone());
        let completed = recommended_ids
            .as_ref()
            .is_some_and(|ids| ids.iter().all(|pid| ratings_all.contains_key(pid)));
        let pool_ids_day = pool_ids.get(day).cloned().unwrap_or_default();
        let record = DailyRecommendationPageRecord {
            date: day.clone(),
            pool_count: pool_ids_day.len(),
            pool_ids: pool_ids_day,
            recommended_ids,
            created_at,
            completed,
        };
        records.push(RecommendationRecordSummary {
            date: record.date.clone(),
            pool_count: record.pool_count,
            recommended_ids: record.recommended_ids.clone(),
            created_at: record.created_at.clone(),
            completed: record.completed,
        });
        daily_lookup.insert(day.clone(), record);
    }

    let mut selected_date = requested_date.clone();
    if selected_date
        .as_ref()
        .is_none_or(|day| !daily_lookup.contains_key(day))
    {
        if let Some(requested) = requested_date.as_ref()
            && pool_ids.contains_key(requested)
        {
            selected_date = Some(requested.clone());
        } else {
            selected_date = dates.first().cloned().or_else(|| requested_date.clone());
        }
    }
    let mut record = selected_date
        .as_ref()
        .and_then(|day| daily_lookup.get(day).cloned());
    if record.is_none()
        && let Some(day) = selected_date.clone()
    {
        let pool_ids_day = pool_ids.get(&day).cloned().unwrap_or_default();
        record = Some(DailyRecommendationPageRecord {
            date: day,
            pool_count: pool_ids_day.len(),
            pool_ids: pool_ids_day,
            recommended_ids: None,
            created_at: None,
            completed: false,
        });
    }

    let has_recommended = record
        .as_ref()
        .and_then(|item| item.recommended_ids.as_ref())
        .is_some();
    let recommended_ids: Vec<String> = record
        .as_ref()
        .and_then(|item| item.recommended_ids.clone())
        .unwrap_or_default();
    let complete = has_recommended
        && recommended_ids
            .iter()
            .all(|pid| ratings_all.contains_key(pid));

    let by_id: HashMap<&str, usize> = papers
        .iter()
        .enumerate()
        .map(|(index, paper)| (paper.id.as_str(), index))
        .collect();
    let is_visible =
        |paper: &PaperRecord| show_hidden || ratings_all.get(&paper.id).copied() != Some(1);

    let mut flat: Vec<(&'static str, &'static str, usize)> = Vec::new();
    if has_recommended && !complete {
        for paper_id in &recommended_ids {
            if let Some(&index) = by_id.get(paper_id.as_str())
                && is_visible(&papers[index])
            {
                flat.push(("incomplete", "", index));
            }
        }
    } else if has_recommended && complete {
        let recommended_pairs: Vec<(usize, &PaperRecord)> = recommended_ids
            .iter()
            .enumerate()
            .filter_map(|(index, paper_id)| {
                by_id
                    .get(paper_id.as_str())
                    .map(|&paper_index| (index, &papers[paper_index]))
            })
            .filter(|(_, paper)| is_visible(paper))
            .collect();
        let today_sorted = sort_papers(
            recommended_pairs,
            "interest",
            &ratings_all,
            &recommendation_full,
        );
        for paper in today_sorted {
            let index = by_id[paper.id.as_str()];
            flat.push(("today", "今日推荐", index));
        }
        let recommended_set: HashSet<&str> = recommended_ids.iter().map(String::as_str).collect();
        let other_pairs: Vec<(usize, &PaperRecord)> = papers
            .iter()
            .enumerate()
            .filter(|(_, paper)| !recommended_set.contains(paper.id.as_str()) && is_visible(paper))
            .collect();
        let others_sorted =
            sort_papers(other_pairs, "interest", &ratings_all, &recommendation_full);
        for paper in others_sorted {
            let index = by_id[paper.id.as_str()];
            flat.push(("others", "其他论文 · 按感兴趣程度", index));
        }
    }

    let total = flat.len();
    let start = (page_num - 1).saturating_mul(size);
    let page_slice: Vec<(&'static str, &'static str, usize)> =
        flat.iter().skip(start).take(size).copied().collect();
    let page_refs: Vec<&PaperRecord> = page_slice
        .iter()
        .map(|(_, _, index)| &papers[*index])
        .collect();
    let mut sections: Vec<RecommendationSection> = Vec::new();
    for (key, title, index) in &page_slice {
        if sections.last().is_none_or(|section| section.key != *key) {
            sections.push(RecommendationSection {
                key: (*key).to_owned(),
                title: (*title).to_owned(),
                items: Vec::new(),
            });
        }
        sections
            .last_mut()
            .expect("section was just inserted")
            .items
            .push(papers[*index].clone());
    }

    let today_visible = flat
        .iter()
        .filter(|(key, _, _)| *key == "today" || *key == "incomplete")
        .count();
    let others_visible = flat.iter().filter(|(key, _, _)| *key == "others").count();
    let hidden_recommended = recommended_ids
        .iter()
        .filter(|paper_id| ratings_all.get(*paper_id).copied() == Some(1))
        .count();
    let hidden_all = papers
        .iter()
        .filter(|paper| ratings_all.get(&paper.id).copied() == Some(1))
        .count();
    let pool_count = record.as_ref().map(|item| item.pool_count).unwrap_or(0);
    let recommended_visible = recommended_ids
        .iter()
        .filter(|paper_id| {
            by_id
                .get(paper_id.as_str())
                .is_some_and(|&index| is_visible(&papers[index]))
        })
        .count();

    let (empty_kind, meta) = if papers.is_empty() {
        ("no-papers".to_owned(), "论文池 0 篇".to_owned())
    } else if record.is_none() {
        ("no-record".to_owned(), "暂无日报数据".to_owned())
    } else if !has_recommended {
        ("pending".to_owned(), format!("当日收集 {pool_count} 篇"))
    } else if !complete {
        (
            if total == 0 { "incomplete-hidden" } else { "" }.to_owned(),
            format!("今日推荐 {recommended_visible} 篇 · 当日收集 {pool_count} 篇"),
        )
    } else {
        (
            if total == 0 { "complete-hidden" } else { "" }.to_owned(),
            format!(
                "当日收集 {pool_count} 篇 · 今日推荐 {recommended_visible} 篇 · 其他 {others_visible} 篇"
            ),
        )
    };

    let payload = page_payload(
        &page_refs,
        &ratings_all,
        &recommendation_full,
        &papers,
        &by_id,
        &favorites,
        local_pdfs,
        page_num,
        size,
        total,
    );

    Ok(RecommendationPageResponse {
        ok: true,
        date: selected_date,
        records,
        record,
        complete,
        has_recommended,
        has_groups: total > 0,
        show_empty: total == 0,
        empty_kind,
        meta,
        sections,
        today_visible,
        others_visible,
        recommended_visible,
        hidden_recommended,
        hidden_all,
        paper_count: papers.len(),
        pool_count,
        show_hidden,
        payload,
    })
}

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PreferencesRecommendation {
    pub has_signal: bool,
    pub stats: RecommendationStats,
    pub positive_tags: Vec<String>,
    pub negative_tags: Vec<String>,
}

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PreferencesResponse {
    pub ok: bool,
    pub recommendation: PreferencesRecommendation,
    pub hidden_count: usize,
    pub recommendation_profile: RecommendationProfile,
    pub archives: Vec<RatingArchive>,
    pub ai_configured: bool,
    pub ai_features: AiFeatures,
}

pub async fn get_preferences(storage: &Storage) -> Result<PreferencesResponse, RecommendError> {
    let papers = storage.list_papers().await?;
    let ratings_all = storage.load_ratings().await?;
    let profile = storage.recommendation_profile().await?;
    let archives = storage.list_feedback_archives().await?;
    let ai_features = storage.ai_features().await?;
    let ai_configured = storage.list_ai_providers().await?.configured;
    let effective_profile = IntentProfile::from_storage(&profile, ai_features.recommendation);
    let recommendation =
        RecommendationModel::new(&papers).recommend(&ratings_all, &effective_profile);
    let hidden_count = papers
        .iter()
        .filter(|paper| ratings_all.get(&paper.id).copied() == Some(1))
        .count();
    Ok(PreferencesResponse {
        ok: true,
        recommendation: PreferencesRecommendation {
            has_signal: recommendation.has_signal,
            stats: recommendation.stats.clone(),
            positive_tags: recommendation.positive_tags.clone(),
            negative_tags: recommendation.negative_tags.clone(),
        },
        hidden_count,
        recommendation_profile: profile,
        archives,
        ai_configured,
        ai_features,
    })
}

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
    let papers = storage.list_papers().await?;
    let pool = papers_for_day(&papers, date);
    if pool.is_empty() {
        return Err(invalid("该日期没有采集到论文"));
    }
    let daily_saved = storage.list_daily_recommendations().await?;
    if let Some(existing) = daily_saved.get(date) {
        let ratings = storage.load_ratings().await?;
        return Ok(DailyMutationResponse {
            ok: true,
            created: false,
            rebuilt: None,
            date: date.to_owned(),
            recommended_ids: existing.recommended_ids.clone(),
            completed: existing_completed(existing, &ratings),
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
    let papers = storage.list_papers().await?;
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
