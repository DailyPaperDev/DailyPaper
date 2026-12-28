use std::time::Duration;

use dailypaper_ga::{GaError, ServerEvent, wait_for_ack_with_timeout, wait_for_ready_with_timeout};
use tokio::sync::mpsc;

#[tokio::test]
async fn ready_wait_handles_success_failure_invalid_order_and_timeout() {
    let (sender, mut receiver) = mpsc::channel(4);
    sender.send(ServerEvent::Ready).await.unwrap();
    assert!(
        wait_for_ready_with_timeout(&mut receiver, Duration::from_millis(10))
            .await
            .is_ok()
    );

    sender.send(ServerEvent::LoadFailed).await.unwrap();
    assert!(matches!(
        wait_for_ready_with_timeout(&mut receiver, Duration::from_millis(10)).await,
        Err(GaError::LoadFailed)
    ));

    sender
        .send(ServerEvent::Acknowledged("stale".to_owned()))
        .await
        .unwrap();
    assert!(matches!(
        wait_for_ready_with_timeout(&mut receiver, Duration::from_millis(10)).await,
        Err(GaError::InvalidStatus)
    ));

    assert!(matches!(
        wait_for_ready_with_timeout(&mut receiver, Duration::from_millis(1)).await,
        Err(GaError::ReadyTimeout)
    ));

    drop(sender);
    assert!(matches!(
        wait_for_ready_with_timeout(&mut receiver, Duration::from_millis(10)).await,
        Err(GaError::ServerStopped)
    ));
}

#[tokio::test]
async fn ack_wait_ignores_stale_callbacks_and_returns_matching_ack() {
    let (sender, mut receiver) = mpsc::channel(4);
    sender
        .send(ServerEvent::Acknowledged("stale".to_owned()))
        .await
        .unwrap();
    sender.send(ServerEvent::Ready).await.unwrap();
    sender
        .send(ServerEvent::Acknowledged("expected".to_owned()))
        .await
        .unwrap();
    assert!(
        wait_for_ack_with_timeout(&mut receiver, "expected", Duration::from_millis(10))
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn ack_wait_reports_load_failure_timeout_and_closed_channel() {
    let (sender, mut receiver) = mpsc::channel(4);
    sender.send(ServerEvent::LoadFailed).await.unwrap();
    assert!(matches!(
        wait_for_ack_with_timeout(&mut receiver, "expected", Duration::from_millis(10)).await,
        Err(GaError::LoadFailed)
    ));

    let (sender, mut receiver) = mpsc::channel(4);
    assert!(matches!(
        wait_for_ack_with_timeout(&mut receiver, "expected", Duration::from_millis(1)).await,
        Err(GaError::AckTimeout)
    ));
    drop(sender);
    assert!(matches!(
        wait_for_ack_with_timeout(&mut receiver, "expected", Duration::from_millis(10)).await,
        Err(GaError::ServerStopped)
    ));
}
