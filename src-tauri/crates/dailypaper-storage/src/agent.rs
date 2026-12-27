use serde::{Deserialize, Serialize};
use sqlx::{QueryBuilder, Row, Sqlite, SqliteConnection, SqlitePool};

use crate::{Storage, StorageError};

const MAX_SEARCH_LIMIT: usize = 100;
const MAX_SNIPPET_CHARS: usize = 300;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentConversationIndexRow {
    pub conversation_id: String,
    pub paper_id: Option<String>,
    pub attachment_id: Option<String>,
    pub title: String,
    pub created_at: String,
    pub updated_at: String,
    pub message_count: u32,
    pub compacted_at: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentMessageIndexEntry {
    pub message_id: String,
    pub role: String,
    pub text: String,
    pub created_at: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AgentSearchHit {
    pub conversation_id: String,
    pub message_id: String,
    pub role: String,
    pub text_snippet: String,
    pub created_at: String,
    pub rank: f64,
}

fn conversation_from_row(
    row: &sqlx::sqlite::SqliteRow,
) -> Result<AgentConversationIndexRow, StorageError> {
    let message_count: i64 = row.try_get("message_count")?;
    let message_count = u32::try_from(message_count).map_err(|_| StorageError::InvalidRecord)?;
    Ok(AgentConversationIndexRow {
        conversation_id: row.try_get("conversation_id")?,
        paper_id: row.try_get("paper_id")?,
        attachment_id: row.try_get("attachment_id")?,
        title: row.try_get("title")?,
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
        message_count,
        compacted_at: row.try_get("compacted_at")?,
    })
}

async fn upsert_conversation_on(
    connection: &mut SqliteConnection,
    row: &AgentConversationIndexRow,
) -> Result<(), StorageError> {
    sqlx::query(
        "INSERT INTO agent_conversations \
         (conversation_id, paper_id, attachment_id, title, created_at, updated_at, \
          message_count, compacted_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?) \
         ON CONFLICT(conversation_id) DO UPDATE SET \
          paper_id = excluded.paper_id, attachment_id = excluded.attachment_id, \
          title = excluded.title, created_at = excluded.created_at, \
          updated_at = excluded.updated_at, message_count = excluded.message_count, \
          compacted_at = excluded.compacted_at",
    )
    .bind(&row.conversation_id)
    .bind(row.paper_id.as_deref())
    .bind(row.attachment_id.as_deref())
    .bind(&row.title)
    .bind(&row.created_at)
    .bind(&row.updated_at)
    .bind(i64::from(row.message_count))
    .bind(row.compacted_at.as_deref())
    .execute(&mut *connection)
    .await?;
    Ok(())
}

async fn clear_messages_on(
    connection: &mut SqliteConnection,
    conversation_id: &str,
) -> Result<(), StorageError> {
    sqlx::query("DELETE FROM agent_message_fts WHERE conversation_id = ?")
        .bind(conversation_id)
        .execute(&mut *connection)
        .await?;
    sqlx::query("DELETE FROM agent_message_index WHERE conversation_id = ?")
        .bind(conversation_id)
        .execute(&mut *connection)
        .await?;
    Ok(())
}

async fn insert_messages_on(
    connection: &mut SqliteConnection,
    conversation_id: &str,
    entries: &[AgentMessageIndexEntry],
) -> Result<(), StorageError> {
    for entry in entries {
        sqlx::query(
            "INSERT INTO agent_message_index \
             (conversation_id, message_id, role, text, created_at) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(conversation_id)
        .bind(&entry.message_id)
        .bind(&entry.role)
        .bind(&entry.text)
        .bind(&entry.created_at)
        .execute(&mut *connection)
        .await?;
        sqlx::query(
            "INSERT INTO agent_message_fts (conversation_id, message_id, role, text) \
             VALUES (?, ?, ?, ?)",
        )
        .bind(conversation_id)
        .bind(&entry.message_id)
        .bind(&entry.role)
        .bind(&entry.text)
        .execute(&mut *connection)
        .await?;
    }
    Ok(())
}

fn build_fts_query(tokens: &[&str]) -> String {
    tokens
        .iter()
        .map(|token| format!("\"{}\"", token.replace('"', "\"\"")))
        .collect::<Vec<_>>()
        .join(" ")
}

fn escape_like_token(token: &str) -> String {
    token
        .replace('!', "!!")
        .replace('%', "!%")
        .replace('_', "!_")
}

fn find_case_insensitive(haystack: &[char], needle: &str) -> Option<usize> {
    let needle = needle.chars().collect::<Vec<_>>();
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|window| {
        window
            .iter()
            .zip(&needle)
            .all(|(left, right)| left.to_lowercase().eq(right.to_lowercase()))
    })
}

fn build_snippet(text: &str, tokens: &[&str]) -> String {
    let trimmed = text.trim();
    let chars = trimmed.chars().collect::<Vec<_>>();
    if chars.len() <= MAX_SNIPPET_CHARS {
        return trimmed.to_owned();
    }
    let match_index = tokens
        .iter()
        .find_map(|token| find_case_insensitive(&chars, token));
    let (start, end) = match match_index {
        Some(index) => {
            let start = index
                .saturating_sub(80)
                .min(chars.len().saturating_sub(MAX_SNIPPET_CHARS));
            (start, (start + MAX_SNIPPET_CHARS).min(chars.len()))
        }
        None => (0, MAX_SNIPPET_CHARS),
    };
    let mut snippet = String::new();
    if start > 0 {
        snippet.push('…');
    }
    snippet.extend(&chars[start..end]);
    if end < chars.len() {
        snippet.push('…');
    }
    snippet
}

async fn search_fts(
    pool: &SqlitePool,
    fts_query: &str,
    paper_id: Option<&str>,
    limit: usize,
    tokens: &[&str],
) -> Result<Vec<AgentSearchHit>, StorageError> {
    let mut builder = QueryBuilder::<Sqlite>::new(
        "SELECT m.conversation_id, m.message_id, m.role, m.text, m.created_at, \
                bm25(agent_message_fts) AS score \
         FROM agent_message_fts \
         JOIN agent_message_index AS m \
           ON m.conversation_id = agent_message_fts.conversation_id \
          AND m.message_id = agent_message_fts.message_id \
         JOIN agent_conversations AS c \
           ON c.conversation_id = agent_message_fts.conversation_id \
         WHERE agent_message_fts MATCH ",
    );
    builder.push_bind(fts_query);
    if let Some(paper_id) = paper_id {
        builder.push(" AND c.paper_id = ");
        builder.push_bind(paper_id);
    }
    builder.push(
        " ORDER BY score ASC, m.created_at DESC, m.conversation_id ASC, m.message_id ASC LIMIT ",
    );
    builder.push_bind(limit as i64);
    let rows = builder.build().fetch_all(pool).await?;
    rows.iter()
        .map(|row| {
            let text: String = row.try_get("text")?;
            Ok(AgentSearchHit {
                conversation_id: row.try_get("conversation_id")?,
                message_id: row.try_get("message_id")?,
                role: row.try_get("role")?,
                text_snippet: build_snippet(&text, tokens),
                created_at: row.try_get("created_at")?,
                rank: row.try_get("score")?,
            })
        })
        .collect()
}

async fn search_like(
    pool: &SqlitePool,
    tokens: &[&str],
    paper_id: Option<&str>,
    limit: usize,
) -> Result<Vec<AgentSearchHit>, StorageError> {
    let mut builder = QueryBuilder::<Sqlite>::new(
        "SELECT m.conversation_id, m.message_id, m.role, m.text, m.created_at \
         FROM agent_message_index AS m \
         JOIN agent_conversations AS c ON c.conversation_id = m.conversation_id \
         WHERE 1 = 1",
    );
    if let Some(paper_id) = paper_id {
        builder.push(" AND c.paper_id = ");
        builder.push_bind(paper_id);
    }
    for token in tokens {
        builder.push(" AND m.text LIKE ");
        builder.push_bind(format!("%{}%", escape_like_token(token)));
        builder.push(" ESCAPE '!'");
    }
    builder.push(" ORDER BY m.created_at DESC, m.conversation_id ASC, m.message_id ASC LIMIT ");
    builder.push_bind(limit as i64);
    let rows = builder.build().fetch_all(pool).await?;
    rows.iter()
        .map(|row| {
            let text: String = row.try_get("text")?;
            Ok(AgentSearchHit {
                conversation_id: row.try_get("conversation_id")?,
                message_id: row.try_get("message_id")?,
                role: row.try_get("role")?,
                text_snippet: build_snippet(&text, tokens),
                created_at: row.try_get("created_at")?,
                rank: 0.0,
            })
        })
        .collect()
}

impl Storage {
    pub async fn agent_upsert_conversation(
        &self,
        row: &AgentConversationIndexRow,
    ) -> Result<(), StorageError> {
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        upsert_conversation_on(&mut transaction, row).await?;
        transaction.commit().await?;
        Ok(())
    }

    pub async fn agent_delete_conversation(
        &self,
        conversation_id: &str,
    ) -> Result<(), StorageError> {
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        clear_messages_on(&mut transaction, conversation_id).await?;
        sqlx::query("DELETE FROM agent_conversations WHERE conversation_id = ?")
            .bind(conversation_id)
            .execute(&mut *transaction)
            .await?;
        transaction.commit().await?;
        Ok(())
    }

    pub async fn agent_replace_messages(
        &self,
        conversation_id: &str,
        entries: &[AgentMessageIndexEntry],
    ) -> Result<(), StorageError> {
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        clear_messages_on(&mut transaction, conversation_id).await?;
        insert_messages_on(&mut transaction, conversation_id, entries).await?;
        transaction.commit().await?;
        Ok(())
    }

    pub async fn agent_list_conversations(
        &self,
        paper_id: Option<&str>,
    ) -> Result<Vec<AgentConversationIndexRow>, StorageError> {
        let pool = self.pool();
        let mut builder = QueryBuilder::<Sqlite>::new(
            "SELECT conversation_id, paper_id, attachment_id, title, created_at, updated_at, \
                    message_count, compacted_at FROM agent_conversations WHERE 1 = 1",
        );
        if let Some(paper_id) = paper_id {
            builder.push(" AND paper_id = ");
            builder.push_bind(paper_id);
        }
        builder.push(" ORDER BY updated_at DESC, conversation_id DESC");
        let rows = builder.build().fetch_all(&pool).await?;
        rows.iter().map(conversation_from_row).collect()
    }

    pub async fn agent_search_messages(
        &self,
        query: &str,
        paper_id: Option<&str>,
        limit: usize,
    ) -> Result<Vec<AgentSearchHit>, StorageError> {
        let tokens = query.split_whitespace().collect::<Vec<_>>();
        if tokens.is_empty() {
            return Ok(Vec::new());
        }
        let limit = limit.clamp(1, MAX_SEARCH_LIMIT);
        let fts_query = build_fts_query(&tokens);
        let pool = self.pool();
        match search_fts(&pool, &fts_query, paper_id, limit, &tokens).await {
            Ok(hits) if !hits.is_empty() => Ok(hits),
            Ok(_) | Err(_) => search_like(&pool, &tokens, paper_id, limit).await,
        }
    }

    pub async fn agent_rebuild_search_index(
        &self,
        rows: &[(AgentConversationIndexRow, Vec<AgentMessageIndexEntry>)],
    ) -> Result<(), StorageError> {
        let pool = self.pool();
        let mut transaction = pool.begin().await?;
        sqlx::query("DELETE FROM agent_message_fts")
            .execute(&mut *transaction)
            .await?;
        sqlx::query("DELETE FROM agent_message_index")
            .execute(&mut *transaction)
            .await?;
        sqlx::query("DELETE FROM agent_conversations")
            .execute(&mut *transaction)
            .await?;
        for (conversation, entries) in rows {
            upsert_conversation_on(&mut transaction, conversation).await?;
            clear_messages_on(&mut transaction, &conversation.conversation_id).await?;
            insert_messages_on(&mut transaction, &conversation.conversation_id, entries).await?;
        }
        transaction.commit().await?;
        Ok(())
    }
}
