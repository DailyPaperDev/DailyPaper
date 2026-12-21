//! Paged favorites read model shared by desktop IPC and offline tests.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use crate::favorites::rating_label;
use crate::papers::PaperRecord;
use crate::{FavoriteRecord, Storage, StorageError};

pub const FAVORITES_MAX_PAGE_SIZE: usize = 100;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FavoritesPage {
    pub items: Vec<PaperRecord>,
    pub ratings: BTreeMap<String, i64>,
    pub ratings_labels: BTreeMap<String, String>,
    pub favorites: Vec<FavoriteRecord>,
    pub page: usize,
    pub page_size: usize,
    pub total: usize,
    pub total_pages: usize,
    pub total_favorites: usize,
    pub hidden_count: usize,
    pub show_hidden: bool,
}

impl Storage {
    pub async fn favorites_page(
        &self,
        page: usize,
        page_size: usize,
        show_hidden: bool,
    ) -> Result<FavoritesPage, StorageError> {
        if page == 0 {
            return Err(StorageError::InvalidValue("page 必须是正整数".to_owned()));
        }
        if !(1..=FAVORITES_MAX_PAGE_SIZE).contains(&page_size) {
            return Err(StorageError::InvalidValue(format!(
                "pageSize 必须是 1–{FAVORITES_MAX_PAGE_SIZE} 的整数"
            )));
        }
        let papers = self.list_papers().await?;
        let ratings_all = self.load_ratings().await?;
        let favorites = self.list_favorites().await?;
        let papers_by_id: HashMap<String, PaperRecord> = papers
            .into_iter()
            .map(|paper| (paper.id.clone(), paper))
            .collect();
        let pairs: Vec<(FavoriteRecord, PaperRecord)> = favorites
            .into_iter()
            .filter_map(|favorite| {
                papers_by_id
                    .get(&favorite.paper_id)
                    .cloned()
                    .map(|paper| (favorite, paper))
            })
            .collect();
        let total_favorites = pairs.len();
        let hidden_count = pairs
            .iter()
            .filter(|(_, paper)| ratings_all.get(&paper.id) == Some(&1))
            .count();
        let visible: Vec<(FavoriteRecord, PaperRecord)> = pairs
            .into_iter()
            .filter(|(_, paper)| show_hidden || ratings_all.get(&paper.id) != Some(&1))
            .collect();
        let total = visible.len();
        let start = (page - 1).saturating_mul(page_size);
        let sliced: Vec<(FavoriteRecord, PaperRecord)> =
            visible.into_iter().skip(start).take(page_size).collect();
        let items: Vec<PaperRecord> = sliced.iter().map(|(_, paper)| paper.clone()).collect();
        let favorites: Vec<FavoriteRecord> =
            sliced.into_iter().map(|(favorite, _)| favorite).collect();
        let ratings: BTreeMap<String, i64> = items
            .iter()
            .filter_map(|paper| {
                ratings_all
                    .get(&paper.id)
                    .map(|rating| (paper.id.clone(), *rating))
            })
            .collect();
        let ratings_labels: BTreeMap<String, String> = (1..=5)
            .map(|rating| (rating.to_string(), rating_label(rating).to_owned()))
            .collect();
        let total_pages = if total > 0 {
            total.div_ceil(page_size)
        } else {
            1
        };
        Ok(FavoritesPage {
            items,
            ratings,
            ratings_labels,
            favorites,
            page,
            page_size,
            total,
            total_pages,
            total_favorites,
            hidden_count,
            show_hidden,
        })
    }
}
