//! Work task API for the native TSX desktop.
use crate::dto::work::{AgentProbe, AgentProcesses, TaskSkillChoice, WorkDraft, WorkTranscript};
use crate::{
    errors::AppError,
    libs::process::{AgentProcessAdapter, SystemAgentProcessAdapter},
    models::domain::{agent_kind::AgentKind, task::TaskPermissions},
    services::{
        agent::check_agent_init_status,
        task::{CreateTaskAgentInput, CreateTaskInput},
    },
};
use nsh_core::prelude::*;

/// Local agent discovery, task execution and transcript retrieval.
#[module]
pub struct Work;

#[module]
impl Work {
    /// Snapshot of running agents when a picker is open.
    pub async fn processes() -> Result<AgentProcesses, JsError> {
        super::desktop::run(|_| async {
            let states = tokio::task::spawn_blocking(|| {
                SystemAgentProcessAdapter::default().check_processes()
            })
            .await
            .map_err(|error| AppError::WorkerFailed.with_source(error))??;
            Ok(AgentProcesses {
                codex: states.codex,
                claude: states.claude,
                opencode: states.opencode,
                workbuddy: states.workbuddy,
            })
        })
        .await
    }

    /// Probe one product so failures remain isolated to its own row.
    pub async fn inspect(kind: AgentKind) -> Result<AgentProbe, JsError> {
        super::desktop::run(move |services| async move {
            let info = tokio::task::spawn_blocking(move || {
                check_agent_init_status(services.runtime.adapter(kind))
            })
            .await
            .map_err(|error| AppError::WorkerFailed.with_source(error))??;
            Ok(AgentProbe {
                installed: info.login.installed,
                logged_in: info.login.logged_in,
                model: info.config.model,
                mode: info.config.reasoning_effort,
            })
        })
        .await
    }

    /// Only show skills eligible for this workspace.
    pub async fn skills(workspace_id: Option<String>) -> Result<Vec<TaskSkillChoice>, JsError> {
        super::desktop::run(move |s| async move {
            let skills = match workspace_id {
                Some(id) => s.skills.list_for_workspace(&id).await?,
                None => s.skills.list().await?,
            };
            Ok(skills
                .into_iter()
                .map(|skill| TaskSkillChoice {
                    id: skill.id,
                    name: skill.display_name,
                    description: skill.description,
                })
                .collect())
        })
        .await
    }

    /// Freeze the task and return its ID before starting the parallel run.
    pub async fn prepare(draft: WorkDraft) -> Result<String, JsError> {
        super::desktop::run(move |s| async move {
            let agents = draft
                .agents
                .into_iter()
                .map(|agent| CreateTaskAgentInput {
                    agent_kind: agent.kind,
                    model: agent.model,
                    mode: agent.mode,
                })
                .collect();
            let detail = s
                .tasks
                .create(CreateTaskInput {
                    workspace_id: draft.workspace_id,
                    title: task_title(&draft.prompt),
                    prompt: draft.prompt,
                    agents,
                    permissions: TaskPermissions {
                        file_access: draft.file_access,
                        command_execution: draft.command_execution,
                    },
                    skill_ids: draft.skill_ids,
                })
                .await?;
            Ok(detail.task.id)
        })
        .await
    }

    /// Run one prepared task to completion.
    pub async fn execute(id: String) -> Result<(), JsError> {
        super::desktop::run(move |s| async move { s.execution.run(&id, s.runtime.clone()).await })
            .await
    }

    /// An empty target list broadcasts to every resumable agent.
    pub async fn follow_up(
        id: String,
        prompt: String,
        targets: Vec<String>,
    ) -> Result<(), JsError> {
        super::desktop::run(move |s| async move {
            s.execution
                .continue_task(&id, &prompt, &targets, s.runtime.clone())
                .await
        })
        .await
    }

    /// Stop a single execution without interrupting siblings.
    pub async fn stop_agent(agent_id: String) -> Result<(), JsError> {
        super::desktop::run(move |s| async move { s.execution.stop_agent(&agent_id).await }).await
    }

    /// Restore the persisted state and conversations without exposing session IDs or local paths.
    pub async fn detail(id: String) -> Result<WorkTranscript, JsError> {
        super::desktop::run(move |s| async move {
            let detail = s.tasks.get(&id).await?;
            Ok(detail.into())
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
