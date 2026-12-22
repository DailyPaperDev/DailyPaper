//! Private favorites and notes stored in SQLite.

use serde::{Deserialize, Serialize};
use sqlx::{Row, SqliteConnection};

use crate::papers::PaperRecord;
use crate::sql::{paper_exists, sqlite_utc_now};
use crate::{Storage, StorageError};

const DEFAULT_FOLDER: &str = "待精读";
const MAX_NOTE_LENGTH: usize = 10_000;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FavoriteRecord {
    pub paper_id: String,
    pub folder: String,
    pub note: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FavoriteToggleResult {
    pub paper_id: String,
    pub favorite: bool,
    pub favorite_record: Option<FavoriteRecord>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FavoriteNoteResult {
    pub paper_id: String,
    pub favorite_record: Option<FavoriteRecord>,
}

fn favorite_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<FavoriteRecord, StorageError> {
    Ok(FavoriteRecord {
        paper_id: row.try_get("paper_id")?,
        folder: row.try_get("folder")?,
        note: row.try_get("note")?,
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
    })
}

async fn load_favorite(
    connection: &mut SqliteConnection,
    paper_id: &str,
) -> Result<Option<FavoriteRecord>, StorageError> {
    let row = sqlx::query(
        "SELECT paper_id, folder, note, created_at, updated_at \
         FROM favorites WHERE paper_id = ?",
    )
    .bind(paper_id)
    .fetch_optional(&mut *connection)
    .await?;
    row.as_ref().map(favorite_from_row).transpose()
}

impl Storage {
    pub async fn list_favorites(&self) -> Result<Vec<FavoriteRecord>, StorageError> {
        let pool = self.pool();
        let mut connection = pool.acquire().await?;
        let rows = sqlx::query(
            "SELECT paper_id, folder, note, created_at, updated_at \
             FROM favorites ORDER BY created_at DESC, paper_id ASC",
        )
        .fetch_all(&mut *connection)
        .await?;
        let mut favorites = Vec::with_capacity(rows.len());
        for row in rows {
            favorites.push(favorite_from_row(&row)?);
        }
        Ok(favorites)
    }

    pub async fn is_favorite(&self, paper_id: &str) -> Result<bool, StorageError> {
        let pool = self.pool();
        let exists: i64 =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM favorites WHERE paper_id = ?)")
                .bind(paper_id)
                .fetch_one(&pool)
                .await?;
        Ok(exists != 0)
    }

    pub async fn favorites_markdown(&self) -> Result<String, StorageError> {
        let papers = self.list_papers().await?;
        let ratings = self.load_ratings().await?;
        let favorites = self.list_favorites().await?;
        let pool = self.pool();
        let local_now: Option<String> =
            sqlx::query_scalar("SELECT strftime('%Y/%m/%d %H:%M:%S', 'now', 'localtime')")
                .fetch_one(&pool)
                .await?;
        Ok(build_favorites_markdown(
            &papers,
            &ratings,
            &favorites,
            &local_now.unwrap_or_default(),
        ))
    }

    pub async fn set_favorite(
        &self,
        paper_id: &str,
        favorite: bool,
    ) -> Result<FavoriteToggleResult, StorageError> {
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        if !paper_exists(&mut transaction, paper_id).await? {
            return Err(StorageError::InvalidValue(format!(
                "未知的论文 id：{paper_id:?}"
            )));
        }
        let record = if favorite {
            let existing = load_favorite(&mut transaction, paper_id).await?;
            let now = sqlite_utc_now(&mut transaction).await?;
            if existing.is_some() {
                sqlx::query("UPDATE favorites SET updated_at = ? WHERE paper_id = ?")
                    .bind(&now)
                    .bind(paper_id)
                    .execute(&mut *transaction)
                    .await?;
            } else {
                sqlx::query(
                    "INSERT INTO favorites \
                     (paper_id, folder, note, created_at, updated_at) \
                     VALUES (?, ?, '', ?, ?)",
                )
                .bind(paper_id)
                .bind(DEFAULT_FOLDER)
                .bind(&now)
                .bind(&now)
                .execute(&mut *transaction)
                .await?;
                sqlx::query("DELETE FROM favorite_pdf_attempts WHERE paper_id = ?")
                    .bind(paper_id)
                    .execute(&mut *transaction)
                    .await?;
            }
            load_favorite(&mut transaction, paper_id).await?
        } else {
            sqlx::query("DELETE FROM favorites WHERE paper_id = ?")
                .bind(paper_id)
                .execute(&mut *transaction)
                .await?;
            sqlx::query("DELETE FROM favorite_pdf_attempts WHERE paper_id = ?")
                .bind(paper_id)
                .execute(&mut *transaction)
                .await?;
            None
        };
        transaction.commit().await?;
        Ok(FavoriteToggleResult {
            paper_id: paper_id.to_owned(),
            favorite,
            favorite_record: record,
        })
    }

    pub async fn set_favorite_note(
        &self,
        paper_id: &str,
        note: &str,
    ) -> Result<FavoriteNoteResult, StorageError> {
        if note.chars().count() > MAX_NOTE_LENGTH {
            return Err(StorageError::InvalidValue(format!(
                "笔记必须是最多 {MAX_NOTE_LENGTH} 字符的文本"
            )));
        }
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        let existing = load_favorite(&mut transaction, paper_id).await?;
        if existing.is_none() {
            return Err(StorageError::InvalidValue(
                "只能给收藏夹中的论文保存笔记".to_owned(),
            ));
        }
        let now = sqlite_utc_now(&mut transaction).await?;
        sqlx::query("UPDATE favorites SET note = ?, updated_at = ? WHERE paper_id = ?")
            .bind(note.trim())
            .bind(&now)
            .bind(paper_id)
            .execute(&mut *transaction)
            .await?;
        let record = load_favorite(&mut transaction, paper_id).await?;
        transaction.commit().await?;
        Ok(FavoriteNoteResult {
            paper_id: paper_id.to_owned(),
            favorite_record: record,
        })
    }
}

pub(crate) fn rating_label(rating: i64) -> &'static str {
    match rating {
        1 => "不感兴趣",
        2 => "较少关注",
        3 => "一般",
        4 => "感兴趣",
        5 => "非常感兴趣",
        _ => "",
    }
}

pub(crate) fn build_favorites_markdown(
    papers: &[PaperRecord],
    ratings: &std::collections::BTreeMap<String, i64>,
    favorites: &[FavoriteRecord],
    local_now: &str,
) -> String {
    let papers_by_id: std::collections::BTreeMap<&str, &PaperRecord> = papers
        .iter()
        .map(|paper| (paper.id.as_str(), paper))
        .collect();
    let mut lines: Vec<String> = vec![
        "# 论文收藏夹 · 待精读".to_owned(),
        String::new(),
        format!("导出时间：{local_now}"),
        String::new(),
    ];
    for (index, favorite) in favorites.iter().enumerate() {
        let Some(paper) = papers_by_id.get(favorite.paper_id.as_str()) else {
            continue;
        };
        lines.push(format!("## {}. {}", index + 1, paper.title));
        lines.push(String::new());
        lines.push(format!(
            "- 期刊：{}｜在线发表：{}",
            paper.journal, paper.published
        ));
        lines.push(format!(
            "- DOI：[{}](https://doi.org/{})",
            paper.doi, paper.doi
        ));
        let rating_text = match ratings.get(&paper.id) {
            Some(rating) if (1..=5).contains(rating) => {
                format!("{}（{rating} 档）", rating_label(*rating))
            }
            _ => "未评".to_owned(),
        };
        lines.push(format!("- 评分：{rating_text}"));
        if !paper.tags.is_empty() {
            lines.push(format!("- 主题：{}", paper.tags.join("、")));
        }
        if paper.pool_only {
            lines.extend([
                String::new(),
                "### 摘要".to_owned(),
                String::new(),
                paper
                    .abstract_text
                    .clone()
                    .filter(|text| !text.is_empty())
                    .or_else(|| Some(paper.method.clone()).filter(|text| !text.is_empty()))
                    .unwrap_or_default(),
            ]);
        } else {
            lines.extend([
                String::new(),
                "### 核心方法".to_owned(),
                String::new(),
                paper.method.clone(),
                String::new(),
                "### 方法学贡献".to_owned(),
                String::new(),
                paper.contribution.clone(),
                String::new(),
                "### 数据与代码".to_owned(),
                String::new(),
                paper.data_code.clone(),
            ]);
        }
        if !paper.links.is_empty() {
            lines.extend([String::new(), "### 公开资源".to_owned(), String::new()]);
            for link in &paper.links {
                lines.push(format!("- [{}]({})", link.label, link.url));
            }
        }
        lines.extend([
            String::new(),
            "### 待读笔记 / AI 解读".to_owned(),
            String::new(),
        ]);
        let note = favorite.note.trim();
        lines.push(if note.is_empty() {
            "（尚无笔记）".to_owned()
        } else {
            note.to_owned()
        });
        if let Some(url) = paper.pdf_url.as_deref().filter(|text| !text.is_empty()) {
            lines.extend([String::new(), format!("PDF：{url}")]);
        } else if let Some(url) = paper.oa_url.as_deref().filter(|text| !text.is_empty()) {
            lines.extend([String::new(), format!("开放获取全文：{url}")]);
        }
        lines.extend([String::new(), "---".to_owned(), String::new()]);
    }
    lines.join("\n")
}
