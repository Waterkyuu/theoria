use crate::models::domain::agent_activity::{AgentActivityStatus, ContextUsage};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Deserialize)]
struct CodexRolloutEvent {
    /// Structured payload written by Codex for one rollout event.
    payload: Option<CodexRolloutPayload>,
    /// Official App Server notification method when protocol events are persisted.
    method: Option<String>,
    /// Official App Server notification parameters.
    params: Option<CodexNotificationParams>,
}

#[derive(Debug, Deserialize)]
struct CodexRolloutPayload {
    /// Event or response-item discriminator.
    #[serde(rename = "type")]
    event_type: String,
    /// Tool name when the response item invokes a tool.
    name: Option<String>,
    /// Identifier that pairs a tool invocation with its output.
    call_id: Option<String>,
    /// Token accounting attached to a token_count event.
    info: Option<CodexTokenInfo>,
}

#[derive(Debug, Deserialize)]
struct CodexTokenInfo {
    /// Most recent model call rather than all tokens spent by the thread.
    last_token_usage: Option<CodexLastTokenUsage>,
    /// Effective input context capacity reported by the runtime.
    model_context_window: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct CodexLastTokenUsage {
    /// Current model input, including cached input tokens.
    input_tokens: u64,
}

#[derive(Debug, Deserialize)]
struct CodexNotificationParams {
    /// Current thread lifecycle for thread/status/changed notifications.
    status: Option<CodexThreadStatus>,
    /// Current or terminal turn lifecycle for turn notifications.
    turn: Option<CodexTurnStatus>,
}

#[derive(Debug, Deserialize)]
struct CodexThreadStatus {
    /// Thread lifecycle discriminator such as active or systemError.
    #[serde(rename = "type")]
    status_type: String,
    /// Reasons an active turn cannot proceed without the user.
    #[serde(rename = "activeFlags", default)]
    active_flags: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct CodexTurnStatus {
    /// Official turn lifecycle such as inProgress, completed, interrupted, or failed.
    status: String,
}

/// Maps persisted Codex turn events to the official shared board lifecycle.
pub(crate) fn codex_status_from_jsonl(
    contents: &str,
    process_running: bool,
) -> Option<AgentActivityStatus> {
    let mut status = None;
    let mut pending_user_input = None;

    for event in contents
        .lines()
        .filter_map(|line| serde_json::from_str::<CodexRolloutEvent>(line).ok())
    {
        match event.method.as_deref() {
            Some("thread/status/changed") => {
                if let Some(thread_status) = event
                    .params
                    .as_ref()
                    .and_then(|params| params.status.as_ref())
                {
                    status = match thread_status.status_type.as_str() {
                        "active"
                            if thread_status.active_flags.iter().any(|flag| {
                                matches!(flag.as_str(), "waitingOnApproval" | "waitingOnUserInput")
                            }) =>
                        {
                            Some(AgentActivityStatus::Waiting)
                        }
                        "active" => Some(AgentActivityStatus::Running),
                        "idle" => Some(AgentActivityStatus::Finish),
                        "systemError" => Some(AgentActivityStatus::Error),
                        _ => status,
                    };
                }
                continue;
            }
            Some("turn/started") => {
                status = Some(AgentActivityStatus::Running);
                continue;
            }
            Some("turn/completed") => {
                status = match event
                    .params
                    .as_ref()
                    .and_then(|params| params.turn.as_ref())
                    .map(|turn| turn.status.as_str())
                {
                    Some("completed") => Some(AgentActivityStatus::Finish),
                    Some("interrupted" | "failed") => Some(AgentActivityStatus::Error),
                    Some("inProgress") => Some(AgentActivityStatus::Running),
                    _ => status,
                };
                continue;
            }
            _ => {}
        }
        let Some(payload) = event.payload else {
            continue;
        };
        match payload.event_type.as_str() {
            "task_started" => {
                status = Some(AgentActivityStatus::Running);
                pending_user_input = None;
            }
            "function_call" | "custom_tool_call"
                if payload.name.as_deref() == Some("request_user_input") =>
            {
                status = Some(AgentActivityStatus::Waiting);
                pending_user_input = payload.call_id;
            }
            "function_call_output" | "custom_tool_call_output"
                if payload.call_id == pending_user_input =>
            {
                status = Some(AgentActivityStatus::Running);
                pending_user_input = None;
            }
            "task_complete" => {
                status = Some(AgentActivityStatus::Finish);
                pending_user_input = None;
            }
            "turn_aborted" => {
                status = Some(AgentActivityStatus::Error);
                pending_user_input = None;
            }
            "reasoning"
            | "agent_reasoning"
            | "agent_message"
            | "message"
            | "token_count"
            | "function_call"
            | "custom_tool_call"
            | "function_call_output"
            | "custom_tool_call_output"
                if status.is_none() =>
            {
                status = Some(AgentActivityStatus::Running);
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

/// Uses only recent model calls, so cumulative spend never masquerades as context occupancy.
pub(crate) fn codex_context_usage_from_jsonl(contents: &str) -> Option<ContextUsage> {
    let mut latest = None;
    for event in contents
        .lines()
        .filter_map(|line| serde_json::from_str::<CodexRolloutEvent>(line).ok())
    {
        let Some(payload) = event.payload else {
            continue;
        };
        if payload.event_type == "context_compacted" {
            latest = None;
        }
        if payload.event_type != "token_count" {
            continue;
        }
        let Some(info) = payload.info else {
            continue;
        };
        latest = info.last_token_usage.and_then(|usage| {
            let window_tokens = info.model_context_window.filter(|window| *window > 0)?;
            Some(ContextUsage {
                used_tokens: usage.input_tokens,
                window_tokens,
            })
        });
    }
    latest
}

/// Resolves only titles for already bounded rollout paths without exposing thread identifiers.
pub(crate) fn codex_titles_by_rollout_path(
    database_path: &Path,
    rollout_paths: &[PathBuf],
) -> HashMap<PathBuf, String> {
    let Ok(database) = Connection::open_with_flags(
        database_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) else {
        return HashMap::new();
    };
    let Ok(mut statement) = database.prepare(
        "SELECT COALESCE(NULLIF(TRIM(name), ''), NULLIF(TRIM(title), '')) \
         FROM threads WHERE rollout_path = ?1 LIMIT 1",
    ) else {
        return HashMap::new();
    };
    let mut titles = HashMap::new();

    for path in rollout_paths {
        let title = statement
            .query_row([path.to_string_lossy().as_ref()], |row| {
                row.get::<_, Option<String>>(0)
            })
            .optional();
        if let Ok(Some(Some(title))) = title {
            // A manual Codex rename takes precedence through the query's name/title ordering.
            titles.insert(path.clone(), title);
        }
    }

    titles
}
