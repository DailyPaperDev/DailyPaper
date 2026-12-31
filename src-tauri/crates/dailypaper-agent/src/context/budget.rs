use dailypaper_ai::AiProviderConfig;
use rig::{
    completion::{Message, ToolDefinition},
    message::{AssistantContent, ToolResultContent, UserContent},
};
use serde::{Deserialize, Serialize};

const LEGACY_THRESHOLD_TOKENS: u64 = 48_000;
const LEGACY_HISTORY_BUDGET_TOKENS: u64 = 32_000;
const LEGACY_RETAIN_TAIL_TOKENS: u64 = 12_000;
const DEFAULT_OUTPUT_MAX_TOKENS: u64 = 8_192;
const HEADROOM_MIN_TOKENS: u64 = 1_024;
const HEADROOM_MAX_TOKENS: u64 = 32_768;
const SAFETY_MARGIN_MIN_TOKENS: u64 = 256;
const SAFETY_MARGIN_MAX_TOKENS: u64 = 4_096;
const INLINE_TOOL_RESULT_MIN_TOKENS: u64 = 512;
const INLINE_TOOL_RESULT_MAX_TOKENS: u64 = 6_000;
const OLD_TOOL_RESULT_MIN_TOKENS: u64 = 128;
const OLD_TOOL_RESULT_MAX_TOKENS: u64 = 1_500;
const MEMORY_BUDGET_MIN_TOKENS: u64 = 200;
const MEMORY_BUDGET_MAX_TOKENS: u64 = 1_200;
const BYTES_PER_TOKEN: u64 = 4;
const MESSAGE_OVERHEAD_TOKENS: u64 = 4;
const ATTACHMENT_TOKENS: u64 = 1_200;

const USAGE_EWMA_ALPHA: f64 = 0.25;
const USAGE_SCALE_MIN: f64 = 0.25;
const USAGE_SCALE_MAX: f64 = 4.0;
const OVERFLOW_SHRINK_FACTOR: f64 = 0.8;
const OVERFLOW_PRESSURE_MIN: f64 = 0.25;

pub const PINNED_STATE_TOKEN_BUDGET: u64 = 300;
pub const MEMORY_RECALL_MAX_ITEMS: u32 = 8;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BudgetPolicy {
    pub context_window: Option<u32>,
    pub max_output_tokens: Option<u32>,
    pub threshold_tokens: u64,
    pub input_budget: u64,
    pub safety_margin_tokens: u64,
    pub history_budget: u64,
    pub retain_tail: u64,
    pub inline_tool_result_limit: u64,
    pub old_tool_result_target: u64,
    pub memory_budget: u64,
    pub pinned_state_budget: u64,
    pub max_memory_items: u32,
}

impl Default for BudgetPolicy {
    fn default() -> Self {
        Self::legacy()
    }
}

impl BudgetPolicy {
    pub fn from_config(config: &AiProviderConfig) -> Self {
        Self::from_limits(config.context_window, config.max_output_tokens)
    }

    pub fn from_limits(context_window: Option<u32>, max_output_tokens: Option<u32>) -> Self {
        let Some(window) = context_window.filter(|value| *value > 0) else {
            return Self::legacy();
        };
        let window = u64::from(window);
        let max_valid_output = window.saturating_sub(1).max(1);
        let default_output =
            clamp_u64(window / 8, 1, DEFAULT_OUTPUT_MAX_TOKENS).min(max_valid_output);
        let mut output = max_output_tokens
            .filter(|value| *value > 0)
            .map(u64::from)
            .unwrap_or(default_output);
        if output >= window {
            output = clamp_u64(window / 4, 1, max_valid_output);
        }
        output = clamp_u64(output, 1, max_valid_output);

        let remaining_after_output = window.saturating_sub(output).max(1);
        let headroom = clamp_u64(window / 4, HEADROOM_MIN_TOKENS, HEADROOM_MAX_TOKENS);
        let raw_threshold =
            (window.saturating_mul(9) / 10).min(window.saturating_sub(headroom.max(output)));
        let threshold = raw_threshold.max(1);
        let input_budget = threshold.min(remaining_after_output).max(1);
        let raw_safety = clamp_u64(
            input_budget / 10,
            SAFETY_MARGIN_MIN_TOKENS,
            SAFETY_MARGIN_MAX_TOKENS,
        );
        let safety = raw_safety.min(input_budget.saturating_sub(1));
        let history_budget = input_budget.saturating_sub(safety).max(1);
        let retain_upper = threshold / 2;
        let retain_raw = (window.saturating_sub(output).saturating_mul(16) / 100).min(retain_upper);
        let retain_tail = retain_raw.min(history_budget);
        let inline_tool_result_limit = clamp_u64(
            history_budget / 8,
            INLINE_TOOL_RESULT_MIN_TOKENS,
            INLINE_TOOL_RESULT_MAX_TOKENS,
        );
        let old_tool_result_target = clamp_u64(
            inline_tool_result_limit / 4,
            OLD_TOOL_RESULT_MIN_TOKENS,
            OLD_TOOL_RESULT_MAX_TOKENS,
        );
        let memory_budget = clamp_u64(
            history_budget / 20,
            MEMORY_BUDGET_MIN_TOKENS,
            MEMORY_BUDGET_MAX_TOKENS,
        );

        Self {
            context_window: Some(u32::try_from(window).unwrap_or(u32::MAX)),
            max_output_tokens: u32::try_from(output).ok(),
            threshold_tokens: threshold,
            input_budget,
            safety_margin_tokens: safety,
            history_budget,
            retain_tail,
            inline_tool_result_limit,
            old_tool_result_target,
            memory_budget,
            pinned_state_budget: PINNED_STATE_TOKEN_BUDGET,
            max_memory_items: MEMORY_RECALL_MAX_ITEMS,
        }
    }

    pub fn legacy() -> Self {
        Self {
            context_window: None,
            max_output_tokens: None,
            threshold_tokens: LEGACY_THRESHOLD_TOKENS,
            input_budget: LEGACY_THRESHOLD_TOKENS,
            safety_margin_tokens: 0,
            history_budget: LEGACY_HISTORY_BUDGET_TOKENS,
            retain_tail: LEGACY_RETAIN_TAIL_TOKENS,
            inline_tool_result_limit: 4_000,
            old_tool_result_target: 1_000,
            memory_budget: MEMORY_BUDGET_MAX_TOKENS,
            pinned_state_budget: PINNED_STATE_TOKEN_BUDGET,
            max_memory_items: MEMORY_RECALL_MAX_ITEMS,
        }
    }

    pub fn output_reserve_tokens(&self) -> u64 {
        self.max_output_tokens.map(u64::from).unwrap_or(0)
    }

    pub fn effective_window_tokens(&self) -> u64 {
        self.context_window
            .filter(|value| *value > 0)
            .map(u64::from)
            .unwrap_or(self.threshold_tokens)
    }

    pub fn history_budget_for_overhead(&self, overhead_tokens: u64) -> u64 {
        if self.context_window.is_none() {
            return self.history_budget;
        }
        self.input_budget
            .saturating_sub(self.safety_margin_tokens)
            .saturating_sub(overhead_tokens)
    }

    pub fn history_budget_for_overhead_usize(&self, overhead_tokens: u64) -> usize {
        usize::try_from(self.history_budget_for_overhead(overhead_tokens)).unwrap_or(usize::MAX)
    }

    pub fn history_budget_usize(&self) -> usize {
        usize::try_from(self.history_budget).unwrap_or(usize::MAX)
    }

    pub fn history_budget_for_overhead_anchored(
        &self,
        overhead_tokens: u64,
        anchor: &UsageAnchor,
    ) -> u64 {
        let calibrated_overhead = anchor.scale_estimate(overhead_tokens);
        let budget = self.history_budget_for_overhead(calibrated_overhead);
        anchor.apply_overflow_pressure(budget)
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UsageAnchor {
    pub estimate_scale: f64,
    pub overflow_pressure: f64,
    pub sample_count: u32,
    pub overflow_count: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_estimated_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_prompt_tokens: Option<u64>,
}

impl Default for UsageAnchor {
    fn default() -> Self {
        Self {
            estimate_scale: 1.0,
            overflow_pressure: 1.0,
            sample_count: 0,
            overflow_count: 0,
            last_estimated_tokens: None,
            last_prompt_tokens: None,
        }
    }
}

impl UsageAnchor {
    pub fn observe(&mut self, estimated_tokens: u64, prompt_tokens: u64) {
        if prompt_tokens == 0 {
            return;
        }
        let baseline = estimated_tokens.max(1) as f64;
        let ratio = (prompt_tokens as f64 / baseline).clamp(USAGE_SCALE_MIN, USAGE_SCALE_MAX);
        let current = self.estimate_scale();
        self.estimate_scale = if self.sample_count == 0 {
            ratio
        } else {
            current * (1.0 - USAGE_EWMA_ALPHA) + ratio * USAGE_EWMA_ALPHA
        }
        .clamp(USAGE_SCALE_MIN, USAGE_SCALE_MAX);
        self.sample_count = self.sample_count.saturating_add(1);
        self.last_estimated_tokens = Some(estimated_tokens);
        self.last_prompt_tokens = Some(prompt_tokens);
    }

    pub fn observe_usage(&mut self, estimated_tokens: u64, prompt_tokens: u64) {
        self.observe(estimated_tokens, prompt_tokens);
    }

    pub fn record_overflow(&mut self) {
        self.overflow_count = self.overflow_count.saturating_add(1);
        self.overflow_pressure =
            (self.overflow_pressure() * OVERFLOW_SHRINK_FACTOR).max(OVERFLOW_PRESSURE_MIN);
    }

    pub fn clear_overflow_pressure(&mut self) {
        self.overflow_pressure = 1.0;
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn estimate_scale(&self) -> f64 {
        normalized_unit_scale(self.estimate_scale, USAGE_SCALE_MIN, USAGE_SCALE_MAX)
    }

    pub fn overflow_pressure(&self) -> f64 {
        normalized_unit_scale(self.overflow_pressure, OVERFLOW_PRESSURE_MIN, 1.0)
    }

    pub fn scale_estimate(&self, raw_tokens: u64) -> u64 {
        if raw_tokens == 0 {
            return 0;
        }
        let scaled = raw_tokens as f64 * self.estimate_scale();
        ceil_f64_to_u64(scaled).max(1)
    }

    pub fn apply_overflow_pressure(&self, budget_tokens: u64) -> u64 {
        if budget_tokens == 0 {
            return 0;
        }
        let shrunk = budget_tokens as f64 * self.overflow_pressure();
        floor_f64_to_u64(shrunk).clamp(1, budget_tokens)
    }

    pub fn shrink_budget_for_overflow(&self, budget_tokens: u64) -> u64 {
        self.apply_overflow_pressure(budget_tokens)
    }
}

pub fn estimate_text_tokens(text: &str) -> u64 {
    if text.is_empty() {
        return 0;
    }
    let mut cjk_chars = 0u64;
    let mut other_bytes = 0u64;
    for character in text.chars() {
        if is_cjk(character) {
            cjk_chars = cjk_chars.saturating_add(1);
        } else {
            other_bytes = other_bytes.saturating_add(character.len_utf8() as u64);
        }
    }
    let cjk_aware = cjk_chars.saturating_add(other_bytes.div_ceil(BYTES_PER_TOKEN));
    let bytes = u64::try_from(text.len()).unwrap_or(u64::MAX);
    let heuristic = bytes.div_ceil(BYTES_PER_TOKEN);
    cjk_aware.max(heuristic).max(1)
}

pub fn estimate_message_text_tokens(text: &str) -> u64 {
    if text.is_empty() {
        return 0;
    }
    estimate_text_tokens(text).saturating_add(MESSAGE_OVERHEAD_TOKENS)
}

pub fn estimate_json_tokens<T: serde::Serialize + ?Sized>(value: &T) -> u64 {
    serde_json::to_string(value)
        .map(|text| estimate_text_tokens(&text))
        .unwrap_or(1)
}

pub fn estimate_message_tokens(message: &Message) -> u64 {
    let content_tokens = match message {
        Message::User { content } => content
            .iter()
            .map(estimate_user_content_tokens)
            .fold(0u64, u64::saturating_add),
        Message::Assistant(turn) => turn
            .content
            .iter()
            .map(estimate_assistant_content_tokens)
            .fold(0u64, u64::saturating_add),
        Message::System { content } => estimate_text_tokens(content),
    };
    content_tokens.saturating_add(MESSAGE_OVERHEAD_TOKENS)
}

pub fn estimate_tool_definition_tokens(tool: &ToolDefinition) -> u64 {
    let name_tokens = estimate_text_tokens(tool.name.as_ref());
    let description_tokens = estimate_text_tokens(&tool.description);
    let parameter_tokens = estimate_json_tokens(&tool.parameters);
    name_tokens
        .saturating_add(description_tokens)
        .saturating_add(parameter_tokens)
        .saturating_add(MESSAGE_OVERHEAD_TOKENS)
}

pub fn estimate_tool_definitions_tokens(tools: &[ToolDefinition]) -> u64 {
    tools
        .iter()
        .map(estimate_tool_definition_tokens)
        .fold(0u64, u64::saturating_add)
}

fn estimate_user_content_tokens(content: &UserContent) -> u64 {
    match content {
        UserContent::Text(text) => estimate_text_tokens(&text.text),
        UserContent::ToolResult(result) => result
            .content
            .iter()
            .map(|item| match item {
                ToolResultContent::Text(text) => estimate_text_tokens(&text.text),
                ToolResultContent::Json { value } => estimate_json_tokens(value),
                ToolResultContent::Image(_) => ATTACHMENT_TOKENS,
            })
            .fold(0u64, u64::saturating_add),
        UserContent::Image(_)
        | UserContent::Audio(_)
        | UserContent::Video(_)
        | UserContent::Document(_) => ATTACHMENT_TOKENS,
    }
}

fn estimate_assistant_content_tokens(content: &AssistantContent) -> u64 {
    match content {
        AssistantContent::Text(text) => estimate_text_tokens(&text.text),
        AssistantContent::Reasoning(reasoning) => estimate_text_tokens(&reasoning.text),
        AssistantContent::ToolCall(call) => {
            let name_tokens = estimate_text_tokens(call.function.name.as_ref());
            let argument_tokens = estimate_json_tokens(&call.function.arguments);
            name_tokens.saturating_add(argument_tokens)
        }
        AssistantContent::Image(_) => ATTACHMENT_TOKENS,
        AssistantContent::Opaque(opaque) => estimate_json_tokens(opaque),
        _ => estimate_json_tokens(content),
    }
}

fn is_cjk(character: char) -> bool {
    matches!(
        character as u32,
        0x2E80..=0x2FFF
            | 0x3000..=0x303F
            | 0x3040..=0x30FF
            | 0x3100..=0x31FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xA960..=0xA97F
            | 0xAC00..=0xD7FF
            | 0xF900..=0xFAFF
            | 0xFE30..=0xFE4F
            | 0xFF00..=0xFFEF
            | 0x20000..=0x323AF
    )
}

fn normalized_unit_scale(value: f64, min: f64, max: f64) -> f64 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        1.0
    }
}

fn ceil_f64_to_u64(value: f64) -> u64 {
    if !value.is_finite() {
        return if value.is_sign_positive() {
            u64::MAX
        } else {
            0
        };
    }
    if value <= 0.0 {
        0
    } else if value >= u64::MAX as f64 {
        u64::MAX
    } else {
        value.ceil() as u64
    }
}

fn floor_f64_to_u64(value: f64) -> u64 {
    if !value.is_finite() {
        return if value.is_sign_positive() {
            u64::MAX
        } else {
            0
        };
    }
    if value <= 0.0 {
        0
    } else if value >= u64::MAX as f64 {
        u64::MAX
    } else {
        value.floor() as u64
    }
}

fn clamp_u64(value: u64, min: u64, max: u64) -> u64 {
    value.max(min).min(max.max(min))
}

#[cfg(test)]
mod tests {
    use dailypaper_ai::AiProviderType;
    use rig::message::ToolName;
    use rig_memory::HeuristicTokenCounter;
    use serde_json::json;

    use super::*;

    fn config(window: Option<u32>, output: Option<u32>) -> AiProviderConfig {
        AiProviderConfig::new(
            AiProviderType::OpenAiCompatible,
            "https://api.example.org/v1",
            "test-model",
            "test-key",
        )
        .with_limits(window, output)
    }

    #[test]
    fn unconfigured_window_uses_legacy_budget() {
        let policy = BudgetPolicy::from_limits(None, None);
        assert_eq!(policy.threshold_tokens, 48_000);
        assert_eq!(policy.history_budget, 32_000);
        assert_eq!(policy.retain_tail, 12_000);
        assert_eq!(policy.context_window, None);
        assert_eq!(policy.max_output_tokens, None);
        assert_eq!(policy.history_budget_for_overhead(100_000), 32_000);
        assert_eq!(policy.inline_tool_result_limit, 4_000);
        assert_eq!(policy.old_tool_result_target, 1_000);
        assert_eq!(policy.memory_budget, 1_200);
        assert_eq!(policy.pinned_state_budget, 300);
    }

    #[test]
    fn standard_windows_follow_the_dp_073_formula() {
        let cases = [
            (
                8_192_u32, 1_024_u64, 6_144, 6_144, 614, 5_530, 1_146, 691, 172, 276,
            ),
            (
                32_768, 4_096, 24_576, 24_576, 2_457, 22_119, 4_587, 2_764, 691, 1_105,
            ),
            (
                131_072, 8_192, 98_304, 98_304, 4_096, 94_208, 19_660, 6_000, 1_500, 1_200,
            ),
            (
                1_048_576, 8_192, 943_718, 943_718, 4_096, 939_622, 166_461, 6_000, 1_500, 1_200,
            ),
        ];
        for (
            window,
            output,
            threshold,
            input,
            safety,
            history,
            retain,
            inline,
            old_target,
            memory,
        ) in cases
        {
            let policy = BudgetPolicy::from_limits(Some(window), None);
            assert_eq!(policy.context_window, Some(window));
            assert_eq!(
                policy.max_output_tokens,
                Some(u32::try_from(output).unwrap())
            );
            assert_eq!(policy.threshold_tokens, threshold, "window {window}");
            assert_eq!(policy.input_budget, input, "window {window}");
            assert_eq!(policy.safety_margin_tokens, safety, "window {window}");
            assert_eq!(policy.history_budget, history, "window {window}");
            assert_eq!(policy.retain_tail, retain, "window {window}");
            assert_eq!(policy.inline_tool_result_limit, inline, "window {window}");
            assert_eq!(policy.old_tool_result_target, old_target, "window {window}");
            assert_eq!(policy.memory_budget, memory, "window {window}");
            assert_eq!(policy.pinned_state_budget, 300);
            assert!(policy.max_output_tokens.unwrap() > 0);
            assert!(policy.threshold_tokens <= u64::from(window));
            assert!(policy.input_budget <= policy.threshold_tokens);
            assert!(policy.retain_tail <= policy.history_budget);
        }
    }

    #[test]
    fn explicit_output_reserve_is_respected_and_invalid_values_are_clamped() {
        let explicit = BudgetPolicy::from_limits(Some(128_000), Some(4_096));
        assert_eq!(explicit.max_output_tokens, Some(4_096));
        assert_eq!(
            explicit.history_budget_for_overhead(0),
            explicit.input_budget - explicit.safety_margin_tokens
        );

        let zero = BudgetPolicy::from_limits(Some(128_000), Some(0));
        assert_eq!(zero.max_output_tokens, Some(8_192));

        let oversized = BudgetPolicy::from_limits(Some(128_000), Some(500_000));
        assert!(oversized.max_output_tokens.unwrap() > 0);
        assert!(u64::from(oversized.max_output_tokens.unwrap()) < 128_000);

        let config_policy = BudgetPolicy::from_config(&config(Some(32_768), Some(2_048)));
        assert_eq!(config_policy.max_output_tokens, Some(2_048));
    }

    #[test]
    fn history_budget_subtracts_overhead_and_safety() {
        let policy = BudgetPolicy::from_limits(Some(131_072), Some(8_192));
        assert_eq!(policy.history_budget_for_overhead(0), 94_208);
        assert_eq!(policy.history_budget_for_overhead(10_000), 84_208);
        assert_eq!(policy.history_budget_for_overhead(100_000), 0);

        let legacy = BudgetPolicy::from_limits(None, None);
        assert_eq!(legacy.history_budget_for_overhead(100_000), 32_000);
    }

    #[test]
    fn anchored_history_budget_applies_calibration_and_overflow_pressure() {
        let policy = BudgetPolicy::from_limits(Some(131_072), Some(8_192));
        let mut anchor = UsageAnchor::default();
        anchor.observe(100, 200);
        assert_eq!(anchor.estimate_scale(), 2.0);
        assert_eq!(
            policy.history_budget_for_overhead_anchored(10_000, &anchor),
            74_208
        );

        anchor.record_overflow();
        let shrunk = policy.history_budget_for_overhead_anchored(10_000, &anchor);
        assert_eq!(shrunk, 59_366);
        anchor.clear_overflow_pressure();
        assert_eq!(
            policy.history_budget_for_overhead_anchored(10_000, &anchor),
            74_208
        );
    }

    #[test]
    fn tiny_windows_never_underflow_or_produce_zero_output_reserve() {
        for window in [1_u32, 2, 16, 1_024] {
            for requested_output in [None, Some(0), Some(window), Some(u32::MAX)] {
                let policy = BudgetPolicy::from_limits(Some(window), requested_output);
                assert_eq!(policy.context_window, Some(window));
                assert!(policy.max_output_tokens.is_some_and(|value| value > 0));
                assert!(policy.threshold_tokens > 0, "window {window}");
                assert!(policy.input_budget > 0, "window {window}");
                assert!(policy.history_budget_for_overhead(0) > 0, "window {window}");
                assert!(policy.safety_margin_tokens <= policy.input_budget);
                assert!(policy.retain_tail <= policy.history_budget);
                assert_eq!(
                    policy.history_budget_for_overhead(policy.input_budget),
                    0,
                    "window {window}"
                );
                assert!(
                    policy.history_budget_for_overhead(u64::MAX) == 0,
                    "window {window}"
                );
            }
        }
    }

    #[test]
    fn cjk_text_is_counted_more_conservatively_than_ascii() {
        let chinese = "研究结果表明该方法有效".repeat(10);
        let ascii = "a".repeat(chinese.chars().count());
        assert!(estimate_text_tokens(&chinese) > estimate_text_tokens(&ascii) * 3);
        assert_eq!(estimate_text_tokens(&"a".repeat(100)), 25);
        assert!(estimate_text_tokens(&"研".repeat(100)) >= 100);
        assert_eq!(estimate_text_tokens("中文abcd"), 3);
        assert_eq!(estimate_text_tokens(""), 0);

        let message = Message::user("中文测试");
        assert_eq!(estimate_message_tokens(&message), 8);
        let heuristic = HeuristicTokenCounter::default().count(&message);
        assert!(estimate_message_tokens(&message) >= heuristic as u64);
    }

    #[test]
    fn tool_definition_tokens_include_schema_and_overhead() {
        let tool = ToolDefinition::new(
            ToolName::new("read_page").unwrap(),
            "Read one indexed paper page",
            json!({
                "type": "object",
                "properties": {
                    "pageIndex": {"type": "integer"}
                }
            }),
        );
        let tokens = estimate_tool_definition_tokens(&tool);
        assert!(tokens > 4);
        assert_eq!(estimate_tool_definitions_tokens(&[tool]), tokens);
    }

    #[test]
    fn usage_anchor_uses_ewma_calibration_from_provider_usage() {
        let mut anchor = UsageAnchor::default();
        assert_eq!(anchor.estimate_scale(), 1.0);
        anchor.observe_usage(100, 200);
        assert_eq!(anchor.sample_count, 1);
        assert_eq!(anchor.estimate_scale(), 2.0);
        assert_eq!(anchor.scale_estimate(100), 200);

        anchor.observe(100, 100);
        assert_eq!(anchor.sample_count, 2);
        assert!((anchor.estimate_scale() - 1.75).abs() < f64::EPSILON);
        assert_eq!(anchor.scale_estimate(100), 175);
        assert_eq!(anchor.last_estimated_tokens, Some(100));
        assert_eq!(anchor.last_prompt_tokens, Some(100));
    }

    #[test]
    fn overflow_pressure_shrinks_budget_without_zeroing_it() {
        let mut anchor = UsageAnchor::default();
        assert_eq!(anchor.apply_overflow_pressure(1_000), 1_000);
        anchor.record_overflow();
        assert_eq!(anchor.overflow_count, 1);
        assert!((anchor.overflow_pressure() - 0.8).abs() < f64::EPSILON);
        assert_eq!(anchor.apply_overflow_pressure(1_000), 800);
        anchor.record_overflow();
        assert_eq!(anchor.apply_overflow_pressure(1_000), 640);
        for _ in 0..20 {
            anchor.record_overflow();
        }
        assert_eq!(anchor.overflow_pressure(), 0.25);
        assert_eq!(anchor.apply_overflow_pressure(1_000), 250);
        assert_eq!(anchor.apply_overflow_pressure(1), 1);
        assert_eq!(anchor.apply_overflow_pressure(0), 0);
    }

    #[test]
    fn usage_anchor_serializes_with_camel_case_and_safe_defaults() {
        let mut anchor = UsageAnchor::default();
        anchor.observe(100, 250);
        let value = serde_json::to_value(&anchor).unwrap();
        assert_eq!(value["estimateScale"], json!(2.5));
        assert_eq!(value["sampleCount"], json!(1));
        assert!(value.get("lastPromptTokens").is_some());

        let restored: UsageAnchor = serde_json::from_str("{}").unwrap();
        assert_eq!(restored, UsageAnchor::default());
    }
}
