//! Daily recommendation page read model.

use std::collections::{BTreeMap, HashMap, HashSet};

use dailypaper_storage::{LocalPdfRecord, PaperRecord, Storage};

use crate::pool::{group_ids_by_day, sort_papers};

use super::{
    PagePayload, RecommendError, clean_date, load_recommendation_context, page_payload, parse_page,
};

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RecommendationRecordSummary {
    pub date: String,
    pub pool_count: usize,
    pub visible_count: usize,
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

    let by_id: HashMap<&str, usize> = papers
        .iter()
        .enumerate()
        .map(|(index, paper)| (paper.id.as_str(), index))
        .collect();
    let is_visible =
        |paper: &PaperRecord| show_hidden || ratings_all.get(&paper.id).copied() != Some(1);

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
        let visible_count = match recommended_ids.as_ref() {
            None => 0,
            Some(ids) if !completed => ids
                .iter()
                .filter(|paper_id| {
                    by_id
                        .get(paper_id.as_str())
                        .is_some_and(|&index| is_visible(&papers[index]))
                })
                .count(),
            Some(_) => papers.iter().filter(|paper| is_visible(paper)).count(),
        };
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
            visible_count,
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
