use std::{collections::HashMap, sync::Mutex};

use rig::tool::{ToolExecutionError, ToolOutput};
use serde_json::Value;

#[derive(Clone)]
enum CachedOutcome {
    Ok(ToolOutput),
    Err(ToolExecutionError),
}

#[derive(Default)]
struct LedgerState {
    recovering: bool,
    current_occurrences: HashMap<String, usize>,
    first_outcomes: HashMap<(String, usize), CachedOutcome>,
}

#[derive(Default)]
pub struct RunLedger {
    state: Mutex<LedgerState>,
}

impl RunLedger {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn begin_recovery(&self) {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        state.recovering = true;
        state.current_occurrences.clear();
    }

    pub fn replay(
        &self,
        tool_name: &str,
        input: &Value,
    ) -> Option<Result<ToolOutput, ToolExecutionError>> {
        let signature = call_signature(tool_name, input);
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        let occurrence = *state
            .current_occurrences
            .entry(signature.clone())
            .or_insert(0);
        *state
            .current_occurrences
            .get_mut(&signature)
            .expect("occurrence was just inserted") += 1;
        if !state.recovering {
            return None;
        }
        state
            .first_outcomes
            .get(&(signature, occurrence))
            .cloned()
            .map(cached_outcome)
    }

    pub fn record(
        &self,
        tool_name: &str,
        input: &Value,
        outcome: &Result<ToolOutput, ToolExecutionError>,
    ) {
        let signature = call_signature(tool_name, input);
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        let occurrence = state
            .current_occurrences
            .get(&signature)
            .copied()
            .unwrap_or(1)
            .saturating_sub(1);
        state
            .first_outcomes
            .entry((signature, occurrence))
            .or_insert_with(|| match outcome {
                Ok(output) => CachedOutcome::Ok(output.clone()),
                Err(error) => CachedOutcome::Err(error.clone()),
            });
    }
}

fn cached_outcome(outcome: CachedOutcome) -> Result<ToolOutput, ToolExecutionError> {
    match outcome {
        CachedOutcome::Ok(output) => Ok(output),
        CachedOutcome::Err(error) => Err(error),
    }
}

fn call_signature(tool_name: &str, input: &Value) -> String {
    let mut canonical = String::new();
    write_canonical_json(&mut canonical, input);
    format!("{tool_name}:{canonical}")
}

fn write_canonical_json(output: &mut String, value: &Value) {
    match value {
        Value::Object(map) => {
            output.push('{');
            let mut keys = map.keys().collect::<Vec<_>>();
            keys.sort_unstable();
            for (index, key) in keys.into_iter().enumerate() {
                if index > 0 {
                    output.push(',');
                }
                output.push_str(&serde_json::to_string(key).unwrap_or_default());
                output.push(':');
                write_canonical_json(output, &map[key]);
            }
            output.push('}');
        }
        Value::Array(items) => {
            output.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    output.push(',');
                }
                write_canonical_json(output, item);
            }
            output.push(']');
        }
        other => output.push_str(&serde_json::to_string(other).unwrap_or_default()),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn recovery_replays_completed_calls_once_and_runs_duplicates() {
        let ledger = RunLedger::new();
        let input = json!({"b": 2, "a": 1});
        assert!(ledger.replay("read_page", &input).is_none());
        ledger.record(
            "read_page",
            &input,
            &Ok(ToolOutput::json(json!({"ok": true}))),
        );

        ledger.begin_recovery();
        let reordered = json!({"a": 1, "b": 2});
        let replayed = ledger
            .replay("read_page", &reordered)
            .expect("completed call replays");
        assert_eq!(
            replayed.expect("cached ok").as_json(),
            Some(&json!({"ok": true}))
        );

        assert!(ledger.replay("read_page", &reordered).is_none());
        assert!(
            ledger
                .replay("read_page", &json!({"a": 1, "b": 99}))
                .is_none()
        );
    }

    #[test]
    fn recovery_replays_cached_errors_without_reexecuting() {
        let ledger = RunLedger::new();
        let input = json!({"fileId": "abc"});
        assert!(ledger.replay("Read", &input).is_none());
        ledger.record(
            "Read",
            &input,
            &Err(ToolExecutionError::not_found("missing")),
        );
        ledger.begin_recovery();
        let error = ledger
            .replay("Read", &input)
            .expect("completed error replays")
            .expect_err("cached error");
        assert!(error.to_string().contains("missing"));
    }
}
