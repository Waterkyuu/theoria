//! Workspace navigation and run board subscriptions for the native TSX shell.
use crate::dto::shell::{BoardActivity, BoardEvent, NamedMount, TaskSummary, WorkspaceEntry};
use crate::{
    errors::AppError,
    libs::{activity::SystemAgentActivityAdapter, process::SystemAgentProcessAdapter},
    services::{activity::SystemAgentActivityMonitor, process::AgentProcessMonitor},
};
use nsh_core::prelude::*;
use std::{path::PathBuf, time::Duration};
use tokio::sync::watch;

/// Sidebar data, workspace and task operations, and live agent activities.
#[module]
pub struct Shell;

#[module]
impl Shell {
    /// Ordered workspace registrations for the sidebar and workspace pickers.
    pub async fn workspaces() -> Result<Vec<WorkspaceEntry>, JsError> {
        super::desktop::run(|s| async move {
            Ok(s.workspaces
                .list()
                .await?
                .into_iter()
                .map(|space| WorkspaceEntry {
                    id: space.id,
                    name: space.name,
                    source_kind: space.source_kind,
                    source_path: space.source_path.to_string_lossy().into_owned(),
                    pinned_at_ms: space.pinned_at_ms,
                })
                .collect())
        })
        .await
    }

    /// Recent personal tasks or tasks scoped to a single workspace.
    pub async fn tasks(workspace_id: Option<String>) -> Result<Vec<TaskSummary>, JsError> {
        super::desktop::run(move |s| async move {
            Ok(s.tasks
                .list(workspace_id.as_deref())
                .await?
                .into_iter()
                .map(|task| TaskSummary {
                    id: task.id,
                    workspace_id: task.workspace_id,
                    kind: task.kind,
                    title: task.title,
                    status: task.status,
                    pinned: task.pinned_at_ms.is_some(),
                })
                .collect())
        })
        .await
    }

    /// Only folder names are needed for workspace skill links.
    pub async fn skills(workspace_id: String) -> Result<Vec<String>, JsError> {
        super::desktop::run(move |s| async move {
            let skills = s.skills.list_for_workspace(&workspace_id).await?;
            Ok(skills.into_iter().map(|skill| skill.folder_name).collect())
        })
        .await
    }

    /// Each link opens the version mounted in this workspace.
    pub async fn mounts(workspace_id: String, page: u32) -> Result<Vec<NamedMount>, JsError> {
        super::desktop::run(move |s| async move {
            Ok(s.benchmarks
                .mounts(&workspace_id, page)
                .await?
                .into_iter()
                .map(|row| NamedMount {
                    id: row.id,
                    name: row.name,
                    workspace_id: row.workspace_id,
                    benchmark_id: row.benchmark_id,
                    version_id: row.version_id,
                    pinned: row.pinned_at_ms.is_some(),
                })
                .collect())
        })
        .await
    }

    /// A folder from the system picker registers a local workspace.
    pub async fn create_workspace(name: String, folder: Option<String>) -> Result<String, JsError> {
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
    pub async fn open_workspace(id: String) -> Result<(), JsError> {
        let path = super::desktop::run(move |s| async move {
            let path = s.workspaces.get(&id).await?.source_path;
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
            .map_err(|_| JsError::from(AppError::WorkspaceFilesystemFailed))
    }

    /// Persist the workspace's pin time for sidebar ordering.
    pub async fn pin_workspace(id: String, pinned: bool) -> Result<(), JsError> {
        super::desktop::run(move |s| async move {
            s.workspaces.set_pin(&id, pinned).await?;
            Ok(())
        })
        .await
    }

    /// Persist the task's pin time within its scope.
    pub async fn pin_task(id: String, pinned: bool) -> Result<(), JsError> {
        super::desktop::run(move |s| async move {
            s.tasks.set_pin(&id, pinned).await?;
            Ok(())
        })
        .await
    }

    /// Change the workspace label without renaming its folder.
    pub async fn rename_workspace(id: String, name: String) -> Result<(), JsError> {
        super::desktop::run(move |s| async move {
            s.workspaces.rename(&id, name).await?;
            Ok(())
        })
        .await
    }

    /// Change the task title.
    pub async fn rename_task(id: String, name: String) -> Result<(), JsError> {
        super::desktop::run(move |s| async move {
            s.tasks.rename(&id, name).await?;
            Ok(())
        })
        .await
    }

    /// Only a match against the persisted managed name can authorize file removal.
    pub async fn remove_workspace(id: String, confirmation: String) -> Result<(), JsError> {
        super::desktop::run(move |s| async move {
            s.workspace_cleanup
                .remove_workspace(&id, &confirmation)
                .await
        })
        .await
    }

    /// Stop the task and clean up its isolated files and results.
    pub async fn delete_task(id: String) -> Result<(), JsError> {
        super::desktop::run(move |s| async move { s.task_cleanup.delete_task(&id).await }).await
    }

    /// Deliver only the newest board snapshot. Releasing this subscription
    /// stops both system monitors even while no activities are changing.
    pub fn on_board(listener: Callback<BoardEvent>, cx: CallCx<'_>) -> Stop {
        let (closed, stop) = watch::channel(());
        let (tx, mut rx) = watch::channel(Vec::new());
        let failure = listener.clone();
        cx.start(async move {
            if let Err(message) = super::desktop::run(move |_| observe(tx, closed)).await {
                failure.post(BoardEvent::Failure {
                    error: message.message().to_owned(),
                });
            }
        });
        cx.start(async move {
            while rx.changed().await.is_ok() {
                listener.post(BoardEvent::Snapshot {
                    items: rx.borrow_and_update().clone(),
                });
            }
        });
        Stop::new(move || drop(stop))
    }
}

async fn observe(
    tx: watch::Sender<Vec<BoardActivity>>,
    closed: watch::Sender<()>,
) -> Result<(), AppError> {
    let monitors = tokio::task::spawn_blocking(move || {
        let changed = tx.clone();
        let activity = SystemAgentActivityMonitor::start(
            SystemAgentActivityAdapter::default(),
            Default::default(),
            move |snapshot| {
                changed.send_replace(snapshot.into_iter().map(Into::into).collect());
            },
        )
        .map_err(|error| AppError::ProcessProbeFailed.with_source(error))?;
        let handle = activity.handle();
        let process = AgentProcessMonitor::start(
            SystemAgentProcessAdapter::default(),
            Duration::from_secs(1),
            move |states| handle.update_process_states(states),
        )?;
        activity
            .handle()
            .update_process_states(process.current_states()?);
        tx.send_replace(
            activity
                .current_activities()
                .into_iter()
                .map(Into::into)
                .collect(),
        );
        Ok::<_, AppError>((process, activity))
    })
    .await
    .map_err(|error| AppError::WorkerFailed.with_source(error))??;
    // Dropping the owner closes the channel even when no events arrive.
    closed.closed().await;
    tokio::task::spawn_blocking(move || drop(monitors))
        .await
        .map_err(|error| AppError::WorkerFailed.with_source(error))
}
