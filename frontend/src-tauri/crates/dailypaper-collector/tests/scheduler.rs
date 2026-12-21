use serde_json::json;
use std::sync::Arc;
use tempfile::tempdir;

use dailypaper_collector::{
    CollectorConfig, CollectorManager, is_due, latest_due_slot, load_config, next_run_at,
    schedule_state,
};
use dailypaper_storage::Storage;

const NOON_SHANGHAI_2026_12_22: i64 = 1_797_912_000;
const SIX_AM_UTC_2026_12_21: i64 = 1_797_804_000;

fn config_with_schedule(times: &[&str], enabled: bool) -> CollectorConfig {
    CollectorConfig::from_json_str(
        &json!({
            "keywords": ["genome"],
            "journals": {"core": ["Nature"], "extended": []},
            "journalIssns": {"Nature": ["0028-0836"]},
            "sources": {"europepmc": {"enabled": true}},
            "schedule": {"enabled": enabled, "times": times}
        })
        .to_string(),
    )
    .unwrap()
}

#[test]
fn computes_due_slots_next_run_and_trigger_rules() {
    let noon_times = vec!["06:00".to_owned(), "12:00".to_owned(), "21:00".to_owned()];
    assert_eq!(
        latest_due_slot(&noon_times, NOON_SHANGHAI_2026_12_22),
        Some(12 * 60)
    );
    assert_eq!(
        latest_due_slot(&noon_times, SIX_AM_UTC_2026_12_21),
        Some(6 * 60)
    );
    assert_eq!(
        latest_due_slot(&["13:00".to_owned()], NOON_SHANGHAI_2026_12_22),
        None
    );
    assert_eq!(
        next_run_at(&noon_times, NOON_SHANGHAI_2026_12_22),
        "2026-12-22T21:00:00+08:00"
    );
    assert_eq!(
        next_run_at(
            &["06:00".to_owned(), "21:00".to_owned()],
            NOON_SHANGHAI_2026_12_22
        ),
        "2026-12-22T21:00:00+08:00"
    );
    assert_eq!(
        next_run_at(&["06:00".to_owned()], NOON_SHANGHAI_2026_12_22),
        "2026-12-23T06:00:00+08:00"
    );
    assert_eq!(next_run_at(&[], NOON_SHANGHAI_2026_12_22), "");

    let times = vec!["06:00".to_owned(), "12:00".to_owned(), "21:00".to_owned()];
    let now = NOON_SHANGHAI_2026_12_22;
    assert!(is_due(&times, true, None, None, now));
    assert!(!is_due(&times, false, None, None, now));
    assert!(!is_due(&["13:00".to_owned()], true, None, None, now));
    assert!(!is_due(&times, true, None, Some(("2026-12-22", 720)), now));
    assert!(is_due(&times, true, None, Some(("2026-12-22", 360)), now));
    assert!(is_due(&times, true, None, Some(("2026-12-21", 720)), now));
    assert!(!is_due(
        &times,
        true,
        Some("2026-12-22T04:00:00Z"),
        None,
        now
    ));
    assert!(is_due(
        &times,
        true,
        Some("2026-12-21T22:00:00Z"),
        None,
        now
    ));
    assert!(is_due(&times, true, Some("bad-timestamp"), None, now));

    let config = config_with_schedule(&["21:00", "06:00"], false);
    let status = schedule_state(&config, now);
    assert!(!status.enabled);
    assert_eq!(status.times, vec!["06:00", "21:00"]);
    assert_eq!(status.scheduled_hour, 6);
    assert_eq!(status.next_run_at, "2026-12-22T21:00:00+08:00");
}

#[tokio::test]
async fn manager_exposes_status_and_persists_schedule_updates() {
    let temp = tempdir().unwrap();
    let storage = Arc::new(Storage::open(temp.path().join("radar.db")).await.unwrap());
    let reload_storage = storage.clone();
    let manager = CollectorManager::new(storage, config_with_schedule(&["06:00"], true));
    let status = manager.status().await.unwrap();
    assert!(status.ok);
    assert!(status.enabled);
    assert!(!status.running);
    assert!(!status.has_papers);
    assert_eq!(status.paper_count, 0);
    assert_eq!(status.scheduled_hour, 6);
    assert_eq!(status.schedule.times, vec!["06:00"]);
    assert!(!status.next_run_at.is_empty());
    assert!(status.last_run_at.is_none());
    assert!(status.last_report.is_none());
    assert!(status.last_error.is_none());
    assert!(status.progress.is_none());

    let updated = manager
        .update_schedule(&["21:30".to_owned(), "07:15".to_owned()], Some(false))
        .await
        .unwrap();
    assert!(!updated.enabled);
    assert_eq!(updated.times, vec!["07:15", "21:30"]);
    assert_eq!(updated.scheduled_hour, 7);
    let status = manager.status().await.unwrap();
    assert!(!status.enabled);
    assert_eq!(status.schedule.times, vec!["07:15", "21:30"]);
    assert_eq!(status.scheduled_hour, 7);
    assert!(
        manager
            .update_schedule(&["bad".to_owned()], None)
            .await
            .is_err()
    );
    assert_eq!(
        manager.status().await.unwrap().schedule.times,
        vec!["07:15", "21:30"]
    );

    let persisted = load_config(&reload_storage).await.unwrap();
    assert_eq!(persisted.schedule_times(), vec!["07:15", "21:30"]);
    let restarted = CollectorManager::new(reload_storage, persisted);
    let restarted_status = restarted.status().await.unwrap();
    assert!(!restarted_status.enabled);
    assert_eq!(restarted_status.schedule.times, vec!["07:15", "21:30"]);
}
