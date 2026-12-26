use crate::models::domain::{
    task::{TaskKind, TaskStatus},
    workspace::WorkspaceSourceKind,
};
use nsh_core::prelude::*;

/// One registered folder in the sidebar.
#[derive(Clone, JsObject)]
pub(crate) struct WorkspaceEntry {
    /// Stable registration key.
    pub(crate) id: String,
    /// User-facing label.
    pub(crate) name: String,
    /// Ownership determines deletion behavior.
    pub(crate) source_kind: WorkspaceSourceKind,
    /// Registered path shown in workspace settings.
    pub(crate) source_path: String,
    /// Milliseconds since the epoch when pinned.
    #[prop(nullable)]
    pub(crate) pinned_at_ms: Option<i64>,
}

/// History row without prompts or execution data.
#[derive(Clone, JsObject)]
pub(crate) struct TaskSummary {
    /// Stable task identifier.
    pub(crate) id: String,
    /// Absent for personal history.
    #[prop(nullable)]
    pub(crate) workspace_id: Option<String>,
    /// Determines the task detail screen.
    pub(crate) kind: TaskKind,
    /// User-editable name.
    pub(crate) title: String,
    /// Aggregate lifecycle.
    pub(crate) status: TaskStatus,
    /// Whether this row appears above recent tasks.
    pub(crate) pinned: bool,
}

/// A named sidebar link to a specific published version.
#[derive(Clone, JsObject)]
pub(crate) struct NamedMount {
    /// Association identifier.
    pub(crate) id: String,
    /// Catalog title.
    pub(crate) name: String,
    /// Workspace containing the link.
    pub(crate) workspace_id: String,
    /// Published definition.
    pub(crate) benchmark_id: String,
    /// Pinned content version.
    pub(crate) version_id: String,
    /// Whether this mount sorts first.
    pub(crate) pinned: bool,
}

/// Live board snapshots and failures share the subscription's lifetime.
#[derive(Clone, JsObject)]
#[prop(tag = "kind")]
pub(crate) enum BoardEvent {
    Snapshot {
        /// Ordered activity summaries, with no raw event payloads.
        items: Vec<BoardActivity>,
    },
    Failure {
        /// Safe localized explanation of monitor startup failure.
        error: String,
    },
}

/// Conversation summary safe to display in the board.
#[derive(Clone, JsObject)]
pub(crate) struct BoardActivity {
    /// Opaque local activity identifier.
    id: String,
    /// Optional conversation title.
    #[prop(nullable)]
    title: Option<String>,
    /// Product owning the conversation.
    agent: crate::models::domain::agent_kind::AgentKind,
    /// Display column.
    status: crate::models::domain::agent_activity::AgentActivityStatus,
    /// Latest filesystem observation.
    updated_at_ms: u64,
    /// Context occupancy if the product reports a window.
    #[prop(nullable)]
    usage: Option<BoardUsage>,
}

/// Last known occupancy of a context window.
#[derive(Clone, JsObject)]
pub(crate) struct BoardUsage {
    /// Tokens in use.
    used: u64,
    /// Capacity reported by the provider.
    window: u64,
}

impl From<crate::models::domain::agent_activity::AgentActivity> for BoardActivity {
    fn from(item: crate::models::domain::agent_activity::AgentActivity) -> Self {
        Self {
            id: item.id,
            title: item.title,
            agent: item.agent,
            status: item.status,
            updated_at_ms: item.updated_at_ms,
            usage: item.context_usage.map(|usage| BoardUsage {
                used: usage.used_tokens,
                window: usage.window_tokens,
            }),
        }
    }
}
