use dailypaper_ai::{AiError, AiErrorCategory};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OverflowKind {
    Context,
    Output,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct OverflowRecoveryState {
    recovered: bool,
}

impl OverflowRecoveryState {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn take_recovery(&mut self, error: &AiError) -> Option<OverflowKind> {
        if self.recovered {
            return None;
        }
        let kind = classify_overflow(error)?;
        self.recovered = true;
        Some(kind)
    }

    #[cfg(test)]
    pub(crate) fn recovered(&self) -> bool {
        self.recovered
    }
}

pub(crate) fn classify_overflow(error: &AiError) -> Option<OverflowKind> {
    if error.category == AiErrorCategory::Length {
        return Some(OverflowKind::Context);
    }
    let message = error.message.to_ascii_lowercase();
    let output_markers = [
        "max_tokens",
        "max tokens",
        "max_output_tokens",
        "maximum number of output",
        "output token limit",
        "response too long",
    ];
    if output_markers.iter().any(|marker| message.contains(marker)) {
        return Some(OverflowKind::Output);
    }
    let context_markers = [
        "context_length_exceeded",
        "context length",
        "maximum context",
        "too many tokens",
        "prompt is too long",
        "input is too long",
        "token limit",
        "context window",
        "exceeds the model",
    ];
    if context_markers
        .iter()
        .any(|marker| message.contains(marker))
    {
        return Some(OverflowKind::Context);
    }
    None
}

#[cfg(test)]
pub(crate) fn shrink_history_budget(current: usize) -> usize {
    let reduced = current.saturating_mul(7) / 10;
    if current <= 512 {
        0
    } else {
        reduced.max(512).min(current.saturating_sub(1))
    }
}

pub(crate) fn shrink_output_tokens(
    current: Option<u64>,
    context_window: Option<u32>,
) -> Option<u64> {
    let window = context_window.filter(|window| *window > 1).map(u64::from);
    let base = current
        .filter(|value| *value > 0)
        .or_else(|| window.map(|window| (window / 8).clamp(1, 8_192)));
    let Some(base) = base else {
        return current;
    };
    let reduced = (base.saturating_mul(3) / 4)
        .max(256)
        .min(base.saturating_sub(1).max(1));
    Some(match window {
        Some(window) => reduced.min(window.saturating_sub(1).max(1)),
        None => reduced,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_context_and_output_length_failures() {
        assert_eq!(
            classify_overflow(&AiError::new(AiErrorCategory::Length, "length")),
            Some(OverflowKind::Context)
        );
        assert_eq!(
            classify_overflow(&AiError::new(
                AiErrorCategory::Unknown,
                "context_length_exceeded: prompt is too long"
            )),
            Some(OverflowKind::Context)
        );
        assert_eq!(
            classify_overflow(&AiError::new(
                AiErrorCategory::Unknown,
                "max_tokens is larger than the output token limit"
            )),
            Some(OverflowKind::Output)
        );
        assert_eq!(
            classify_overflow(&AiError::new(AiErrorCategory::Rate, "rate limited")),
            None
        );
    }

    #[test]
    fn recovery_runs_at_most_once() {
        let mut state = OverflowRecoveryState::new();
        let error = AiError::new(AiErrorCategory::Length, "context length exceeded");
        assert_eq!(state.take_recovery(&error), Some(OverflowKind::Context));
        assert_eq!(state.take_recovery(&error), None);
        assert!(state.recovered());
    }

    #[test]
    fn shrink_helpers_never_return_zero_when_recovery_is_possible() {
        assert_eq!(shrink_history_budget(4_000), 2_800);
        assert_eq!(shrink_history_budget(300), 0);
        assert_eq!(shrink_output_tokens(Some(1_024), Some(8_192)), Some(768));
        assert_eq!(shrink_output_tokens(Some(1), Some(8_192)), Some(1));
        assert_eq!(shrink_output_tokens(None, Some(1)), None);
    }
}
