use std::time::{Duration, Instant};

use dailypaper_ga::{
    GaError, GaRateLimiter, ServerEvent, wait_for_ack_with_timeout, wait_for_ready_with_timeout,
};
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

#[test]
fn rate_limiter_caps_burst_and_refills_over_time() {
    let started_at = Instant::now();
    let mut limiter = GaRateLimiter::new_at(3, Duration::from_secs(1), started_at);

    assert_eq!(limiter.try_acquire_at(started_at, 5), 3);
    assert_eq!(limiter.try_acquire_at(started_at, 1), 0);
    assert_eq!(
        limiter.try_acquire_at(started_at + Duration::from_millis(999), 1),
        0
    );
    assert_eq!(
        limiter.try_acquire_at(started_at + Duration::from_secs(1), 2),
        1
    );
    assert_eq!(
        limiter.try_acquire_at(started_at + Duration::from_secs(2), 5),
        1
    );
    assert_eq!(
        limiter.try_acquire_at(started_at + Duration::from_secs(10), 5),
        3
    );
    assert_eq!(
        limiter.try_acquire_at(started_at + Duration::from_secs(10), 1),
        0
    );
}
