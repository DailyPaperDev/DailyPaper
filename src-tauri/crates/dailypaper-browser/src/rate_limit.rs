use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use rand::RngExt;

use crate::PublisherPolicy;

const MAX_BACKOFF_SHIFT: u32 = 16;

pub trait RateLimitPolicy {
    fn min_interval(&self) -> Duration;
    fn jitter(&self) -> Duration;
    fn base_backoff(&self) -> Duration;
    fn max_backoff(&self) -> Duration;
    fn challenge_backoff(&self) -> Duration;
    fn max_challenge_backoff(&self) -> Duration;
}

impl RateLimitPolicy for PublisherPolicy {
    fn min_interval(&self) -> Duration {
        self.min_interval
    }

    fn jitter(&self) -> Duration {
        self.jitter
    }

    fn base_backoff(&self) -> Duration {
        self.base_backoff
    }

    fn max_backoff(&self) -> Duration {
        self.max_backoff
    }

    fn challenge_backoff(&self) -> Duration {
        self.challenge_backoff
    }

    fn max_challenge_backoff(&self) -> Duration {
        self.max_challenge_backoff
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum FailureKind {
    Transient,
    Challenge,
}

#[derive(Clone, Debug, Default)]
struct DomainState {
    next_allowed_at: Option<Instant>,
    cooldown_until: Option<Instant>,
    consecutive_failures: u32,
}

#[derive(Clone, Debug, Default)]
pub struct DomainThrottle {
    domains: HashMap<String, DomainState>,
}

impl DomainThrottle {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reserve<P: RateLimitPolicy + ?Sized>(
        &mut self,
        domain: &str,
        policy: &P,
        now: Instant,
        jitter: Duration,
    ) -> Duration {
        let domain = normalize_domain(domain);
        let state = self.domains.entry(domain).or_default();
        let earliest = state
            .next_allowed_at
            .unwrap_or(now)
            .max(state.cooldown_until.unwrap_or(now))
            .max(now);
        let delay = earliest.saturating_duration_since(now);
        let spacing = policy
            .min_interval()
            .saturating_add(jitter.min(policy.jitter()));
        state.next_allowed_at = Some(earliest.checked_add(spacing).unwrap_or(earliest));
        delay
    }

    pub fn record_success(&mut self, domain: &str) {
        let domain = normalize_domain(domain);
        if let Some(state) = self.domains.get_mut(&domain) {
            state.consecutive_failures = 0;
            state.cooldown_until = None;
        }
    }

    pub fn record_failure<P: RateLimitPolicy + ?Sized>(
        &mut self,
        domain: &str,
        policy: &P,
        now: Instant,
        kind: FailureKind,
    ) -> Duration {
        let domain = normalize_domain(domain);
        let state = self.domains.entry(domain).or_default();
        state.consecutive_failures = state.consecutive_failures.saturating_add(1);
        let (base, maximum) = match kind {
            FailureKind::Transient => (policy.base_backoff(), policy.max_backoff()),
            FailureKind::Challenge => (policy.challenge_backoff(), policy.max_challenge_backoff()),
        };
        let shift = state
            .consecutive_failures
            .saturating_sub(1)
            .min(MAX_BACKOFF_SHIFT);
        let multiplier = 1u32 << shift;
        let cooldown = base.saturating_mul(multiplier).min(maximum);
        let until = now.checked_add(cooldown).unwrap_or(now);
        let cooldown_until = state
            .cooldown_until
            .map(|existing| existing.max(until))
            .unwrap_or(until);
        state.cooldown_until = Some(cooldown_until);
        state.next_allowed_at = Some(
            state
                .next_allowed_at
                .map(|existing| existing.max(cooldown_until))
                .unwrap_or(cooldown_until),
        );
        cooldown
    }

    pub fn enforce_cooldown(&mut self, domain: &str, now: Instant, cooldown: Duration) -> Duration {
        if cooldown.is_zero() {
            return self.cooldown_remaining(domain, now);
        }
        let domain = normalize_domain(domain);
        let state = self.domains.entry(domain).or_default();
        let until = now.checked_add(cooldown).unwrap_or(now);
        let cooldown_until = state
            .cooldown_until
            .map(|existing| existing.max(until))
            .unwrap_or(until);
        state.cooldown_until = Some(cooldown_until);
        state.next_allowed_at = Some(
            state
                .next_allowed_at
                .map(|existing| existing.max(cooldown_until))
                .unwrap_or(cooldown_until),
        );
        cooldown_until.saturating_duration_since(now)
    }

    pub fn cooldown_remaining(&self, domain: &str, now: Instant) -> Duration {
        let domain = normalize_domain(domain);
        self.domains
            .get(&domain)
            .and_then(|state| state.cooldown_until)
            .map(|until| until.saturating_duration_since(now))
            .unwrap_or_default()
    }

    pub fn clear(&mut self, domain: &str) {
        self.domains.remove(&normalize_domain(domain));
    }
}

pub fn random_jitter(maximum: Duration) -> Duration {
    let millis = u64::try_from(maximum.as_millis()).unwrap_or(u64::MAX);
    if millis == 0 {
        return Duration::ZERO;
    }
    Duration::from_millis(rand::rng().random_range(0..=millis))
}

fn normalize_domain(domain: &str) -> String {
    let normalized = domain.trim().trim_end_matches('.').to_ascii_lowercase();
    normalized
        .strip_prefix("www.")
        .unwrap_or(&normalized)
        .to_owned()
}
