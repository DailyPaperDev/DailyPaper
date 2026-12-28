use std::fs;

use dailypaper_paths::{PathConfig, read_path_config};
use dailypaper_storage::{
    CheckedJournalRecord, CollectionBatch, CollectionCandidate, CollectionSourceStatus,
    LocalPdfUpdate, Storage, migrate_data_dir, migrate_data_dir_with_progress,
    validate_data_dir_migration,
};
use serde_json::json;
use tempfile::tempdir;

const PDF_BODY: &[u8] = b"%PDF-1.4\nsynthetic pdf body\n%%EOF\n";

async fn seeded_source() -> (tempfile::TempDir, Storage, std::path::PathBuf) {
    let temp = tempdir().unwrap();
    let source_dir = temp.path().join("source-data");
    let database = source_dir.join("radar.db");
    let storage = Storage::open(&database).await.unwrap();
    storage
        .apply_collection_batch(&CollectionBatch {
            collected_date: "2026-12-20".to_owned(),
            window_start: "2026-12-13".to_owned(),
            window_end: "2026-12-20".to_owned(),
            raw_hits: 1,
            sources: vec![CollectionSourceStatus {
                source: "europepmc".to_owned(),
                raw_hits: 1,
                error: None,
            }],
            checked_journals: vec![CheckedJournalRecord {
                name: "Nature".to_owned(),
                group: "core".to_owned(),
                records: 1,
                new: 1,
            }],
            candidates: vec![CollectionCandidate {
                id: "paper-1".to_owned(),
                title: "Paper one".to_owned(),
                short_title: None,
                doi: "10.1000/paper-1".to_owned(),
                journal: "Nature".to_owned(),
                journal_group: "core".to_owned(),
                published: "2026-12-19".to_owned(),
                abstract_text: "Abstract".to_owned(),
                tags: Vec::new(),
                links: Vec::new(),
                source: "europepmc".to_owned(),
                source_id: "PPR-1".to_owned(),
                source_url: "https://example.org/paper-1".to_owned(),
                authors: Vec::new(),
                issn: "0028-0836".to_owned(),
                extra: json!({}),
            }],
            fetched_at: "2026-12-20T06:00:00Z".to_owned(),
        })
        .await
        .unwrap();
    let pdf_dir = source_dir.join("pdfs");
    fs::create_dir_all(&pdf_dir).unwrap();
    fs::write(pdf_dir.join("first.pdf"), PDF_BODY).unwrap();
    fs::write(pdf_dir.join("second.pdf"), [PDF_BODY, b"second\n"].concat()).unwrap();
    storage
        .upsert_local_pdf(LocalPdfUpdate {
            paper_id: "paper-1".to_owned(),
            file_name: "first.pdf".to_owned(),
            source_url: "https://example.org/paper-1.pdf".to_owned(),
            size_bytes: PDF_BODY.len() as i64,
            status: "ready".to_owned(),
            error: None,
        })
        .await
        .unwrap();
    storage
        .write_private_json(
            "config/collector.json",
            &json!({"schedule": {"times": ["06:00", "18:00"]}}),
        )
        .await
        .unwrap();
    storage
        .write_private_json("collector-journals.json", &json!({"journals": ["Nature"]}))
        .await
        .unwrap();
    storage
        .write_private_json("collector-state.json", &json!({"runs": []}))
        .await
        .unwrap();
    (temp, storage, source_dir)
}

#[tokio::test]
async fn migrates_database_pdfs_and_config_atomically_with_progress() {
    let (temp, storage, source_dir) = seeded_source().await;
    let source_agent_dir = source_dir.join("agent/conversations");
    fs::create_dir_all(&source_agent_dir).unwrap();
    fs::write(
        source_agent_dir.join("conversation-1.jsonl"),
        "{\"type\":\"meta\"}\n",
    )
    .unwrap();
    let source_db = source_dir.join("radar.db");
    let source_pdfs = source_dir.join("pdfs");
    fs::create_dir_all(source_pdfs.join("library")).unwrap();
    fs::write(source_pdfs.join("library/attachment.pdf"), PDF_BODY).unwrap();
    let active_config = temp.path().join("active-paths.json");
    let target = temp.path().join("target-data");

    let mut progress = Vec::new();
    let report = migrate_data_dir_with_progress(
        &source_db,
        &source_pdfs,
        &source_dir,
        &target.to_string_lossy(),
        "{\"default\":true}",
        &active_config,
        &mut |stage, percent, message| {
            progress.push((stage.to_owned(), percent, message.to_owned()))
        },
    )
    .await
    .unwrap();
    assert!(report.ok);
    assert!(report.changed);
    assert!(report.verified);
    assert_eq!(report.data_dir, target.to_string_lossy());
    assert_eq!(report.db_path, target.join("radar.db").to_string_lossy());
    assert_eq!(report.pdf_dir, target.join("pdfs").to_string_lossy());
    assert_eq!(report.db.counts["papers"], 1);
    assert_eq!(report.db.counts["local_pdfs"], 1);
    assert_eq!(report.pdfs.files, 3);
    assert_eq!(report.pdfs.bytes, (PDF_BODY.len() * 3 + 7) as u64);
    assert_eq!(
        report.copied,
        vec![
            "config/collector.json",
            "collector-journals.json",
            "collector-state.json",
            "agent"
        ]
    );
    assert!(target.join("radar.db").is_file());
    assert!(target.join("paths.json").is_file());
    assert!(target.join("config/collector.json").is_file());
    assert!(target.join("collector-journals.json").is_file());
    assert!(target.join("collector-state.json").is_file());
    assert_eq!(
        fs::read(target.join("agent/conversations/conversation-1.jsonl")).unwrap(),
        b"{\"type\":\"meta\"}\n"
    );
    assert_eq!(fs::read(target.join("pdfs/first.pdf")).unwrap(), PDF_BODY);
    assert_eq!(
        fs::read(target.join("pdfs/library/attachment.pdf")).unwrap(),
        PDF_BODY
    );
    assert_eq!(
        read_path_config(&active_config).unwrap(),
        PathConfig::for_paths(&target, &target.join("radar.db"), &target.join("pdfs"),)
    );
    assert!(!target.with_file_name("target-data.migrating").exists());
    assert!(source_db.is_file());
    assert!(source_pdfs.join("first.pdf").is_file());
    let stages: Vec<&str> = progress.iter().map(|item| item.0.as_str()).collect();
    for expected in [
        "prepare", "database", "pdfs", "config", "switch", "finalize",
    ] {
        assert!(stages.contains(&expected), "missing stage {expected}");
    }
    let percents: Vec<u8> = progress.iter().map(|item| item.1).collect();
    assert!(percents.windows(2).all(|pair| pair[0] <= pair[1]));
    assert_eq!(percents.last().copied(), Some(99));

    let target_storage = Storage::open_with_data_dir(target.join("radar.db"), &target)
        .await
        .unwrap();
    let paper = target_storage.paper_pdf_info("paper-1").await.unwrap();
    assert_eq!(paper.title, "Paper one");
    assert!(storage.has_user_data().await.unwrap());
}

#[tokio::test]
async fn validates_targets_and_preserves_source_on_failures() {
    let (temp, _storage, source_dir) = seeded_source().await;
    let source_db = source_dir.join("radar.db");
    let source_pdfs = source_dir.join("pdfs");
    let target = temp.path().join("target");

    for (value, expected) in [
        ("", "请输入新的数据目录"),
        ("relative/data", "请填写绝对路径"),
        (
            source_dir.to_string_lossy().as_ref(),
            "新数据目录与当前数据目录相同",
        ),
    ] {
        let error =
            validate_data_dir_migration(&source_db, &source_pdfs, &source_dir, value).unwrap_err();
        assert_eq!(error.to_string(), expected);
    }
    let nested = source_dir.join("nested");
    for target in [nested.clone(), nested.join("missing-child")] {
        let error = validate_data_dir_migration(
            &source_db,
            &source_pdfs,
            &source_dir,
            &target.to_string_lossy(),
        )
        .unwrap_err();
        assert!(error.to_string().contains("不能位于当前数据目录内"));
        assert!(!nested.exists());
    }

    let occupied = temp.path().join("occupied");
    fs::create_dir_all(&occupied).unwrap();
    fs::write(occupied.join("keep.txt"), "keep").unwrap();
    let error = validate_data_dir_migration(
        &source_db,
        &source_pdfs,
        &source_dir,
        &occupied.to_string_lossy(),
    )
    .unwrap_err();
    assert_eq!(error.to_string(), "目标目录不是空目录，请选择空文件夹");
    assert_eq!(
        fs::read_to_string(occupied.join("keep.txt")).unwrap(),
        "keep"
    );

    let staging = temp.path().join("target.migrating");
    fs::create_dir_all(&staging).unwrap();
    let error = migrate_data_dir(
        &source_db,
        &source_pdfs,
        &source_dir,
        &target.to_string_lossy(),
        "{}",
        &temp.path().join("active.json"),
    )
    .await
    .unwrap_err();
    assert!(error.to_string().contains("迁移暂存目录"));
    fs::remove_dir_all(&staging).unwrap();

    fs::write(source_pdfs.join("notes.txt"), "not a pdf").unwrap();
    let error = migrate_data_dir(
        &source_db,
        &source_pdfs,
        &source_dir,
        &target.to_string_lossy(),
        "{}",
        &temp.path().join("active.json"),
    )
    .await
    .unwrap_err();
    assert_eq!(error.to_string(), "源目录中存在非 PDF 文件：notes.txt");
    assert!(!target.exists());
    assert!(!staging.exists());
    fs::remove_file(source_pdfs.join("notes.txt")).unwrap();
    fs::remove_file(source_pdfs.join("second.pdf")).unwrap();
    fs::remove_file(source_pdfs.join("first.pdf")).unwrap();
    fs::remove_dir(&source_pdfs).unwrap();
    fs::remove_file(source_dir.join("config/collector.json")).unwrap();

    let empty_target = temp.path().join("empty-target");
    fs::create_dir_all(&empty_target).unwrap();
    let report = migrate_data_dir(
        &source_db,
        &source_pdfs,
        &source_dir,
        &empty_target.to_string_lossy(),
        "{\"default\":true}",
        &temp.path().join("active.json"),
    )
    .await
    .unwrap();
    assert_eq!(report.pdfs.files, 0);
    assert_eq!(
        fs::read_to_string(empty_target.join("config/collector.json")).unwrap(),
        "{\"default\":true}"
    );

    let missing = temp.path().join("missing.db");
    let error = validate_data_dir_migration(
        &missing,
        &source_pdfs,
        &source_dir,
        &temp.path().join("another").to_string_lossy(),
    )
    .unwrap_err();
    assert!(error.to_string().contains("当前数据库不存在"));
}
