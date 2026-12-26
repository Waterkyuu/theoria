//! Workspace navigation and run board subscriptions for the native TSX shell.
use crate::{
    adapters::{activity::SystemAgentActivityAdapter, process::SystemAgentProcessAdapter},
    domain::{
        agent_activity::{AgentActivity, AgentActivityStatus},
        workspace::WorkspaceSourceKind,
    },
    error::{AppError, DisplayError},
    services::{activity::SystemAgentActivityMonitor, process::AgentProcessMonitor},
};
use nsh_core::{prelude::*, JsonValue};
use serde_json::json;
use std::{path::PathBuf, time::Duration};
use tokio::sync::{oneshot, watch};

/// Sidebar data, workspace and task operations, and live agent activities.
#[module]
pub struct Shell;

#[module]
impl Shell {
    /// Ordered workspace registrations for the sidebar and workspace pickers.
    pub async fn workspaces() -> Result<JsonValue, String> {
        super::desktop::run(|s| async move {
            let spaces = s.workspaces.list().await?;
            Ok(JsonValue::Array(
                spaces
                    .into_iter()
                    .map(|space| {
                        json!({
                            "id": space.id,
                            "name": space.name,
                            "sourceKind": space.source_kind.as_str(),
                            "sourcePath": space.source_path.to_string_lossy(),
                            "pinnedAtMs": space.pinned_at_ms,
                        })
                    })
                    .collect(),
            ))
        })
        .await
    }

    /// Recent personal tasks or tasks scoped to a single workspace.
    pub async fn tasks(workspace_id: Option<String>) -> Result<JsonValue, String> {
        super::desktop::run(move |s| async move {
            let tasks = s.tasks.list(workspace_id.as_deref()).await?;
            Ok(JsonValue::Array(
                tasks
                    .into_iter()
                    .map(|task| {
                        json!({
                            "id": task.id,
                            "workspaceId": task.workspace_id,
                            "kind": task.kind.as_str(),
                            "title": task.title,
                            "status": task.status.as_str(),
                            "pinned": task.pinned_at_ms.is_some(),
                        })
                    })
                    .collect(),
            ))
        })
        .await
    }

    /// Only folder names are needed for workspace skill links.
    pub async fn skills(workspace_id: String) -> Result<Vec<String>, String> {
        super::desktop::run(move |s| async move {
            let skills = s.skills.list_for_workspace(&workspace_id).await?;
            Ok(skills.into_iter().map(|skill| skill.folder_name).collect())
        })
        .await
    }

    /// Each link opens the version mounted in this workspace.
    pub async fn mounts(workspace_id: String, page: u32) -> Result<JsonValue, String> {
        super::desktop::run(move |s| async move {
            let mut rows = Vec::new();
            for mount in s.benchmarks.mounts(&workspace_id, page).await? {
                let detail = s
                    .benchmarks
                    .detail(&mount.benchmark_id, Some(&mount.version_id))
                    .await?;
                rows.push(json!({
                    "id": mount.id,
                    "name": detail.summary.name,
                    "benchmarkId": mount.benchmark_id,
                    "workspaceId": mount.workspace_id,
                    "versionId": mount.version_id,
                    "pinned": mount.pinned_at_ms.is_some(),
                }));
            }
            Ok(JsonValue::Array(rows))
        })
        .await
    }

    /// A folder from the system picker registers a local workspace.
    pub async fn create_workspace(name: String, folder: Option<String>) -> Result<String, String> {
        super::desktop::run(move |s| async move {
            let space = if let Some(folder) = folder {
                let path = PathBuf::from(folder);
                if !path.is_absolute() {
                    return Err(AppError::InvalidWorkspace);
                }
                let name = if name.trim().is_empty() {
                    path.file_name()
                        .ok_or(AppError::InvalidWorkspace)?
                        .to_string_lossy()
                        .into_owned()
                } else {
                    name
                };
                s.workspaces.register_external(name, path).await?
            } else {
                s.workspaces.create_managed(name).await?
            };
            Ok(space.id)
        })
        .await
    }

    /// Open a registered directory without granting scripts filesystem access.
    pub async fn open_workspace(id: String) -> Result<(), String> {
        let path = super::desktop::run(move |s| async move {
            let path = s
                .workspaces
                .list()
                .await?
                .into_iter()
                .find(|space| space.id == id)
                .ok_or(AppError::InvalidWorkspace)?
                .source_path;
            if !path.is_absolute()
                || !tokio::fs::metadata(&path)
                    .await
                    .is_ok_and(|entry| entry.is_dir())
            {
                return Err(AppError::InvalidWorkspace);
            }
            Ok(path)
        })
        .await?;
        open_path(path)
            .await
            .map_err(|_| DisplayError::from(AppError::WorkspaceFilesystemFailed).message)
    }

    /// Persist the workspace's pin time for sidebar ordering.
    pub async fn pin_workspace(id: String, pinned: bool) -> Result<(), String> {
        super::desktop::run(move |s| async move {
            s.workspaces.set_pin(&id, pinned).await?;
            Ok(())
        })
        .await
    }

    /// Persist the task's pin time within its scope.
    pub async fn pin_task(id: String, pinned: bool) -> Result<(), String> {
        super::desktop::run(move |s| async move {
            s.tasks.set_pin(&id, pinned).await?;
            Ok(())
        })
        .await
    }

    /// Change the workspace label without renaming its folder.
    pub async fn rename_workspace(id: String, name: String) -> Result<(), String> {
        super::desktop::run(move |s| async move {
            s.workspaces.rename(&id, name).await?;
            Ok(())
        })
        .await
    }

    /// Change the task title.
    pub async fn rename_task(id: String, name: String) -> Result<(), String> {
        super::desktop::run(move |s| async move {
            s.tasks.rename(&id, name).await?;
            Ok(())
        })
        .await
    }

    /// Only a match against the persisted managed name can authorize file removal.
    pub async fn remove_workspace(id: String, confirmation: String) -> Result<(), String> {
        super::desktop::run(move |s| async move {
            let confirmed = s.workspaces.list().await?.iter().any(|space| {
                space.id == id
                    && space.source_kind == WorkspaceSourceKind::Managed
                    && space.name == confirmation
            });
            s.workspace_cleanup.remove_workspace(&id, confirmed).await
        })
        .await
    }

    /// Stop the task and clean up its isolated files and results.
    pub async fn delete_task(id: String) -> Result<(), String> {
        super::desktop::run(move |s| async move { s.task_cleanup.delete_task(&id).await }).await
    }

    /// Deliver only the newest board snapshot. Releasing this subscription
    /// stops both system monitors even while no activities are changing.
    pub fn on_board(listener: Callback<JsonValue>, cx: CallCx<'_>) -> Stop {
        let (stop, closed) = oneshot::channel();
        let (tx, mut rx) = watch::channel(JsonValue::Null);
        let failure = listener.clone();
        cx.start(async move {
            if let Err(message) = super::desktop::run(move |_| observe(tx, closed)).await {
                failure.post(json!({"error": message}));
            }
        });
        cx.start(async move {
            while rx.changed().await.is_ok() {
                listener.post(rx.borrow_and_update().clone());
            }
        });
        Stop::new(move || drop(stop))
    }
}

/// Convert the local summaries on a worker thread, without exporting agent
/// session metadata, raw events, or filesystem locations.
fn board_snapshot(items: Vec<AgentActivity>) -> JsonValue {
    JsonValue::Array(
        items
            .into_iter()
            .map(|item| {
                json!({
                    "id": item.id,
                    "title": item.title,
                    "agent": item.agent.as_str(),
                    "status": match item.status {
                        AgentActivityStatus::Running => "Running",
                        AgentActivityStatus::Waiting => "Waiting",
                        AgentActivityStatus::Finish => "Finished",
                        AgentActivityStatus::Error => "Failed",
                    },
                    "updatedAtMs": item.updated_at_ms,
                    "usage": item.context_usage.map(|usage| json!({
                        "used": usage.used_tokens,
                        "window": usage.window_tokens,
                    })),
                })
            })
            .collect(),
    )
}

async fn observe(
    tx: watch::Sender<JsonValue>,
    closed: oneshot::Receiver<()>,
) -> Result<(), AppError> {
    let monitors = tokio::task::spawn_blocking(move || {
        let changed = tx.clone();
        let activity = SystemAgentActivityMonitor::start(
            SystemAgentActivityAdapter::default(),
            Default::default(),
            move |snapshot| {
                changed.send_replace(board_snapshot(snapshot));
            },
        )
        .map_err(|_| AppError::ProcessProbeFailed)?;
        let handle = activity.handle();
        let process = AgentProcessMonitor::start(
            SystemAgentProcessAdapter::default(),
            Duration::from_secs(1),
            move |states| handle.update_process_states(states),
        )?;
        activity
            .handle()
            .update_process_states(process.current_states()?);
        tx.send_modify(|items| *items = board_snapshot(activity.current_activities()));
        Ok::<_, AppError>((process, activity))
    })
    .await
    .map_err(|_| AppError::WorkerFailed)??;
    let _ = closed.await;
    tokio::task::spawn_blocking(move || drop(monitors))
        .await
        .map_err(|_| AppError::WorkerFailed)
}
