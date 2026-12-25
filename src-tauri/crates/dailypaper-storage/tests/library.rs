mod support;

use dailypaper_storage::{
    LibraryAttachmentInput, LibraryAuthorLink, LibraryPaperInput, LibraryPaperMetadata,
    LibraryReference, Storage, StorageError, normalize_library_doi, normalize_title_key,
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
        issn: "1234-5678".to_owned(),
        publisher: "Test Publisher".to_owned(),
        article_type: "journal-article".to_owned(),
        language: "en".to_owned(),
        published_online: "2026-01-01".to_owned(),
        published_print: "2026-01-02".to_owned(),
        author_links: vec![LibraryAuthorLink {
            name: "Ada Lovelace".to_owned(),
            url: "https://orcid.org/0000-0001-2345-6789".to_owned(),
        }],
        references: vec![LibraryReference {
            key: "ref-1".to_owned(),
            doi: "10.1000/ref".to_owned(),
            title: "Reference title".to_owned(),
            unstructured: "Reference citation".to_owned(),
            ..Default::default()
        }],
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
async fn updates_and_validates_library_collection_icons() {
    let (_temp, storage, _pool) = temp_storage().await;
    let created = storage.create_library_collection("Icons").await.unwrap();
    assert_eq!(created.icon, "folder");

    let updated = storage
        .set_library_collection_icon(&created.id, "star")
        .await
        .unwrap();
    assert_eq!(updated.icon, "star");
    assert_eq!(updated.name, "Icons");

    let listed = storage.library_collections().await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].icon, "star");

    let renamed = storage
        .rename_library_collection(&created.id, "Renamed Icons")
        .await
        .unwrap();
    assert_eq!(renamed.icon, "star");

    let invalid = storage
        .set_library_collection_icon(&created.id, "not-an-icon")
        .await;
    assert!(matches!(invalid, Err(StorageError::InvalidValue(_))));
    let missing = storage
        .set_library_collection_icon("missing-collection", "star")
        .await;
    assert!(matches!(missing, Err(StorageError::InvalidValue(_))));
    let still_star = storage.library_collections().await.unwrap();
    assert_eq!(still_star[0].icon, "star");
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

#[test]
fn normalizes_titles_for_duplicate_matching() {
    assert_eq!(
        normalize_title_key("  Café — Genome: A  Study! "),
        "cafe genome a study"
    );
    assert_eq!(
        normalize_title_key("DNA-seq & 中文标题"),
        "dna seq 中文标题"
    );
    assert_eq!(normalize_title_key("   "), "");
}

#[tokio::test]
async fn finds_duplicate_library_papers_by_doi_title_and_similarity() {
    let (_temp, storage, pool) = temp_storage().await;
    let preprint = storage
        .upsert_library_paper(paper_input(
            "10.1101/2026.01.01.123",
            "Genome-wide analysis of nanopore sequencing reads in human samples",
        ))
        .await
        .unwrap();
    let collection = storage.create_library_collection("Genomics").await.unwrap();
    storage
        .add_library_paper_to_collection(&preprint.paper.id, &collection.id)
        .await
        .unwrap();
    storage
        .add_library_attachment(&LibraryAttachmentInput {
            id: "att-dup".to_owned(),
            paper_id: preprint.paper.id.clone(),
            file_name: "att-dup.pdf".to_owned(),
            display_name: "Preprint.pdf".to_owned(),
            source_url: String::new(),
            kind: "uploaded".to_owned(),
            size_bytes: 1024,
            page_count: Some(12),
        })
        .await
        .unwrap();
    // A pool paper that is not a Library member must not be returned.
    let other = storage
        .upsert_library_paper(paper_input("10.1000/member-other", "Unrelated member"))
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO papers (id, run_date, position, published, journal, journal_group, title, doi, \
         method, contribution, data_code, availability, links_json, tags_json, abstract, pool_only) \
         SELECT 'pool-nonmember-dup', run_date, position + 100, published, journal, journal_group, \
         'Genome-wide analysis of nanopore sequencing reads in human samples', '10.1101/2026.01.01.999', \
         method, contribution, data_code, availability, links_json, tags_json, abstract, pool_only \
         FROM papers WHERE id = ?",
    )
    .bind(&other.paper.id)
    .execute(&pool)
    .await
    .unwrap();

    let by_doi = storage
        .find_library_duplicates(&LibraryPaperMetadata {
            doi: "https://doi.org/10.1101/2026.01.01.123".to_owned(),
            title: "Different title".to_owned(),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(by_doi.len(), 1);
    assert_eq!(by_doi[0].paper.paper.id, preprint.paper.id);
    assert_eq!(by_doi[0].match_reasons, vec!["doi".to_owned()]);
    assert_eq!(by_doi[0].paper.attachments.len(), 1);
    assert_eq!(by_doi[0].paper.collection_ids, vec![collection.id.clone()]);

    let by_title = storage
        .find_library_duplicates(&LibraryPaperMetadata {
            title: "Genome wide analysis of nanopore sequencing reads in human samples.".to_owned(),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(by_title.len(), 1);
    assert_eq!(by_title[0].paper.paper.id, preprint.paper.id);
    assert_eq!(by_title[0].match_reasons, vec!["title".to_owned()]);

    let by_similar = storage
        .find_library_duplicates(&LibraryPaperMetadata {
            title: "Genome-wide analysis of nanopore sequencing reads in human sample".to_owned(),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(by_similar.len(), 1);
    assert_eq!(by_similar[0].paper.paper.id, preprint.paper.id);
    assert!(
        by_similar[0]
            .match_reasons
            .contains(&"similarTitle".to_owned())
    );

    let unmatched = storage
        .find_library_duplicates(&LibraryPaperMetadata {
            doi: "10.1000/nothing".to_owned(),
            title: "A completely unrelated paper".to_owned(),
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(unmatched.is_empty());
}

#[tokio::test]
async fn merges_preprint_and_journal_versions_with_published_metadata_preferred() {
    let (_temp, storage, _pool) = temp_storage().await;
    let mut preprint = paper_input(
        "10.1101/2026.01.01.123",
        "Nanopore sequencing of human genomes",
    );
    preprint.metadata.journal = "bioRxiv".to_owned();
    preprint.metadata.published = "2026-01-01".to_owned();
    let preprint = storage.upsert_library_paper(preprint).await.unwrap();
    let paper_id = preprint.paper.id.clone();

    let mut journal = paper_input(
        "10.1038/s41586-026-0001-1",
        "Nanopore sequencing of human genomes",
    );
    journal.metadata.journal = "Nature".to_owned();
    journal.metadata.published = "2026-06-01".to_owned();
    journal.metadata.volume = "640".to_owned();
    journal.metadata.issue = "2".to_owned();
    journal.metadata.pages = "100-110".to_owned();
    let merged = storage.upsert_library_paper(journal).await.unwrap();
    assert!(!merged.created);
    assert_eq!(merged.paper.id, paper_id);
    assert_eq!(merged.paper.doi, "10.1038/s41586-026-0001-1");
    assert_eq!(merged.paper.journal, "Nature");
    assert_eq!(merged.paper.published, "2026-06-01");

    let page = storage
        .library_page("", None, None, "added", 1, 20)
        .await
        .unwrap();
    assert_eq!(page.all_count, 1);
    assert_eq!(page.items[0].volume, "640");
    assert_eq!(page.items[0].issue, "2");
    assert_eq!(page.items[0].pages, "100-110");

    // Looking up the old preprint DOI still resolves to the merged paper and
    // does not downgrade journal metadata.
    let mut old_again = paper_input(
        "10.1101/2026.01.01.123",
        "Nanopore sequencing of human genomes",
    );
    old_again.metadata.journal = "bioRxiv".to_owned();
    old_again.metadata.published = "2026-01-01".to_owned();
    let resolved = storage.upsert_library_paper(old_again).await.unwrap();
    assert_eq!(resolved.paper.id, paper_id);
    assert_eq!(resolved.paper.journal, "Nature");
    assert_eq!(resolved.paper.doi, "10.1038/s41586-026-0001-1");

    // A preprint arriving by title after a journal version keeps journal metadata.
    let mut later_preprint = paper_input("10.1101/2026.05.05.555", "Another published paper");
    later_preprint.metadata.journal = "bioRxiv".to_owned();
    let later_preprint = storage.upsert_library_paper(later_preprint).await.unwrap();
    let later_id = later_preprint.paper.id.clone();
    let mut later_journal = paper_input("10.1000/another-journal", "Another published paper");
    later_journal.metadata.journal = "Science".to_owned();
    later_journal.metadata.doi = "10.1000/another-journal".to_owned();
    let merged = storage.upsert_library_paper(later_journal).await.unwrap();
    assert_eq!(merged.paper.id, later_id);
    assert_eq!(merged.paper.journal, "Science");
    let mut downgrade = paper_input("10.1101/2026.06.06.666", "Another published paper");
    downgrade.metadata.journal = "bioRxiv".to_owned();
    let resolved = storage.upsert_library_paper(downgrade).await.unwrap();
    assert_eq!(resolved.paper.id, later_id);
    assert_eq!(resolved.paper.journal, "Science");
    assert_eq!(resolved.paper.doi, "10.1000/another-journal");
}

#[tokio::test]
async fn updates_library_paper_metadata_and_keeps_old_aliases() {
    let (_temp, storage, _pool) = temp_storage().await;
    let created = storage
        .upsert_library_paper(paper_input("10.1101/2026.02.02.777", "Old preprint title"))
        .await
        .unwrap();
    let paper_id = created.paper.id.clone();
    let mut replacement = paper_input("10.1038/replacement", "Published replacement title");
    replacement.metadata.journal = "Nature Methods".to_owned();
    replacement.metadata.published = "2026-07-07".to_owned();
    replacement.metadata.volume = "21".to_owned();
    replacement.metadata.pages = "1-9".to_owned();
    replacement.source = "pdf".to_owned();
    replacement.source_id = "10.1038/replacement".to_owned();
    replacement.source_url = String::new();
    let updated = storage
        .update_library_paper_metadata(&paper_id, replacement)
        .await
        .unwrap();
    assert_eq!(updated.paper.id, paper_id);
    assert_eq!(updated.paper.title, "Published replacement title");
    assert_eq!(updated.paper.journal, "Nature Methods");
    assert_eq!(updated.paper.doi, "10.1038/replacement");
    let page = storage
        .library_page("", None, None, "added", 1, 20)
        .await
        .unwrap();
    assert_eq!(page.items[0].volume, "21");
    assert_eq!(page.items[0].pages, "1-9");

    // Old DOI/title remain aliases and resolve to the same paper.
    let old_lookup = storage
        .find_library_duplicates(&LibraryPaperMetadata {
            doi: "10.1101/2026.02.02.777".to_owned(),
            title: "Old preprint title".to_owned(),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(old_lookup.len(), 1);
    assert_eq!(old_lookup[0].paper.paper.id, paper_id);
    assert!(old_lookup[0].match_reasons.contains(&"doi".to_owned()));
    assert!(old_lookup[0].match_reasons.contains(&"title".to_owned()));
}

#[tokio::test]
async fn soft_deletes_papers_keeping_relations_and_restores_them() {
    let (_temp, storage, pool) = temp_storage().await;
    let paper = storage
        .upsert_library_paper(paper_input("10.1000/trash-one", "Trash paper one"))
        .await
        .unwrap();
    let paper_id = paper.paper.id.clone();
    let collection = storage.create_library_collection("Trash").await.unwrap();
    storage
        .add_library_paper_to_collection(&paper_id, &collection.id)
        .await
        .unwrap();
    let tags = storage
        .set_library_paper_tags(&paper_id, &["Important".to_owned()])
        .await
        .unwrap();
    storage
        .add_library_attachment(&LibraryAttachmentInput {
            id: "att-trash".to_owned(),
            paper_id: paper_id.clone(),
            file_name: "att-trash.pdf".to_owned(),
            display_name: "Trash.pdf".to_owned(),
            source_url: String::new(),
            kind: "uploaded".to_owned(),
            size_bytes: 512,
            page_count: Some(2),
        })
        .await
        .unwrap();
    let original_added_at: String =
        sqlx::query_scalar("SELECT added_at FROM library_papers WHERE paper_id = ?")
            .bind(&paper_id)
            .fetch_one(&pool)
            .await
            .unwrap();

    storage.delete_library_paper(&paper_id).await.unwrap();
    let page = storage
        .library_page("", None, None, "added", 1, 20)
        .await
        .unwrap();
    assert_eq!(page.total, 0);
    assert_eq!(page.all_count, 0);
    let duplicates = storage
        .find_library_duplicates(&LibraryPaperMetadata {
            doi: "10.1000/trash-one".to_owned(),
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(duplicates.is_empty());
    assert_eq!(
        storage
            .library_attachments_for_paper(&paper_id)
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        storage
            .library_collection_ids_for_paper(&paper_id)
            .await
            .unwrap(),
        vec![collection.id.clone()]
    );
    assert_eq!(storage.library_tags().await.unwrap()[0].paper_count, 1);

    let trash = storage.library_trash().await.unwrap();
    assert_eq!(trash.len(), 1);
    let item = &trash[0];
    assert_eq!(item.paper.paper.id, paper_id);
    assert_eq!(item.paper.paper.title, "Trash paper one");
    assert_eq!(item.paper.authors, vec!["Ada Lovelace", "Grace Hopper"]);
    assert_eq!(item.paper.volume, "12");
    assert_eq!(item.paper.issue, "3");
    assert_eq!(item.paper.pages, "45-67");
    assert_eq!(item.paper.collection_ids, vec![collection.id.clone()]);
    assert_eq!(item.paper.user_tags.len(), 1);
    assert_eq!(item.paper.user_tags[0].id, tags[0].id);
    assert_eq!(item.paper.attachments.len(), 1);
    assert_eq!(item.paper.attachments[0].id, "att-trash");
    assert!(!item.deleted_at.is_empty());

    assert!(storage.delete_library_paper(&paper_id).await.is_err());
    assert!(
        storage
            .delete_library_paper("does-not-exist")
            .await
            .is_err()
    );

    storage.restore_library_paper(&paper_id).await.unwrap();
    assert!(storage.library_trash().await.unwrap().is_empty());
    let restored_added_at: String =
        sqlx::query_scalar("SELECT added_at FROM library_papers WHERE paper_id = ?")
            .bind(&paper_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(restored_added_at, original_added_at);
    let page = storage
        .library_page("", None, None, "added", 1, 20)
        .await
        .unwrap();
    assert_eq!(page.total, 1);
    let restored = &page.items[0];
    assert_eq!(restored.paper.id, paper_id);
    assert_eq!(restored.authors, vec!["Ada Lovelace", "Grace Hopper"]);
    assert_eq!(restored.attachments.len(), 1);
    assert_eq!(restored.collection_ids, vec![collection.id.clone()]);
    assert_eq!(restored.user_tags.len(), 1);
    assert_eq!(restored.volume, "12");
    assert!(storage.restore_library_paper("missing").await.is_err());
}

#[tokio::test]
async fn trash_lists_newest_deleted_first_and_readding_clears_trash() {
    let (_temp, storage, pool) = temp_storage().await;
    let first = storage
        .upsert_library_paper(paper_input("10.1000/trash-a", "Trash A"))
        .await
        .unwrap();
    let second = storage
        .upsert_library_paper(paper_input("10.1000/trash-b", "Trash B"))
        .await
        .unwrap();
    storage.delete_library_paper(&first.paper.id).await.unwrap();
    storage
        .delete_library_paper(&second.paper.id)
        .await
        .unwrap();
    sqlx::query("UPDATE library_trash SET deleted_at = ? WHERE paper_id = ?")
        .bind("2026-01-01T00:00:00Z")
        .bind(&first.paper.id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE library_trash SET deleted_at = ? WHERE paper_id = ?")
        .bind("2026-01-02T00:00:00Z")
        .bind(&second.paper.id)
        .execute(&pool)
        .await
        .unwrap();
    let trash = storage.library_trash().await.unwrap();
    assert_eq!(trash.len(), 2);
    assert_eq!(trash[0].paper.paper.id, second.paper.id);
    assert_eq!(trash[0].deleted_at, "2026-01-02T00:00:00Z");
    assert_eq!(trash[1].paper.paper.id, first.paper.id);

    storage.add_library_paper(&first.paper.id).await.unwrap();
    let trash = storage.library_trash().await.unwrap();
    assert_eq!(trash.len(), 1);
    assert_eq!(trash[0].paper.paper.id, second.paper.id);
    assert!(
        storage
            .library_refresh_target(&first.paper.id)
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        storage
            .library_refresh_target(&second.paper.id)
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn renames_tags_with_validation_and_uniqueness() {
    let (_temp, storage, _pool) = temp_storage().await;
    let paper = storage
        .upsert_library_paper(paper_input("10.1000/rename-tag", "Tag paper"))
        .await
        .unwrap();
    let tags = storage
        .set_library_paper_tags(&paper.paper.id, &["CRISPR".to_owned(), "Review".to_owned()])
        .await
        .unwrap();
    let crispr = tags.iter().find(|tag| tag.name == "CRISPR").unwrap();
    let review = tags.iter().find(|tag| tag.name == "Review").unwrap();

    let renamed = storage
        .rename_library_tag(&crispr.id, "  Genome   Editing  ")
        .await
        .unwrap();
    assert_eq!(renamed.id, crispr.id);
    assert_eq!(renamed.name, "Genome Editing");
    assert_eq!(renamed.paper_count, 1);
    let page = storage
        .library_page("", None, None, "added", 1, 20)
        .await
        .unwrap();
    assert_eq!(page.items[0].user_tags.len(), 2);
    assert!(
        page.items[0]
            .user_tags
            .iter()
            .any(|tag| tag.id == crispr.id && tag.name == "Genome Editing")
    );

    let duplicate = storage
        .rename_library_tag(&review.id, "genome editing")
        .await;
    assert!(matches!(duplicate, Err(StorageError::InvalidValue(_))));
    let empty = storage.rename_library_tag(&review.id, "   ").await;
    assert!(matches!(empty, Err(StorageError::InvalidValue(_))));
    let missing = storage.rename_library_tag("missing", "New").await;
    assert!(matches!(missing, Err(StorageError::InvalidValue(_))));
}

#[tokio::test]
async fn refresh_metadata_updates_authors_and_source_fields() {
    let (_temp, storage, _pool) = temp_storage().await;
    let mut initial = paper_input("10.1101/2026.03.03.123", "Old preprint title");
    initial.source = "biorxiv".to_owned();
    initial.source_id = "10.1101/2026.03.03.123".to_owned();
    initial.metadata.authors = vec!["Old Author".to_owned()];
    let created = storage.upsert_library_paper(initial).await.unwrap();
    let paper_id = created.paper.id.clone();

    let target = storage
        .library_refresh_target(&paper_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(target.paper_id, paper_id);
    assert_eq!(target.doi, "10.1101/2026.03.03.123");
    assert_eq!(target.title, "Old preprint title");

    let refreshed = LibraryPaperMetadata {
        doi: "10.1038/s41586-026-1234-5".to_owned(),
        title: "Published journal title".to_owned(),
        authors: vec!["New Author".to_owned(), "Second Author".to_owned()],
        journal: "Nature".to_owned(),
        published: "2026-07-01".to_owned(),
        abstract_text: Some("Refreshed abstract.".to_owned()),
        url: Some("https://example.org/refreshed".to_owned()),
        keywords: vec!["Refreshed".to_owned()],
        volume: "640".to_owned(),
        issue: "2".to_owned(),
        pages: "100-110".to_owned(),
        issn: "0028-0836, 1476-4687".to_owned(),
        publisher: "Springer Nature".to_owned(),
        article_type: "journal-article".to_owned(),
        language: "en".to_owned(),
        published_online: "2026-06-15".to_owned(),
        published_print: "2026-07-01".to_owned(),
        author_links: vec![LibraryAuthorLink {
            name: "New Author".to_owned(),
            url: "https://orcid.org/0000-0002-0000-0001".to_owned(),
        }],
        references: vec![LibraryReference {
            key: "ref-2".to_owned(),
            doi: "10.1000/ref-2".to_owned(),
            title: "Refreshed reference title".to_owned(),
            unstructured: "Refreshed reference".to_owned(),
            ..Default::default()
        }],
    };
    storage
        .refresh_library_paper_metadata(&paper_id, refreshed)
        .await
        .unwrap();
    let page = storage
        .library_page("", None, None, "added", 1, 20)
        .await
        .unwrap();
    let item = &page.items[0];
    assert_eq!(item.paper.id, paper_id);
    assert_eq!(item.paper.doi, "10.1038/s41586-026-1234-5");
    assert_eq!(item.paper.title, "Published journal title");
    assert_eq!(item.paper.journal, "Nature");
    assert_eq!(item.paper.published, "2026-07-01");
    assert_eq!(
        item.paper.abstract_text.as_deref(),
        Some("Refreshed abstract.")
    );
    assert_eq!(item.paper.tags, vec!["Refreshed"]);
    assert_eq!(item.authors, vec!["New Author", "Second Author"]);
    assert_eq!(item.volume, "640");
    assert_eq!(item.issue, "2");
    assert_eq!(item.pages, "100-110");
    assert_eq!(item.issn, "0028-0836, 1476-4687");
    assert_eq!(item.publisher, "Springer Nature");
    assert_eq!(item.article_type, "journal-article");
    assert_eq!(item.language, "en");
    assert_eq!(item.published_online, "2026-06-15");
    assert_eq!(item.published_print, "2026-07-01");
    assert_eq!(item.author_links.len(), 1);
    assert_eq!(
        item.author_links[0].url,
        "https://orcid.org/0000-0002-0000-0001"
    );
    assert_eq!(item.references.len(), 1);
    assert_eq!(item.references[0].doi, "10.1000/ref-2");
    assert_eq!(item.references[0].title, "Refreshed reference title");

    // Empty refreshed fields keep the previous values.
    let sparse = LibraryPaperMetadata {
        title: "Sparse refresh title".to_owned(),
        ..Default::default()
    };
    storage
        .refresh_library_paper_metadata(&paper_id, sparse)
        .await
        .unwrap();
    let page = storage
        .library_page("", None, None, "added", 1, 20)
        .await
        .unwrap();
    let item = &page.items[0];
    assert_eq!(item.paper.title, "Sparse refresh title");
    assert_eq!(item.paper.journal, "Nature");
    assert_eq!(item.authors, vec!["New Author", "Second Author"]);
    assert_eq!(item.volume, "640");
    assert_eq!(item.issue, "2");
    assert_eq!(item.pages, "100-110");
    assert_eq!(item.issn, "0028-0836, 1476-4687");
    assert_eq!(item.publisher, "Springer Nature");
    assert_eq!(item.article_type, "journal-article");
    assert_eq!(item.language, "en");
    assert_eq!(item.published_online, "2026-06-15");
    assert_eq!(item.published_print, "2026-07-01");
    assert_eq!(item.author_links.len(), 1);
    assert_eq!(item.references.len(), 1);

    // Only active Library members can be refreshed.
    storage.delete_library_paper(&paper_id).await.unwrap();
    assert!(
        storage
            .refresh_library_paper_metadata(
                &paper_id,
                LibraryPaperMetadata {
                    title: "Should not apply".to_owned(),
                    ..Default::default()
                },
            )
            .await
            .is_err()
    );
    assert!(
        storage
            .refresh_library_paper_metadata("missing", LibraryPaperMetadata::default())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn purges_trashed_paper_removing_attachments_relations_and_orphan_tags() {
    let (_temp, storage, pool) = temp_storage().await;
    let paper = storage
        .upsert_library_paper(paper_input("10.1000/purge-one", "Purge paper one"))
        .await
        .unwrap();
    let paper_id = paper.paper.id.clone();
    let collection = storage.create_library_collection("Purge").await.unwrap();
    storage
        .add_library_paper_to_collection(&paper_id, &collection.id)
        .await
        .unwrap();
    storage
        .set_library_paper_tags(&paper_id, &["PurgeTag".to_owned()])
        .await
        .unwrap();
    storage
        .add_library_attachment(&LibraryAttachmentInput {
            id: "att-purge".to_owned(),
            paper_id: paper_id.clone(),
            file_name: "att-purge.pdf".to_owned(),
            display_name: "Purge.pdf".to_owned(),
            source_url: String::new(),
            kind: "uploaded".to_owned(),
            size_bytes: 128,
            page_count: Some(1),
        })
        .await
        .unwrap();

    // Active papers cannot be purged directly.
    assert!(storage.purge_library_paper(&paper_id).await.is_err());
    storage.delete_library_paper(&paper_id).await.unwrap();
    let files = storage.purge_library_paper(&paper_id).await.unwrap();
    assert_eq!(files, vec!["att-purge.pdf".to_owned()]);

    assert!(storage.library_trash().await.unwrap().is_empty());
    assert!(
        storage
            .library_attachments_for_paper(&paper_id)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        storage
            .library_collection_ids_for_paper(&paper_id)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(storage.library_tags().await.unwrap().is_empty());
    let page = storage
        .library_page("", None, None, "added", 1, 20)
        .await
        .unwrap();
    assert_eq!(page.total, 0);
    let paper_still_exists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM papers WHERE id = ?")
        .bind(&paper_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(paper_still_exists, 1);
    assert!(storage.purge_library_paper(&paper_id).await.is_err());
    assert!(storage.restore_library_paper(&paper_id).await.is_err());
}
