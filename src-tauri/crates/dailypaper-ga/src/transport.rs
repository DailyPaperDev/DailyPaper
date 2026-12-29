use std::time::{Duration, Instant};

use tokio::sync::mpsc;

use crate::{GaError, ServerEvent};

pub const TAG_READY_TIMEOUT: Duration = Duration::from_secs(8);
pub const EVENT_ACK_TIMEOUT: Duration = Duration::from_secs(7);
pub const REQUEST_DRAIN_DELAY: Duration = Duration::from_millis(500);

#[derive(Clone, Debug)]
pub struct GaRateLimiter {
    capacity: usize,
    refill_interval: Duration,
    available: usize,
    last_refill: Instant,
}

impl GaRateLimiter {
    pub fn new(capacity: usize, refill_interval: Duration) -> Self {
        Self::new_at(capacity, refill_interval, Instant::now())
    }

    pub fn new_at(capacity: usize, refill_interval: Duration, now: Instant) -> Self {
        Self {
            capacity,
            refill_interval,
            available: capacity,
            last_refill: now,
        }
    }

    pub fn try_acquire(&mut self, requested: usize) -> usize {
        self.try_acquire_at(Instant::now(), requested)
    }

    pub fn try_acquire_at(&mut self, now: Instant, requested: usize) -> usize {
        self.refill_at(now);
        let granted = requested.min(self.available);
        self.available -= granted;
        granted
    }

    fn refill_at(&mut self, now: Instant) {
        if self.capacity == 0 {
            return;
        }
        if self.available >= self.capacity {
            self.last_refill = now;
            return;
        }
        if self.refill_interval.is_zero() {
            self.available = self.capacity;
            self.last_refill = now;
            return;
        }
        if now <= self.last_refill {
            return;
        }
        let elapsed = now.duration_since(self.last_refill);
        let periods = elapsed.as_nanos() / self.refill_interval.as_nanos();
        if periods == 0 {
            return;
        }
        let needed = self.capacity - self.available;
        if periods >= needed as u128 {
            self.available = self.capacity;
            self.last_refill = now;
            return;
        }
        let periods = periods as u32;
        self.available += periods as usize;
        self.last_refill += self.refill_interval * periods;
    }
}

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
