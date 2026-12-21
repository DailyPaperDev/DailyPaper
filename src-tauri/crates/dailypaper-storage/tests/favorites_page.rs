mod support;

use dailypaper_storage::{FavoritesPage, Storage, StorageError};
use sqlx::SqlitePool;
use tempfile::tempdir;

async fn seeded_storage() -> (tempfile::TempDir, Storage, SqlitePool) {
    let temp = tempdir().unwrap();
    let database = temp.path().join("radar.db");
    let storage = Storage::open(&database).await.unwrap();
    let pool = support::sqlite_pool(&database).await;
    sqlx::query("INSERT INTO journals (name, tier, position) VALUES ('Nature', 'core', 1)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO runs (date, label, run_at, window_start, window_end, window_label, summary, conclusion, sources_note, checked_journals_json) VALUES ('2026-12-20', 'Recent', '2026-12-20T00:00:00Z', '', '', '', '', '', '', '[]')")
        .execute(&pool)
        .await
        .unwrap();
    for (id, position, title) in [
        ("paper-a", 1, "Alpha"),
        ("paper-b", 2, "Beta"),
        ("paper-c", 3, "Gamma"),
    ] {
        sqlx::query(
            "INSERT INTO papers (id, run_date, position, published, journal, journal_group, title, doi, method, contribution, data_code, availability, links_json, tags_json, abstract, pool_only) \
             VALUES (?, '2026-12-20', ?, '2026-12-19', 'Nature', 'core', ?, ?, '', '', '', 'verified', '[]', '[]', '', 0)",
        )
        .bind(id)
        .bind(position)
        .bind(title)
        .bind(format!("10.1000/{id}"))
        .execute(&pool)
        .await
        .unwrap();
    }
    for (paper_id, rating) in [("paper-a", 5), ("paper-b", 1), ("paper-c", 3)] {
        sqlx::query("INSERT INTO feedback (paper_id, rating, updated_at) VALUES (?, ?, '2026-12-20T00:00:00Z')")
            .bind(paper_id)
            .bind(rating)
            .execute(&pool)
            .await
            .unwrap();
    }
    for (paper_id, created_at) in [
        ("paper-a", "2026-12-20T02:00:00Z"),
        ("paper-b", "2026-12-20T03:00:00Z"),
        ("paper-c", "2026-12-20T01:00:00Z"),
    ] {
        sqlx::query(
            "INSERT INTO favorites (paper_id, folder, note, created_at, updated_at) \
             VALUES (?, '待精读', '', ?, ?)",
        )
        .bind(paper_id)
        .bind(created_at)
        .bind(created_at)
        .execute(&pool)
        .await
        .unwrap();
    }
    (temp, storage, pool)
}

fn item_ids(page: &FavoritesPage) -> Vec<&str> {
    page.items.iter().map(|paper| paper.id.as_str()).collect()
}

#[tokio::test]
async fn pages_visible_favorites_and_hides_negative_ratings() {
    let (_temp, storage, _pool) = seeded_storage().await;
    let first = storage.favorites_page(1, 1, false).await.unwrap();
    assert_eq!(item_ids(&first), vec!["paper-a"]);
    assert_eq!(first.favorites.len(), 1);
    assert_eq!(first.favorites[0].paper_id, "paper-a");
    assert_eq!(first.ratings.get("paper-a"), Some(&5));
    assert_eq!(first.ratings.len(), 1);
    assert_eq!(first.ratings_labels.len(), 5);
    assert_eq!(
        first.ratings_labels.get("1").map(String::as_str),
        Some("不感兴趣")
    );
    assert_eq!(first.page, 1);
    assert_eq!(first.page_size, 1);
    assert_eq!(first.total, 2);
    assert_eq!(first.total_pages, 2);
    assert_eq!(first.total_favorites, 3);
    assert_eq!(first.hidden_count, 1);
    assert!(!first.show_hidden);

    let second = storage.favorites_page(2, 1, false).await.unwrap();
    assert_eq!(item_ids(&second), vec!["paper-c"]);
    assert_eq!(second.favorites[0].paper_id, "paper-c");
    assert_eq!(second.ratings.get("paper-c"), Some(&3));

    let with_hidden = storage.favorites_page(1, 2, true).await.unwrap();
    assert_eq!(item_ids(&with_hidden), vec!["paper-b", "paper-a"]);
    assert_eq!(with_hidden.favorites.len(), 2);
    assert_eq!(with_hidden.ratings.get("paper-b"), Some(&1));
    assert_eq!(with_hidden.ratings.get("paper-a"), Some(&5));
    assert_eq!(with_hidden.total, 3);
    assert_eq!(with_hidden.total_pages, 2);
    assert_eq!(with_hidden.hidden_count, 1);
    assert!(with_hidden.show_hidden);
}

#[tokio::test]
async fn empty_and_out_of_range_pages_validate_inputs() {
    let (_temp, storage, _pool) = seeded_storage().await;
    let beyond = storage.favorites_page(3, 2, false).await.unwrap();
    assert!(beyond.items.is_empty());
    assert!(beyond.favorites.is_empty());
    assert_eq!(beyond.total, 2);
    assert_eq!(beyond.total_pages, 1);
    assert_eq!(beyond.total_favorites, 3);

    assert!(matches!(
        storage.favorites_page(0, 10, false).await,
        Err(StorageError::InvalidValue(message)) if message == "page 必须是正整数"
    ));
    for size in [0, 101] {
        assert!(matches!(
            storage.favorites_page(1, size, false).await,
            Err(StorageError::InvalidValue(message))
                if message == "pageSize 必须是 1–100 的整数"
        ));
    }
}
