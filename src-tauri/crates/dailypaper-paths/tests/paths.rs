use std::{
    fs,
    path::{Path, PathBuf},
};

use tempfile::tempdir;

use dailypaper_paths::{DataDirectoryStore, PathError, PathInputs};

fn inputs(root: &std::path::Path) -> PathInputs {
    PathInputs {
        default_data_dir: root.join("default-data"),
        default_config_dir: root.join("legacy-runtime"),
        current_dir: root.to_path_buf(),
        home_dir: Some(root.join("home")),
        env_data_dir: None,
        env_db_path: None,
        env_pdf_dir: None,
        env_paths_config: None,
        persisted_data_dir: None,
        explicit_data_dir: None,
        explicit_db_path: None,
    }
}

#[test]
fn resolves_legacy_paths_file_and_environment_precedence() {
    let temp = tempdir().expect("temporary directory should be available");
    let root = temp.path();
    fs::create_dir_all(root.join("legacy-runtime")).expect("config directory should exist");
    fs::write(
        root.join("legacy-runtime/paths.json"),
        r#"{"dataDir":"./configured-data","dbPath":"./configured.db","pdfDir":"./configured-pdfs"}"#,
    )
    .expect("paths config should be written");
    let mut inputs = inputs(root);

    let configured = inputs.resolve().expect("config paths should resolve");
    assert_eq!(configured.data_dir, root.join("configured-data"));
    assert_eq!(configured.database_path, root.join("configured.db"));
    assert_eq!(configured.pdf_dir, root.join("configured-pdfs"));

    inputs.env_data_dir = Some("./environment-data".to_owned());
    inputs.env_db_path = Some("./environment.db".to_owned());
    let from_environment = inputs.resolve().expect("environment paths should resolve");
    assert_eq!(from_environment.data_dir, root.join("environment-data"));
    assert_eq!(from_environment.database_path, root.join("environment.db"));
    assert_eq!(
        from_environment.pdf_dir,
        root.join("environment-data/pdfs"),
        "the paths file follows DAILYPAPER_DATA_DIR unless explicitly overridden"
    );

    inputs.env_paths_config = Some(
        root.join("legacy-runtime/paths.json")
            .to_string_lossy()
            .into_owned(),
    );
    let configured_resource = inputs.resolve().expect("explicit paths config should load");
    assert_eq!(configured_resource.pdf_dir, root.join("configured-pdfs"));

    inputs.explicit_data_dir = Some("./explicit-data".to_owned());
    inputs.explicit_db_path = Some("./explicit.db".to_owned());
    let explicit = inputs.resolve().expect("explicit paths should resolve");
    assert_eq!(explicit.data_dir, root.join("explicit-data"));
    assert_eq!(explicit.database_path, root.join("explicit.db"));
}

#[test]
fn ignores_empty_values_in_legacy_config() {
    let temp = tempdir().expect("temporary directory should be available");
    let root = temp.path();
    fs::create_dir_all(root.join("legacy-runtime")).expect("config directory should exist");
    fs::write(
        root.join("legacy-runtime/paths.json"),
        r#"{"dataDir":"","dbPath":"","pdfDir":""}"#,
    )
    .expect("paths config should be written");

    let resolved = inputs(root)
        .resolve()
        .expect("empty config values should fall back to defaults");

    assert_eq!(resolved.data_dir, root.join("default-data"));
    assert_eq!(resolved.database_path, root.join("default-data/radar.db"));
    assert_eq!(resolved.pdf_dir, root.join("default-data/pdfs"));
}

#[test]
fn resolves_tilde_and_default_paths_to_absolute_paths() {
    let temp = tempdir().expect("temporary directory should be available");
    let root = temp.path();
    let mut inputs = inputs(root);

    let default = inputs.resolve().expect("default paths should resolve");
    assert_eq!(default.data_dir, root.join("default-data"));
    assert_eq!(default.database_path, root.join("default-data/radar.db"));
    assert_eq!(default.pdf_dir, root.join("default-data/pdfs"));

    inputs.env_data_dir = Some("~/papers".to_owned());
    let home = inputs.resolve().expect("tilde paths should resolve");
    assert_eq!(home.data_dir, root.join("home/papers"));
}

#[test]
fn rejects_invalid_path_config_without_silently_using_defaults() {
    let temp = tempdir().expect("temporary directory should be available");
    let root = temp.path();
    let config = root.join("broken.json");
    fs::write(&config, r#"{"dataDir": 42}"#).expect("invalid config should be written");
    let mut inputs = inputs(root);
    inputs.env_paths_config = Some(config.to_string_lossy().into_owned());

    assert!(matches!(inputs.resolve(), Err(PathError::InvalidConfig(_))));

    fs::write(&config, r#"{"dataDir":"   "}"#).expect("blank path should be written");
    assert!(matches!(inputs.resolve(), Err(PathError::InvalidValue)));
}

#[test]
fn expands_a_missing_home_as_an_explicit_error() {
    let temp = tempdir().expect("temporary directory should be available");
    let mut inputs = inputs(temp.path());
    inputs.home_dir = None;
    inputs.env_data_dir = Some("~/papers".to_owned());

    assert!(matches!(inputs.resolve(), Err(PathError::HomeUnavailable)));
}

#[test]
fn persisted_data_directory_takes_precedence_over_legacy_config() {
    let temp = tempdir().expect("temporary directory should be available");
    let root = temp.path();
    fs::create_dir_all(root.join("legacy-runtime")).expect("config directory should exist");
    fs::write(
        root.join("legacy-runtime/paths.json"),
        r#"{"dataDir":"./legacy-data"}"#,
    )
    .expect("paths config should be written");
    let mut inputs = inputs(root);
    inputs.persisted_data_dir = Some("./remembered-data".to_owned());

    let resolved = inputs.resolve().expect("persisted path should resolve");

    assert_eq!(resolved.data_dir, root.join("remembered-data"));
}

#[test]
fn app_data_directory_store_round_trips_and_replaces_the_pointer() {
    let temp = tempdir().expect("temporary directory should be available");
    let store = DataDirectoryStore::new(temp.path().join("app-data"));
    let first = temp.path().join("first-data");
    let second = temp.path().join("second-data");

    assert_eq!(store.load().expect("missing pointer should be okay"), None);
    store.save(&first).expect("first pointer should save");
    assert_eq!(
        store.load().expect("first pointer should load"),
        Some(first.to_string_lossy().into_owned())
    );
    store.save(&second).expect("updated pointer should save");
    assert_eq!(
        store.load().expect("updated pointer should load"),
        Some(second.to_string_lossy().into_owned())
    );
    assert!(store.file_path().is_file());

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        assert_eq!(
            fs::metadata(store.file_path())
                .expect("pointer file should exist")
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
        assert_eq!(
            fs::metadata(store.file_path().parent().expect("parent should exist"))
                .expect("app data directory should exist")
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
    }
}

#[test]
fn first_launch_default_is_persisted_and_reused_on_next_resolution() {
    let temp = tempdir().expect("temporary directory should be available");
    let root = temp.path();
    let store = DataDirectoryStore::new(root.join("app-data"));
    let initial_inputs = inputs(root);

    assert_eq!(store.load().expect("pointer should be absent"), None);
    let first = initial_inputs
        .resolve()
        .expect("first-run paths should resolve");
    store
        .save(&first.data_dir)
        .expect("first-run path should persist");

    let mut next_inputs = inputs(root);
    next_inputs.persisted_data_dir = store.load().expect("pointer should load");
    let next = next_inputs
        .resolve()
        .expect("persisted paths should resolve");

    assert_eq!(next.data_dir, first.data_dir);
}

#[test]
fn restores_canonical_directory_after_onboarding_switch() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let store = DataDirectoryStore::new(root.join("app-data"));
    let mut inputs = inputs(root);
    let runtime = dailypaper_paths::RuntimePaths::from_inputs(&inputs).unwrap();
    let picked = root.join("custom data");
    fs::create_dir(&picked).unwrap();
    let target = fs::canonicalize(picked).unwrap();
    let db = target.join("radar.db");
    let pdfs = target.join("pdfs");
    let config = dailypaper_paths::PathConfig::for_paths(&target, &db, &pdfs);
    dailypaper_paths::write_path_config(runtime.config_path(), &config).unwrap();
    store.save(&target).unwrap();
    runtime.update(target.clone(), db, pdfs);
    assert_eq!(
        runtime.describe().unwrap().data_dir,
        target.to_string_lossy()
    );

    inputs.persisted_data_dir = store.load().unwrap();
    let restarted = dailypaper_paths::RuntimePaths::from_inputs(&inputs).unwrap();
    assert_eq!(restarted.current(), runtime.current());
}

#[test]
fn rejects_corrupt_or_relative_app_data_location_records() {
    let temp = tempdir().expect("temporary directory should be available");
    let app_data = temp.path().join("app-data");
    fs::create_dir_all(&app_data).expect("app data directory should exist");
    let store = DataDirectoryStore::new(&app_data);
    fs::write(store.file_path(), r#"{"version":99,"dataDir":"./old"}"#)
        .expect("unsupported pointer should be written");
    assert!(matches!(
        store.load(),
        Err(PathError::UnsupportedLocationVersion)
    ));
    fs::write(store.file_path(), r#"{"version":1,"dataDir":"./relative"}"#)
        .expect("relative pointer should be written");
    assert!(matches!(store.load(), Err(PathError::InvalidValue)));

    assert!(matches!(
        store.save(Path::new("relative")),
        Err(PathError::InvalidValue)
    ));
}

#[test]
fn explicit_paths_can_override_all_configured_locations() {
    let temp = tempdir().expect("temporary directory should be available");
    let root = temp.path();
    let mut inputs = inputs(root);
    inputs.explicit_data_dir = Some(root.join("chosen").to_string_lossy().into_owned());
    inputs.env_db_path = Some(root.join("environment.db").to_string_lossy().into_owned());

    let result = inputs.resolve().expect("paths should resolve");
    assert_eq!(result.data_dir, PathBuf::from(root).join("chosen"));
    assert_eq!(result.database_path, root.join("environment.db"));
    assert_eq!(
        result.pdf_dir,
        root.join("chosen/pdfs"),
        "PDF directory follows the selected data directory unless explicitly configured"
    );
}

#[test]
fn describes_runtime_sources_and_updates_after_explicit_switch() {
    let temp = tempdir().expect("temporary directory should be available");
    let root = temp.path();
    let mut inputs = inputs(root);
    inputs.env_db_path = Some("./environment.db".to_owned());
    let runtime = dailypaper_paths::RuntimePaths::from_inputs(&inputs).unwrap();
    let description = runtime.describe().unwrap();
    assert_eq!(description.data_source, "default");
    assert_eq!(description.db_source, "environment");
    assert_eq!(description.pdf_source, "default");
    assert_eq!(
        description.config_path,
        root.join("legacy-runtime")
            .join("paths.json")
            .to_string_lossy()
    );
    assert!(!description.config_exists);

    let config_path = root.join("active/paths.json");
    let data_dir = root.join("new-data");
    let db_path = data_dir.join("radar.db");
    let pdf_dir = data_dir.join("pdfs");
    dailypaper_paths::write_path_config(
        &config_path,
        &dailypaper_paths::PathConfig::for_paths(&data_dir, &db_path, &pdf_dir),
    )
    .unwrap();
    let written = dailypaper_paths::read_path_config(&config_path).unwrap();
    assert_eq!(
        written.data_dir.as_deref(),
        Some(data_dir.to_string_lossy().as_ref())
    );
    assert_eq!(
        written.db_path.as_deref(),
        Some(db_path.to_string_lossy().as_ref())
    );
    assert_eq!(
        written.pdf_dir.as_deref(),
        Some(pdf_dir.to_string_lossy().as_ref())
    );

    let runtime = dailypaper_paths::RuntimePaths::from_inputs(&PathInputs {
        env_paths_config: Some(config_path.to_string_lossy().into_owned()),
        ..inputs
    })
    .unwrap();
    let stored = runtime.describe().unwrap();
    assert_eq!(stored.db_source, "environment");
    assert_eq!(stored.pdf_source, "config");
    assert!(stored.config_exists);

    runtime.update(data_dir.clone(), db_path.clone(), pdf_dir.clone());
    let updated = runtime.describe().unwrap();
    assert_eq!(updated.data_dir, data_dir.to_string_lossy());
    assert_eq!(updated.db_path, db_path.to_string_lossy());
    assert_eq!(updated.pdf_dir, pdf_dir.to_string_lossy());
}
