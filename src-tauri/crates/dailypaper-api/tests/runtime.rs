use dailypaper_api::save_agent_artifact;
use tempfile::tempdir;

const MAX_AGENT_ARTIFACT_BYTES: usize = 2 * 1024 * 1024;

#[tokio::test]
async fn writes_artifact_to_the_selected_absolute_path() {
    let temp = tempdir().unwrap();
    let target = temp.path().join("Square diagram.svg");
    let content = "<svg xmlns=\"http://www.w3.org/2000/svg\"><title>图示</title></svg>";

    let response = save_agent_artifact(target.to_string_lossy().into_owned(), content.to_owned())
        .await
        .unwrap();

    assert!(response.ok);
    assert_eq!(tokio::fs::read_to_string(&target).await.unwrap(), content);
}

#[tokio::test]
async fn overwrites_existing_files_with_the_selected_content() {
    let temp = tempdir().unwrap();
    let target = temp.path().join("preview.html");
    tokio::fs::write(&target, "old").await.unwrap();

    save_agent_artifact(
        target.to_string_lossy().into_owned(),
        "<p>new</p>".to_owned(),
    )
    .await
    .unwrap();

    assert_eq!(
        tokio::fs::read_to_string(&target).await.unwrap(),
        "<p>new</p>"
    );
}

#[tokio::test]
async fn rejects_invalid_paths_and_missing_parent_directories() {
    let temp = tempdir().unwrap();
    let valid = temp.path().join("artifact.html");

    for path in ["", "   ", "relative/artifact.html"] {
        let error = save_agent_artifact(path.to_owned(), "content".to_owned())
            .await
            .unwrap_err();
        assert!(!error.is_empty());
    }

    let missing_parent = temp.path().join("missing").join("artifact.html");
    let error = save_agent_artifact(
        missing_parent.to_string_lossy().into_owned(),
        "content".to_owned(),
    )
    .await
    .unwrap_err();
    assert_eq!(error, "目标文件夹不存在");

    let parent_file = temp.path().join("not-a-directory");
    tokio::fs::write(&parent_file, "file").await.unwrap();
    let child = parent_file.join("artifact.html");
    let error = save_agent_artifact(child.to_string_lossy().into_owned(), "content".to_owned())
        .await
        .unwrap_err();
    assert_eq!(error, "目标路径不是文件夹");

    let error = save_agent_artifact(
        format!("{}\0artifact.html", valid.to_string_lossy()),
        "content".to_owned(),
    )
    .await
    .unwrap_err();
    assert_eq!(error, "保存内容包含非法字符");
}

#[tokio::test]
async fn rejects_directories_nul_content_and_oversized_payloads() {
    let temp = tempdir().unwrap();
    let directory = temp.path().join("folder");
    tokio::fs::create_dir(&directory).await.unwrap();

    let error = save_agent_artifact(
        directory.to_string_lossy().into_owned(),
        "content".to_owned(),
    )
    .await
    .unwrap_err();
    assert_eq!(error, "保存路径不能是文件夹");

    let target = temp.path().join("artifact.html");
    let error = save_agent_artifact(
        target.to_string_lossy().into_owned(),
        "bad\0content".to_owned(),
    )
    .await
    .unwrap_err();
    assert_eq!(error, "保存内容包含非法字符");

    let oversized = "a".repeat(MAX_AGENT_ARTIFACT_BYTES + 1);
    let error = save_agent_artifact(target.to_string_lossy().into_owned(), oversized)
        .await
        .unwrap_err();
    assert_eq!(error, "文件内容过大，无法保存");
    assert!(!target.exists());
}
