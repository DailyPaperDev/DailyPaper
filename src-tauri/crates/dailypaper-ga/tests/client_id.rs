mod support;

use dailypaper_ga::{CLIENT_ID_PATH, load_client_id, load_or_create_client_id, validate_client_id};
use serde_json::json;

use support::test_storage;

#[tokio::test]
async fn creates_and_persists_a_stable_client_id() {
    let context = test_storage().await;
    assert_eq!(load_client_id(&context.storage).await.unwrap(), None);

    let first = load_or_create_client_id(&context.storage)
        .await
        .expect("create client id");
    assert!(validate_client_id(&first).is_ok());

    let second = load_or_create_client_id(&context.storage)
        .await
        .expect("reuse client id");
    assert_eq!(first, second);

    let stored = context
        .storage
        .read_private_json(CLIENT_ID_PATH)
        .await
        .unwrap()
        .expect("stored file");
    assert_eq!(stored["version"], 1);
    assert_eq!(stored["clientId"].as_str(), Some(first.as_str()));
}

#[tokio::test]
async fn replaces_invalid_or_future_client_id_files() {
    let context = test_storage().await;
    context
        .storage
        .write_private_json(
            CLIENT_ID_PATH,
            &json!({"version": 1, "clientId": "not-a-client-id"}),
        )
        .await
        .unwrap();
    assert_eq!(load_client_id(&context.storage).await.unwrap(), None);
    let repaired = load_or_create_client_id(&context.storage)
        .await
        .expect("repair client id");
    assert!(validate_client_id(&repaired).is_ok());
    assert_eq!(
        load_client_id(&context.storage).await.unwrap().as_deref(),
        Some(repaired.as_str())
    );

    context
        .storage
        .write_private_json(
            CLIENT_ID_PATH,
            &json!({"version": 2, "clientId": "123456789.1700000000"}),
        )
        .await
        .unwrap();
    assert_eq!(load_client_id(&context.storage).await.unwrap(), None);
    let refreshed = load_or_create_client_id(&context.storage)
        .await
        .expect("replace future version");
    assert_ne!(refreshed, "123456789.1700000000");
}

#[tokio::test]
async fn concurrent_creation_returns_one_identity() {
    let context = test_storage().await;
    let mut handles = Vec::new();
    for _ in 0..8 {
        let storage = context.storage.clone();
        handles.push(tokio::spawn(async move {
            load_or_create_client_id(&storage).await.expect("client id")
        }));
    }
    let mut ids = Vec::new();
    for handle in handles {
        ids.push(handle.await.expect("join"));
    }
    assert!(ids.iter().all(|client_id| client_id == &ids[0]));
}
