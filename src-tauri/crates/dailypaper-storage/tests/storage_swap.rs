mod support;

use dailypaper_storage::{Storage, StorageError};
use tempfile::tempdir;

#[tokio::test]
async fn swaps_database_and_data_directory_for_existing_handles() {
    let temp = tempdir().unwrap();
    let first_db = temp.path().join("first/radar.db");
    let first_data = temp.path().join("first");
    let storage = Storage::open_with_data_dir(&first_db, &first_data)
        .await
        .unwrap();
    let clone = storage.clone();
    storage.set_pdf_auto_download(false).await.unwrap();
    storage
        .write_private_json("state.json", &serde_json::json!({"first": true}))
        .await
        .unwrap();

    let second_db = temp.path().join("second/radar.db");
    let second_data = temp.path().join("second-data");
    let seeded = Storage::open_with_data_dir(&second_db, &second_data)
        .await
        .unwrap();
    seeded.set_pdf_auto_download(true).await.unwrap();
    drop(seeded);

    storage.swap_to(&second_db, &second_data).await.unwrap();
    assert_eq!(storage.data_dir(), second_data);
    assert_eq!(clone.data_dir(), second_data);
    assert!(storage.pdf_auto_download_enabled().await.unwrap());
    assert!(clone.pdf_auto_download_enabled().await.unwrap());
    assert_eq!(storage.read_private_json("state.json").await.unwrap(), None);
    storage
        .write_private_json("state.json", &serde_json::json!({"second": true}))
        .await
        .unwrap();
    assert_eq!(
        clone.read_private_json("state.json").await.unwrap(),
        Some(serde_json::json!({"second": true}))
    );
    assert!(
        !std::fs::read_to_string(second_data.join("state.json"))
            .unwrap()
            .is_empty()
    );
    assert!(
        !std::fs::read_to_string(first_data.join("state.json"))
            .unwrap()
            .is_empty()
    );

    let reopened_first = Storage::open_with_data_dir(&first_db, &first_data)
        .await
        .unwrap();
    assert!(!reopened_first.pdf_auto_download_enabled().await.unwrap());

    let broken = temp.path().join("broken/radar.db");
    std::fs::create_dir_all(broken.parent().unwrap()).unwrap();
    std::fs::write(&broken, b"not a sqlite database").unwrap();
    let error = storage
        .swap_to(&broken, temp.path().join("broken-data"))
        .await
        .unwrap_err();
    assert!(matches!(error, StorageError::Database(_)));
    assert_eq!(storage.data_dir(), second_data);
    assert!(storage.pdf_auto_download_enabled().await.unwrap());
    let _ = support::sqlite_pool(&second_db).await;
}
