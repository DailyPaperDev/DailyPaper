use std::collections::BTreeMap;

use dailypaper_ga::{
    GaBatch, GaConfig, GaEvent, GaTrackRequest, MAX_EVENTS_PER_BATCH, generate_client_id,
    to_js_json, validate_batch, validate_client_id, validate_measurement_id,
    validate_track_request,
};
use serde_json::{Value, json};

fn event(name: &str, params: BTreeMap<String, Value>) -> GaEvent {
    GaEvent {
        name: name.to_owned(),
        params,
    }
}

#[test]
fn validates_measurement_ids_and_derives_the_measurement_suffix() {
    let config = GaConfig::new("G-TEST1234")
        .expect("valid measurement id")
        .with_debug_mode(true);
    assert_eq!(config.measurement_id(), "G-TEST1234");
    assert_eq!(config.measurement_suffix(), "TEST1234");
    assert!(config.debug_mode());

    for invalid in [
        "",
        "GTM-WM6B22ZH",
        "UA-12345",
        "G-",
        "G-abc",
        "G-ABC!",
        "G-123456789012345678901234567890123",
    ] {
        assert!(
            validate_measurement_id(invalid).is_err(),
            "expected invalid measurement id: {invalid}"
        );
    }
}

#[test]
fn validates_client_ids_and_generates_the_ga_shape() {
    assert!(validate_client_id("123456789.1700000000").is_ok());
    for invalid in [
        "",
        "123",
        "123.456.789",
        "abc.123",
        "12345678901234567.1",
        "1.12345678901234567",
    ] {
        assert!(
            validate_client_id(invalid).is_err(),
            "expected invalid: {invalid}"
        );
    }
    assert!(validate_client_id(&generate_client_id()).is_ok());
}

#[test]
fn validates_event_batches_and_reserved_params() {
    let mut params = BTreeMap::new();
    params.insert(
        "items".to_owned(),
        json!([{"item_name": "paper", "quantity": 1}]),
    );
    let valid = GaTrackRequest {
        events: vec![event("paper_open", params)],
    };
    assert!(validate_track_request(&valid).is_ok());

    let empty = GaTrackRequest { events: Vec::new() };
    assert!(validate_track_request(&empty).is_err());

    let too_many = GaTrackRequest {
        events: (0..=MAX_EVENTS_PER_BATCH)
            .map(|index| event(&format!("event_{index}"), BTreeMap::new()))
            .collect(),
    };
    assert!(validate_track_request(&too_many).is_err());

    let long_name = "a".repeat(41);
    for invalid_name in ["", "1event", "event-name", long_name.as_str()] {
        let request = GaTrackRequest {
            events: vec![event(invalid_name, BTreeMap::new())],
        };
        assert!(validate_track_request(&request).is_err());
    }

    for reserved_name in ["send_to", "event_callback", "event_timeout"] {
        let mut reserved = BTreeMap::new();
        reserved.insert(reserved_name.to_owned(), json!("injected"));
        assert!(
            validate_track_request(&GaTrackRequest {
                events: vec![event("app_start", reserved)],
            })
            .is_err(),
            "expected reserved parameter to be rejected: {reserved_name}"
        );
    }

    let mut invalid_param = BTreeMap::new();
    invalid_param.insert("bad-name".to_owned(), json!("value"));
    assert!(
        validate_track_request(&GaTrackRequest {
            events: vec![event("app_start", invalid_param)],
        })
        .is_err()
    );

    let mut too_many_params = BTreeMap::new();
    for index in 0..=25 {
        too_many_params.insert(format!("param_{index}"), json!(index));
    }
    assert!(
        validate_track_request(&GaTrackRequest {
            events: vec![event("app_start", too_many_params)],
        })
        .is_err()
    );
}

#[test]
fn rejects_oversized_nested_and_unknown_payloads() {
    let mut deep = json!("leaf");
    for _ in 0..10 {
        deep = json!([deep]);
    }
    let mut params = BTreeMap::new();
    params.insert("nested".to_owned(), deep);
    assert!(
        validate_track_request(&GaTrackRequest {
            events: vec![event("app_start", params)],
        })
        .is_err()
    );

    let mut large = BTreeMap::new();
    large.insert("payload".to_owned(), json!("x".repeat(40 * 1024)));
    assert!(
        validate_track_request(&GaTrackRequest {
            events: vec![event("app_start", large)],
        })
        .is_err()
    );

    let batch = GaBatch {
        client_id: "123456789.1700000000".to_owned(),
        events: vec![event("app_start", BTreeMap::new())],
    };
    assert!(validate_batch(&batch).is_ok());

    let extra_field = json!({
        "events": [{
            "name": "app_start",
            "params": {},
            "callback": "injected"
        }]
    });
    assert!(serde_json::from_value::<GaTrackRequest>(extra_field).is_err());
}

#[test]
fn js_json_escapes_unicode_line_separators() {
    let serialized = to_js_json(&json!({"text": "a\u{2028}b\u{2029}c"})).expect("serialize");
    assert!(serialized.contains("\\u2028"));
    assert!(serialized.contains("\\u2029"));
    assert!(!serialized.contains('\u{2028}'));
    assert!(!serialized.contains('\u{2029}'));
}
