use std::{collections::HashMap, time::Duration};

use futures::StreamExt;
use rig::{
    Agent, AgentBuilder,
    agent::{CompletionCall, MultiTurnStreamItem},
    completion::{Effort, GenerationOptions, Message, OnUnsupported, PromptError, Reasoning},
    message::{
        AssistantContent, ImageDetail, ImageMediaType, MimeType, ToolCall, ToolResultContent,
        UserContent,
    },
    operation::Completion,
    streaming::{Item, PartKind, StreamEvent},
    tool::DynamicTool,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::watch;

use crate::{AiError, AiErrorCategory, AiProviderConfig, AiProviderType, client::map_rig_error};

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AgentReasoningLevel {
    Off,
    #[default]
    Low,
    Medium,
    High,
}

impl AgentReasoningLevel {
    fn to_generation_options(self) -> GenerationOptions {
        let reasoning = match self {
            Self::Off => Reasoning::Off,
            Self::Low => Reasoning::Effort(Effort::Low),
            Self::Medium => Reasoning::Effort(Effort::Medium),
            Self::High => Reasoning::Effort(Effort::High),
        };
        GenerationOptions::default()
            .reasoning(reasoning)
            .on_unsupported(OnUnsupported::Ignore)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentPromptImage {
    pub data_base64: String,
    #[serde(default = "default_image_media_type")]
    pub media_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

fn default_image_media_type() -> String {
    "image/png".to_owned()
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AgentRunResult {
    pub final_text: String,
    pub usage: Value,
    #[serde(default)]
    pub transcript: Vec<Value>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(
    tag = "type",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum AgentAiEvent {
    StepStart,
    TextStart {
        id: String,
    },
    TextDelta {
        id: String,
        delta: String,
    },
    TextEnd {
        id: String,
    },
    ReasoningStart {
        id: String,
    },
    ReasoningDelta {
        id: String,
        delta: String,
    },
    ReasoningEnd {
        id: String,
    },
    ToolInputStart {
        tool_call_id: String,
        tool_name: String,
    },
    ToolInputDelta {
        tool_call_id: String,
        delta: String,
    },
    ToolInputAvailable {
        tool_call_id: String,
        tool_name: String,
        input: Value,
    },
    ToolOutputAvailable {
        tool_call_id: String,
        tool_name: String,
        output: Value,
    },
    ToolOutputError {
        tool_call_id: String,
        tool_name: String,
        error_text: String,
    },
}

fn image_media_type(value: &str) -> Option<ImageMediaType> {
    let normalized = value.trim().to_ascii_lowercase();
    ImageMediaType::from_mime_type(&normalized).or(match normalized.as_str() {
        "image/jpg" => Some(ImageMediaType::JPEG),
        _ => None,
    })
}

pub fn build_prompt_message(text: &str, images: &[AgentPromptImage]) -> Message {
    let mut content = vec![UserContent::text(text)];
    for image in images {
        if image.data_base64.trim().is_empty() {
            continue;
        }
        content.push(UserContent::image_base64(
            image.data_base64.trim().to_owned(),
            image_media_type(&image.media_type),
            Some(ImageDetail::Auto),
        ));
    }
    Message::User { content }
}

fn build_agent<M>(
    model: M,
    preamble: &str,
    tools: Vec<DynamicTool>,
    reasoning: AgentReasoningLevel,
) -> Agent
where
    M: Into<rig::DynModel<Completion>>,
{
    AgentBuilder::new(model)
        .preamble(preamble.to_owned())
        .dynamic_tools(tools)
        .options(reasoning.to_generation_options())
        .temperature(0.2)
        .build()
}

fn make_model(
    config: &AiProviderConfig,
    shared: dailypaper_net::SharedClient,
    preamble: &str,
    tools: Vec<DynamicTool>,
    reasoning: AgentReasoningLevel,
) -> Agent {
    let transport = crate::client::build_transport(&config.base_url, shared);
    match config.provider_type {
        AiProviderType::OpenAiCompatible => {
            let client = rig::providers::openai::OpenAIConfig::new(config.api_key.clone())
                .with_base_url(config.base_url.clone())
                .connect(transport);
            build_agent(
                client.responses(config.model.clone()),
                preamble,
                tools,
                reasoning,
            )
        }
        AiProviderType::Anthropic => {
            let client = rig::providers::anthropic::AnthropicConfig::new(config.api_key.clone())
                .with_base_url(config.base_url.clone())
                .connect(transport);
            build_agent(
                client.completion(config.model.clone()),
                preamble,
                tools,
                reasoning,
            )
        }
        AiProviderType::Gemini => {
            let client = rig::providers::gemini::GeminiConfig::new(config.api_key.clone())
                .with_base_url(config.base_url.clone())
                .connect(transport);
            build_agent(
                client.completion(config.model.clone()),
                preamble,
                tools,
                reasoning,
            )
        }
    }
}

fn map_prompt_error(error: &PromptError) -> AiError {
    match error {
        PromptError::Provider(error) => map_rig_error(error, "论文阅读 Agent"),
        PromptError::Cancelled { .. } => AiError::new(AiErrorCategory::Cancelled, "已取消生成"),
        PromptError::MaxTurns { max_turns, .. } => AiError::new(
            AiErrorCategory::Input,
            format!("Agent 已达到最大步数限制（{max_turns} 步）"),
        ),
        other => AiError::new(
            AiErrorCategory::Unknown,
            format!("论文阅读 Agent 执行失败：{}", other),
        ),
    }
}

fn tool_output_value(content: &[ToolResultContent]) -> Value {
    let mut values = Vec::new();
    for item in content {
        match item {
            ToolResultContent::Json { value } => values.push(value.clone()),
            ToolResultContent::Text(text) => values.push(Value::String(text.text.clone())),
            ToolResultContent::Image(image) => values.push(json!({
                "type": "image",
                "mediaType": image.media_type.as_ref().map(MimeType::to_mime_type),
            })),
        }
    }
    match values.len() {
        0 => Value::Null,
        1 => values.pop().unwrap_or(Value::Null),
        _ => Value::Array(values),
    }
}

fn emit_tool_call(
    call: &ToolCall,
    emitted: &mut std::collections::HashSet<String>,
    on_event: &(dyn Fn(AgentAiEvent) + Send + Sync),
) {
    let call_id = call.id.to_string();
    if !emitted.insert(call_id.clone()) {
        return;
    }
    let tool_name = call.function.name.to_string();
    let raw_arguments = call.function.raw_arguments();
    on_event(AgentAiEvent::ToolInputStart {
        tool_call_id: call_id.clone(),
        tool_name: tool_name.clone(),
    });
    if !raw_arguments.is_empty() {
        on_event(AgentAiEvent::ToolInputDelta {
            tool_call_id: call_id.clone(),
            delta: raw_arguments,
        });
    }
    on_event(AgentAiEvent::ToolInputAvailable {
        tool_call_id: call_id,
        tool_name,
        input: Value::Object(call.function.arguments.clone()),
    });
}

fn transcript_values(response: &rig::agent::PromptResponse) -> Vec<Value> {
    response
        .messages
        .iter()
        .filter_map(|message| serde_json::to_value(message).ok())
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub async fn run_agent_stream(
    config: &AiProviderConfig,
    preamble: &str,
    history: Vec<Message>,
    prompt: Message,
    tools: Vec<DynamicTool>,
    reasoning: AgentReasoningLevel,
    max_turns: usize,
    timeout: Option<Duration>,
    mut cancel: watch::Receiver<bool>,
    on_event: &(dyn Fn(AgentAiEvent) + Send + Sync),
) -> Result<AgentRunResult, AiError> {
    let future = run_agent_stream_inner(
        config,
        preamble,
        history,
        prompt,
        tools,
        reasoning,
        max_turns,
        &mut cancel,
        on_event,
    );
    match timeout {
        Some(timeout) => tokio::time::timeout(timeout, future)
            .await
            .map_err(|_| AiError::new(AiErrorCategory::Connection, "论文阅读 Agent 运行超时"))?,
        None => future.await,
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_agent_stream_inner(
    config: &AiProviderConfig,
    preamble: &str,
    history: Vec<Message>,
    prompt: Message,
    tools: Vec<DynamicTool>,
    reasoning: AgentReasoningLevel,
    max_turns: usize,
    cancel: &mut watch::Receiver<bool>,
    on_event: &(dyn Fn(AgentAiEvent) + Send + Sync),
) -> Result<AgentRunResult, AiError> {
    config.validate()?;
    if *cancel.borrow() {
        return Err(AiError::new(AiErrorCategory::Cancelled, "已取消生成"));
    }
    let agent = make_model(
        config,
        crate::client::shared_http_client(),
        preamble,
        tools,
        reasoning,
    );
    let mut stream = agent
        .prompt(prompt)
        .history(history)
        .max_turns(max_turns.max(1))
        .stream();

    let mut turn = 0usize;
    let mut current_turn_started = false;
    let mut part_ids: HashMap<(usize, usize), String> = HashMap::new();
    let mut emitted_calls: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut final_result: Option<AgentRunResult> = None;

    loop {
        let item = tokio::select! {
            biased;
            changed = cancel.changed() => {
                if changed.is_err() || *cancel.borrow() {
                    return Err(AiError::new(AiErrorCategory::Cancelled, "已取消生成"));
                }
                continue;
            }
            item = stream.next() => item,
        };
        let Some(item) = item else {
            break;
        };
        let item = item.map_err(|error| map_prompt_error(&error))?;
        match item {
            MultiTurnStreamItem::StreamAssistantItem(Item::Event(event)) => {
                if !current_turn_started {
                    current_turn_started = true;
                    on_event(AgentAiEvent::StepStart);
                }
                match event {
                    StreamEvent::Start { part, kind, name } => match kind {
                        PartKind::Text => {
                            let id = format!("text-{turn}-{}", part.index());
                            part_ids.insert((turn, part.index()), id.clone());
                            on_event(AgentAiEvent::TextStart { id });
                        }
                        PartKind::Reasoning => {
                            let id = format!("reasoning-{turn}-{}", part.index());
                            part_ids.insert((turn, part.index()), id.clone());
                            on_event(AgentAiEvent::ReasoningStart { id });
                        }
                        PartKind::ToolCall => {
                            let _ = name;
                        }
                        _ => {}
                    },
                    StreamEvent::Text { part, text } => {
                        if let Some(id) = part_ids.get(&(turn, part.index())) {
                            on_event(AgentAiEvent::TextDelta {
                                id: id.clone(),
                                delta: text,
                            });
                        }
                    }
                    StreamEvent::Reasoning { part, text } => {
                        if let Some(id) = part_ids.get(&(turn, part.index())) {
                            on_event(AgentAiEvent::ReasoningDelta {
                                id: id.clone(),
                                delta: text,
                            });
                        }
                    }
                    StreamEvent::Arguments { part, json } => {
                        let _ = (part, json);
                    }
                    StreamEvent::End { part, content } => match content {
                        AssistantContent::Text(_) => {
                            if let Some(id) = part_ids.remove(&(turn, part.index())) {
                                on_event(AgentAiEvent::TextEnd { id });
                            }
                        }
                        AssistantContent::Reasoning(_) => {
                            if let Some(id) = part_ids.remove(&(turn, part.index())) {
                                on_event(AgentAiEvent::ReasoningEnd { id });
                            }
                        }
                        AssistantContent::ToolCall(call) => {
                            emit_tool_call(&call, &mut emitted_calls, on_event);
                        }
                        _ => {}
                    },
                }
            }
            MultiTurnStreamItem::ToolCall { tool_call } => {
                emit_tool_call(&tool_call, &mut emitted_calls, on_event);
            }
            MultiTurnStreamItem::ToolResult { tool_result } => {
                let call_id = tool_result.call.to_string();
                let tool_name = tool_result.name.to_string();
                let output = tool_output_value(&tool_result.content);
                if tool_result.is_error {
                    on_event(AgentAiEvent::ToolOutputError {
                        tool_call_id: call_id,
                        tool_name,
                        error_text: output
                            .as_str()
                            .map(ToOwned::to_owned)
                            .unwrap_or_else(|| output.to_string()),
                    });
                } else {
                    on_event(AgentAiEvent::ToolOutputAvailable {
                        tool_call_id: call_id,
                        tool_name,
                        output,
                    });
                }
            }
            MultiTurnStreamItem::CompletionCall(CompletionCall { call_index, .. }) => {
                turn = call_index + 1;
                current_turn_started = false;
                part_ids.clear();
            }
            MultiTurnStreamItem::FinalResponse(response) => {
                let usage = serde_json::to_value(response.usage).unwrap_or_else(|_| json!({}));
                let transcript = transcript_values(&response);
                final_result = Some(AgentRunResult {
                    final_text: response.output(),
                    usage,
                    transcript,
                });
            }
            _ => {}
        }
    }

    final_result
        .ok_or_else(|| AiError::new(AiErrorCategory::Unknown, "论文阅读 Agent 未返回最终结果"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rig::completion::{Effort, OnUnsupported, Reasoning};

    #[test]
    fn reasoning_levels_map_to_generation_options() {
        let cases = [
            (AgentReasoningLevel::Off, Reasoning::Off),
            (AgentReasoningLevel::Low, Reasoning::Effort(Effort::Low)),
            (
                AgentReasoningLevel::Medium,
                Reasoning::Effort(Effort::Medium),
            ),
            (AgentReasoningLevel::High, Reasoning::Effort(Effort::High)),
        ];
        for (level, expected) in cases {
            let options = level.to_generation_options();
            assert_eq!(options.reasoning, Some(expected));
            assert_eq!(options.on_unsupported, Some(OnUnsupported::Ignore));
        }
    }

    #[test]
    fn prompt_errors_classify_cancellation_and_max_turns() {
        let cancelled = map_prompt_error(&PromptError::Cancelled {
            chat_history: Vec::new(),
            reason: "user stopped".to_owned(),
        });
        assert_eq!(cancelled.category, AiErrorCategory::Cancelled);
        assert_eq!(cancelled.message, "已取消生成");

        let max_turns = map_prompt_error(&PromptError::MaxTurns {
            max_turns: 7,
            chat_history: Vec::new(),
            prompt: Message::user("continue"),
        });
        assert_eq!(max_turns.category, AiErrorCategory::Input);
        assert!(max_turns.message.contains("7"));
    }
}
