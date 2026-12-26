use crate::libs::activity::readable_transcript_title;
use crate::models::domain::agent_activity::{AgentActivityStatus, ContextUsage};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct ClaudeTranscriptEvent {
    /// Transcript event discriminator.
    #[serde(rename = "type")]
    event_type: Option<String>,
    /// Official Claude Code hook lifecycle discriminator.
    hook_event_name: Option<String>,
    /// Official Notification subtype such as permission_prompt or idle_prompt.
    notification_type: Option<String>,
    /// System-event subtype used for terminal failures.
    subtype: Option<String>,
    /// Conversation message carried by user and assistant events.
    message: Option<ClaudeTranscriptMessage>,
    /// WorkBuddy stores the role directly on its message event.
    role: Option<String>,
    /// WorkBuddy stores content directly on its message event.
    content: Option<ClaudeTranscriptContent>,
    /// WorkBuddy marks generated command traffic so it cannot become a task title.
    #[serde(rename = "providerData")]
    provider_data: Option<WorkBuddyProviderData>,
    /// Claude Code marker written for API failures in persisted transcripts.
    #[serde(rename = "isApiErrorMessage", default)]
    is_api_error_message: bool,
}

#[derive(Debug, Deserialize)]
struct ClaudeTranscriptMessage {
    /// Message role supplied by the transcript protocol.
    role: String,
    /// Reason the assistant stopped its current response.
    stop_reason: Option<String>,
    /// String or block-based message content.
    content: Option<ClaudeTranscriptContent>,
    /// Exact model identifier used by the assistant response.
    model: Option<String>,
    /// Provider-reported input accounting for this response.
    usage: Option<ClaudeInputUsage>,
}

#[derive(Debug, Deserialize)]
struct ClaudeInputUsage {
    /// Uncached model input tokens.
    input_tokens: u64,
    /// Input tokens written to Claude's prompt cache.
    #[serde(default)]
    cache_creation_input_tokens: u64,
    /// Input tokens read from Claude's prompt cache.
    #[serde(default)]
    cache_read_input_tokens: u64,
}

#[derive(Debug, Deserialize)]
struct WorkBuddyProviderData {
    /// Generated slash-command events are not user-authored task descriptions.
    #[serde(rename = "skipRun", default)]
    skip_run: bool,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum ClaudeTranscriptContent {
    Text(String),
    Blocks(Vec<ClaudeTranscriptBlock>),
}

#[derive(Debug, Deserialize)]
struct ClaudeTranscriptBlock {
    /// Content-block discriminator such as tool_use or tool_result.
    #[serde(rename = "type")]
    block_type: String,
    /// Tool identifier created by a tool_use block.
    id: Option<String>,
    /// Tool name supplied by a tool_use block.
    name: Option<String>,
    /// Identifier that links a tool_result block to the request.
    tool_use_id: Option<String>,
    /// Text carried by Claude text blocks and WorkBuddy input_text blocks.
    text: Option<String>,
}

/// Maps Claude Code transcript messages to prompt, question, completion, and failure states.
pub(crate) fn claude_status_from_jsonl(
    contents: &str,
    process_running: bool,
) -> Option<AgentActivityStatus> {
    let mut status = None;
    let mut pending_question = None;

    for event in contents
        .lines()
        .filter_map(|line| serde_json::from_str::<ClaudeTranscriptEvent>(line).ok())
    {
        match event.hook_event_name.as_deref() {
            Some("PermissionRequest") => {
                status = Some(AgentActivityStatus::Waiting);
                continue;
            }
            Some("Notification")
                if matches!(
                    event.notification_type.as_deref(),
                    Some("permission_prompt" | "idle_prompt" | "elicitation_dialog")
                ) =>
            {
                status = Some(AgentActivityStatus::Waiting);
                continue;
            }
            Some("Stop") => {
                status = Some(AgentActivityStatus::Finish);
                continue;
            }
            Some("StopFailure") => {
                status = Some(AgentActivityStatus::Error);
                continue;
            }
            Some("UserPromptSubmit" | "PreToolUse" | "PostToolUse" | "PostToolUseFailure") => {
                status = Some(AgentActivityStatus::Running);
                continue;
            }
            _ => {}
        }
        if event.is_api_error_message || event.subtype.as_deref() == Some("api_error") {
            status = Some(AgentActivityStatus::Error);
            pending_question = None;
            continue;
        }
        let Some(message) = event.message else {
            continue;
        };
        match (event.event_type.as_deref(), message.role.as_str()) {
            (Some("user"), "user") => {
                let answered_question = match &message.content {
                    Some(ClaudeTranscriptContent::Blocks(blocks)) => blocks.iter().any(|block| {
                        block.block_type == "tool_result" && block.tool_use_id == pending_question
                    }),
                    Some(ClaudeTranscriptContent::Text(_)) | None => false,
                };
                if answered_question || pending_question.is_none() {
                    status = Some(AgentActivityStatus::Running);
                    if answered_question {
                        pending_question = None;
                    }
                }
            }
            (Some("assistant"), "assistant") => {
                if let Some(ClaudeTranscriptContent::Blocks(blocks)) = &message.content {
                    if let Some(question) = blocks.iter().find(|block| {
                        block.block_type == "tool_use"
                            && block.name.as_deref() == Some("AskUserQuestion")
                    }) {
                        pending_question = question.id.clone();
                        status = Some(AgentActivityStatus::Waiting);
                        continue;
                    }
                }
                status = match message.stop_reason.as_deref() {
                    Some("end_turn" | "stop_sequence") => Some(AgentActivityStatus::Finish),
                    Some("max_tokens" | "refusal") => Some(AgentActivityStatus::Error),
                    Some("tool_use") | None => Some(AgentActivityStatus::Running),
                    Some(_) => status,
                };
            }
            _ => {}
        }
    }

    match status {
        Some(AgentActivityStatus::Running | AgentActivityStatus::Waiting) if !process_running => {
            Some(AgentActivityStatus::Error)
        }
        value => value,
    }
}

/// Restricts estimates to model families with a documented context-window size.
fn claude_model_window_tokens(model: &str) -> Option<u64> {
    const ONE_MILLION_MODELS: &[&str] = &[
        "claude-sonnet-4-6",
        "claude-sonnet-5",
        "claude-opus-4-6",
        "claude-opus-4-7",
        "claude-opus-4-8",
        "claude-opus-5",
        "claude-mythos",
        "claude-fable",
    ];
    const TWO_HUNDRED_THOUSAND_MODELS: &[&str] = &[
        "claude-3-",
        "claude-haiku-4-5",
        "claude-sonnet-4-5",
        "claude-sonnet-4-",
        "claude-opus-4-5",
        "claude-opus-4-",
    ];

    if ONE_MILLION_MODELS
        .iter()
        .any(|prefix| model.starts_with(prefix))
    {
        Some(1_000_000)
    } else if TWO_HUNDRED_THOUSAND_MODELS
        .iter()
        .any(|prefix| model.starts_with(prefix))
    {
        Some(200_000)
    } else {
        None
    }
}

/// Claude reports cached input separately, but all three input categories occupy context.
pub(crate) fn claude_context_usage_from_jsonl(contents: &str) -> Option<ContextUsage> {
    let mut latest = None;
    for event in contents
        .lines()
        .filter_map(|line| serde_json::from_str::<ClaudeTranscriptEvent>(line).ok())
    {
        if event.subtype.as_deref() == Some("compact_boundary") {
            latest = None;
        }
        if event.event_type.as_deref() != Some("assistant") {
            continue;
        }
        let Some(message) = event.message else {
            continue;
        };
        latest = message
            .usage
            .zip(
                message
                    .model
                    .as_deref()
                    .and_then(claude_model_window_tokens),
            )
            .map(|(usage, window_tokens)| ContextUsage {
                used_tokens: usage
                    .input_tokens
                    .saturating_add(usage.cache_creation_input_tokens)
                    .saturating_add(usage.cache_read_input_tokens),
                window_tokens,
            });
    }
    latest
}

/// Extracts the first user-authored prompt while ignoring generated command traffic.
pub(crate) fn transcript_title_from_jsonl(contents: &str) -> Option<String> {
    contents
        .lines()
        .filter_map(|line| serde_json::from_str::<ClaudeTranscriptEvent>(line).ok())
        .filter(|event| {
            !event
                .provider_data
                .as_ref()
                .is_some_and(|data| data.skip_run)
        })
        .find_map(|event| {
            let (role, content) = match event.message {
                Some(message) => (Some(message.role), message.content),
                None => (event.role, event.content),
            };
            if role.as_deref() != Some("user") {
                return None;
            }
            match content? {
                ClaudeTranscriptContent::Text(text) => readable_transcript_title(&text),
                ClaudeTranscriptContent::Blocks(blocks) => blocks.into_iter().find_map(|block| {
                    matches!(block.block_type.as_str(), "text" | "input_text")
                        .then_some(block.text)
                        .flatten()
                        .and_then(|text| readable_transcript_title(&text))
                }),
            }
        })
}
