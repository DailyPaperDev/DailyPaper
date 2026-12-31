use std::fmt;

use serde::{Deserialize, Serialize};

use super::budget::{
    BudgetPolicy, UsageAnchor, estimate_message_text_tokens, estimate_text_tokens,
};

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ContextLayerKind {
    System,
    Paper,
    PinnedState,
    Memory,
    Compaction,
    RecentHistory,
    CurrentTurn,
}

impl ContextLayerKind {
    pub const ALL: [Self; 7] = [
        Self::System,
        Self::Paper,
        Self::PinnedState,
        Self::Memory,
        Self::Compaction,
        Self::RecentHistory,
        Self::CurrentTurn,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Paper => "paper",
            Self::PinnedState => "pinned-state",
            Self::Memory => "memory",
            Self::Compaction => "compaction",
            Self::RecentHistory => "recent-history",
            Self::CurrentTurn => "current-turn",
        }
    }

    pub const fn is_cache_stable_prefix(self) -> bool {
        matches!(self, Self::System | Self::Paper)
    }

    pub const fn uses_history_budget(self) -> bool {
        matches!(self, Self::Compaction | Self::RecentHistory)
    }
}

impl fmt::Display for ContextLayerKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextLayerUsage {
    pub kind: ContextLayerKind,
    #[serde(default)]
    pub tokens: u64,
    #[serde(default)]
    pub raw_tokens: u64,
    #[serde(default)]
    pub item_count: u32,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ContextCheckpointSummary {
    pub id: String,
    pub summary: String,
    pub up_to_index: usize,
    pub covered_message_count: usize,
    pub token_before: Option<u64>,
    pub token_after: Option<u64>,
    pub model: Option<String>,
    pub created_at: String,
    pub status: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ContextProjectionInput {
    pub system_prefix: String,
    pub paper_workspace: String,
    pub pinned_state: String,
    pub memories: Vec<String>,
    pub compaction_checkpoint: Option<String>,
    pub recent_history: Vec<String>,
    pub current_turn: String,
    pub tool_schema_tokens: u64,
}

impl ContextProjectionInput {
    pub fn project(&self, policy: &BudgetPolicy, anchor: &UsageAnchor) -> ContextView {
        project_context(self, policy, anchor)
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextLayer {
    pub kind: ContextLayerKind,
    #[serde(default)]
    pub content: String,
    pub usage: ContextLayerUsage,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextView {
    pub budget: BudgetPolicy,
    pub layers: Vec<ContextLayer>,
    pub raw_tool_schema_tokens: u64,
    pub tool_schema_tokens: u64,
    pub estimated_input_tokens: u64,
    pub estimated_history_tokens: u64,
    pub history_budget_tokens: u64,
    pub usage_ratio: f64,
    pub threshold_ratio: f64,
}

impl ContextView {
    pub fn layer(&self, kind: ContextLayerKind) -> Option<&ContextLayer> {
        self.layers.iter().find(|layer| layer.kind == kind)
    }

    pub fn census(&self) -> Vec<ContextLayerUsage> {
        self.layers
            .iter()
            .map(|layer| layer.usage.clone())
            .collect()
    }

    pub fn status(&self) -> ContextStatus {
        ContextStatus::from_view(self)
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ContextStatus {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conversation_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paper_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    pub context_window: Option<u32>,
    pub output_reserve_tokens: u64,
    pub threshold_tokens: u64,
    pub input_budget_tokens: u64,
    pub history_budget_tokens: u64,
    pub safety_margin_tokens: u64,
    pub retain_tail_tokens: u64,
    pub estimated_input_tokens: u64,
    pub tool_schema_tokens: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actual_prompt_tokens: Option<u64>,
    pub usage_ratio: f64,
    pub threshold_ratio: f64,
    pub compacting: bool,
    pub layers: Vec<ContextLayerUsage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latest_checkpoint: Option<ContextCheckpointSummary>,
    pub memory_count: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compaction_status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub used_memory_ids: Vec<String>,
}

impl ContextStatus {
    pub fn from_view(view: &ContextView) -> Self {
        let memory_count = view
            .layer(ContextLayerKind::Memory)
            .map(|layer| layer.usage.item_count)
            .unwrap_or(0);
        Self {
            conversation_id: None,
            paper_id: None,
            model: None,
            context_window: view.budget.context_window,
            output_reserve_tokens: view.budget.output_reserve_tokens(),
            threshold_tokens: view.budget.threshold_tokens,
            input_budget_tokens: view.budget.input_budget,
            history_budget_tokens: view.history_budget_tokens,
            safety_margin_tokens: view.budget.safety_margin_tokens,
            retain_tail_tokens: view.budget.retain_tail,
            estimated_input_tokens: view.estimated_input_tokens,
            tool_schema_tokens: view.tool_schema_tokens,
            actual_prompt_tokens: None,
            usage_ratio: view.usage_ratio,
            threshold_ratio: view.threshold_ratio,
            compacting: false,
            layers: view.census(),
            latest_checkpoint: None,
            memory_count,
            compaction_status: None,
            memory_enabled: None,
            used_memory_ids: Vec::new(),
        }
    }

    pub fn with_identity(
        mut self,
        conversation_id: Option<String>,
        paper_id: Option<String>,
        model: Option<String>,
    ) -> Self {
        self.conversation_id = conversation_id;
        self.paper_id = paper_id;
        self.model = model;
        self
    }

    pub fn with_actual_prompt_tokens(mut self, prompt_tokens: u64) -> Self {
        self.actual_prompt_tokens = Some(prompt_tokens);
        self.recalculate_ratios();
        self
    }

    pub fn with_budget(mut self, policy: &BudgetPolicy) -> Self {
        self.context_window = policy.context_window;
        self.output_reserve_tokens = policy.output_reserve_tokens();
        self.threshold_tokens = policy.threshold_tokens;
        self.input_budget_tokens = policy.input_budget;
        if self.layers.is_empty() {
            self.history_budget_tokens = policy.history_budget;
        }
        self.safety_margin_tokens = policy.safety_margin_tokens;
        self.retain_tail_tokens = policy.retain_tail;
        self.recalculate_ratios();
        self
    }

    pub fn with_compaction_state(
        mut self,
        compacting: bool,
        latest_checkpoint: Option<ContextCheckpointSummary>,
    ) -> Self {
        self.compacting = compacting;
        self.compaction_status = Some(if compacting {
            "running".to_owned()
        } else if latest_checkpoint.is_some() {
            "completed".to_owned()
        } else {
            "idle".to_owned()
        });
        self.latest_checkpoint = latest_checkpoint;
        self
    }

    pub fn with_compaction_status(mut self, status: Option<&str>) -> Self {
        self.compaction_status = status.map(str::to_owned);
        self
    }

    pub fn with_memory_state(mut self, enabled: bool, used_memory_ids: Vec<String>) -> Self {
        self.memory_enabled = Some(enabled);
        self.used_memory_ids = used_memory_ids;
        self
    }

    pub fn with_memory_count(mut self, memory_count: usize) -> Self {
        self.memory_count = u32::try_from(memory_count).unwrap_or(u32::MAX);
        self
    }

    fn recalculate_ratios(&mut self) {
        let used = self
            .actual_prompt_tokens
            .unwrap_or(self.estimated_input_tokens);
        let effective_window = self
            .context_window
            .filter(|value| *value > 0)
            .map(u64::from)
            .unwrap_or(self.threshold_tokens);
        self.usage_ratio = ratio(used, effective_window);
        self.threshold_ratio = ratio(used, self.threshold_tokens);
    }
}

pub fn project_context(
    input: &ContextProjectionInput,
    policy: &BudgetPolicy,
    anchor: &UsageAnchor,
) -> ContextView {
    let layers = ContextLayerKind::ALL
        .into_iter()
        .map(|kind| build_layer(kind, input, anchor))
        .collect::<Vec<_>>();
    let raw_tool_schema_tokens = input.tool_schema_tokens;
    let tool_schema_tokens = anchor.scale_estimate(raw_tool_schema_tokens);
    let non_history_overhead = layers
        .iter()
        .filter(|layer| !layer.kind.uses_history_budget())
        .map(|layer| layer.usage.tokens)
        .fold(tool_schema_tokens, u64::saturating_add);
    let history_budget_tokens =
        anchor.apply_overflow_pressure(policy.history_budget_for_overhead(non_history_overhead));
    let estimated_history_tokens = layers
        .iter()
        .filter(|layer| layer.kind.uses_history_budget())
        .map(|layer| layer.usage.tokens)
        .fold(0u64, u64::saturating_add);
    let estimated_input_tokens = layers
        .iter()
        .map(|layer| layer.usage.tokens)
        .fold(tool_schema_tokens, u64::saturating_add);
    let usage_ratio = ratio(estimated_input_tokens, policy.effective_window_tokens());
    let threshold_ratio = ratio(estimated_input_tokens, policy.threshold_tokens);

    ContextView {
        budget: *policy,
        layers,
        raw_tool_schema_tokens,
        tool_schema_tokens,
        estimated_input_tokens,
        estimated_history_tokens,
        history_budget_tokens,
        usage_ratio,
        threshold_ratio,
    }
}

fn build_layer(
    kind: ContextLayerKind,
    input: &ContextProjectionInput,
    anchor: &UsageAnchor,
) -> ContextLayer {
    match kind {
        ContextLayerKind::System => text_layer(kind, input.system_prefix.clone(), anchor),
        ContextLayerKind::Paper => text_layer(kind, input.paper_workspace.clone(), anchor),
        ContextLayerKind::PinnedState => text_layer(kind, input.pinned_state.clone(), anchor),
        ContextLayerKind::Memory => item_layer(kind, &input.memories, false, anchor),
        ContextLayerKind::Compaction => {
            optional_text_layer(kind, input.compaction_checkpoint.as_deref(), anchor)
        }
        ContextLayerKind::RecentHistory => item_layer(kind, &input.recent_history, true, anchor),
        ContextLayerKind::CurrentTurn => text_layer(kind, input.current_turn.clone(), anchor),
    }
}

fn text_layer(kind: ContextLayerKind, content: String, anchor: &UsageAnchor) -> ContextLayer {
    let raw_tokens = estimate_text_tokens(&content);
    let item_count = u32::from(!content.trim().is_empty());
    layer_from_tokens(kind, content, raw_tokens, item_count, anchor)
}

fn optional_text_layer(
    kind: ContextLayerKind,
    content: Option<&str>,
    anchor: &UsageAnchor,
) -> ContextLayer {
    let content = content.unwrap_or_default();
    let raw_tokens = estimate_text_tokens(content);
    let item_count = u32::from(!content.trim().is_empty());
    layer_from_tokens(kind, content.to_owned(), raw_tokens, item_count, anchor)
}

fn item_layer(
    kind: ContextLayerKind,
    items: &[String],
    count_message_overhead: bool,
    anchor: &UsageAnchor,
) -> ContextLayer {
    let items = items
        .iter()
        .map(String::as_str)
        .filter(|item| !item.trim().is_empty())
        .collect::<Vec<_>>();
    let content = items.join("\n");
    let raw_tokens = if count_message_overhead {
        items
            .iter()
            .map(|item| estimate_message_text_tokens(item))
            .fold(0u64, u64::saturating_add)
    } else {
        estimate_text_tokens(&content)
    };
    let item_count = u32::try_from(items.len()).unwrap_or(u32::MAX);
    layer_from_tokens(kind, content, raw_tokens, item_count, anchor)
}

fn layer_from_tokens(
    kind: ContextLayerKind,
    content: String,
    raw_tokens: u64,
    item_count: u32,
    anchor: &UsageAnchor,
) -> ContextLayer {
    let tokens = anchor.scale_estimate(raw_tokens);
    ContextLayer {
        kind,
        content,
        usage: ContextLayerUsage {
            kind,
            tokens,
            raw_tokens,
            item_count,
        },
    }
}

fn ratio(numerator: u64, denominator: u64) -> f64 {
    if denominator == 0 {
        0.0
    } else {
        numerator as f64 / denominator as f64
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn sample_input() -> ContextProjectionInput {
        ContextProjectionInput {
            system_prefix: "You are a careful paper reading agent.".to_owned(),
            paper_workspace: "Paper: Attention Is All You Need".to_owned(),
            pinned_state: "Goal: explain the method from the paper only.".to_owned(),
            memories: vec![
                "User prefers concise Chinese answers".to_owned(),
                "The paper evaluates translation quality".to_owned(),
            ],
            compaction_checkpoint: Some("Earlier discussion covered section 3.".to_owned()),
            recent_history: vec![
                "User: Summarize the method.".to_owned(),
                "Assistant: The paper uses self-attention.".to_owned(),
            ],
            current_turn: "What evidence supports this claim?".to_owned(),
            tool_schema_tokens: 400,
        }
    }

    #[test]
    fn layers_always_follow_canonical_stable_prefix_order() {
        let input = sample_input();
        let policy = BudgetPolicy::from_limits(Some(131_072), Some(8_192));
        let view = project_context(&input, &policy, &UsageAnchor::default());
        let kinds = view
            .layers
            .iter()
            .map(|layer| layer.kind)
            .collect::<Vec<_>>();
        assert_eq!(kinds, ContextLayerKind::ALL);
        assert_eq!(kinds[0], ContextLayerKind::System);
        assert_eq!(kinds[1], ContextLayerKind::Paper);
        assert_eq!(kinds[2], ContextLayerKind::PinnedState);
        assert!(kinds[0].is_cache_stable_prefix());
        assert!(kinds[1].is_cache_stable_prefix());
        assert!(!kinds[2].is_cache_stable_prefix());
    }

    #[test]
    fn projection_computes_layer_census_history_budget_and_ratio() {
        let input = sample_input();
        let policy = BudgetPolicy::from_limits(Some(131_072), Some(8_192));
        let view = project_context(&input, &policy, &UsageAnchor::default());

        assert_eq!(view.layers.len(), ContextLayerKind::ALL.len());
        assert_eq!(view.tool_schema_tokens, 400);
        assert_eq!(view.raw_tool_schema_tokens, 400);
        assert_eq!(
            view.layer(ContextLayerKind::System)
                .unwrap()
                .usage
                .raw_tokens,
            estimate_text_tokens(&input.system_prefix)
        );
        assert_eq!(
            view.layer(ContextLayerKind::RecentHistory)
                .unwrap()
                .usage
                .raw_tokens,
            input
                .recent_history
                .iter()
                .map(|item| estimate_message_text_tokens(item))
                .sum::<u64>()
        );
        assert_eq!(
            view.layer(ContextLayerKind::Memory)
                .unwrap()
                .usage
                .item_count,
            2
        );
        assert_eq!(
            view.layer(ContextLayerKind::RecentHistory)
                .unwrap()
                .usage
                .item_count,
            2
        );
        assert_eq!(
            view.layer(ContextLayerKind::Compaction)
                .unwrap()
                .usage
                .item_count,
            1
        );

        let layer_total = view
            .layers
            .iter()
            .map(|layer| layer.usage.tokens)
            .sum::<u64>();
        assert_eq!(view.estimated_input_tokens, layer_total + 400);
        let history_total = view
            .layers
            .iter()
            .filter(|layer| layer.kind.uses_history_budget())
            .map(|layer| layer.usage.tokens)
            .sum::<u64>();
        assert_eq!(view.estimated_history_tokens, history_total);

        let overhead = view
            .layers
            .iter()
            .filter(|layer| !layer.kind.uses_history_budget())
            .map(|layer| layer.usage.tokens)
            .sum::<u64>()
            + view.tool_schema_tokens;
        assert_eq!(
            view.history_budget_tokens,
            policy.history_budget_for_overhead(overhead)
        );
        assert!((view.usage_ratio - view.estimated_input_tokens as f64 / 131_072.0).abs() < 1e-12);
        assert!(
            (view.threshold_ratio
                - view.estimated_input_tokens as f64 / policy.threshold_tokens as f64)
                .abs()
                < 1e-12
        );
    }

    #[test]
    fn empty_input_produces_zero_census_without_nan_or_overflow() {
        let policy = BudgetPolicy::from_limits(Some(8_192), None);
        let view = project_context(
            &ContextProjectionInput::default(),
            &policy,
            &UsageAnchor::default(),
        );
        assert_eq!(view.layers.len(), 7);
        assert_eq!(view.estimated_input_tokens, 0);
        assert_eq!(view.estimated_history_tokens, 0);
        assert_eq!(view.usage_ratio, 0.0);
        assert_eq!(view.threshold_ratio, 0.0);
        assert!(view.usage_ratio.is_finite());
        assert!(view.layers.iter().all(|layer| layer.usage.tokens == 0));
    }

    #[test]
    fn usage_anchor_calibrates_projection_and_overflow_budget() {
        let input = sample_input();
        let policy = BudgetPolicy::from_limits(Some(131_072), Some(8_192));
        let mut anchor = UsageAnchor::default();
        anchor.observe(100, 200);
        let view = project_context(&input, &policy, &anchor);

        for layer in &view.layers {
            assert_eq!(layer.usage.tokens, layer.usage.raw_tokens * 2);
        }
        assert_eq!(view.tool_schema_tokens, 800);
        let overhead = view
            .layers
            .iter()
            .filter(|layer| !layer.kind.uses_history_budget())
            .map(|layer| layer.usage.tokens)
            .sum::<u64>()
            + view.tool_schema_tokens;
        let unpressured = policy.history_budget_for_overhead(overhead);
        assert_eq!(view.history_budget_tokens, unpressured);

        anchor.record_overflow();
        let pressured = project_context(&input, &policy, &anchor);
        assert_eq!(
            pressured.history_budget_tokens,
            anchor.apply_overflow_pressure(unpressured)
        );
        assert!(pressured.history_budget_tokens < unpressured);
    }

    #[test]
    fn tiny_window_projection_keeps_positive_history_budget() {
        for window in [1_u32, 2, 16, 1_024] {
            let policy = BudgetPolicy::from_limits(Some(window), None);
            let view = project_context(
                &ContextProjectionInput::default(),
                &policy,
                &UsageAnchor::default(),
            );
            assert!(view.history_budget_tokens > 0, "window {window}");
            assert!(view.history_budget_tokens <= view.budget.input_budget);

            let populated = project_context(&sample_input(), &policy, &UsageAnchor::default());
            assert!(populated.history_budget_tokens <= populated.budget.input_budget);
        }
    }

    #[test]
    fn context_status_serializes_camel_case_and_runtime_fields() {
        let input = sample_input();
        let policy = BudgetPolicy::from_limits(Some(131_072), Some(8_192));
        let view = project_context(&input, &policy, &UsageAnchor::default());
        let checkpoint = ContextCheckpointSummary {
            id: "compact-1".to_owned(),
            summary: "Earlier discussion summary".to_owned(),
            up_to_index: 12,
            covered_message_count: 12,
            token_before: Some(80_000),
            token_after: Some(3_000),
            model: Some("test-model".to_owned()),
            created_at: "2026-12-31T18:00:00Z".to_owned(),
            status: Some("completed".to_owned()),
        };
        let status = view
            .status()
            .with_actual_prompt_tokens(20_000)
            .with_compaction_state(true, Some(checkpoint))
            .with_memory_count(9);

        assert_eq!(status.context_window, Some(131_072));
        assert_eq!(status.actual_prompt_tokens, Some(20_000));
        assert!(status.compacting);
        assert_eq!(status.memory_count, 9);
        assert!((status.usage_ratio - 20_000.0 / 131_072.0).abs() < 1e-12);
        assert_eq!(status.layers.len(), 7);

        let value = serde_json::to_value(&status).unwrap();
        assert_eq!(value["contextWindow"], json!(131_072));
        assert_eq!(value["actualPromptTokens"], json!(20_000));
        assert_eq!(value["layers"][2]["kind"], json!("pinned-state"));
        assert_eq!(value["layers"][4]["kind"], json!("compaction"));
        assert_eq!(value["latestCheckpoint"]["coveredMessageCount"], json!(12));
        assert_eq!(value["latestCheckpoint"]["tokenBefore"], json!(80_000));
        assert_eq!(value["latestCheckpoint"]["tokenAfter"], json!(3_000));
        assert_eq!(value["compacting"], json!(true));

        let restored: ContextStatus = serde_json::from_value(value).unwrap();
        assert_eq!(restored.context_window, status.context_window);
        assert_eq!(restored.actual_prompt_tokens, status.actual_prompt_tokens);
        assert_eq!(restored.layers, status.layers);
        assert_eq!(restored.latest_checkpoint, status.latest_checkpoint);
        assert!((restored.usage_ratio - status.usage_ratio).abs() < 1e-12);
        assert!((restored.threshold_ratio - status.threshold_ratio).abs() < 1e-12);
    }

    #[test]
    fn context_status_deserializes_with_defaults() {
        let status: ContextStatus = serde_json::from_str("{}").unwrap();
        assert_eq!(status, ContextStatus::default());
        assert_eq!(status.layers.len(), 0);
        assert_eq!(status.usage_ratio, 0.0);
    }

    #[test]
    fn with_budget_preserves_projected_history_budget() {
        let input = sample_input();
        let policy = BudgetPolicy::from_limits(Some(131_072), Some(8_192));
        let view = project_context(&input, &policy, &UsageAnchor::default());
        let status = view.status().with_budget(&policy);
        assert_eq!(status.history_budget_tokens, view.history_budget_tokens);
        assert!(view.history_budget_tokens < policy.history_budget);
    }
}
