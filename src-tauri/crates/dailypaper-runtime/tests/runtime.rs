use tempfile::tempdir;

use dailypaper_paths::ResolvedPaths;
use dailypaper_runtime::RuntimeService;

#[test]
fn initializes_app_data_and_exposes_a_stable_runtime_info() {
    let temp = tempdir().expect("temporary directory should be available");
    let data_dir = temp.path().join("data");
    let log_dir = temp.path().join("logs");

    let paths = ResolvedPaths {
        data_dir: data_dir.clone(),
        database_path: data_dir.join("radar.db"),
        pdf_dir: data_dir.join("pdfs"),
        config_path: data_dir.join("paths.json"),
    };
    let runtime = RuntimeService::initialize("test-version", paths, &log_dir)
        .expect("runtime initialization should succeed");

    assert_eq!(runtime.info().version, "test-version");
    assert_eq!(runtime.info().data_dir, data_dir.to_string_lossy());
    assert_eq!(
        runtime.info().database_path,
        data_dir.join("radar.db").to_string_lossy()
    );
    assert_eq!(
        runtime.info().pdf_dir,
        data_dir.join("pdfs").to_string_lossy()
    );
    assert_eq!(
        runtime.info().config_path,
        data_dir.join("paths.json").to_string_lossy()
    );
    assert!(data_dir.is_dir());
    assert!(log_dir.is_dir());

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        assert_eq!(
            std::fs::metadata(&data_dir)
                .expect("data directory should exist")
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
        assert_eq!(
            std::fs::metadata(&log_dir)
                .expect("log directory should exist")
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
    }
}
