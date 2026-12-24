mod support;

use dailypaper_storage::{
    LibraryAttachmentInput, LibraryPaperInput, LibraryPaperMetadata, Storage, StorageError,
    normalize_library_doi,
};
use sqlx::SqlitePool;
use tempfile::tempdir;

async fn temp_storage() -> (tempfile::TempDir, Storage, SqlitePool) {
    let temp = tempdir().unwrap();
    let database = temp.path().join("radar.db");
    let storage = Storage::open(&database).await.unwrap();
    let pool = support::sqlite_pool(&database).await;
    (temp, storage, pool)
}

fn metadata(doi: &str, title: &str) -> LibraryPaperMetadata {
    LibraryPaperMetadata {
        doi: doi.to_owned(),
        title: title.to_owned(),
        authors: vec!["Ada Lovelace".to_owned(), "Grace Hopper".to_owned()],
        journal: "Journal of Tests".to_owned(),
        published: "2026-01-02".to_owned(),
        abstract_text: Some("An abstract about testing.".to_owned()),
        url: Some("https://example.org/paper".to_owned()),
        keywords: vec!["Testing".to_owned(), "Library".to_owned()],
        volume: "12".to_owned(),
        issue: "3".to_owned(),
        pages: "45-67".to_owned(),
    }
}

fn paper_input(doi: &str, title: &str) -> LibraryPaperInput {
    LibraryPaperInput {
        metadata: metadata(doi, title),
        source: "crossref".to_owned(),
        source_id: doi.to_owned(),
        source_url: "https://api.crossref.org/works/x".to_owned(),
    }
}

#[tokio::test]
async fn normalize_doi_strips_prefixes_and_rejects_invalid_values() {
    assert_eq!(
        normalize_library_doi(" https://doi.org/10.1000/ABC.1 ").unwrap(),
        "10.1000/abc.1"
    );
    assert_eq!(normalize_library_doi("doi:10.1000/X").unwrap(), "10.1000/x");
    assert_eq!(normalize_library_doi("   ").unwrap(), "");
    assert!(matches!(
        normalize_library_doi("not-a-doi"),
        Err(StorageError::InvalidValue(_))
    ));
}

#[tokio::test]
async fn upserts_library_papers_deduplicating_by_doi() {
    let (_temp, storage, _pool) = temp_storage().await;
    let created = storage
        .upsert_library_paper(paper_input("10.1000/ABC", "First title"))
        .await
        .unwrap();
    assert!(created.created);
    assert_eq!(created.paper.doi, "10.1000/abc");
    assert_eq!(created.paper.title, "First title");
    assert_eq!(created.paper.journal, "Journal of Tests");
    assert_eq!(
        created.paper.abstract_text.as_deref(),
        Some("An abstract about testing.")
    );
    assert_eq!(created.paper.tags, vec!["Testing", "Library"]);
    assert_eq!(created.paper.links.len(), 1);

    let mut second = paper_input("https://doi.org/10.1000/abc", "Updated title");
    second.metadata.abstract_text = Some("Updated abstract.".to_owned());
    second.metadata.journal = "Renamed Journal".to_owned();
    let updated = storage.upsert_library_paper(second).await.unwrap();
    assert!(!updated.created);
    assert_eq!(updated.paper.id, created.paper.id);
    assert_eq!(updated.paper.title, "Updated title");
    assert_eq!(updated.paper.journal, "Renamed Journal");
    assert_eq!(
        updated.paper.abstract_text.as_deref(),
        Some("Updated abstract.")
    );

    let page = storage
        .library_page("", None, None, "added", 1, 20)
        .await
        .unwrap();
    assert_eq!(page.all_count, 1);
    assert_eq!(page.total, 1);
    assert_eq!(page.items[0].paper.id, created.paper.id);
    assert_eq!(page.items[0].authors, vec!["Ada Lovelace", "Grace Hopper"]);
}

#[tokio::test]
async fn creates_synthetic_doi_for_pdf_without_identifier() {
    let (_temp, storage, _pool) = temp_storage().await;
    let mut input = paper_input("", "PDF only title");
    input.metadata.keywords.clear();
    let result = storage.upsert_library_paper(input).await.unwrap();
    assert!(result.created);
    assert!(result.paper.doi.starts_with("local:lib-"));
    let page = storage
        .library_page("pdf only", None, None, "title", 1, 20)
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.items[0].paper.title, "PDF only title");
}

#[tokio::test]
async fn manages_collections_and_filters_library_page() {
    let (_temp, storage, _pool) = temp_storage().await;
    let first = storage
        .upsert_library_paper(paper_input("10.1000/one", "Alpha paper"))
        .await
        .unwrap();
    let second = storage
        .upsert_library_paper(paper_input("10.1000/two", "Beta paper"))
        .await
        .unwrap();

    let collection = storage.create_library_collection("Genomics").await.unwrap();
    assert_eq!(collection.paper_count, 0);
    let duplicate = storage.create_library_collection("genomics").await;
    assert!(matches!(duplicate, Err(StorageError::InvalidValue(_))));
    let other = storage.create_library_collection("Methods").await.unwrap();
    let renamed = storage
        .rename_library_collection(&other.id, "Methods & Tools")
        .await
        .unwrap();
    assert_eq!(renamed.name, "Methods & Tools");

    let assigned = storage
        .set_library_paper_collections(&first.paper.id, std::slice::from_ref(&collection.id))
        .await
        .unwrap();
    assert_eq!(assigned, vec![collection.id.clone()]);
    let page = storage
        .library_page("", Some(&collection.id), None, "added", 1, 20)
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.items[0].paper.id, first.paper.id);
    assert_eq!(page.items[0].collection_ids, vec![collection.id.clone()]);
    assert_eq!(page.collections.len(), 2);
    assert_eq!(
        page.collections
            .iter()
            .find(|item| item.id == collection.id)
            .unwrap()
            .paper_count,
        1
    );

    let all = storage
        .library_page("beta", None, None, "title", 1, 20)
        .await
        .unwrap();
    assert_eq!(all.total, 1);
    assert_eq!(all.items[0].paper.id, second.paper.id);

    storage
        .delete_library_collection(&collection.id)
        .await
        .unwrap();
    let remaining = storage
        .library_page("", Some(&collection.id), None, "added", 1, 20)
        .await
        .unwrap();
    assert_eq!(remaining.total, 0);
}

#[tokio::test]
async fn manages_tags_with_case_insensitive_uniqueness() {
    let (_temp, storage, _pool) = temp_storage().await;
    let first = storage
        .upsert_library_paper(paper_input("10.1000/tag-a", "Alpha paper"))
        .await
        .unwrap();
    let second = storage
        .upsert_library_paper(paper_input("10.1000/tag-b", "Beta paper"))
        .await
        .unwrap();

    let tags = storage
        .set_library_paper_tags(
            &first.paper.id,
            &[
                "  CRISPR  ".to_owned(),
                "crispr".to_owned(),
                "Review".to_owned(),
            ],
        )
        .await
        .unwrap();
    assert_eq!(tags.len(), 2);
    assert_eq!(tags[0].name, "CRISPR");
    assert_eq!(tags[1].name, "Review");
    let all_tags = storage.library_tags().await.unwrap();
    assert_eq!(all_tags.len(), 2);
    assert!(all_tags.iter().all(|tag| tag.paper_count == 1));

    let tag_id = tags[0].id.clone();
    let page = storage
        .library_page("", None, Some(&tag_id), "title", 1, 20)
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.items[0].paper.id, first.paper.id);
    assert_eq!(page.items[0].user_tags.len(), 2);

    storage
        .set_library_paper_tags(&second.paper.id, &["CRISPR".to_owned()])
        .await
        .unwrap();
    let tags = storage.library_tags().await.unwrap();
    assert_eq!(tags.len(), 2);
    assert_eq!(
        tags.iter()
            .find(|tag| tag.name == "CRISPR")
            .unwrap()
            .paper_count,
        2
    );
    assert_eq!(
        tags.iter()
            .find(|tag| tag.name == "Review")
            .unwrap()
            .paper_count,
        1
    );

    storage
        .set_library_paper_tags(&first.paper.id, &[])
        .await
        .unwrap();
    storage
        .set_library_paper_tags(&second.paper.id, &[])
        .await
        .unwrap();
    assert!(storage.library_tags().await.unwrap().is_empty());
}

#[tokio::test]
async fn stores_multiple_pdf_attachments_per_paper() {
    let (_temp, storage, _pool) = temp_storage().await;
    let result = storage
        .upsert_library_paper(paper_input("10.1000/files", "Multi PDF paper"))
        .await
        .unwrap();
    let paper_id = result.paper.id.clone();
    for (id, name, kind) in [
        ("att-1", "Manuscript.pdf", "uploaded"),
        ("att-2", "Supplement.pdf", "downloaded"),
    ] {
        let attachment = storage
            .add_library_attachment(&LibraryAttachmentInput {
                id: id.to_owned(),
                paper_id: paper_id.clone(),
                file_name: format!("{id}.pdf"),
                display_name: name.to_owned(),
                source_url: "https://example.org/file.pdf".to_owned(),
                kind: kind.to_owned(),
                size_bytes: 1234,
                page_count: Some(3),
            })
            .await
            .unwrap();
        assert_eq!(attachment.display_name, name);
    }
    let attachments = storage
        .library_attachments_for_paper(&paper_id)
        .await
        .unwrap();
    assert_eq!(attachments.len(), 2);
    assert_eq!(attachments[0].id, "att-1");
    assert_eq!(attachments[1].id, "att-2");

    let page = storage
        .library_page("multi pdf", None, None, "added", 1, 20)
        .await
        .unwrap();
    assert_eq!(page.items[0].attachments.len(), 2);

    let removed = storage
        .remove_library_attachment("att-1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(removed.file_name, "att-1.pdf");
    assert_eq!(
        storage
            .library_attachments_for_paper(&paper_id)
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(
        storage
            .remove_library_attachment("missing")
            .await
            .unwrap()
            .is_none()
    );

    let invalid = storage
        .add_library_attachment(&LibraryAttachmentInput {
            id: "att-3".to_owned(),
            paper_id: paper_id.clone(),
            file_name: "../bad.pdf".to_owned(),
            display_name: "Bad".to_owned(),
            source_url: String::new(),
            kind: "uploaded".to_owned(),
            size_bytes: 0,
            page_count: None,
        })
        .await;
    assert!(matches!(invalid, Err(StorageError::InvalidValue(_))));
}

#[tokio::test]
async fn library_page_sorts_and_searches_across_fields() {
    let (_temp, storage, _pool) = temp_storage().await;
    let first = storage
        .upsert_library_paper(paper_input("10.1000/search-a", "Alpha Title"))
        .await
        .unwrap();
    let mut second = paper_input("10.1000/search-b", "Beta Title");
    second.metadata.authors = vec!["Special Author".to_owned()];
    second.metadata.journal = "Alpha Journal".to_owned();
    second.metadata.published = "2027-05-06".to_owned();
    let second = storage.upsert_library_paper(second).await.unwrap();

    let by_author = storage
        .library_page("special author", None, None, "title", 1, 20)
        .await
        .unwrap();
    assert_eq!(by_author.total, 1);
    assert_eq!(by_author.items[0].paper.id, second.paper.id);

    let sorted = storage
        .library_page("", None, None, "title", 1, 1)
        .await
        .unwrap();
    assert_eq!(sorted.total, 2);
    assert_eq!(sorted.total_pages, 2);
    assert_eq!(sorted.items[0].paper.title, "Alpha Title");
    let second_page = storage
        .library_page("", None, None, "title", 2, 1)
        .await
        .unwrap();
    assert_eq!(second_page.items[0].paper.id, second.paper.id);

    let by_published = storage
        .library_page("", None, None, "published", 1, 20)
        .await
        .unwrap();
    assert_eq!(by_published.items[0].paper.id, second.paper.id);

    let published_asc = storage
        .library_page("", None, None, "published_asc", 1, 20)
        .await
        .unwrap();
    assert_eq!(published_asc.items[0].paper.id, first.paper.id);

    let title_desc = storage
        .library_page("", None, None, "title_desc", 1, 20)
        .await
        .unwrap();
    assert_eq!(title_desc.sort, "title_desc");
    assert_eq!(title_desc.items[0].paper.id, second.paper.id);

    let authors_asc = storage
        .library_page("", None, None, "authors", 1, 20)
        .await
        .unwrap();
    assert_eq!(authors_asc.sort, "authors");
    assert_eq!(authors_asc.items[0].paper.id, first.paper.id);
    let authors_desc = storage
        .library_page("", None, None, "authors_desc", 1, 20)
        .await
        .unwrap();
    assert_eq!(authors_desc.items[0].paper.id, second.paper.id);

    let journal_asc = storage
        .library_page("", None, None, "journal", 1, 20)
        .await
        .unwrap();
    assert_eq!(journal_asc.sort, "journal");
    assert_eq!(journal_asc.items[0].paper.id, second.paper.id);
    let journal_desc = storage
        .library_page("", None, None, "journal_desc", 1, 20)
        .await
        .unwrap();
    assert_eq!(journal_desc.items[0].paper.id, first.paper.id);
}

#[tokio::test]
async fn library_membership_and_add_to_collection_preserves_existing() {
    let (_temp, storage, pool) = temp_storage().await;
    let paper = storage
        .upsert_library_paper(paper_input("10.1000/member", "Member paper"))
        .await
        .unwrap();
    let first = storage.create_library_collection("First").await.unwrap();
    let second = storage.create_library_collection("Second").await.unwrap();
    let assigned = storage
        .add_library_paper_to_collection(&paper.paper.id, &first.id)
        .await
        .unwrap();
    assert_eq!(assigned, vec![first.id.clone()]);
    let assigned = storage
        .add_library_paper_to_collection(&paper.paper.id, &second.id)
        .await
        .unwrap();
    assert_eq!(assigned.len(), 2);
    let page = storage
        .library_page("", Some(&first.id), None, "added", 1, 20)
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.all_count, 1);
    assert_eq!(page.items[0].volume, "12");
    assert_eq!(page.items[0].issue, "3");
    assert_eq!(page.items[0].pages, "45-67");

    sqlx::query(
        "INSERT INTO papers (id, run_date, position, published, journal, journal_group, title, doi, \
         method, contribution, data_code, availability, links_json, tags_json, abstract, pool_only) \
         SELECT 'pool-nonmember', run_date, position + 100, published, journal, journal_group, 'Pool only paper', \
         '10.1000/pool-only', method, contribution, data_code, availability, links_json, tags_json, abstract, pool_only \
         FROM papers WHERE id = ?",
    )
    .bind(&paper.paper.id)
    .execute(&pool)
    .await
    .unwrap();
    let searched = storage
        .library_page("pool only", None, None, "added", 1, 20)
        .await
        .unwrap();
    assert_eq!(searched.total, 0);
    assert_eq!(searched.all_count, 1);
}
