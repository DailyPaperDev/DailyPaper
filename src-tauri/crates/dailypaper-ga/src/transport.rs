use std::time::Duration;

use tokio::sync::mpsc;

use crate::{GaError, ServerEvent};

pub const TAG_READY_TIMEOUT: Duration = Duration::from_secs(8);
pub const EVENT_ACK_TIMEOUT: Duration = Duration::from_secs(7);
pub const REQUEST_DRAIN_DELAY: Duration = Duration::from_millis(500);

pub async fn wait_for_ready(events: &mut mpsc::Receiver<ServerEvent>) -> Result<(), GaError> {
    wait_for_ready_with_timeout(events, TAG_READY_TIMEOUT).await
}

pub async fn wait_for_ready_with_timeout(
    events: &mut mpsc::Receiver<ServerEvent>,
    timeout: Duration,
) -> Result<(), GaError> {
    let event = tokio::time::timeout(timeout, events.recv())
        .await
        .map_err(|_| GaError::ReadyTimeout)?
        .ok_or(GaError::ServerStopped)?;
    match event {
        ServerEvent::Ready => Ok(()),
        ServerEvent::LoadFailed => Err(GaError::LoadFailed),
        ServerEvent::Acknowledged(_) => Err(GaError::InvalidStatus),
    }
}

pub async fn wait_for_ack(
    events: &mut mpsc::Receiver<ServerEvent>,
    request_id: &str,
) -> Result<(), GaError> {
    wait_for_ack_with_timeout(events, request_id, EVENT_ACK_TIMEOUT).await
}

pub async fn wait_for_ack_with_timeout(
    events: &mut mpsc::Receiver<ServerEvent>,
    request_id: &str,
    timeout: Duration,
) -> Result<(), GaError> {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        let event = tokio::time::timeout_at(deadline, events.recv())
            .await
            .map_err(|_| GaError::AckTimeout)?
            .ok_or(GaError::ServerStopped)?;
        match event {
            ServerEvent::Acknowledged(id) if id == request_id => return Ok(()),
            ServerEvent::LoadFailed => return Err(GaError::LoadFailed),
            ServerEvent::Ready | ServerEvent::Acknowledged(_) => {}
        }
    }
}
