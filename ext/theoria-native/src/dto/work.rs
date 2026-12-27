use crate::models::domain::{
    agent_kind::AgentKind,
    task::{TaskDetail, TaskStatus},
};
use nsh_core::prelude::*;
use serde::Deserialize;

/// A local agent with its configuration frozen at dispatch time.
#[derive(Clone, JsObject)]
pub(crate) struct WorkAgentChoice {
    /// Product identifier accepted by the execution service.
    pub(crate) kind: AgentKind,
    /// Optional model from the local agent's settings.
    pub(crate) model: Option<String>,
    /// Optional reasoning effort from the same settings snapshot.
    pub(crate) mode: Option<String>,
}

/// Request for a single isolated task.
#[derive(Clone, JsObject)]
pub(crate) struct WorkDraft {
    /// User-owned or managed workspace, absent for a personal task.
    pub(crate) workspace_id: Option<String>,
    /// Initial message.
    pub(crate) prompt: String,
    /// Agents in panel order.
    pub(crate) agents: Vec<WorkAgentChoice>,
    /// Access to isolated files.
    pub(crate) file_access: crate::models::domain::task::FileAccess,
    /// Permission for child commands.
    pub(crate) command_execution: crate::models::domain::task::CommandExecution,
    /// Explicit choices for personal tasks only.
    pub(crate) skill_ids: Vec<String>,
}

/// Running products detected by a single process scan.
#[derive(Clone, JsObject)]
pub(crate) struct AgentProcesses {
    /// Codex is running.
    pub(crate) codex: bool,
    /// Claude Code is running.
    pub(crate) claude: bool,
    /// OpenCode is running.
    pub(crate) opencode: bool,
    /// WorkBuddy is running.
    pub(crate) workbuddy: bool,
}

/// Only settings that may appear in the agent picker.
#[derive(Clone, JsObject)]
pub(crate) struct AgentProbe {
    /// Whether a local executable is available.
    pub(crate) installed: bool,
    /// Whether local login is complete.
    pub(crate) logged_in: bool,
    /// Current model identifier.
    #[prop(nullable)]
    pub(crate) model: Option<String>,
    /// Current reasoning preset.
    #[prop(nullable)]
    pub(crate) mode: Option<String>,
}

/// A skill eligible for a new task.
#[derive(Clone, JsObject)]
pub(crate) struct TaskSkillChoice {
    /// Managed library identifier.
    pub(crate) id: String,
    /// Display name from the manifest.
    pub(crate) name: String,
    /// What the skill provides.
    pub(crate) description: String,
}

#[derive(Clone, Deserialize, JsObject)]
#[serde(rename_all = "camelCase")]
struct Metrics {
    /// Wall clock duration reported by the adapter.
    #[prop(nullable)]
    total_duration_ms: Option<u64>,
    /// First output latency when the agent exposes it.
    #[prop(nullable)]
    time_to_first_token_ms: Option<u64>,
    /// Agent usage snapshot, absent on unmetered turns.
    #[prop(nullable)]
    token_usage: Option<Usage>,
    /// Tool count as recorded by the agent.
    #[prop(nullable)]
    tool_call_count: Option<u64>,
    /// Per-tool timings, without sensitive arguments and output.
    #[prop(nullable)]
    tool_calls: Option<Vec<Tool>>,
    /// Changes to the execution directory relative to its task baseline.
    #[prop(nullable)]
    files: Option<Changes>,
}

#[derive(Clone, Deserialize, JsObject)]
#[serde(rename_all = "camelCase")]
struct Usage {
    /// Total input and output tokens.
    total_tokens: u64,
    /// Number of input tokens reported.
    #[prop(nullable)]
    input_tokens: Option<u64>,
    /// Number of generated tokens.
    #[prop(nullable)]
    output_tokens: Option<u64>,
    /// Input tokens read from cache.
    #[prop(nullable)]
    cached_input_tokens: Option<u64>,
}

#[derive(Clone, Deserialize, JsObject)]
struct Changes {
    /// Newly created files.
    added: u64,
    /// Edited files.
    modified: u64,
    /// Deleted files.
    deleted: u64,
}

#[derive(Clone, Deserialize, JsObject)]
#[serde(rename_all = "camelCase")]
struct Tool {
    /// Adapter-reported tool identifier.
    name: String,
    /// Recorded outcome.
    status: String,
    /// Elapsed time for this call.
    duration_ms: u64,
}

/// A persisted turn without tool arguments, session IDs or local paths.
#[derive(Clone, JsObject)]
struct WorkTurn {
    /// User message for this turn.
    prompt: String,
    /// Reply once the turn has produced text.
    #[prop(nullable)]
    response: Option<String>,
    /// Public counters available for this turn.
    #[prop(nullable)]
    metrics: Option<Metrics>,
}

/// Agent panel shown in a comparison.
#[derive(Clone, JsObject)]
struct WorkAgent {
    /// Execution identifier used for stop and resume.
    id: String,
    /// Product that owns the session.
    kind: AgentKind,
    /// Frozen model selection.
    #[prop(nullable)]
    model: Option<String>,
    /// Frozen reasoning mode.
    #[prop(nullable)]
    mode: Option<String>,
    /// Latest execution lifecycle.
    status: TaskStatus,
    /// A private session handle exists in native storage.
    resumable: bool,
    /// Measurements from the most recent result.
    #[prop(nullable)]
    metrics: Option<Metrics>,
    /// Ordered conversation with this product.
    turns: Vec<WorkTurn>,
}

/// Restored task comparison.
#[derive(Clone, JsObject)]
pub(crate) struct WorkTranscript {
    /// Saved task title.
    title: String,
    /// Aggregate state controlling follow-ups.
    status: TaskStatus,
    /// Sessions in their original panel order.
    agents: Vec<WorkAgent>,
}

impl From<TaskDetail> for WorkTranscript {
    fn from(detail: TaskDetail) -> Self {
        // Decode only the display fields. A malformed historical metric cannot hide an answer.
        let mut turns = std::collections::HashMap::<_, Vec<_>>::new();
        for turn in detail.turns {
            turns.entry(turn.task_agent_id).or_default().push(WorkTurn {
                prompt: turn.prompt,
                response: turn.response_text,
                metrics: serde_json::from_str(&turn.metrics_json).ok(),
            });
        }
        let agents = detail
            .agents
            .into_iter()
            .map(|agent| {
                let result = detail.results.iter().find(|r| r.task_agent_id == agent.id);
                let metrics: Option<Metrics> =
                    result.and_then(|r| serde_json::from_str(&r.metrics_json).ok());
                let turns = turns.remove(&agent.id).unwrap_or_else(|| {
                    vec![WorkTurn {
                        prompt: detail.prompt.clone(),
                        response: result.and_then(|r| r.response_text.clone()),
                        metrics: metrics.clone(),
                    }]
                });
                WorkAgent {
                    id: agent.id,
                    kind: agent.agent_kind,
                    model: agent.model_snapshot,
                    mode: agent.mode_snapshot,
                    status: agent.status,
                    resumable: agent.session_id.is_some(),
                    metrics,
                    turns,
                }
            })
            .collect();
        Self {
            title: detail.task.title,
            status: detail.task.status,
            agents,
        }
    }
}
