//! Native benchmark catalog, draft and evaluation commands.
use crate::{
    dto::benchmark::{
        ArtifactPreview, AssetPreview, CatalogEntry, DraftInput, DraftView, EnvironmentStatus,
        ImportPreview, LaunchInput, LaunchIssue, LaunchResult, Mount, PublishedBenchmark, RunPage,
    },
    errors::AppError,
    libs::benchmark_environment::EnvironmentAction,
    models::domain::{
        agent_kind::AgentKind,
        benchmark::{BenchmarkDraftSummary, BenchmarkFile, BenchmarkTag},
        benchmark_task::{
            BenchmarkArtifactFile, BenchmarkRerunConfiguration, BenchmarkTaskConfiguration,
        },
        task::{FileAccess, TaskPermissions},
    },
};
use nsh_core::prelude::*;
use std::time::{SystemTime, UNIX_EPOCH};

/// Local benchmarks, their workspace versions, and the evaluations they own.
#[module]
pub struct Benchmarks;

fn launch_key() -> Result<String, AppError> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| AppError::WorkerFailed.with_source(error))?;
    Ok(format!(
        "desktop-{}-{}",
        std::process::id(),
        stamp.as_nanos()
    ))
}

/// A product may have several model profiles in historical runs.
fn unique_agents(kinds: impl IntoIterator<Item = AgentKind>) -> Vec<AgentKind> {
    let mut unique = Vec::new();
    for kind in kinds {
        if !unique.contains(&kind) {
            unique.push(kind);
        }
    }
    unique
}

impl LaunchInput {
    fn configuration(self) -> Result<BenchmarkTaskConfiguration, AppError> {
        let kinds = self
            .options
            .profiles
            .iter()
            .map(|p| AgentKind::parse(&p.agent_kind).ok_or(AppError::InvalidBenchmark))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(BenchmarkTaskConfiguration {
            workspace_id: self.workspace_id,
            mount_id: self.mount_id,
            expected_version_id: self.version_id,
            permissions: TaskPermissions {
                file_access: if self.allow_edits {
                    FileAccess::AllowEdits
                } else {
                    FileAccess::ReadOnly
                },
                command_execution: self.command_execution,
            },
            agent_kinds: unique_agents(kinds),
            run_options: self.options,
        })
    }
}

#[module]
impl Benchmarks {
    /// A filtered page of current published versions.
    pub async fn list(
        search: String,
        tags: Vec<String>,
        author: Option<String>,
        sort: String,
        page: u32,
    ) -> Result<Vec<CatalogEntry>, JsError> {
        super::desktop::run(move |s| async move {
            Ok(s.benchmarks
                .list(&search, &tags, author.as_deref(), &sort, page)
                .await?
                .into_iter()
                .map(Into::into)
                .collect())
        })
        .await
    }

    /// All available classifications.
    pub async fn tags() -> Result<Vec<BenchmarkTag>, JsError> {
        super::desktop::run(move |s| async move { s.benchmarks.tags().await }).await
    }

    /// Creates a local classification using an approved icon name.
    pub async fn create_tag(name: String, icon: String) -> Result<BenchmarkTag, JsError> {
        super::desktop::run(move |s| async move { s.benchmarks.create_tag(&name, &icon).await })
            .await
    }

    /// Reads the latest or a specific immutable version.
    pub async fn detail(
        id: String,
        version: Option<String>,
    ) -> Result<PublishedBenchmark, JsError> {
        super::desktop::run(move |s| async move {
            s.benchmarks
                .detail(&id, version.as_deref())
                .await
                .map(Into::into)
        })
        .await
    }

    /// Reads draft metadata without transferring case bodies for the entire page.
    pub async fn drafts(page: u32) -> Result<Vec<BenchmarkDraftSummary>, JsError> {
        super::desktop::run(move |s| async move { s.benchmarks.drafts(page).await }).await
    }

    /// Opens an editable draft with its concurrency token.
    pub async fn draft(id: String) -> Result<DraftView, JsError> {
        super::desktop::run(move |s| async move { s.benchmarks.draft(&id).await.map(Into::into) })
            .await
    }

    /// Persists incomplete content and returns field-specific publication issues.
    pub async fn save_draft(input: DraftInput) -> Result<DraftView, JsError> {
        super::desktop::run(move |s| async move {
            s.benchmarks
                .save_draft(input.id, input.revision, input.benchmark_id, input.document)
                .await
                .map(Into::into)
        })
        .await
    }

    /// Publishes one previously saved revision.
    pub async fn publish(id: String, revision: i64) -> Result<PublishedBenchmark, JsError> {
        super::desktop::run(move |s| async move {
            s.benchmarks.publish(&id, revision).await.map(Into::into)
        })
        .await
    }

    /// Retires a personal benchmark without changing mounted versions.
    pub async fn archive(id: String) -> Result<(), JsError> {
        super::desktop::run(move |s| async move { s.benchmarks.archive(&id).await.map(drop) }).await
    }

    /// Shows the portable template before copying assets.
    pub async fn preview_import(path: String) -> Result<ImportPreview, JsError> {
        super::desktop::run(move |s| async move {
            let preview = s.benchmarks.preview_import(path.into()).await?;
            Ok(ImportPreview {
                name: preview.name,
                description: preview.description,
                case_count: preview.cases.len(),
                file_count: preview.file_count,
                issues: preview.issues.into_iter().map(Into::into).collect(),
            })
        })
        .await
    }

    /// Imports a confirmed template into an editable draft.
    pub async fn import_folder(path: String, tag_id: String) -> Result<DraftView, JsError> {
        super::desktop::run(move |s| async move {
            s.benchmarks
                .import_folder(path.into(), &tag_id)
                .await
                .map(Into::into)
        })
        .await
    }

    /// Copies a selected local file into immutable storage.
    pub async fn import_asset(source: String, path: String) -> Result<BenchmarkFile, JsError> {
        super::desktop::run(move |s| async move {
            s.benchmarks.import_asset(source.into(), &path).await
        })
        .await
    }

    /// Saves new text content under a new managed file identifier.
    pub async fn save_text_asset(path: String, text: String) -> Result<BenchmarkFile, JsError> {
        super::desktop::run(
            move |s| async move { s.benchmarks.save_text_asset(&path, &text).await },
        )
        .await
    }

    /// Reads a bounded display preview by opaque asset identifier.
    pub async fn asset_preview(id: String) -> Result<AssetPreview, JsError> {
        super::desktop::run(move |s| async move {
            let preview = s.benchmarks.asset_preview(&id).await?;
            Ok(AssetPreview {
                text: preview.text,
                size_bytes: preview.size_bytes,
                truncated: preview.truncated,
            })
        })
        .await
    }

    /// Attaches one explicit version to a workspace.
    pub async fn mount(workspace: String, id: String, version: String) -> Result<Mount, JsError> {
        super::desktop::run(move |s| async move {
            s.benchmarks
                .mount(workspace, id, version)
                .await
                .map(Into::into)
        })
        .await
    }

    /// Updates the content version of an existing attachment.
    pub async fn update_mount(
        workspace: String,
        id: String,
        version: String,
    ) -> Result<Mount, JsError> {
        super::desktop::run(move |s| async move {
            s.benchmarks
                .update_mount(&workspace, &id, &version)
                .await
                .map(Into::into)
        })
        .await
    }

    /// Changes sidebar ordering without changing content.
    pub async fn pin_mount(workspace: String, id: String, pinned: bool) -> Result<Mount, JsError> {
        super::desktop::run(move |s| async move {
            s.benchmarks
                .set_mount_pin(&workspace, &id, pinned)
                .await
                .map(Into::into)
        })
        .await
    }

    /// Detaches a benchmark while preserving workspace history.
    pub async fn unmount(workspace: String, id: String) -> Result<(), JsError> {
        super::desktop::run(move |s| async move { s.benchmarks.unmount(&workspace, &id).await })
            .await
    }

    /// Inspects dependencies or executes an explicitly selected setup operation.
    pub async fn environment(
        action: Option<EnvironmentAction>,
    ) -> Result<EnvironmentStatus, JsError> {
        super::desktop::run(move |s| async move {
            let env = match action {
                None => s.runs.environment().await?,
                Some(action) => s.runs.repair_environment(action).await?,
            };
            Ok(EnvironmentStatus {
                harbor: env.harbor,
                docker: env.docker,
                verifier_image: env.verifier_image,
                docker_install_url: env.docker_install_url.into(),
            })
        })
        .await
    }

    /// Checks the selected products and starts only the validated matrix.
    pub async fn launch(input: LaunchInput) -> Result<LaunchResult, JsError> {
        super::desktop::run(move |s| async move {
            let preview = s
                .runs
                .preview_with_runtime(input.configuration()?, s.runtime.clone())
                .await?;
            if !preview.issues.is_empty() {
                let issues = preview
                    .issues
                    .into_iter()
                    .map(|issue| LaunchIssue {
                        kind: issue.kind,
                        agent: issue.agent_kind,
                        position: issue.case_position,
                    })
                    .collect();
                return Ok(LaunchResult::Blocked { issues });
            }
            let run = s
                .runs
                .start_and_execute(preview.configuration, &launch_key()?, s.runtime.clone())
                .await?;
            Ok(LaunchResult::Started { id: run.task.id })
        })
        .await
    }

    /// Stops an active matrix and lets the orchestrator drain in-flight trials.
    pub async fn cancel(id: String) -> Result<(), JsError> {
        super::desktop::run(move |s| async move { s.runs.cancel(&id).await.map(drop) }).await
    }

    /// Continues unfinished trials after interruption.
    pub async fn resume(id: String) -> Result<String, JsError> {
        super::desktop::run(move |s| async move {
            Ok(s.runs
                .resume_and_execute(&id, s.runtime.clone())
                .await?
                .task
                .id)
        })
        .await
    }

    /// Reuses frozen permissions and profiles. A missing mount requires explicit confirmation.
    pub async fn rerun(id: String, restore_mount: bool) -> Result<Option<String>, JsError> {
        super::desktop::run(move |s| async move {
            let source = s.runs.get(&id).await?;
            let config = BenchmarkRerunConfiguration {
                source_task_id: id,
                agent_kinds: unique_agents(source.agents.iter().map(|agent| agent.agent_kind)),
                permissions: source.permissions,
                run_options: None,
                restore_mount,
            };
            match s
                .runs
                .rerun_and_execute(config, &launch_key()?, s.runtime.clone())
                .await
            {
                Ok(run) => Ok(Some(run.task.id)),
                Err(AppError::BenchmarkMountRequired) if !restore_mount => Ok(None),
                Err(e) => Err(e),
            }
        })
        .await
    }

    /// Returns one page of trials. Only the inspected trial includes response content.
    pub async fn results(
        id: String,
        page: u32,
        inspect: Option<String>,
    ) -> Result<RunPage, JsError> {
        super::desktop::run(move |s| async move {
            s.runs
                .results(&id, page, inspect.as_deref())
                .await?
                .try_into()
        })
        .await
    }

    /// Lists file changes retained for a completed trial.
    pub async fn artifacts(
        task: String,
        trial: String,
    ) -> Result<Vec<BenchmarkArtifactFile>, JsError> {
        super::desktop::run(move |s| async move { s.runs.execution_artifacts(&task, &trial).await })
            .await
    }

    /// Reads a bounded preview only for a file owned by the selected trial.
    pub async fn artifact_preview(
        task: String,
        trial: String,
        path: String,
    ) -> Result<ArtifactPreview, JsError> {
        super::desktop::run(move |s| async move {
            let file = s
                .runs
                .execution_artifact_preview(&task, &trial, &path)
                .await?;
            Ok(ArtifactPreview {
                path: file.path,
                text: file.text,
                truncated: file.truncated,
            })
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rerun_preserves_product_order_without_repeating_multi_model_agents() {
        let kinds = unique_agents([AgentKind::Claude, AgentKind::Codex, AgentKind::Claude]);
        assert_eq!(kinds, vec![AgentKind::Claude, AgentKind::Codex]);
    }
}
