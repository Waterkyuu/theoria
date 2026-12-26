//! Native benchmark catalog, draft and evaluation commands for the TSX views.
use super::services::Services;
use crate::domain::{
    agent_kind::AgentKind,
    benchmark::{
        BenchmarkDetail, BenchmarkDocument, BenchmarkDraft, BenchmarkMount, BenchmarkSummary,
        BenchmarkTag,
    },
    benchmark_task::{
        BenchmarkRerunConfiguration, BenchmarkRunOptions, BenchmarkTaskConfiguration,
    },
    task::TaskPermissions,
};
use crate::error::AppError;
use crate::services::agent_runtime::AgentRuntimeCaches;
use nsh_core::{prelude::*, JsonValue};
use serde::Deserialize;
use serde_json::json;
use std::time::{SystemTime, UNIX_EPOCH};

/// Local benchmarks, their workspace versions, and the evaluations they own.
#[module]
pub struct Benchmarks;

fn tag(row: BenchmarkTag) -> JsonValue {
    json!({"id": row.id, "name": row.name, "icon": row.icon})
}

fn summary(row: BenchmarkSummary) -> JsonValue {
    json!({
        "id": row.id, "name": row.name, "description": row.description,
        "tagId": row.tag_id, "author": row.author, "archived": row.archived,
        "versionId": row.version_id, "versionNumber": row.version_number,
        "caseCount": row.case_count, "source": row.source,
    })
}

fn detail(row: BenchmarkDetail) -> JsonValue {
    json!({
        "summary": summary(row.summary), "versionId": row.version_id,
        "versionNumber": row.version_number, "document": row.document,
    })
}

fn draft(row: BenchmarkDraft) -> JsonValue {
    json!({
        "id": row.id, "revision": row.revision, "benchmarkId": row.benchmark_id,
        "document": row.document, "issues": row.document.publication_issues(),
    })
}

fn mount(row: BenchmarkMount) -> JsonValue {
    json!({
        "id": row.id, "workspaceId": row.workspace_id, "benchmarkId": row.benchmark_id,
        "versionId": row.version_id, "pinned": row.pinned_at_ms.is_some(),
    })
}

fn caches(s: &Services) -> AgentRuntimeCaches {
    AgentRuntimeCaches {
        codex: s.codex.clone(),
        claude: s.claude.clone(),
    }
}

fn launch_key() -> Result<String, AppError> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| AppError::WorkerFailed)?;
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

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DraftInput {
    /// Omitted for a new draft.
    id: Option<String>,
    /// Last persisted revision for conflict detection.
    revision: Option<i64>,
    /// Published definition being edited, absent for duplicates.
    benchmark_id: Option<String>,
    /// Editable content, including incomplete cases.
    document: BenchmarkDocument,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct LaunchInput {
    /// Workspace selected in the shell.
    workspace_id: String,
    /// Workspace-local attachment.
    mount_id: String,
    /// Prevents launching a newly updated version from a stale editor.
    version_id: String,
    /// Explicit opt-in to isolated file edits.
    allow_edits: bool,
    /// Frozen command policy checked by the service.
    command_execution: String,
    /// Matrix selection and pinned runner.
    options: BenchmarkRunOptions,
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
                    "allow_edits"
                } else {
                    "read_only"
                }
                .into(),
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
    ) -> Result<JsonValue, String> {
        super::desktop::run(move |s| async move {
            let rows = s
                .benchmarks
                .list(&search, &tags, author.as_deref(), &sort, page)
                .await?;
            Ok(JsonValue::Array(rows.into_iter().map(summary).collect()))
        })
        .await
    }

    /// All available classifications.
    pub async fn tags() -> Result<JsonValue, String> {
        super::desktop::run(|s| async move {
            Ok(JsonValue::Array(
                s.benchmarks.tags().await?.into_iter().map(tag).collect(),
            ))
        })
        .await
    }

    /// Creates a local classification using an approved icon name.
    pub async fn create_tag(name: String, icon: String) -> Result<JsonValue, String> {
        super::desktop::run(move |s| async move {
            Ok(tag(s.benchmarks.create_tag(&name, &icon).await?))
        })
        .await
    }

    /// Reads the latest or a specific immutable version.
    pub async fn detail(id: String, version: Option<String>) -> Result<JsonValue, String> {
        super::desktop::run(move |s| async move {
            Ok(detail(s.benchmarks.detail(&id, version.as_deref()).await?))
        })
        .await
    }

    /// Reads draft metadata without transferring case bodies for the entire page.
    pub async fn drafts(page: u32) -> Result<JsonValue, String> {
        super::desktop::run(move |s| async move {
            let mut rows = Vec::new();
            for id in s.benchmarks.drafts(page).await? {
                let row = s.benchmarks.draft(&id).await?;
                rows.push(json!({"id": id, "name": row.document.name, "caseCount": row.document.cases.len(), "revision": row.revision}));
            }
            Ok(JsonValue::Array(rows))
        }).await
    }

    /// Opens an editable draft with its concurrency token.
    pub async fn draft(id: String) -> Result<JsonValue, String> {
        super::desktop::run(move |s| async move { Ok(draft(s.benchmarks.draft(&id).await?)) }).await
    }

    /// Persists incomplete content and returns field-specific publication issues.
    pub async fn save_draft(input: JsonValue) -> Result<JsonValue, String> {
        super::desktop::run(move |s| async move {
            let data: DraftInput =
                serde_json::from_value(input).map_err(|_| AppError::InvalidBenchmark)?;
            Ok(draft(
                s.benchmarks
                    .save_draft(data.id, data.revision, data.benchmark_id, data.document)
                    .await?,
            ))
        })
        .await
    }

    /// Publishes one previously saved revision.
    pub async fn publish(id: String, revision: i64) -> Result<JsonValue, String> {
        super::desktop::run(move |s| async move {
            Ok(detail(s.benchmarks.publish(&id, revision).await?))
        })
        .await
    }

    /// Retires a personal benchmark without changing mounted versions.
    pub async fn archive(id: String) -> Result<(), String> {
        super::desktop::run(move |s| async move { s.benchmarks.archive(&id).await.map(drop) }).await
    }

    /// Shows the portable template before copying assets.
    pub async fn preview_import(path: String) -> Result<JsonValue, String> {
        super::desktop::run(move |s| async move {
            let preview = s.benchmarks.preview_import(path.into()).await?;
            Ok(json!({
                "name": preview.name, "description": preview.description, "caseCount": preview.cases.len(),
                "fileCount": preview.file_count, "issues": preview.issues,
            }))
        }).await
    }

    /// Imports a confirmed template into an editable draft.
    pub async fn import_folder(path: String, tag_id: String) -> Result<JsonValue, String> {
        super::desktop::run(move |s| async move {
            Ok(draft(
                s.benchmarks.import_folder(path.into(), &tag_id).await?,
            ))
        })
        .await
    }

    /// Copies a selected local file into immutable storage.
    pub async fn import_asset(source: String, path: String) -> Result<JsonValue, String> {
        super::desktop::run(move |s| async move {
            Ok(json!(
                s.benchmarks.import_asset(source.into(), &path).await?
            ))
        })
        .await
    }

    /// Saves new text content under a new managed file identifier.
    pub async fn save_text_asset(path: String, text: String) -> Result<JsonValue, String> {
        super::desktop::run(move |s| async move {
            Ok(json!(s.benchmarks.save_text_asset(&path, &text).await?))
        })
        .await
    }

    /// Reads a bounded display preview by opaque asset identifier.
    pub async fn asset_preview(id: String) -> Result<JsonValue, String> {
        super::desktop::run(move |s| async move {
            let preview = s.benchmarks.asset_preview(&id).await?;
            Ok(json!({"text": preview.text, "sizeBytes": preview.size_bytes, "truncated": preview.truncated}))
        }).await
    }

    /// Attaches one explicit version to a workspace.
    pub async fn mount(
        workspace: String,
        id: String,
        version: String,
    ) -> Result<JsonValue, String> {
        super::desktop::run(move |s| async move {
            Ok(mount(s.benchmarks.mount(workspace, id, version).await?))
        })
        .await
    }

    /// Updates the content version of an existing attachment.
    pub async fn update_mount(
        workspace: String,
        id: String,
        version: String,
    ) -> Result<JsonValue, String> {
        super::desktop::run(move |s| async move {
            Ok(mount(
                s.benchmarks.update_mount(&workspace, &id, &version).await?,
            ))
        })
        .await
    }

    /// Changes sidebar ordering without changing content.
    pub async fn pin_mount(
        workspace: String,
        id: String,
        pinned: bool,
    ) -> Result<JsonValue, String> {
        super::desktop::run(move |s| async move {
            Ok(mount(
                s.benchmarks.set_mount_pin(&workspace, &id, pinned).await?,
            ))
        })
        .await
    }

    /// Detaches a benchmark while preserving workspace history.
    pub async fn unmount(workspace: String, id: String) -> Result<(), String> {
        super::desktop::run(move |s| async move { s.benchmarks.unmount(&workspace, &id).await })
            .await
    }

    /// Inspects dependencies or executes an explicitly selected setup operation.
    pub async fn environment(action: Option<String>) -> Result<JsonValue, String> {
        super::desktop::run(move |s| async move {
            let env = match action {
                None => s.runs.environment().await?,
                Some(value) => {
                    let action = serde_json::from_value(JsonValue::String(value))
                        .map_err(|_| AppError::InvalidBenchmark)?;
                    s.runs.repair_environment(action).await?
                }
            };
            Ok(json!(env))
        })
        .await
    }

    /// Checks the selected products and starts only the validated matrix.
    pub async fn launch(input: JsonValue) -> Result<JsonValue, String> {
        super::desktop::run(move |s| async move {
            let input: LaunchInput = serde_json::from_value(input).map_err(|_| AppError::InvalidBenchmark)?;
            let preview = s.runs.preview_with_runtime(input.configuration()?, caches(&s)).await?;
            if !preview.issues.is_empty() {
                let issues: Vec<_> = preview.issues.iter().map(|issue| json!({
                    "kind": format!("{:?}", issue.kind),
                    "agent": issue.agent_kind.map(AgentKind::as_str), "position": issue.case_position,
                })).collect();
                return Ok(json!({"issues": issues}));
            }
            let run = s.runs.start_and_execute(preview.configuration, &launch_key()?, caches(&s)).await?;
            Ok(json!({"id": run.task.id}))
        }).await
    }

    /// Stops an active matrix and lets the orchestrator drain in-flight trials.
    pub async fn cancel(id: String) -> Result<(), String> {
        super::desktop::run(move |s| async move { s.runs.cancel(&id).await.map(drop) }).await
    }

    /// Continues unfinished trials after interruption.
    pub async fn resume(id: String) -> Result<String, String> {
        super::desktop::run(move |s| async move {
            Ok(s.runs.resume_and_execute(&id, caches(&s)).await?.task.id)
        })
        .await
    }

    /// Reuses frozen permissions and profiles. A missing mount requires explicit confirmation.
    pub async fn rerun(id: String, restore_mount: bool) -> Result<Option<String>, String> {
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
                .rerun_and_execute(config, &launch_key()?, caches(&s))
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
    ) -> Result<JsonValue, String> {
        super::desktop::run(move |s| async move {
            let run = s.runs.get(&id).await?;
            let agents: Vec<_> = run.agents.iter().map(|a| {
                let trials = run.executions.iter().filter(|t| t.task_agent_id == a.id);
                json!({
                    "id": a.id, "kind": a.agent_kind.as_str(), "model": a.profile.model,
                    "passed": trials.clone().filter(|t| t.verdict.as_deref() == Some("passed")).count(),
                    "finished": trials.clone().filter(|t| t.phase == "finished").count(),
                    "total": trials.count(),
                })
            }).collect();
            let trials: Vec<_> = run.executions.iter().skip((page as usize).saturating_mul(20)).take(20)
                .map(|t| {
                    let case = run.cases.iter().find(|c| c.id == t.task_case_id).ok_or(AppError::BenchmarkNotFound)?;
                    let inspected = (inspect.as_ref() == Some(&t.id)).then(|| json!({
                        "prompt": case.content.prompt, "response": t.response_text, "report": t.report,
                        "metrics": t.metrics.as_ref().map(|m| json!({
                            "durationMs": m.total_duration_ms, "toolCalls": m.tool_call_count,
                            "tokens": m.token_usage.as_ref().map(|usage| usage.total_tokens),
                        })),
                    }));
                    Ok(json!({
                        "id": t.id, "agentId": t.task_agent_id, "case": case.content.name, "attempt": t.attempt,
                        "phase": t.phase, "status": t.verdict.as_ref().or(t.termination_reason.as_ref()).unwrap_or(&t.phase),
                        "detail": inspected,
                    }))
                }).collect::<Result<_, AppError>>()?;
            Ok(json!({
                "id": run.task.id, "name": run.benchmark_name, "versionNumber": run.version_number,
                "status": run.task.status.as_str(), "completionReason": run.completion_reason,
                "cancelRequested": run.cancel_requested, "fileAccess": run.permissions.file_access,
                "commandExecution": run.permissions.command_execution, "agents": agents, "trials": trials,
                "caseCount": run.cases.len(), "trialCount": run.executions.len(),
            }))
        }).await
    }

    /// Lists file changes retained for a completed trial.
    pub async fn artifacts(task: String, trial: String) -> Result<JsonValue, String> {
        super::desktop::run(move |s| async move {
            let rows = s.runs.execution_artifacts(&task, &trial).await?;
            Ok(JsonValue::Array(
                rows.into_iter()
                    .map(|file| {
                        json!({
                            "path": file.path, "change": file.change, "sizeBytes": file.size_bytes,
                        })
                    })
                    .collect(),
            ))
        })
        .await
    }

    /// Reads a bounded preview only for a file owned by the selected trial.
    pub async fn artifact_preview(
        task: String,
        trial: String,
        path: String,
    ) -> Result<JsonValue, String> {
        super::desktop::run(move |s| async move {
            let file = s
                .runs
                .execution_artifact_preview(&task, &trial, &path)
                .await?;
            Ok(json!({"path": file.path, "text": file.text, "truncated": file.truncated}))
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
