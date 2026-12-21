use dailypaper_storage::Storage;
use tempfile::tempdir;

#[tokio::test]
async fn persists_onboarding_meta_and_detects_user_data() {
    let temp = tempdir().unwrap();
    let database = temp.path().join("radar.db");
    let storage = Storage::open(&database).await.unwrap();
    let initial = storage.onboarding_meta().await.unwrap();
    assert!(!initial.completed);
    assert!(!initial.skipped);
    assert_eq!(initial.completed_at, None);
    assert!(!storage.has_user_data().await.unwrap());

    let completed = storage.complete_onboarding(false).await.unwrap();
    assert!(completed.completed);
    assert!(!completed.skipped);
    assert!(completed.completed_at.is_some());
    assert_eq!(
        storage
            .meta_value("onboardingCompleted")
            .await
            .unwrap()
            .as_deref(),
        Some("1")
    );
    assert_eq!(
        storage
            .meta_value("onboardingSkipped")
            .await
            .unwrap()
            .as_deref(),
        Some("0")
    );

    let skipped = storage.complete_onboarding(true).await.unwrap();
    assert!(skipped.completed);
    assert!(skipped.skipped);
    assert!(skipped.completed_at.is_some());
    storage.close().await;
    drop(storage);

    let reopened = Storage::open(&database).await.unwrap();
    let persisted = reopened.onboarding_meta().await.unwrap();
    assert!(persisted.completed);
    assert!(persisted.skipped);
    assert!(persisted.completed_at.is_some());

    reopened
        .set_recommendation_profile(&["genome".to_owned()], "desc", false)
        .await
        .unwrap();
    assert!(reopened.has_user_data().await.unwrap());
}
