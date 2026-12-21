use serde_json::json;
use tempfile::tempdir;

use dailypaper_storage::{Storage, StorageError};

async fn new_storage() -> (tempfile::TempDir, Storage) {
    let temp = tempdir().unwrap();
    let storage = Storage::open(temp.path().join("radar.db")).await.unwrap();
    (temp, storage)
}

#[tokio::test]
async fn writes_and_reads_private_json_and_text_atomically() {
    let (temp, storage) = new_storage().await;
    assert_eq!(storage.data_dir(), temp.path());
    assert_eq!(
        storage.private_file_path("config/collector.json").unwrap(),
        temp.path().join("config/collector.json")
    );

    assert_eq!(
        storage
            .read_private_json("config/collector.json")
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        storage
            .read_private_text("collector-state.json")
            .await
            .unwrap(),
        None
    );

    let config = json!({"keywords": ["基因组"], "schedule": {"enabled": true}});
    storage
        .write_private_json("config/collector.json", &config)
        .await
        .unwrap();
    assert_eq!(
        storage
            .read_private_json("config/collector.json")
            .await
            .unwrap(),
        Some(config.clone())
    );
    let text = storage
        .read_private_text("config/collector.json")
        .await
        .unwrap()
        .unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(parsed, config);
    assert!(text.ends_with('\n'));

    storage
        .write_private_json("config/collector.json", &json!({"keywords": ["updated"]}))
        .await
        .unwrap();
    assert_eq!(
        storage
            .read_private_json("config/collector.json")
            .await
            .unwrap(),
        Some(json!({"keywords": ["updated"]}))
    );

    storage
        .write_private_text("collector/latest.json", "{\"raw\":true}")
        .await
        .unwrap();
    assert_eq!(
        storage
            .read_private_text("collector/latest.json")
            .await
            .unwrap(),
        Some("{\"raw\":true}".to_owned())
    );

    let config_dir = temp.path().join("config");
    let entries = std::fs::read_dir(&config_dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect::<Vec<_>>();
    assert_eq!(entries, vec![std::ffi::OsString::from("collector.json")]);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        assert_eq!(
            std::fs::metadata(config_dir.join("collector.json"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
        assert_eq!(
            std::fs::metadata(&config_dir).unwrap().permissions().mode() & 0o777,
            0o700
        );
    }
}

#[tokio::test]
async fn rejects_unsafe_relative_paths_and_preserves_read_errors() {
    let (_temp, storage) = new_storage().await;
    let invalid_paths = [
        "",
        "/tmp/absolute.json",
        "../outside.json",
        "config/../../outside.json",
        ".",
        "config\\collector.json",
        "a\0b.json",
    ];
    for path in invalid_paths {
        assert!(
            matches!(
                storage.private_file_path(path),
                Err(StorageError::InvalidPath)
            ),
            "expected invalid path for {path:?}"
        );
        assert!(matches!(
            storage.write_private_text(path, "x").await,
            Err(StorageError::InvalidPath)
        ));
        assert!(matches!(
            storage.read_private_json(path).await,
            Err(StorageError::InvalidPath)
        ));
    }
    let too_long = "a".repeat(300);
    assert!(matches!(
        storage.private_file_path(&too_long),
        Err(StorageError::InvalidPath)
    ));

    storage
        .write_private_text("broken.json", "{not json")
        .await
        .unwrap();
    assert!(matches!(
        storage.read_private_json("broken.json").await,
        Err(StorageError::InvalidStoredData(_))
    ));
    assert_eq!(
        storage.read_private_text("broken.json").await.unwrap(),
        Some("{not json".to_owned())
    );
    storage
        .write_private_json("broken.json", &json!({"recovered": true}))
        .await
        .unwrap();
    assert_eq!(
        storage.read_private_json("broken.json").await.unwrap(),
        Some(json!({"recovered": true}))
    );
}

#[cfg(unix)]
#[tokio::test]
async fn refuses_symlinked_private_files() {
    let temp = tempdir().unwrap();
    let storage = Storage::open(temp.path().join("db/radar.db"))
        .await
        .unwrap();
    let outside = temp.path().join("outside.json");
    std::fs::write(&outside, "{\"secret\":true}").unwrap();
    std::os::unix::fs::symlink(&outside, storage.data_dir().join("linked.json")).unwrap();

    assert!(matches!(
        storage.read_private_text("linked.json").await,
        Err(StorageError::InvalidPath)
    ));
    storage
        .write_private_json("linked.json", &json!({"safe": true}))
        .await
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(&outside).unwrap(),
        "{\"secret\":true}"
    );
    assert_eq!(
        storage.read_private_json("linked.json").await.unwrap(),
        Some(json!({"safe": true}))
    );
}

#[tokio::test]
async fn explicit_data_dir_owns_private_files_separately_from_the_database() {
    let temp = tempdir().unwrap();
    let database = temp.path().join("db/radar.db");
    let data_dir = temp.path().join("custom-data");
    let storage = Storage::open_with_data_dir(&database, &data_dir)
        .await
        .unwrap();
    assert_eq!(storage.data_dir(), data_dir);
    assert!(data_dir.is_dir());

    storage
        .write_private_json("collector-state.json", &json!({"version": 1}))
        .await
        .unwrap();
    assert!(data_dir.join("collector-state.json").is_file());
    assert!(!temp.path().join("db/collector-state.json").exists());

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&data_dir).unwrap().permissions().mode() & 0o777,
            0o700
        );
    }
}
