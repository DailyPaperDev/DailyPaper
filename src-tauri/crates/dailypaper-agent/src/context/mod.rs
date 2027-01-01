pub mod budget;
pub mod memory;
pub mod overflow;
pub mod projection;
pub mod tool_result;

use dailypaper_ai::AiProviderConfig;

pub use budget::{
    BudgetPolicy, MEMORY_RECALL_MAX_ITEMS, PINNED_STATE_TOKEN_BUDGET, UsageAnchor,
    estimate_json_tokens, estimate_message_text_tokens, estimate_message_tokens,
    estimate_text_tokens, estimate_tool_definition_tokens, estimate_tool_definitions_tokens,
};
pub use memory::{MEMORY_CONTEXT_HEADER, MemoryContextBlock, build_memory_context};
pub use projection::{
    ContextCheckpointSummary, ContextLayer, ContextLayerKind, ContextLayerUsage,
    ContextProjectionInput, ContextStatus, ContextView, project_context,
};

#[derive(Clone, Debug, Default)]
pub struct ContextManager {
    policy: BudgetPolicy,
    usage_anchor: UsageAnchor,
}

impl ContextManager {
    pub fn new(policy: BudgetPolicy, usage_anchor: UsageAnchor) -> Self {
        Self {
            policy,
            usage_anchor,
        }
    }

    pub fn from_config(config: &AiProviderConfig) -> Self {
        Self::new(BudgetPolicy::from_config(config), UsageAnchor::default())
    }

    pub fn from_limits(context_window: Option<u32>, max_output_tokens: Option<u32>) -> Self {
        Self::new(
            BudgetPolicy::from_limits(context_window, max_output_tokens),
            UsageAnchor::default(),
        )
    }

    pub fn policy(&self) -> &BudgetPolicy {
        &self.policy
    }

    pub fn usage_anchor(&self) -> &UsageAnchor {
        &self.usage_anchor
    }

    pub fn observe_provider_usage(&mut self, estimated_tokens: u64, prompt_tokens: u64) {
        self.usage_anchor.observe(estimated_tokens, prompt_tokens);
    }

    pub fn record_provider_overflow(&mut self) {
        self.usage_anchor.record_overflow();
    }

    pub fn clear_overflow_pressure(&mut self) {
        self.usage_anchor.clear_overflow_pressure();
    }

    pub fn project(&self, input: &ContextProjectionInput) -> ContextView {
        project_context(input, &self.policy, &self.usage_anchor)
    }

    pub fn status(&self, input: &ContextProjectionInput) -> ContextStatus {
        self.project(input).status()
    }

    pub fn history_budget_for_raw_overhead(&self, raw_overhead_tokens: u64) -> u64 {
        let calibrated = self.usage_anchor.scale_estimate(raw_overhead_tokens);
        let budget = self.policy.history_budget_for_overhead(calibrated);
        self.usage_anchor.apply_overflow_pressure(budget)
    }

    pub fn raw_history_budget_for_raw_overhead(&self, raw_overhead_tokens: u64) -> usize {
        let scaled_budget = self.history_budget_for_raw_overhead(raw_overhead_tokens);
        let scale = self.usage_anchor.estimate_scale();
        let raw_budget = if scale > 0.0 {
            (scaled_budget as f64 / scale).floor() as u64
        } else {
            scaled_budget
        };
        usize::try_from(raw_budget).unwrap_or(usize::MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_manager_tracks_provider_usage_and_projects_layers() {
        let mut manager = ContextManager::from_limits(Some(8_192), None);
        manager.observe_provider_usage(100, 150);
        let input = ContextProjectionInput {
            system_prefix: "system".to_owned(),
            current_turn: "中文问题".to_owned(),
            ..ContextProjectionInput::default()
        };
        let view = manager.project(&input);
        let status = manager.status(&input);
        assert_eq!(manager.usage_anchor().sample_count, 1);
        assert_eq!(view.layers.len(), 7);
        assert_eq!(status.layers.len(), 7);
        assert_eq!(status.context_window, Some(8_192));
        assert!(status.output_reserve_tokens > 0);
    }

    #[test]
    fn raw_history_budget_matches_anchored_policy_budget_in_raw_token_space() {
        let mut manager = ContextManager::from_limits(Some(131_072), Some(8_192));
        assert_eq!(manager.history_budget_for_raw_overhead(10_000), 84_208);
        assert_eq!(manager.raw_history_budget_for_raw_overhead(10_000), 84_208);

        manager.observe_provider_usage(100, 200);
        assert_eq!(manager.history_budget_for_raw_overhead(10_000), 74_208);
        assert_eq!(manager.raw_history_budget_for_raw_overhead(10_000), 37_104);

        manager.record_provider_overflow();
        assert_eq!(manager.history_budget_for_raw_overhead(10_000), 59_366);
        assert_eq!(manager.raw_history_budget_for_raw_overhead(10_000), 29_683);
    }
}
