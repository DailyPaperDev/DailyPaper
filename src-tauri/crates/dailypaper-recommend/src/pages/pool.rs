//! Paper-pool page read model and filtering options.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use dailypaper_storage::{LocalPdfRecord, PaperRecord, Storage, normalize_keyword};

use crate::engine::RecommendationModel;
use crate::pool::{
    DEFAULT_POOL_SORT, POOL_SORTS, list_days, matches_tokens, paper_text, parse_query, pool_day,
    sort_papers,
};
use crate::profile::IntentProfile;

use super::{
    PagePayload, RecommendError, all_journals, clean_date, clean_optional_str, page_payload,
    parse_page,
};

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
    pub published: String,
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
    get_pool_page_with_published(
        storage, local_pdfs, date, query, keyword, journal, sort, page, page_size, "",
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn get_pool_page_with_published(
    storage: &Storage,
    local_pdfs: &BTreeMap<String, LocalPdfRecord>,
    date: Option<String>,
    query: &str,
    keyword: &str,
    journal: &str,
    sort: &str,
    page: i64,
    page_size: i64,
    published: &str,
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
    let published_filter = clean_optional_str(published, "published", 32)?;
    let journal_text = clean_optional_str(journal, "journal", 200)?;
    let journal_input = if journal_text.is_empty() {
        "all".to_owned()
    } else {
        journal_text
    };
    let tokens = parse_query(&query_value);

    let papers = storage.list_pool_papers().await?;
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
            if !published_filter.is_empty() && paper.published.trim() != published_filter {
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
        published: published_filter,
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
