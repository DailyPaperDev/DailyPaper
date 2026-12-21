use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

use dailypaper_storage::{
    AiProviderPatch, BackupError, LocalPdfUpdate, Storage, create_backup, inspect_backup,
    restore_backup,
};
use tempfile::tempdir;
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

const PDF_BODY: &[u8] = b"%PDF-1.4\nsynthetic pdf fixture\n%%EOF\n";

async fn seeded_source(root: &Path) -> (Storage, PathBuf, PathBuf) {
    let database = root.join("source/radar.db");
    let pdfs = root.join("source/pdfs");
    let storage = Storage::open(&database).await.unwrap();
    storage.complete_onboarding(false).await.unwrap();
    storage
        .set_recommendation_profile(&["genome".to_owned()], "private preference", false)
        .await
        .unwrap();
    storage
        .create_ai_provider(AiProviderPatch {
            name: Some("Test".to_owned()),
            provider_type: Some("openai-compatible".to_owned()),
            base_url: Some("https://example.org/v1".to_owned()),
            model: Some("test-model".to_owned()),
            api_key: Some("fixture-secret".to_owned()),
            is_default: Some(true),
            clear_api_key: None,
        })
        .await
        .unwrap();
    storage.set_pdf_auto_download(true).await.unwrap();
    fs::create_dir_all(pdfs.join("nested")).unwrap();
    fs::write(pdfs.join("paper.pdf"), PDF_BODY).unwrap();
    fs::write(
        pdfs.join("nested/extra.pdf"),
        [PDF_BODY, b"extra\n"].concat(),
    )
    .unwrap();
    storage
        .upsert_local_pdf(LocalPdfUpdate {
            paper_id: "missing-paper".to_owned(),
            file_name: "paper.pdf".to_owned(),
            source_url: "https://example.org/paper.pdf".to_owned(),
            size_bytes: PDF_BODY.len() as i64,
            status: "ready".to_owned(),
            error: None,
        })
        .await
        .ok();
    (storage, database, pdfs)
}

fn rewrite_archive(source: &Path, destination: &Path, corrupt_database: bool) {
    let mut archive = ZipArchive::new(fs::File::open(source).unwrap()).unwrap();
    let mut writer = ZipWriter::new(fs::File::create(destination).unwrap());
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        let name = entry.name().unwrap().into_owned();
        let mut data = Vec::new();
        entry.read_to_end(&mut data).unwrap();
        if corrupt_database && name == "database.sqlite" {
            data.extend_from_slice(b"corruption");
        }
        writer.start_file(name, options).unwrap();
        writer.write_all(&data).unwrap();
    }
    writer.finish().unwrap();
}

#[tokio::test]
async fn creates_validates_and_restores_private_data_and_nested_pdfs() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let (storage, database, pdfs) = seeded_source(root).await;
    let archive = root.join("snapshots/snapshot.zip");

    let created = create_backup(&archive, &database, &pdfs).await.unwrap();
    assert_eq!(created.pdf_files, 2);
    assert_eq!(created.database, database.to_string_lossy());
    assert!(created.contains_secrets);
    assert_eq!(created.bytes, fs::metadata(&archive).unwrap().len());
    assert!(archive.is_file());

    let inspected = inspect_backup(&archive).await.unwrap();
    assert!(inspected.ok);
    assert_eq!(inspected.version, 1);
    assert_eq!(inspected.files, 3);
    assert_eq!(inspected.pdf_files, 2);

    let restored_db = root.join("restored/radar.db");
    let restored_pdfs = root.join("restored/pdfs");
    let restored = restore_backup(&archive, &restored_db, &restored_pdfs, false, false)
        .await
        .unwrap();
    assert!(restored.ok);
    assert!(!restored.dry_run);
    assert_eq!(restored.pdf_files, 2);
    assert_eq!(restored.rollback, None);
    assert_eq!(fs::read(restored_pdfs.join("paper.pdf")).unwrap(), PDF_BODY);
    assert_eq!(
        fs::read(restored_pdfs.join("nested/extra.pdf")).unwrap(),
        [PDF_BODY, b"extra\n"].concat()
    );

    let reopened = Storage::open(&restored_db).await.unwrap();
    let profile = reopened.recommendation_profile().await.unwrap();
    assert_eq!(profile.keywords, vec!["genome".to_owned()]);
    assert_eq!(profile.description, "private preference");
    let providers = reopened.list_ai_providers().await.unwrap();
    assert_eq!(providers.providers.len(), 1);
    assert_eq!(providers.providers[0].name, "Test");
    assert!(providers.configured);
    assert!(reopened.onboarding_meta().await.unwrap().completed);
    assert!(reopened.pdf_auto_download_enabled().await.unwrap());
    reopened.close().await;
    storage.close().await;
}

#[tokio::test]
async fn refuses_existing_target_without_overwrite_and_supports_dry_run_rollback() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let (storage, database, pdfs) = seeded_source(root).await;
    let archive = root.join("snapshot.zip");
    create_backup(&archive, &database, &pdfs).await.unwrap();

    let target_db = root.join("target/radar.db");
    let target_pdfs = root.join("target/pdfs");
    let target_storage = Storage::open(&target_db).await.unwrap();
    target_storage.complete_onboarding(true).await.unwrap();
    fs::create_dir_all(&target_pdfs).unwrap();
    fs::write(target_pdfs.join("old.pdf"), PDF_BODY).unwrap();
    target_storage.close().await;
    drop(target_storage);

    let error = restore_backup(&archive, &target_db, &target_pdfs, false, false)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("目标位置已有数据"));
    let dry_run = restore_backup(&archive, &target_db, &target_pdfs, true, true)
        .await
        .unwrap();
    assert!(dry_run.dry_run);
    assert_eq!(dry_run.pdf_files, 2);
    assert!(target_pdfs.join("old.pdf").is_file());
    assert!(!target_pdfs.join("paper.pdf").exists());

    let restored = restore_backup(&archive, &target_db, &target_pdfs, true, false)
        .await
        .unwrap();
    let rollback = PathBuf::from(restored.rollback.expect("rollback backup path"));
    assert!(rollback.is_file());
    assert!(inspect_backup(&rollback).await.unwrap().ok);
    assert_eq!(fs::read(target_pdfs.join("paper.pdf")).unwrap(), PDF_BODY);
    assert!(!target_pdfs.join("old.pdf").exists());
    let reopened = Storage::open(&target_db).await.unwrap();
    let meta = reopened.onboarding_meta().await.unwrap();
    assert!(meta.completed);
    assert!(!meta.skipped);
    assert_eq!(
        reopened.recommendation_profile().await.unwrap().keywords,
        vec!["genome".to_owned()]
    );
    reopened.close().await;
    storage.close().await;
}

#[tokio::test]
async fn corrupt_or_malformed_archives_fail_without_changing_targets() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let (storage, database, pdfs) = seeded_source(root).await;
    let archive = root.join("snapshot.zip");
    create_backup(&archive, &database, &pdfs).await.unwrap();

    let corrupt = root.join("corrupted.zip");
    rewrite_archive(&archive, &corrupt, true);
    let target_db = root.join("untouched/radar.db");
    let target_pdfs = root.join("untouched/pdfs");
    let error = restore_backup(&corrupt, &target_db, &target_pdfs, false, false)
        .await
        .unwrap_err();
    assert!(matches!(error, BackupError(_)));
    assert!(!target_db.exists());
    assert!(!target_pdfs.exists());

    let malformed = root.join("malformed.zip");
    {
        let mut writer = ZipWriter::new(fs::File::create(&malformed).unwrap());
        writer
            .start_file(
                "manifest.json",
                SimpleFileOptions::default().compression_method(CompressionMethod::Deflated),
            )
            .unwrap();
        writer.write_all(b"[]").unwrap();
        writer.finish().unwrap();
    }
    let error = inspect_backup(&malformed).await.unwrap_err();
    assert!(error.to_string().contains("清单格式无效"));

    let only_pdf_db = root.join("only-pdf/radar.db");
    let only_pdfs = root.join("only-pdf/pdfs");
    fs::create_dir_all(&only_pdfs).unwrap();
    fs::write(only_pdfs.join("old.pdf"), PDF_BODY).unwrap();
    let error = restore_backup(&archive, &only_pdf_db, &only_pdfs, true, false)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("无法生成完整回滚备份"));
    assert!(only_pdfs.join("old.pdf").is_file());
    assert!(!only_pdf_db.exists());
    storage.close().await;
}

#[tokio::test]
async fn backup_does_not_overwrite_existing_archive() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let (storage, database, pdfs) = seeded_source(root).await;
    let archive = root.join("existing.zip");
    fs::write(&archive, b"keep").unwrap();
    let error = create_backup(&archive, &database, &pdfs).await.unwrap_err();
    assert!(error.to_string().contains("备份目标已存在"));
    assert_eq!(fs::read(&archive).unwrap(), b"keep");
    storage.close().await;
}
