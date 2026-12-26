//! Work task API for the native TSX desktop.
use crate::{
    adapters::process::SystemAgentProcessAdapter,
    domain::{agent_kind::AgentKind, task::TaskDetail},
    error::AppError,
    services::{
        process::check_agent_processes,
        task::{CreateTaskAgentInput, CreateTaskInput},
    },
};
use nsh_core::{prelude::*, JsonValue};
use serde::{Deserialize, Serialize};
use serde_json::json;

/// A local agent with its configuration frozen at dispatch time.
#[derive(Clone, JsObject)]
pub struct WorkAgentChoice {
    /// Product identifier accepted by the execution service.
    pub kind: String,
    /// Optional model from the local agent's settings.
    pub model: Option<String>,
    /// Optional reasoning effort from the same settings snapshot.
    pub mode: Option<String>,
}

/// Request for a single isolated task.
#[derive(Clone, JsObject)]
pub struct WorkDraft {
    /// User-owned or managed workspace, absent for a personal task.
    pub workspace_id: Option<String>,
    /// Initial message.
    pub prompt: String,
    /// Agents in panel order.
    pub agents: Vec<WorkAgentChoice>,
    /// Access to isolated files.
    pub file_access: String,
    /// Permission for child commands.
    pub command_execution: String,
    /// Explicit choices for personal tasks only.
    pub skill_ids: Vec<String>,
}

/// Local agent discovery, task execution and transcript retrieval.
#[module]
pub struct Work;

#[module]
impl Work {
    /// Snapshot of running agents when a picker is open.
    pub async fn processes() -> Result<JsonValue, String> {
        super::desktop::run(|_| async {
            let states = tokio::task::spawn_blocking(|| {
                check_agent_processes(&mut SystemAgentProcessAdapter::default())
            })
            .await
            .map_err(|_| AppError::WorkerFailed)??;
            Ok(json!({
                "codex": states.codex,
                "claude": states.claude,
                "opencode": states.opencode,
                "workbuddy": states.workbuddy,
            }))
        })
        .await
    }

    /// Probe one product so failures remain isolated to its own row.
    pub async fn inspect(kind: String) -> Result<JsonValue, String> {
        super::desktop::run(move |services| async move {
            let kind = AgentKind::parse(&kind).ok_or(AppError::InvalidQuery)?;
            let info = super::services::inspect_agent(services, kind).await?;
            Ok(json!({
                "installed": info.login.installed,
                "loggedIn": info.login.logged_in,
                "model": info.config.model,
                "mode": info.config.reasoning_effort,
            }))
        })
        .await
    }

    /// Only show skills eligible for this workspace.
    pub async fn skills(workspace_id: Option<String>) -> Result<JsonValue, String> {
        super::desktop::run(move |s| async move {
            let skills = match workspace_id {
                Some(id) => s.skills.list_for_workspace(&id).await?,
                None => s.skills.list().await?,
            };
            let entries = skills
                .into_iter()
                .map(|skill| {
                    json!({
                        "id": skill.id,
                        "name": skill.display_name,
                        "description": skill.description,
                    })
                })
                .collect();
            Ok(JsonValue::Array(entries))
        })
        .await
    }

    /// Freeze the task and return its ID before starting the parallel run.
    pub async fn prepare(draft: WorkDraft) -> Result<String, String> {
        super::desktop::run(move |s| async move {
            let agents = draft
                .agents
                .into_iter()
                .map(|agent| {
                    Ok(CreateTaskAgentInput {
                        agent_kind: AgentKind::parse(&agent.kind).ok_or(AppError::InvalidTask)?,
                        model: agent.model,
                        mode: agent.mode,
                    })
                })
                .collect::<Result<Vec<_>, AppError>>()?;
            let detail = s
                .tasks
                .create(CreateTaskInput {
                    workspace_id: draft.workspace_id,
                    title: task_title(&draft.prompt),
                    prompt: draft.prompt,
                    agents,
                    file_access: draft.file_access,
                    command_execution: draft.command_execution,
                    skill_ids: draft.skill_ids,
                })
                .await?;
            Ok(detail.task.id)
        })
        .await
    }

    /// Run one prepared task to completion.
    pub async fn execute(id: String) -> Result<(), String> {
        super::desktop::run(move |s| async move {
            s.execution
                .run(&id, s.codex.clone(), s.claude.clone())
                .await
                .map(|_| ())
        })
        .await
    }

    /// An empty target list broadcasts to every resumable agent.
    pub async fn follow_up(id: String, prompt: String, targets: Vec<String>) -> Result<(), String> {
        super::desktop::run(move |s| async move {
            s.execution
                .continue_task(&id, &prompt, &targets, s.codex.clone(), s.claude.clone())
                .await
                .map(|_| ())
        })
        .await
    }

    /// Stop a single execution without interrupting siblings.
    pub async fn stop_agent(agent_id: String) -> Result<(), String> {
        super::desktop::run(
            move |s| async move { s.execution.stop_agent(&agent_id).await.map(|_| ()) },
        )
        .await
    }

    /// Restore the persisted state and conversations without exposing session IDs or local paths.
    pub async fn detail(id: String) -> Result<JsonValue, String> {
        super::desktop::run(move |s| async move {
            let detail = s.tasks.get(&id).await?;
            Ok(transcript(&detail))
        })
        .await
    }
}

fn task_title(prompt: &str) -> String {
    let first = prompt.trim().lines().next().unwrap_or_default().trim();
    first[..first.floor_char_boundary(120)]
        .chars()
        .take(80)
        .collect()
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Metrics {
    /// Wall clock duration reported by the adapter.
    total_duration_ms: Option<u64>,
    /// First output latency when the agent exposes it.
    time_to_first_token_ms: Option<u64>,
    /// Agent usage snapshot, absent on unmetered turns.
    token_usage: Option<Usage>,
    /// Tool count as recorded by the agent.
    tool_call_count: Option<u64>,
    /// Per-tool timings, without sensitive arguments and output.
    tool_calls: Option<Vec<Tool>>,
    /// Changes to the execution directory relative to its task baseline.
    files: Option<Changes>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Usage {
    /// Total input and output tokens.
    total_tokens: u64,
    /// Number of input tokens reported.
    input_tokens: Option<u64>,
    /// Number of generated tokens.
    output_tokens: Option<u64>,
    /// Input tokens read from cache.
    cached_input_tokens: Option<u64>,
}

#[derive(Deserialize, Serialize)]
struct Changes {
    /// Newly created files.
    added: u64,
    /// Edited files.
    modified: u64,
    /// Deleted files.
    deleted: u64,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Tool {
    /// Adapter-reported tool identifier.
    name: String,
    /// Recorded outcome.
    status: String,
    /// Elapsed time for this call.
    duration_ms: u64,
}

// Allowlist only display metrics. An unreadable historical snapshot should not hide its answer.
fn transcript(detail: &TaskDetail) -> JsonValue {
    let agents = detail
        .agents
        .iter()
        .map(|agent| {
            let result = detail.results.iter().find(|r| r.task_agent_id == agent.id);
            let metrics =
                result.and_then(|r| serde_json::from_str::<Metrics>(&r.metrics_json).ok());
            let mut turns = detail
                .turns
                .iter()
                .filter(|turn| turn.task_agent_id == agent.id)
                .map(|turn| {
                    json!({
                        "prompt": turn.prompt,
                        "response": turn.response_text,
                        "metrics": serde_json::from_str::<Metrics>(&turn.metrics_json).ok()
                    })
                })
                .collect::<Vec<_>>();
            if turns.is_empty() {
                turns.push(json!({
                    "prompt": detail.prompt,
                    "response": result.and_then(|r| r.response_text.as_deref()),
                    "metrics": metrics,
                }));
            }
            json!({
                "id": agent.id,
                "kind": agent.agent_kind.as_str(),
                "model": agent.model_snapshot,
                "mode": agent.mode_snapshot,
                "status": agent.status.as_str(),
                "resumable": agent.session_id.is_some(),
                "metrics": metrics,
                "turns": turns,
            })
        })
        .collect::<Vec<_>>();
    json!({
        "title": detail.task.title,
        "status": detail.task.status.as_str(),
        "agents": agents,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_title_fits_the_storage_byte_limit_without_splitting_unicode() {
        let prompt = format!("  \n {}\nSecond line", "🦀".repeat(60));
        assert_eq!(task_title(&prompt), "🦀".repeat(30));
        assert_eq!(task_title("   First line  \nOther line"), "First line");
    }
}
