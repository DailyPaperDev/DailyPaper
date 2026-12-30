use std::time::{Duration, Instant};

use dailypaper_browser::{
    DomainThrottle, FailureKind, PublisherId, publisher_policy, random_jitter,
};

#[test]
fn reserve_spaces_requests_per_domain() {
    let policy = publisher_policy(PublisherId::Mdpi);
    let now = Instant::now();
    let mut throttle = DomainThrottle::new();

    assert_eq!(
        throttle.reserve("www.mdpi.com", policy, now, Duration::ZERO),
        Duration::ZERO
    );
    assert_eq!(
        throttle.reserve("WWW.MDPI.COM.", policy, now, Duration::ZERO),
        policy.min_interval
    );
    assert_eq!(
        throttle.reserve("mdpi.com", policy, now, Duration::ZERO),
        policy.min_interval * 2
    );
    assert_eq!(
        throttle.reserve("other.mdpi.com", policy, now, Duration::ZERO),
        Duration::ZERO
    );
}

#[test]
fn reserve_caps_jitter_at_policy_limit() {
    let policy = publisher_policy(PublisherId::Mdpi);
    let now = Instant::now();
    let mut throttle = DomainThrottle::new();
    throttle.reserve(
        "www.mdpi.com",
        policy,
        now,
        policy.jitter + Duration::from_secs(60),
    );
    let delay = throttle.reserve("www.mdpi.com", policy, now, Duration::ZERO);
    assert!(delay >= policy.min_interval);
    assert!(delay <= policy.min_interval + policy.jitter);
}

#[test]
fn failures_back_off_exponentially_and_success_resets() {
    let policy = publisher_policy(PublisherId::Frontiers);
    let now = Instant::now();
    let mut throttle = DomainThrottle::new();

    let first = throttle.record_failure("www.frontiersin.org", policy, now, FailureKind::Transient);
    let second =
        throttle.record_failure("www.frontiersin.org", policy, now, FailureKind::Transient);
    assert_eq!(first, policy.base_backoff);
    assert_eq!(second, policy.base_backoff * 2);
    assert_eq!(
        throttle.cooldown_remaining("www.frontiersin.org", now),
        second
    );

    for _ in 0..20 {
        throttle.record_failure("www.frontiersin.org", policy, now, FailureKind::Transient);
    }
    assert_eq!(
        throttle.cooldown_remaining("www.frontiersin.org", now),
        policy.max_backoff
    );

    throttle.record_success("www.frontiersin.org");
    assert_eq!(
        throttle.cooldown_remaining("www.frontiersin.org", now),
        Duration::ZERO
    );
    assert_eq!(
        throttle.record_failure("www.frontiersin.org", policy, now, FailureKind::Transient),
        policy.base_backoff
    );
}

#[test]
fn challenge_failures_use_challenge_backoff() {
    let policy = publisher_policy(PublisherId::SpringerNature);
    let now = Instant::now();
    let mut throttle = DomainThrottle::new();
    let cooldown =
        throttle.record_failure("link.springer.com", policy, now, FailureKind::Challenge);
    assert_eq!(cooldown, policy.challenge_backoff);
    assert_eq!(
        throttle.cooldown_remaining("link.springer.com", now),
        cooldown
    );
}

#[test]
fn explicit_cooldown_extends_but_never_shortens() {
    let now = Instant::now();
    let mut throttle = DomainThrottle::new();
    assert_eq!(
        throttle.enforce_cooldown("www.mdpi.com", now, Duration::from_secs(90)),
        Duration::from_secs(90)
    );
    assert_eq!(
        throttle.enforce_cooldown("www.mdpi.com", now, Duration::from_secs(30)),
        Duration::from_secs(90)
    );
    assert_eq!(
        throttle.cooldown_remaining("www.mdpi.com", now),
        Duration::from_secs(90)
    );
}

#[test]
fn random_jitter_stays_within_bounds() {
    assert_eq!(random_jitter(Duration::ZERO), Duration::ZERO);
    let maximum = Duration::from_millis(100);
    for _ in 0..100 {
        assert!(random_jitter(maximum) <= maximum);
    }
}
