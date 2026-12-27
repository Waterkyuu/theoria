use crate::{
    libs::benchmark_environment::DependencyState,
    models::domain::{
        agent_kind::AgentKind,
        benchmark::{
            BenchmarkDetail, BenchmarkDocument, BenchmarkDraft, BenchmarkMount, BenchmarkSummary,
            BenchmarkValidationIssue,
        },
        benchmark_task::{
            BenchmarkAgentResult, BenchmarkEvaluationCheck, BenchmarkResults, BenchmarkRunOptions,
        },
        task::{CommandExecution, FileAccess, TaskStatus},
    },
};
use nsh_core::prelude::*;
use std::collections::BTreeMap;

/// Saved classification and latest version information.
#[derive(Clone, JsObject)]
pub(crate) struct CatalogEntry {
    /// Stable definition identifier.
    id: String,
    /// Catalog title.
    name: String,
    /// Summary of the task being measured.
    description: String,
    /// Classification identifier.
    tag_id: String,
    /// Determines whether editing is available.
    author: String,
    /// Whether new mounts are disabled.
    archived: bool,
    /// Latest published version identifier.
    version_id: String,
    /// Monotonic published version number.
    version_number: i64,
    /// Number of cases in this version.
    case_count: i64,
    /// Original attribution.
    #[prop(nullable)]
    source: Option<String>,
}
impl From<BenchmarkSummary> for CatalogEntry {
    fn from(row: BenchmarkSummary) -> Self {
        Self {
            id: row.id,
            name: row.name,
            description: row.description,
            tag_id: row.tag_id,
            author: row.author,
            archived: row.archived,
            version_id: row.version_id,
            version_number: row.version_number,
            case_count: row.case_count,
            source: row.source,
        }
    }
}

/// A selected immutable version and its current catalog entry.
#[derive(Clone, JsObject)]
pub(crate) struct PublishedBenchmark {
    /// Current catalog information.
    summary: CatalogEntry,
    /// Version selected by this mount.
    version_id: String,
    /// Version number at publication.
    version_number: i64,
    /// Saved suite contents.
    document: BenchmarkDocument,
}
impl From<BenchmarkDetail> for PublishedBenchmark {
    fn from(row: BenchmarkDetail) -> Self {
        Self {
            summary: row.summary.into(),
            version_id: row.version_id,
            version_number: row.version_number,
            document: row.document,
        }
    }
}

/// Position and reason of an invalid field.
#[derive(Clone, JsObject)]
pub(crate) struct PublicationIssue {
    /// Field path inside the document.
    field: String,
    /// Stable localization key.
    code: String,
}
impl From<BenchmarkValidationIssue> for PublicationIssue {
    fn from(issue: BenchmarkValidationIssue) -> Self {
        Self {
            field: issue.field,
            code: issue.code.into(),
        }
    }
}

/// Editable draft with its concurrency token.
#[derive(Clone, JsObject)]
pub(crate) struct DraftView {
    /// Local draft key.
    id: String,
    /// Revision required for updates.
    revision: i64,
    /// Absent for a new definition.
    #[prop(nullable)]
    benchmark_id: Option<String>,
    /// Working document.
    document: BenchmarkDocument,
    /// Current publication blockers.
    issues: Vec<PublicationIssue>,
}
impl From<BenchmarkDraft> for DraftView {
    fn from(row: BenchmarkDraft) -> Self {
        let issues = row
            .document
            .publication_issues()
            .into_iter()
            .map(Into::into)
            .collect();
        Self {
            id: row.id,
            revision: row.revision,
            benchmark_id: row.benchmark_id,
            document: row.document,
            issues,
        }
    }
}

/// Workspace attachment without storage metadata.
#[derive(Clone, JsObject)]
pub(crate) struct Mount {
    /// Association identifier.
    id: String,
    /// Workspace containing the attachment.
    workspace_id: String,
    /// Library entry.
    benchmark_id: String,
    /// Selected published version.
    version_id: String,
    /// Whether the association sorts first.
    pinned: bool,
}
impl From<BenchmarkMount> for Mount {
    fn from(row: BenchmarkMount) -> Self {
        Self {
            id: row.id,
            workspace_id: row.workspace_id,
            benchmark_id: row.benchmark_id,
            version_id: row.version_id,
            pinned: row.pinned_at_ms.is_some(),
        }
    }
}

/// Portable template preview before copying assets.
#[derive(Clone, JsObject)]
pub(crate) struct ImportPreview {
    /// Template title.
    pub(crate) name: String,
    /// Template purpose.
    pub(crate) description: String,
    /// Number of cases to import.
    pub(crate) case_count: usize,
    /// Number of managed files to create.
    pub(crate) file_count: usize,
    /// Invalid fields requiring edits.
    pub(crate) issues: Vec<PublicationIssue>,
}

/// Bounded text or binary metadata for an imported file.
#[derive(Clone, JsObject)]
pub(crate) struct AssetPreview {
    /// UTF-8 prefix when readable.
    #[prop(nullable)]
    pub(crate) text: Option<String>,
    /// Complete file length.
    pub(crate) size_bytes: u64,
    /// Whether the preview omits trailing bytes.
    pub(crate) truncated: bool,
}

/// Output file selected in a completed trial.
#[derive(Clone, JsObject)]
pub(crate) struct ArtifactPreview {
    /// Path within the trial workspace.
    pub(crate) path: String,
    /// UTF-8 prefix when readable.
    #[prop(nullable)]
    pub(crate) text: Option<String>,
    /// Whether the preview omits trailing bytes.
    pub(crate) truncated: bool,
}

/// Availability of the local benchmark dependencies.
#[derive(Clone, JsObject)]
pub(crate) struct EnvironmentStatus {
    /// Pinned runner version.
    pub(crate) harbor: DependencyState,
    /// Engine availability.
    pub(crate) docker: DependencyState,
    /// Cached verification image.
    pub(crate) verifier_image: DependencyState,
    /// Platform-specific installation page.
    pub(crate) docker_install_url: String,
}

/// A prerequisite blocking execution.
#[derive(Clone, JsObject)]
pub(crate) struct LaunchIssue {
    /// Stable prerequisite identifier.
    pub(crate) kind: crate::models::domain::benchmark_task::BenchmarkPreflightIssueKind,
    /// Affected product.
    #[prop(nullable)]
    pub(crate) agent: Option<AgentKind>,
    /// Zero-based case position.
    #[prop(nullable)]
    pub(crate) position: Option<usize>,
}

/// Exactly one launch outcome is available.
#[derive(Clone, JsObject)]
#[prop(tag = "kind")]
pub(crate) enum LaunchResult {
    Started {
        /// Task to navigate to.
        id: String,
    },
    Blocked {
        /// Requirements to correct before retrying.
        issues: Vec<LaunchIssue>,
    },
}

/// A paged matrix with scores across all pages.
#[derive(Clone, JsObject)]
pub(crate) struct RunPage {
    /// Task to resume or inspect.
    id: String,
    /// Benchmark title.
    name: String,
    /// Published version in use.
    version_number: i64,
    /// Aggregate lifecycle.
    status: TaskStatus,
    /// Reason for a terminal state.
    #[prop(nullable)]
    completion_reason: Option<String>,
    /// Whether a stop has been requested.
    cancel_requested: bool,
    /// Frozen file policy.
    file_access: FileAccess,
    /// Frozen process policy.
    command_execution: CommandExecution,
    /// Number of selected cases.
    case_count: i64,
    /// Number of trials across all pages.
    trial_count: i64,
    /// Aggregate results per profile.
    agents: Vec<BenchmarkAgentResult>,
    /// Current page only.
    trials: Vec<Trial>,
}

/// One cell in the benchmark matrix.
#[derive(Clone, JsObject)]
pub(crate) struct Trial {
    /// Trial identifier.
    id: String,
    /// Profile identifier.
    agent_id: String,
    /// Case title.
    case: String,
    /// Independent repetition.
    attempt: i64,
    /// Lifecycle phase.
    phase: String,
    /// Verdict or latest termination reason.
    #[prop(
        ts = "'agent_error' | 'cancelled' | 'collecting' | 'completed' | 'environment_error' | 'evaluating' | 'evaluation_error' | 'failed' | 'finished' | 'interaction_required' | 'interrupted' | 'passed' | 'preparing' | 'queued' | 'running' | 'stopped' | 'stopping' | 'timed_out' | 'waiting' | 'waiting_permission'"
    )]
    status: String,
    /// Only returned for the requested cell.
    #[prop(nullable)]
    detail: Option<TrialDetail>,
}

/// Public evaluation output without tool payloads or process metadata.
#[derive(Clone, JsObject)]
pub(crate) struct TrialDetail {
    /// Request given to the product.
    prompt: String,
    /// Completed answer.
    #[prop(nullable)]
    response: Option<String>,
    /// Verifier output.
    #[prop(nullable)]
    report: Option<TrialReport>,
    /// Summary measurements.
    #[prop(nullable)]
    metrics: Option<TrialMetrics>,
}

/// Safe evaluation data, preserving external harness metadata.
#[derive(Clone, JsObject)]
pub(crate) struct TrialReport {
    /// All required checks passed.
    passed: bool,
    /// Individual check outcomes.
    checks: Vec<BenchmarkEvaluationCheck>,
    /// Named scores supplied by external evaluators.
    #[prop(nullable)]
    rewards: Option<BTreeMap<String, f64>>,
    /// Pinned harness used for scoring.
    #[prop(nullable)]
    runner_version: Option<String>,
    /// Identity of the upstream task.
    #[prop(nullable)]
    task_checksum: Option<String>,
}

/// Trial counters for the results panel.
#[derive(Clone, JsObject)]
pub(crate) struct TrialMetrics {
    /// Wall time in milliseconds.
    duration_ms: u64,
    /// Number of tool invocations.
    tool_calls: u64,
    /// Provider-reported token usage.
    #[prop(nullable)]
    tokens: Option<u64>,
}

impl TryFrom<BenchmarkResults> for RunPage {
    type Error = crate::errors::AppError;
    fn try_from(run: BenchmarkResults) -> Result<Self, Self::Error> {
        let mut trials = Vec::with_capacity(run.trials.len());
        for t in run.trials {
            let detail = if let Some(d) = t.detail {
                let metrics = d.metrics.map(|m| TrialMetrics {
                    duration_ms: m.total_duration_ms,
                    tool_calls: m.tool_call_count,
                    tokens: m.token_usage.map(|u| u.total_tokens),
                });
                let report = if let Some(r) = d.report {
                    let rewards = r
                        .rewards
                        .map(|scores| {
                            scores
                                .into_iter()
                                .map(|(key, value)| {
                                    value
                                        .as_f64()
                                        .map(|score| (key, score))
                                        .ok_or(Self::Error::TaskResultFailed)
                                })
                                .collect::<Result<_, _>>()
                        })
                        .transpose()?;
                    Some(TrialReport {
                        passed: r.passed,
                        checks: r.checks,
                        rewards,
                        runner_version: r.runner_version,
                        task_checksum: r.task_checksum,
                    })
                } else {
                    None
                };
                Some(TrialDetail {
                    prompt: d.prompt,
                    response: d.response,
                    metrics,
                    report,
                })
            } else {
                None
            };
            trials.push(Trial {
                id: t.id,
                agent_id: t.agent_id,
                case: t.case,
                attempt: t.attempt,
                phase: t.phase,
                status: t.status,
                detail,
            });
        }
        Ok(Self {
            id: run.id,
            name: run.name,
            version_number: run.version_number,
            status: run.status,
            completion_reason: run.completion_reason,
            cancel_requested: run.cancel_requested,
            file_access: run.permissions.file_access,
            command_execution: run.permissions.command_execution,
            case_count: run.case_count,
            trial_count: run.trial_count,
            agents: run.agents,
            trials,
        })
    }
}

#[derive(Clone, JsObject)]
#[prop(exact)]
pub(crate) struct DraftInput {
    /// Omitted for a new draft.
    pub(crate) id: Option<String>,
    /// Last persisted revision for conflict detection.
    pub(crate) revision: Option<i64>,
    /// Published definition being edited, absent for duplicates.
    pub(crate) benchmark_id: Option<String>,
    /// Editable content, including incomplete cases.
    pub(crate) document: BenchmarkDocument,
}

#[derive(Clone, JsObject)]
#[prop(exact)]
pub(crate) struct LaunchInput {
    /// Workspace selected in the shell.
    pub(crate) workspace_id: String,
    /// Workspace-local attachment.
    pub(crate) mount_id: String,
    /// Prevents launching a newly updated version from a stale editor.
    pub(crate) version_id: String,
    /// Explicit opt-in to isolated file edits.
    pub(crate) allow_edits: bool,
    /// Frozen command policy checked by the service.
    pub(crate) command_execution: CommandExecution,
    /// Matrix selection and pinned runner.
    pub(crate) options: BenchmarkRunOptions,
}
