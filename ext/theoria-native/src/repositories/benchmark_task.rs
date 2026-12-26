use crate::models::benchmark::{
    self as benchmark, case as benchmark_case, evaluation as benchmark_evaluation,
    execution as benchmark_execution, mount, task as benchmark_task, task_agent, task_case,
    version,
};
use crate::models::domain::agent_kind::AgentKind;
use crate::models::domain::benchmark::BenchmarkMount;
use crate::models::domain::benchmark_task::{
    BenchmarkCaseExecution, BenchmarkExecutionResult, BenchmarkRunOptions, BenchmarkTaskAgent,
    BenchmarkTaskCase, BenchmarkTaskDetail, NewBenchmarkTaskPlan,
};
use crate::models::domain::task::{Task, TaskKind, TaskPermissions, TaskStatus};
use crate::models::task::{self as task, permissions};
use sea_orm::sea_query::{Expr, OnConflict, Query};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, ConnectionTrait, DatabaseBackend,
    DatabaseConnection, DbErr, EntityTrait, QueryFilter, QueryOrder, QuerySelect,
    SqliteTransactionMode, Statement, TransactionOptions, TransactionTrait,
};
use std::collections::HashMap;

/// A reused launch key with a different payload is distinct from a storage failure.
#[derive(Debug)]
pub(crate) enum PlanError {
    Conflict,
    Storage(DbErr),
}

impl From<DbErr> for PlanError {
    fn from(error: DbErr) -> Self {
        Self::Storage(error)
    }
}

/// Transactional persistence for one top-level Benchmark Task and its execution matrix.
#[derive(Clone)]
pub(crate) struct BenchmarkTaskRepository {
    /// Shared SeaORM connection used for transactional task persistence.
    pub(super) database: DatabaseConnection,
}

impl BenchmarkTaskRepository {
    pub(crate) fn new(database: DatabaseConnection) -> Self {
        Self { database }
    }

    /// Resolves an already committed idempotent request before mutable mount validation.
    pub(crate) async fn by_idempotency_key(
        &self,
        key: &str,
        request_json: &str,
    ) -> Result<Option<BenchmarkTaskDetail>, PlanError> {
        let row = benchmark_task::Entity::find()
            .filter(benchmark_task::Column::IdempotencyKey.eq(key))
            .one(&self.database)
            .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        if row.request_json != request_json {
            return Err(PlanError::Conflict);
        }
        Ok(self.get(&row.task_id).await?)
    }

    /// Writes the common Task identity and all N×M execution rows in one transaction.
    pub(crate) async fn create(
        &self,
        plan: NewBenchmarkTaskPlan,
    ) -> Result<BenchmarkTaskDetail, PlanError> {
        let NewBenchmarkTaskPlan {
            task,
            benchmark,
            agent_kinds,
            run_options,
            permissions: task_permissions,
            idempotency_key,
            request_json,
            rerun_of_task_id,
            restored_mount,
        } = plan;
        let transaction = self.database.begin().await?;
        if let Some(value) = restored_mount {
            mount::Entity::insert(mount::ActiveModel {
                id: Set(value.id),
                workspace_id: Set(value.workspace_id),
                benchmark_id: Set(value.benchmark_id),
                version_id: Set(value.version_id),
                pinned_at_ms: Set(value.pinned_at_ms),
                created_at_ms: Set(value.created_at_ms),
            })
            .on_conflict(
                OnConflict::columns([mount::Column::WorkspaceId, mount::Column::BenchmarkId])
                    .do_nothing()
                    .to_owned(),
            )
            .exec_without_returning(&transaction)
            .await?;
        }
        task::ActiveModel {
            id: Set(task.id.clone()),
            workspace_id: Set(task.workspace_id.clone()),
            title: Set(task.title.clone()),
            kind: Set(task.kind.as_str().to_string()),
            status: Set(task.status.as_str().to_string()),
            configuration_locked_at_ms: Set(task.configuration_locked_at_ms),
            pinned_at_ms: Set(task.pinned_at_ms),
            created_at_ms: Set(task.created_at_ms),
            updated_at_ms: Set(task.updated_at_ms),
        }
        .insert(&transaction)
        .await?;
        permissions::ActiveModel {
            task_id: Set(task.id.clone()),
            file_access: Set(task_permissions.file_access.as_str().to_owned()),
            command_execution: Set(task_permissions.command_execution.as_str().to_owned()),
            created_at_ms: Set(task.created_at_ms),
        }
        .insert(&transaction)
        .await?;
        let inserted = benchmark_task::Entity::insert(benchmark_task::ActiveModel {
            task_id: Set(task.id.clone()),
            version_id: Set(benchmark.version_id.clone()),
            idempotency_key: Set(idempotency_key.clone()),
            request_json: Set(request_json.clone()),
            rerun_of_task_id: Set(rerun_of_task_id),
            result_completeness: Set("incomplete".to_string()),
            completion_reason: Set(None),
            cancel_requested: Set(false),
        })
        .on_conflict(
            OnConflict::column(benchmark_task::Column::IdempotencyKey)
                .do_nothing()
                .to_owned(),
        )
        .exec_without_returning(&transaction)
        .await?;
        if inserted == 0 {
            // Another launch committed between the initial lookup and this transaction.
            transaction.rollback().await?;
            return self
                .by_idempotency_key(&idempotency_key, &request_json)
                .await?
                .ok_or(PlanError::Conflict);
        }

        let profiles = run_options.agent_profiles(&agent_kinds);
        for (position, profile) in profiles.iter().enumerate() {
            task_agent::ActiveModel {
                id: Set(format!("{}-agent-{position}", task.id)),
                task_id: Set(task.id.clone()),
                agent_kind: Set(profile.agent_kind.clone()),
                position: Set(position as i64),
            }
            .insert(&transaction)
            .await?;
        }
        for (position, _) in benchmark.document.cases.iter().enumerate() {
            if run_options
                .case_positions
                .as_ref()
                .is_some_and(|positions| !positions.contains(&position))
            {
                continue;
            }
            let task_case_id = format!("{}-case-{position}", task.id);
            task_case::ActiveModel {
                id: Set(task_case_id.clone()),
                task_id: Set(task.id.clone()),
                case_id: Set(format!("{}-case-{position}", benchmark.version_id)),
                version_id: Set(benchmark.version_id.clone()),
                position: Set(position as i64),
            }
            .insert(&transaction)
            .await?;
            for agent_position in 0..profiles.len() {
                for attempt in 1..=run_options.repetitions {
                    benchmark_execution::ActiveModel {
                        id: Set(format!(
                            "{}-execution-{position}-{agent_position}-{attempt}",
                            task.id
                        )),
                        attempt: Set(i64::from(attempt)),
                        task_id: Set(task.id.clone()),
                        task_case_id: Set(task_case_id.clone()),
                        task_agent_id: Set(format!("{}-agent-{agent_position}", task.id)),
                        phase: Set("queued".to_string()),
                        termination_reason: Set(None),
                        session_id: Set(None),
                        response_text: Set(None),
                        metrics_json: Set(None),
                        started_at_ms: Set(None),
                        finished_at_ms: Set(None),
                    }
                    .insert(&transaction)
                    .await?;
                }
            }
        }
        transaction.commit().await?;
        self.get(&task.id)
            .await?
            .ok_or_else(|| DbErr::Custom("Created benchmark task is missing".into()).into())
    }

    /// Finds the one mount allowed for a Workspace and Benchmark definition.
    pub(crate) async fn mount_for_benchmark(
        &self,
        workspace_id: &str,
        benchmark_id: &str,
    ) -> Result<Option<BenchmarkMount>, DbErr> {
        Ok(mount::Entity::find()
            .filter(mount::Column::WorkspaceId.eq(workspace_id))
            .filter(mount::Column::BenchmarkId.eq(benchmark_id))
            .one(&self.database)
            .await?
            .map(|row| BenchmarkMount {
                id: row.id,
                workspace_id: row.workspace_id,
                benchmark_id: row.benchmark_id,
                version_id: row.version_id,
                pinned_at_ms: row.pinned_at_ms,
                created_at_ms: row.created_at_ms,
            }))
    }

    /// Look up the owning case and phase without decoding any execution payloads.
    pub(crate) async fn execution_location(
        &self,
        task_id: &str,
        execution_id: &str,
    ) -> Result<Option<(String, String)>, DbErr> {
        benchmark_execution::Entity::find_by_id(execution_id)
            .select_only()
            .columns([
                benchmark_execution::Column::TaskCaseId,
                benchmark_execution::Column::Phase,
            ])
            .filter(benchmark_execution::Column::TaskId.eq(task_id))
            .into_tuple()
            .one(&self.database)
            .await
    }

    /// Restores a Benchmark Task without loading work-task inputs.
    pub(crate) async fn get(&self, task_id: &str) -> Result<Option<BenchmarkTaskDetail>, DbErr> {
        let task_row = task::Entity::find_by_id(task_id)
            .one(&self.database)
            .await?;
        let Some(task_row) = task_row else {
            return Ok(None);
        };
        let kind = TaskKind::parse(&task_row.kind)
            .ok_or_else(|| DbErr::Custom("Invalid task kind".into()))?;
        if kind != TaskKind::Benchmark {
            return Err(DbErr::Custom("Expected a benchmark task".into()));
        }
        let task = Task {
            id: task_row.id,
            workspace_id: task_row.workspace_id,
            title: task_row.title,
            kind,
            status: TaskStatus::parse(&task_row.status)
                .ok_or_else(|| DbErr::Custom("Invalid task status".into()))?,
            configuration_locked_at_ms: task_row.configuration_locked_at_ms,
            pinned_at_ms: task_row.pinned_at_ms,
            created_at_ms: task_row.created_at_ms,
            updated_at_ms: task_row.updated_at_ms,
        };
        let extension = benchmark_task::Entity::find_by_id(task_id)
            .one(&self.database)
            .await?
            .ok_or_else(|| DbErr::Custom("Benchmark task extension is missing".into()))?;
        let request: serde_json::Value = serde_json::from_str(&extension.request_json)
            .map_err(|error| DbErr::Json(error.to_string()))?;
        let run_options = request
            .get("runOptions")
            .cloned()
            .map(serde_json::from_value::<BenchmarkRunOptions>)
            .transpose()
            .map_err(|error| DbErr::Json(error.to_string()))?
            .unwrap_or_default();
        let version = version::Entity::find_by_id(&extension.version_id)
            .one(&self.database)
            .await?
            .ok_or_else(|| DbErr::Custom("Benchmark task version is missing".into()))?;
        let definition = benchmark::Entity::find_by_id(&version.benchmark_id)
            .one(&self.database)
            .await?
            .ok_or_else(|| DbErr::Custom("Benchmark definition is missing".into()))?;
        let permission = permissions::Entity::find_by_id(task_id)
            .one(&self.database)
            .await?
            .ok_or_else(|| DbErr::Custom("Task permissions are missing".into()))?;

        let agents = task_agent::Entity::find()
            .filter(task_agent::Column::TaskId.eq(task_id))
            .order_by_asc(task_agent::Column::Position)
            .all(&self.database)
            .await?
            .into_iter()
            .map(|row| {
                Ok(BenchmarkTaskAgent {
                    id: row.id,
                    agent_kind: AgentKind::parse(&row.agent_kind)
                        .ok_or_else(|| DbErr::Custom("Invalid benchmark agent".into()))?,
                    profile: run_options
                        .profiles
                        .get(row.position as usize)
                        .cloned()
                        .unwrap_or_else(|| {
                            crate::models::domain::benchmark_task::BenchmarkAgentProfile {
                                agent_kind: row.agent_kind.clone(),
                                ..Default::default()
                            }
                        }),
                    position: usize::try_from(row.position)
                        .map_err(|_| DbErr::Custom("Invalid agent position".into()))?,
                })
            })
            .collect::<Result<Vec<_>, DbErr>>()?;

        let task_case_rows = task_case::Entity::find()
            .filter(task_case::Column::TaskId.eq(task_id))
            .order_by_asc(task_case::Column::Position)
            .all(&self.database)
            .await?;
        let case_ids = task_case_rows
            .iter()
            .map(|row| row.case_id.clone())
            .collect::<Vec<_>>();
        let case_rows = benchmark_case::Entity::find()
            .filter(benchmark_case::Column::Id.is_in(case_ids))
            .all(&self.database)
            .await?;
        let mut cases_by_id = case_rows
            .into_iter()
            .map(|row| (row.id.clone(), row))
            .collect::<HashMap<_, _>>();
        let cases = task_case_rows
            .into_iter()
            .map(|row| {
                let content = cases_by_id
                    .remove(&row.case_id)
                    .ok_or_else(|| DbErr::Custom("Benchmark task case is missing".into()))?
                    .content_json;
                Ok(BenchmarkTaskCase {
                    id: row.id,
                    case_id: row.case_id,
                    position: usize::try_from(row.position)
                        .map_err(|_| DbErr::Custom("Invalid case position".into()))?,
                    content: serde_json::from_str(&content)
                        .map_err(|error| DbErr::Json(error.to_string()))?,
                })
            })
            .collect::<Result<Vec<_>, DbErr>>()?;

        let execution_rows = benchmark_execution::Entity::find()
            .filter(benchmark_execution::Column::TaskId.eq(task_id))
            .order_by_asc(benchmark_execution::Column::TaskCaseId)
            .order_by_asc(benchmark_execution::Column::TaskAgentId)
            .all(&self.database)
            .await?;
        let execution_ids = execution_rows
            .iter()
            .map(|row| row.id.clone())
            .collect::<Vec<_>>();
        let evaluation_rows = benchmark_evaluation::Entity::find()
            .filter(benchmark_evaluation::Column::ExecutionId.is_in(execution_ids))
            .all(&self.database)
            .await?;
        let mut evaluations_by_execution = evaluation_rows
            .into_iter()
            .map(|row| (row.execution_id.clone(), row))
            .collect::<HashMap<_, _>>();
        let executions = execution_rows
            .into_iter()
            .map(|row| {
                let evaluation = evaluations_by_execution.remove(&row.id);
                let metrics = row
                    .metrics_json
                    .map(|value| serde_json::from_str(&value))
                    .transpose()
                    .map_err(|error| DbErr::Json(error.to_string()))?;
                let (verdict, report) = match evaluation {
                    Some(value) => (
                        Some(value.verdict),
                        Some(
                            serde_json::from_str(&value.report_json)
                                .map_err(|error| DbErr::Json(error.to_string()))?,
                        ),
                    ),
                    None => (None, None),
                };
                Ok(BenchmarkCaseExecution {
                    id: row.id,
                    task_case_id: row.task_case_id,
                    task_agent_id: row.task_agent_id,
                    attempt: u32::try_from(row.attempt)
                        .map_err(|_| DbErr::Custom("Invalid trial number".into()))?,
                    phase: row.phase,
                    termination_reason: row.termination_reason,
                    session_id: row.session_id,
                    response_text: row.response_text,
                    metrics,
                    started_at_ms: row.started_at_ms,
                    finished_at_ms: row.finished_at_ms,
                    verdict,
                    report,
                })
            })
            .collect::<Result<Vec<_>, DbErr>>()?;

        Ok(Some(BenchmarkTaskDetail {
            task,
            benchmark_id: definition.id,
            benchmark_name: definition.name,
            version_id: extension.version_id,
            version_number: version.number,
            rerun_of_task_id: extension.rerun_of_task_id,
            result_completeness: extension.result_completeness,
            completion_reason: extension.completion_reason,
            cancel_requested: extension.cancel_requested,
            run_options,
            permissions: TaskPermissions::parse(
                &permission.file_access,
                &permission.command_execution,
            )
            .ok_or_else(|| DbErr::Custom("Invalid benchmark permissions".into()))?,
            agents,
            cases,
            executions,
        }))
    }

    /// Reconciles one failed worker or all abandoned runs on startup. A committed
    /// cancellation remains terminal even if the worker exited before draining.
    pub(crate) async fn finalize_interrupted(
        &self,
        task_id: Option<&str>,
        now: i64,
    ) -> Result<u64, DbErr> {
        let transaction = self.database.begin().await?;
        let mut count = 0;
        for (cancelled, status, reason) in [
            (true, "stopped", "cancelled"),
            (false, "failed", "interrupted"),
        ] {
            let mut active = Query::select()
                .column(task::Column::Id)
                .from(task::Entity)
                .and_where(task::Column::Kind.eq("benchmark"))
                .and_where(task::Column::Status.is_in(["preparing", "running", "waiting"]))
                .to_owned();
            if let Some(id) = task_id {
                active.and_where(task::Column::Id.eq(id));
            }
            let ids = Query::select()
                .column(benchmark_task::Column::TaskId)
                .from(benchmark_task::Entity)
                .and_where(benchmark_task::Column::TaskId.in_subquery(active))
                .and_where(benchmark_task::Column::CancelRequested.eq(cancelled))
                .to_owned();
            benchmark_execution::Entity::update_many()
                .col_expr(benchmark_execution::Column::Phase, Expr::value("finished"))
                .col_expr(
                    benchmark_execution::Column::TerminationReason,
                    Expr::value(reason),
                )
                .col_expr(benchmark_execution::Column::FinishedAtMs, Expr::value(now))
                .filter(benchmark_execution::Column::TaskId.in_subquery(ids.clone()))
                .filter(benchmark_execution::Column::Phase.ne("finished"))
                .exec(&transaction)
                .await?;
            benchmark_task::Entity::update_many()
                .col_expr(
                    benchmark_task::Column::ResultCompleteness,
                    Expr::value("incomplete"),
                )
                .col_expr(
                    benchmark_task::Column::CompletionReason,
                    Expr::value(reason),
                )
                .filter(benchmark_task::Column::TaskId.in_subquery(ids.clone()))
                .exec(&transaction)
                .await?;
            count += task::Entity::update_many()
                .col_expr(task::Column::Status, Expr::value(status))
                .col_expr(task::Column::UpdatedAtMs, Expr::value(now))
                .filter(task::Column::Id.in_subquery(ids))
                .exec(&transaction)
                .await?
                .rows_affected;
        }
        transaction.commit().await?;
        Ok(count)
    }

    /// Requeues only process-interrupted cells, preserving every committed score and artifact.
    pub(crate) async fn resume_interrupted(&self, task_id: &str, now: i64) -> Result<bool, DbErr> {
        let transaction = self.database.begin().await?;
        let eligible = Query::select()
            .column(benchmark_task::Column::TaskId)
            .from(benchmark_task::Entity)
            .and_where(benchmark_task::Column::CompletionReason.eq("interrupted"))
            .and_where(benchmark_task::Column::CancelRequested.eq(false))
            .to_owned();
        let updated = task::Entity::update_many()
            .col_expr(task::Column::Status, Expr::value("preparing"))
            .col_expr(task::Column::UpdatedAtMs, Expr::value(now))
            .filter(task::Column::Id.eq(task_id))
            .filter(task::Column::Status.eq("failed"))
            .filter(task::Column::Id.in_subquery(eligible))
            .exec(&transaction)
            .await?;
        if updated.rows_affected == 0 {
            transaction.rollback().await?;
            return Ok(false);
        }
        benchmark_execution::Entity::update_many()
            .col_expr(benchmark_execution::Column::Phase, Expr::value("queued"))
            .col_expr(
                benchmark_execution::Column::TerminationReason,
                Expr::value(Option::<String>::None),
            )
            .col_expr(
                benchmark_execution::Column::SessionId,
                Expr::value(Option::<String>::None),
            )
            .col_expr(
                benchmark_execution::Column::ResponseText,
                Expr::value(Option::<String>::None),
            )
            .col_expr(
                benchmark_execution::Column::MetricsJson,
                Expr::value(Option::<String>::None),
            )
            .col_expr(
                benchmark_execution::Column::StartedAtMs,
                Expr::value(Option::<i64>::None),
            )
            .col_expr(
                benchmark_execution::Column::FinishedAtMs,
                Expr::value(Option::<i64>::None),
            )
            .filter(benchmark_execution::Column::TaskId.eq(task_id))
            .filter(benchmark_execution::Column::TerminationReason.eq("interrupted"))
            .exec(&transaction)
            .await?;
        benchmark_task::Entity::update_many()
            .col_expr(
                benchmark_task::Column::CompletionReason,
                Expr::value(Option::<String>::None),
            )
            .filter(benchmark_task::Column::TaskId.eq(task_id))
            .exec(&transaction)
            .await?;
        transaction.commit().await?;
        Ok(true)
    }

    /// Marks a newly created task as runnable after its complete plan is visible.
    pub(crate) async fn mark_running(&self, task_id: &str, now: i64) -> Result<bool, DbErr> {
        let update = task::Entity::update_many()
            .col_expr(task::Column::Status, Expr::value("running"))
            .col_expr(task::Column::UpdatedAtMs, Expr::value(now))
            .filter(task::Column::Id.eq(task_id))
            .filter(task::Column::Status.eq("preparing"))
            .exec(&self.database)
            .await?;
        Ok(update.rows_affected == 1)
    }

    /// Claims one queued matrix cell so duplicate scheduler wakeups cannot start it twice.
    pub(crate) async fn claim_execution(&self, execution_id: &str) -> Result<bool, DbErr> {
        let cancelled_tasks = Query::select()
            .column(benchmark_task::Column::TaskId)
            .from(benchmark_task::Entity)
            .and_where(benchmark_task::Column::CancelRequested.eq(true))
            .to_owned();
        let updated = benchmark_execution::Entity::update_many()
            .col_expr(benchmark_execution::Column::Phase, Expr::value("preparing"))
            .filter(benchmark_execution::Column::Id.eq(execution_id))
            .filter(benchmark_execution::Column::Phase.eq("queued"))
            .filter(benchmark_execution::Column::TaskId.not_in_subquery(cancelled_tasks))
            .exec(&self.database)
            .await?;
        Ok(updated.rows_affected == 1)
    }

    /// Records the moment an Agent receives one case.
    pub(crate) async fn mark_execution_running(
        &self,
        execution_id: &str,
        now: i64,
    ) -> Result<bool, DbErr> {
        let updated = benchmark_execution::Entity::update_many()
            .col_expr(benchmark_execution::Column::Phase, Expr::value("running"))
            .col_expr(benchmark_execution::Column::StartedAtMs, Expr::value(now))
            .filter(benchmark_execution::Column::Id.eq(execution_id))
            .filter(benchmark_execution::Column::Phase.eq("preparing"))
            .exec(&self.database)
            .await?;
        Ok(updated.rows_affected == 1)
    }

    /// Persists cancellation before stopping new claims or signalling an active Agent.
    pub(crate) async fn request_cancel(&self, task_id: &str, now: i64) -> Result<bool, DbErr> {
        let transaction = self.database.begin().await?;
        let active_tasks = Query::select()
            .column(task::Column::Id)
            .from(task::Entity)
            .and_where(task::Column::Status.is_in(["preparing", "running", "waiting"]))
            .to_owned();
        let requested = benchmark_task::Entity::update_many()
            .col_expr(benchmark_task::Column::CancelRequested, Expr::value(true))
            .filter(benchmark_task::Column::TaskId.eq(task_id))
            .filter(benchmark_task::Column::TaskId.in_subquery(active_tasks))
            .exec(&transaction)
            .await?;
        if requested.rows_affected == 0 {
            transaction.commit().await?;
            return Ok(false);
        }
        benchmark_execution::Entity::update_many()
            .col_expr(benchmark_execution::Column::Phase, Expr::value("finished"))
            .col_expr(
                benchmark_execution::Column::TerminationReason,
                Expr::value("cancelled"),
            )
            .col_expr(benchmark_execution::Column::FinishedAtMs, Expr::value(now))
            .filter(benchmark_execution::Column::TaskId.eq(task_id))
            .filter(benchmark_execution::Column::Phase.is_in(["queued", "preparing"]))
            .exec(&transaction)
            .await?;
        benchmark_execution::Entity::update_many()
            .col_expr(benchmark_execution::Column::Phase, Expr::value("stopping"))
            .filter(benchmark_execution::Column::TaskId.eq(task_id))
            .filter(benchmark_execution::Column::Phase.is_in([
                "running",
                "collecting",
                "evaluating",
            ]))
            .exec(&transaction)
            .await?;
        transaction.commit().await?;
        Ok(true)
    }

    /// Saves one cell's output and optional score without allowing later callbacks to overwrite it.
    pub(crate) async fn finish_execution(
        &self,
        execution_id: &str,
        result: BenchmarkExecutionResult,
    ) -> Result<(), DbErr> {
        let metrics_json = result
            .metrics
            .map(|metrics| serde_json::to_string(&metrics))
            .transpose()
            .map_err(|error| DbErr::Json(error.to_string()))?;
        let transaction = self.database.begin().await?;
        let updated = benchmark_execution::Entity::update_many()
            .col_expr(benchmark_execution::Column::Phase, Expr::value("finished"))
            .col_expr(
                benchmark_execution::Column::TerminationReason,
                Expr::value(result.termination_reason),
            )
            .col_expr(
                benchmark_execution::Column::SessionId,
                Expr::value(result.session_id),
            )
            .col_expr(
                benchmark_execution::Column::ResponseText,
                Expr::value(result.response_text),
            )
            .col_expr(
                benchmark_execution::Column::MetricsJson,
                Expr::value(metrics_json),
            )
            .col_expr(
                benchmark_execution::Column::FinishedAtMs,
                Expr::value(result.finished_at_ms),
            )
            .filter(benchmark_execution::Column::Id.eq(execution_id))
            .filter(benchmark_execution::Column::Phase.is_in([
                "preparing",
                "running",
                "collecting",
                "evaluating",
                "stopping",
            ]))
            .exec(&transaction)
            .await?;
        if updated.rows_affected != 1 {
            transaction.rollback().await?;
            return Err(DbErr::Custom("Benchmark execution is not active".into()));
        }
        if let Some(report) = result.report {
            benchmark_evaluation::ActiveModel {
                execution_id: Set(execution_id.to_string()),
                verdict: Set(if report.passed { "passed" } else { "failed" }.to_string()),
                validator_version: Set(1),
                report_json: Set(serde_json::to_string(&report)
                    .map_err(|error| DbErr::Json(error.to_string()))?),
                created_at_ms: Set(result.finished_at_ms),
            }
            .insert(&transaction)
            .await?;
        }
        transaction.commit().await
    }

    /// Derives aggregate lifecycle and completeness from the persisted matrix.
    pub(crate) async fn refresh_status(&self, task_id: &str, now: i64) -> Result<(), DbErr> {
        // Acquire the writer slot before reading so a late worker cannot publish
        // a stale aggregate over a committed cancellation or interruption.
        let transaction = self
            .database
            .begin_with_options(TransactionOptions {
                sqlite_transaction_mode: Some(SqliteTransactionMode::Immediate),
                ..TransactionOptions::default()
            })
            .await?;
        let row = transaction
            .query_one_raw(Statement::from_sql_and_values(
                DatabaseBackend::Sqlite,
                "SELECT t.status, bt.cancel_requested, COUNT(e.id) AS total,
                    COUNT(*) FILTER (WHERE e.phase = 'finished') AS finished,
                    COUNT(*) FILTER (WHERE v.verdict IS NOT NULL
                        OR e.termination_reason IN ('timed_out', 'agent_error')) AS countable
             FROM tasks t
             JOIN benchmark_tasks bt ON bt.task_id = t.id
             LEFT JOIN benchmark_case_executions e ON e.task_id = t.id
             LEFT JOIN benchmark_evaluations v ON v.execution_id = e.id
             WHERE t.id = ? GROUP BY t.id",
                [task_id.into()],
            ))
            .await?
            .ok_or_else(|| DbErr::Custom("Benchmark task is missing".into()))?;
        let total: i64 = row.try_get("", "total")?;
        if total == 0 {
            return Err(DbErr::Custom("Benchmark task matrix is missing".into()));
        }
        let current = TaskStatus::parse(&row.try_get::<String>("", "status")?)
            .ok_or_else(|| DbErr::Custom("Invalid task status".into()))?;
        if matches!(
            current,
            TaskStatus::Completed | TaskStatus::Failed | TaskStatus::Stopped
        ) {
            return transaction.commit().await;
        }
        let finished: i64 = row.try_get("", "finished")?;
        let countable: i64 = row.try_get("", "countable")?;
        let cancelled: bool = row.try_get("", "cancel_requested")?;
        let (status, completeness, reason) = if finished < total {
            ("running", "incomplete", None)
        } else if cancelled {
            ("stopped", "incomplete", Some("cancelled"))
        } else if countable == total {
            ("completed", "complete", Some("normal"))
        } else {
            ("failed", "incomplete", Some("evaluation_error"))
        };
        benchmark_task::Entity::update_many()
            .col_expr(
                benchmark_task::Column::ResultCompleteness,
                Expr::value(completeness),
            )
            .col_expr(
                benchmark_task::Column::CompletionReason,
                Expr::value(reason.map(str::to_string)),
            )
            .filter(benchmark_task::Column::TaskId.eq(task_id))
            .exec(&transaction)
            .await?;
        task::Entity::update_many()
            .col_expr(task::Column::Status, Expr::value(status))
            .col_expr(task::Column::UpdatedAtMs, Expr::value(now))
            .filter(task::Column::Id.eq(task_id))
            .exec(&transaction)
            .await?;
        transaction.commit().await
    }
}
