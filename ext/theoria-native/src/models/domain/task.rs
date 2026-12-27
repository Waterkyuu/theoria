use crate::models::domain::agent_kind::AgentKind;

/// Persisted lifecycle shared by Tasks and their Agent Executions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, nsh_core::prelude::PropEnum)]
pub(crate) enum TaskStatus {
    Preparing,
    Running,
    Waiting,
    Completed,
    Failed,
    Stopped,
}

impl TaskStatus {
    /// Live work takes precedence. A waiting sibling still needs user input even if another failed.
    pub(crate) fn aggregate(agents: &[Self]) -> Option<Self> {
        [
            Self::Running,
            Self::Preparing,
            Self::Waiting,
            Self::Failed,
            Self::Stopped,
            Self::Completed,
        ]
        .into_iter()
        .find(|status| agents.contains(status))
    }

    /// Returns the stable SQLite and desktop identifier.
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Preparing => "preparing",
            Self::Running => "running",
            Self::Waiting => "waiting",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Stopped => "stopped",
        }
    }

    /// Parses a persisted lifecycle identifier.
    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "preparing" => Some(Self::Preparing),
            "running" => Some(Self::Running),
            "waiting" => Some(Self::Waiting),
            "completed" => Some(Self::Completed),
            "failed" => Some(Self::Failed),
            "stopped" => Some(Self::Stopped),
            _ => None,
        }
    }

    /// Reports whether the lifecycle ended and cannot change without another Execution.
    pub(crate) const fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Stopped)
    }
}

/// Determines which business owns a task's inputs and execution lifecycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, nsh_core::prelude::PropEnum)]
pub(crate) enum TaskKind {
    Work,
    Benchmark,
}

impl TaskKind {
    /// Stable identifier shared by storage and the desktop.
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Work => "work",
            Self::Benchmark => "benchmark",
        }
    }
    /// Rejects unknown business types at the storage boundary.
    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "work" => Some(Self::Work),
            "benchmark" => Some(Self::Benchmark),
            _ => None,
        }
    }
}

/// Immutable Task configuration and current aggregate status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Task {
    /// Stable Task identifier.
    pub(crate) id: String,
    /// Optional owning Workspace for scoped Task navigation.
    pub(crate) workspace_id: Option<String>,
    /// User-visible task title.
    pub(crate) title: String,
    /// Business type selecting the task body and orchestrator.
    pub(crate) kind: TaskKind,
    /// Aggregate execution lifecycle.
    pub(crate) status: TaskStatus,
    /// Time after which execution configuration cannot change.
    pub(crate) configuration_locked_at_ms: Option<i64>,
    /// Optional pin time used to order global Recent Tasks.
    pub(crate) pinned_at_ms: Option<i64>,
    /// Creation time in Unix milliseconds.
    pub(crate) created_at_ms: i64,
    /// Latest status update time in Unix milliseconds.
    pub(crate) updated_at_ms: i64,
}

/// One isolated Agent Execution persisted beneath a Task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskAgent {
    /// Stable Execution identifier.
    pub(crate) id: String,
    /// Parent Task identifier.
    pub(crate) task_id: String,
    /// Stable layout position from zero through five.
    pub(crate) slot_index: i64,
    /// Local Agent product used for this Execution.
    pub(crate) agent_kind: AgentKind,
    /// Model frozen at Task creation.
    pub(crate) model_snapshot: Option<String>,
    /// Mode or reasoning setting frozen at Task creation.
    pub(crate) mode_snapshot: Option<String>,
    /// Adapter session identifier used for later messages.
    pub(crate) session_id: Option<String>,
    /// Isolated workspace path relative to application data.
    pub(crate) execution_relative_path: String,
    /// Execution lifecycle.
    pub(crate) status: TaskStatus,
    /// Creation time in Unix milliseconds.
    pub(crate) created_at_ms: i64,
    /// Latest status update time in Unix milliseconds.
    pub(crate) updated_at_ms: i64,
}

/// Access granted to the isolated files of a task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(nsh_core::prelude::PropEnum)]
pub(crate) enum FileAccess {
    #[prop(rename = "read_only")]
    ReadOnly,
    #[prop(rename = "allow_edits")]
    AllowEdits,
}

impl FileAccess {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "read_only" => Some(Self::ReadOnly),
            "allow_edits" => Some(Self::AllowEdits),
            _ => None,
        }
    }

    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::ReadOnly => "read_only",
            Self::AllowEdits => "allow_edits",
        }
    }
}

/// Policy for commands requested by an agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(nsh_core::prelude::PropEnum)]
pub(crate) enum CommandExecution {
    Deny,
    Ask,
    Allow,
}

impl CommandExecution {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "deny" => Some(Self::Deny),
            "ask" => Some(Self::Ask),
            "allow" => Some(Self::Allow),
            _ => None,
        }
    }

    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Deny => "deny",
            Self::Ask => "ask",
            Self::Allow => "allow",
        }
    }
}

/// Frozen file and command permissions for one Task.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TaskPermissions {
    /// Whether an Agent may edit its isolated workspace.
    pub(crate) file_access: FileAccess,
    /// Whether an Agent may execute commands.
    pub(crate) command_execution: CommandExecution,
}

impl TaskPermissions {
    /// Validate the two persisted permission columns at the database boundary.
    pub(crate) fn parse(file_access: &str, command_execution: &str) -> Option<Self> {
        Some(Self {
            file_access: FileAccess::parse(file_access)?,
            command_execution: CommandExecution::parse(command_execution)?,
        })
    }
}

/// Project Skill folder captured into one Task Baseline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskSkill {
    /// Folder name under `.agents/skills`.
    pub(crate) folder_name: String,
    /// Snapshot origin identifier.
    pub(crate) origin: String,
    /// Optional managed Library source identifier.
    pub(crate) library_skill_id: Option<String>,
    /// Skill path relative to application data.
    pub(crate) relative_path: String,
}

/// Persisted output collected for one terminal Agent Execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskAgentResult {
    /// Parent Execution identifier.
    pub(crate) task_agent_id: String,
    /// Terminal lifecycle.
    pub(crate) final_status: TaskStatus,
    /// Final text returned by the Agent.
    pub(crate) response_text: Option<String>,
    /// Changes artifact path relative to application data.
    pub(crate) changes_relative_path: Option<String>,
    /// Existing Comparison metrics encoded as JSON.
    pub(crate) metrics_json: String,
}

/// One preserved user/Agent exchange inside an isolated Execution session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskAgentTurn {
    /// Parent Execution identifier.
    pub(crate) task_agent_id: String,
    /// Zero-based order scoped to the parent Execution.
    pub(crate) sequence: i64,
    /// User message sent for this turn.
    pub(crate) prompt: String,
    /// Terminal lifecycle of this turn.
    pub(crate) final_status: TaskStatus,
    /// Final Agent response, when one was produced.
    pub(crate) response_text: Option<String>,
    /// Existing Comparison metrics encoded as JSON.
    pub(crate) metrics_json: String,
    /// Turn completion time in Unix milliseconds.
    pub(crate) created_at_ms: i64,
}

/// Complete persisted Task view restored from direct Task navigation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskDetail {
    /// Frozen request owned by this work task.
    pub(crate) prompt: String,
    /// Frozen work task input path relative to application data.
    pub(crate) baseline_relative_path: String,
    /// Immutable Task metadata.
    pub(crate) task: Task,
    /// Agent Executions in stable layout order.
    pub(crate) agents: Vec<TaskAgent>,
    /// Frozen runtime permissions.
    pub(crate) permissions: TaskPermissions,
    /// Project Skill snapshot in folder order.
    pub(crate) skills: Vec<TaskSkill>,
    /// Collected terminal results.
    pub(crate) results: Vec<TaskAgentResult>,
    /// Complete ordered turn transcript for every Agent Execution.
    pub(crate) turns: Vec<TaskAgentTurn>,
}

#[cfg(test)]
mod tests {
    use super::TaskPermissions;

    #[test]
    fn accepts_only_supported_permission_identifiers() {
        assert!(TaskPermissions::parse("read_only", "deny").is_some());
        assert!(TaskPermissions::parse("allow_edits", "ask").is_some());
        assert!(TaskPermissions::parse("allow_edits", "allow").is_some());
        assert!(TaskPermissions::parse("write", "deny").is_none());
        assert!(TaskPermissions::parse("read_only", "yes").is_none());
        assert!(TaskPermissions::parse("", "").is_none());
    }
}
