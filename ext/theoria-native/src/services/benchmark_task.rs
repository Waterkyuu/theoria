use super::benchmark_artifacts::{compare_artifacts, copy_directory, preview_artifact};
use super::benchmark_evaluation::{evaluate_checks, execution_metrics};
use crate::errors::AppError;
use crate::libs::agent::{AgentSessionRunOutput, AgentTurnOutcome};
use crate::libs::benchmark_verifier::BenchmarkVerifier;
use crate::models::domain::agent_kind::AgentKind;
use crate::models::domain::agent_status::AgentLoginStatus;
use crate::models::domain::benchmark::{BenchmarkCheck, safe_asset_id, safe_relative_path};
use crate::models::domain::benchmark_task::{
    BenchmarkAgentInvocation, BenchmarkArtifactFile, BenchmarkArtifactPreview,
    BenchmarkCaseExecution, BenchmarkExecutionResult, BenchmarkRerunConfiguration,
    BenchmarkTaskAgent, BenchmarkTaskCase, BenchmarkTaskDetail, NewBenchmarkTaskPlan,
};
use crate::models::domain::benchmark_task::{
    BenchmarkPreflightIssue, BenchmarkPreflightIssueKind, BenchmarkResults, BenchmarkRunner,
    BenchmarkTaskConfiguration, BenchmarkTaskPreview,
};
use crate::models::domain::task::{Task, TaskKind, TaskPermissions, TaskStatus};
use crate::now_ms;
use crate::repositories::benchmark::BenchmarkRepository;
use crate::repositories::benchmark_task::{BenchmarkTaskRepository, PlanError};
use crate::services::agent_runtime::{AgentRuntime, run_benchmark_agent};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

impl From<PlanError> for AppError {
    fn from(value: PlanError) -> Self {
        match value {
            PlanError::Conflict => Self::BenchmarkConflict,
            PlanError::Storage(source) => Self::BenchmarkDatabaseFailed.with_source(source),
        }
    }
}

static IDENTIFIER_SEQUENCE: AtomicU64 = AtomicU64::new(1);
const MAX_CONCURRENT_BENCHMARK_EXECUTIONS: usize = 4;

/// Owned matrix cell state passed to an independently scheduled worker.
struct BenchmarkCellWork {
    /// Owning Task whose aggregate is refreshed after this cell finishes.
    task_id: String,
    /// Frozen Case content for this cell.
    case: BenchmarkTaskCase,
    /// Selected Agent for this cell.
    agent: BenchmarkTaskAgent,
    /// Persisted cell claimed by this worker.
    execution: BenchmarkCaseExecution,
    /// Frozen permissions shared across the Task.
    permissions: TaskPermissions,
    /// Pinned environment and scoring protocol for this cell.
    runner: BenchmarkRunner,
    /// Case baseline failure to persist without starting an Agent.
    baseline_error: Option<AppError>,
}

/// Benchmark execution configuration is independent of catalog editing and work Task inputs.
#[derive(Clone)]
pub(crate) struct BenchmarkTaskService {
    /// Published definitions and workspace mounts.
    repository: BenchmarkRepository,
    /// Atomic benchmark Task plans and result queries.
    task_repository: BenchmarkTaskRepository,
    /// Root of the immutable input assets.
    asset_directory: PathBuf,
    /// Root of Task-owned baselines and execution artifacts.
    app_data_directory: PathBuf,
    /// Serializes explicit setup mutations across dialogs.
    environment_setup: Arc<tokio::sync::Mutex<()>>,
    /// Bounds active Agent calls across every Benchmark Task owned by this service.
    execution_slots: Arc<tokio::sync::Semaphore>,
    /// Task identifiers paired with cancellation signals owned by this service.
    active_tasks: ActiveBenchmarkTasks,
    /// Controlled validator runtime shared by preflight and scoring.
    verifier: Arc<dyn BenchmarkVerifier>,
}

impl BenchmarkTaskService {
    /// Reads only application-owned benchmark materials during preflight.
    pub(crate) fn new(
        repository: BenchmarkRepository,
        task_repository: BenchmarkTaskRepository,
        app_data: PathBuf,
        verifier: Arc<dyn BenchmarkVerifier>,
    ) -> Self {
        Self {
            repository,
            task_repository,
            asset_directory: app_data.join("benchmark-assets"),
            app_data_directory: app_data,
            environment_setup: Arc::new(tokio::sync::Mutex::new(())),
            execution_slots: Arc::new(tokio::sync::Semaphore::new(
                MAX_CONCURRENT_BENCHMARK_EXECUTIONS,
            )),
            active_tasks: ActiveBenchmarkTasks::default(),
            verifier,
        }
    }

    /// Setup stays independent of task creation and never blocks the async runtime.
    pub(crate) async fn environment(
        &self,
    ) -> Result<crate::libs::benchmark_environment::BenchmarkEnvironment, AppError> {
        let app_data = self.app_data_directory.clone();
        tokio::task::spawn_blocking(move || crate::libs::benchmark_environment::inspect(&app_data))
            .await
            .map_err(|error| AppError::WorkerFailed.with_source(error))
    }

    /// An owned setup worker retains serialization even if the initiating window closes.
    pub(crate) async fn repair_environment(
        &self,
        action: crate::libs::benchmark_environment::EnvironmentAction,
    ) -> Result<crate::libs::benchmark_environment::BenchmarkEnvironment, AppError> {
        let guard = self
            .environment_setup
            .clone()
            .try_lock_owned()
            .map_err(|error| AppError::BenchmarkConflict.with_source(error))?;
        let app_data = self.app_data_directory.clone();
        tokio::task::spawn_blocking(move || {
            let _guard = guard;
            crate::libs::benchmark_environment::repair(&app_data, action)
        })
        .await
        .map_err(|error| AppError::WorkerFailed.with_source(error))?
    }

    /// Runs preflight through the shared local Agent login boundary.
    pub(crate) async fn preview_with_runtime(
        &self,
        configuration: BenchmarkTaskConfiguration,
        runtime: AgentRuntime,
    ) -> Result<BenchmarkTaskPreview, AppError> {
        self.preview(configuration, move |kind| {
            runtime.adapter(kind).check_login()
        })
        .await
    }

    /// Creates one immutable plan and detaches its service-owned background worker.
    pub(crate) async fn start_and_execute(
        &self,
        configuration: BenchmarkTaskConfiguration,
        idempotency_key: &str,
        runtime: AgentRuntime,
    ) -> Result<BenchmarkTaskDetail, AppError> {
        let detail = self.start(configuration, idempotency_key).await?;
        if detail.task.status == TaskStatus::Preparing {
            self.dispatch(detail.task.id.clone(), runtime);
        }
        Ok(detail)
    }

    /// Creates one exact-version Rerun and detaches its service-owned background worker.
    pub(crate) async fn rerun_and_execute(
        &self,
        configuration: BenchmarkRerunConfiguration,
        idempotency_key: &str,
        runtime: AgentRuntime,
    ) -> Result<BenchmarkTaskDetail, AppError> {
        let detail = self.rerun(configuration, idempotency_key).await?;
        if detail.task.status == TaskStatus::Preparing {
            self.dispatch(detail.task.id.clone(), runtime);
        }
        Ok(detail)
    }

    /// Keeps execution ownership in the service after the initiating view closes.
    fn dispatch(&self, task_id: String, runtime: AgentRuntime) {
        let worker = self.clone();
        // Dropping a Tokio JoinHandle detaches the task. Its lifecycle remains observable through
        // the persisted matrix and the service-owned cancellation registry.
        std::mem::drop(tokio::spawn(async move {
            worker
                .execute_with(&task_id, move |request| {
                    run_benchmark_agent(request, &runtime)
                })
                .await
        }));
    }

    /// Creates the complete immutable plan before the service schedules execution.
    pub(crate) async fn start(
        &self,
        configuration: BenchmarkTaskConfiguration,
        idempotency_key: &str,
    ) -> Result<BenchmarkTaskDetail, AppError> {
        validate_configuration(&configuration)?;
        if idempotency_key.is_empty() || idempotency_key.len() > 200 {
            return Err(AppError::InvalidBenchmark);
        }
        let request_json = configuration_json(&configuration)?;
        if let Some(detail) = self
            .task_repository
            .by_idempotency_key(idempotency_key, &request_json)
            .await?
        {
            return Ok(detail);
        }
        let mount = self
            .repository
            .workspace_mount(&configuration.workspace_id, &configuration.mount_id)
            .await
            .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))?
            .ok_or(AppError::BenchmarkNotFound)?;
        if mount.version_id != configuration.expected_version_id {
            return Err(AppError::BenchmarkConflict);
        }
        let benchmark = self
            .repository
            .detail(&mount.benchmark_id, Some(&mount.version_id))
            .await
            .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))?
            .ok_or(AppError::BenchmarkNotFound)?;
        if !benchmark.document.publication_issues().is_empty() {
            return Err(AppError::InvalidBenchmark);
        }
        configuration
            .run_options
            .validate(benchmark.document.cases.len())?;
        if configuration.run_options.runner != benchmark.document.runner {
            return Err(AppError::InvalidBenchmark);
        }
        let now = now_ms()?;
        let task = Task {
            id: next_id("benchmark-task")?,
            workspace_id: Some(configuration.workspace_id.clone()),
            title: format!("{} · {now}", benchmark.document.name),
            kind: TaskKind::Benchmark,
            status: TaskStatus::Preparing,
            configuration_locked_at_ms: Some(now),
            pinned_at_ms: None,
            created_at_ms: now,
            updated_at_ms: now,
        };
        self.task_repository
            .create(NewBenchmarkTaskPlan {
                task,
                benchmark,
                agent_kinds: configuration.agent_kinds,
                run_options: configuration.run_options,
                permissions: configuration.permissions,
                idempotency_key: idempotency_key.to_string(),
                request_json,
                rerun_of_task_id: None,
                restored_mount: None,
            })
            .await
            .map_err(AppError::from)
    }

    /// Restores a benchmark result without using the work-task repository path.
    pub(crate) async fn get(&self, task_id: &str) -> Result<BenchmarkTaskDetail, AppError> {
        self.task_repository
            .get(task_id)
            .await
            .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))?
            .ok_or(AppError::TaskNotFound)
    }

    /// One page and its run-wide aggregates for the results screen.
    pub(crate) async fn results(
        &self,
        id: &str,
        page: u32,
        inspect: Option<&str>,
    ) -> Result<BenchmarkResults, AppError> {
        self.task_repository
            .results(id, page, inspect)
            .await
            .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))?
            .ok_or(AppError::TaskNotFound)
    }

    /// Preserves completed cells and marks abandoned process-owned work as interrupted.
    pub(crate) async fn recover_interrupted(&self) -> Result<u64, AppError> {
        self.task_repository
            .finalize_interrupted(None, now_ms()?)
            .await
            .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))
    }

    /// Lists final regular files and their change from the immutable Case baseline.
    pub(crate) async fn execution_artifacts(
        &self,
        task_id: &str,
        execution_id: &str,
    ) -> Result<Vec<BenchmarkArtifactFile>, AppError> {
        let (baseline, workspace, finished) = self.execution_roots(task_id, execution_id).await?;
        if !finished {
            return Ok(Vec::new());
        }
        tokio::task::spawn_blocking(move || compare_artifacts(&baseline, &workspace))
            .await
            .map_err(|error| AppError::WorkerFailed.with_source(error))?
    }

    /// Reads only one bounded regular file owned by the selected execution.
    pub(crate) async fn execution_artifact_preview(
        &self,
        task_id: &str,
        execution_id: &str,
        path: &str,
    ) -> Result<BenchmarkArtifactPreview, AppError> {
        if !safe_relative_path(path) {
            return Err(AppError::InvalidBenchmark);
        }
        let (_, workspace, finished) = self.execution_roots(task_id, execution_id).await?;
        if !finished {
            return Err(AppError::InvalidTask);
        }
        let path = path.to_string();
        tokio::task::spawn_blocking(move || preview_artifact(&workspace, &path))
            .await
            .map_err(|error| AppError::WorkerFailed.with_source(error))?
    }

    async fn execution_roots(
        &self,
        task_id: &str,
        execution_id: &str,
    ) -> Result<(PathBuf, PathBuf, bool), AppError> {
        let (case_id, phase) = self
            .task_repository
            .execution_location(task_id, execution_id)
            .await
            .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))?
            .ok_or(AppError::TaskNotFound)?;
        let case_root = self
            .app_data_directory
            .join("task-runs")
            .join(task_id)
            .join("cases")
            .join(case_id);
        Ok((
            case_root.join("baseline"),
            case_root
                .join("executions")
                .join(execution_id)
                .join("workspace"),
            phase == "finished",
        ))
    }

    /// Creates a new complete Task from a terminal Task's immutable published version.
    pub(crate) async fn rerun(
        &self,
        configuration: BenchmarkRerunConfiguration,
        idempotency_key: &str,
    ) -> Result<BenchmarkTaskDetail, AppError> {
        validate_rerun_configuration(&configuration)?;
        if idempotency_key.is_empty() || idempotency_key.len() > 200 {
            return Err(AppError::InvalidBenchmark);
        }

        let source = self.get(&configuration.source_task_id).await?;
        if !matches!(
            source.task.status,
            TaskStatus::Completed | TaskStatus::Failed | TaskStatus::Stopped
        ) {
            return Err(AppError::InvalidTask);
        }
        let workspace_id = source
            .task
            .workspace_id
            .clone()
            .ok_or(AppError::InvalidTask)?;
        let benchmark = self
            .repository
            .detail(&source.benchmark_id, Some(&source.version_id))
            .await
            .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))?
            .ok_or(AppError::BenchmarkNotFound)?;
        let mut run_options = configuration
            .run_options
            .clone()
            .unwrap_or_else(|| source.run_options.clone());
        run_options.profiles.retain(|profile| {
            configuration
                .agent_kinds
                .iter()
                .any(|kind| kind.as_str() == profile.agent_kind)
        });
        if !run_options.profiles.is_empty() {
            for kind in &configuration.agent_kinds {
                if !run_options
                    .profiles
                    .iter()
                    .any(|profile| profile.agent_kind == kind.as_str())
                {
                    run_options.profiles.push(
                        crate::models::domain::benchmark_task::BenchmarkAgentProfile {
                            agent_kind: kind.as_str().into(),
                            ..Default::default()
                        },
                    );
                }
            }
        }
        run_options.validate(benchmark.document.cases.len())?;
        let request_json = rerun_configuration_json(&configuration, &run_options)?;
        if let Some(detail) = self
            .task_repository
            .by_idempotency_key(idempotency_key, &request_json)
            .await?
        {
            return Ok(detail);
        }
        let current_mount = self
            .task_repository
            .mount_for_benchmark(&workspace_id, &source.benchmark_id)
            .await
            .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))?;
        let restored_mount = if current_mount.is_none() {
            if !configuration.restore_mount {
                return Err(AppError::BenchmarkMountRequired);
            }
            Some(crate::models::domain::benchmark::BenchmarkMount {
                id: next_id("mount")?,
                workspace_id: workspace_id.clone(),
                benchmark_id: source.benchmark_id.clone(),
                version_id: source.version_id.clone(),
                pinned_at_ms: None,
                created_at_ms: now_ms()?,
            })
        } else {
            None
        };
        let now = now_ms()?;
        let task = Task {
            id: next_id("benchmark-task")?,
            workspace_id: Some(workspace_id),
            title: format!("{} · {now}", benchmark.document.name),
            kind: TaskKind::Benchmark,
            status: TaskStatus::Preparing,
            configuration_locked_at_ms: Some(now),
            pinned_at_ms: None,
            created_at_ms: now,
            updated_at_ms: now,
        };
        self.task_repository
            .create(NewBenchmarkTaskPlan {
                task,
                benchmark,
                agent_kinds: configuration.agent_kinds,
                run_options,
                permissions: configuration.permissions,
                idempotency_key: idempotency_key.to_string(),
                request_json,
                rerun_of_task_id: Some(configuration.source_task_id),
                restored_mount,
            })
            .await
            .map_err(AppError::from)
    }

    /// Stops new matrix claims and signals the one active Agent owned by this Task.
    pub(crate) async fn cancel(&self, task_id: &str) -> Result<BenchmarkTaskDetail, AppError> {
        let detail = self.get(task_id).await?;
        if matches!(
            detail.task.status,
            TaskStatus::Completed | TaskStatus::Failed | TaskStatus::Stopped
        ) {
            return Ok(detail);
        }
        self.task_repository
            .request_cancel(task_id, now_ms()?)
            .await
            .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))?;
        self.active_tasks.stop(task_id);
        self.task_repository
            .refresh_status(task_id, now_ms()?)
            .await
            .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))?;
        self.get(task_id).await
    }

    /// Explicitly resumes an interrupted run without changing its immutable plan.
    pub(crate) async fn resume_and_execute(
        &self,
        task_id: &str,
        runtime: AgentRuntime,
    ) -> Result<BenchmarkTaskDetail, AppError> {
        if !self
            .task_repository
            .resume_interrupted(task_id, now_ms()?)
            .await
            .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))?
        {
            return Err(AppError::InvalidTask);
        }
        self.dispatch(task_id.to_string(), runtime);
        self.get(task_id).await
    }

    /// Runs independent matrix cells concurrently and persists each score as it finishes.
    pub(crate) async fn execute_with(
        &self,
        task_id: &str,
        runner: impl Fn(BenchmarkAgentInvocation) -> Result<AgentSessionRunOutput, AppError>
        + Send
        + Sync
        + 'static,
    ) -> Result<(), AppError> {
        let Some(cancellation) = self.active_tasks.register(task_id) else {
            return Ok(());
        };
        let result = self.execute_plan(task_id, runner, cancellation).await;
        let finalization = if result.is_err() {
            match now_ms() {
                Ok(now) => self
                    .task_repository
                    .finalize_interrupted(Some(task_id), now)
                    .await
                    .map(|_| ())
                    .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error)),
                Err(error) => Err(error),
            }
        } else {
            Ok(())
        };
        self.active_tasks.remove(task_id);
        finalization?;
        result
    }

    async fn execute_plan(
        &self,
        task_id: &str,
        runner: impl Fn(BenchmarkAgentInvocation) -> Result<AgentSessionRunOutput, AppError>
        + Send
        + Sync
        + 'static,
        cancellation: Arc<AtomicBool>,
    ) -> Result<(), AppError> {
        let runner = Arc::new(runner);
        let mut detail = self.get(task_id).await?;
        if detail.task.status == TaskStatus::Failed
            && detail.completion_reason.as_deref() == Some("interrupted")
        {
            if !self
                .task_repository
                .resume_interrupted(task_id, now_ms()?)
                .await
                .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))?
            {
                return Ok(());
            }
            detail = self.get(task_id).await?;
        }
        // A stale wakeup must never finalize a plan owned by another worker.
        if !self
            .task_repository
            .mark_running(task_id, now_ms()?)
            .await
            .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))?
        {
            return Ok(());
        }
        let mut workers = tokio::task::JoinSet::new();
        let mut failure = None;
        'cases: for case in &detail.cases {
            if cancellation.load(Ordering::Acquire) {
                break;
            }
            let baseline = self.prepare_case_baseline(task_id, case).await;
            for agent in &detail.agents {
                if cancellation.load(Ordering::Acquire) {
                    break 'cases;
                }
                for execution in detail.executions.iter().filter(|execution| {
                    execution.task_case_id == case.id
                        && execution.task_agent_id == agent.id
                        && execution.phase == "queued"
                }) {
                    while workers.len() >= MAX_CONCURRENT_BENCHMARK_EXECUTIONS {
                        if let Some(result) = workers.join_next().await {
                            if let Err(error) = result.unwrap_or(Err(AppError::WorkerFailed)) {
                                cancellation.store(true, Ordering::Release);
                                failure = Some(error);
                                break 'cases;
                            }
                        }
                    }
                    let worker = self.clone();
                    let cell = BenchmarkCellWork {
                        task_id: task_id.to_string(),
                        case: case.clone(),
                        agent: agent.clone(),
                        execution: execution.clone(),
                        permissions: detail.permissions,
                        runner: detail.run_options.runner.clone(),
                        baseline_error: baseline.as_ref().err().cloned(),
                    };
                    let cancellation = cancellation.clone();
                    let runner = runner.clone();
                    workers.spawn(
                        async move { worker.execute_cell(cell, cancellation, runner).await },
                    );
                }
            }
        }
        while let Some(result) = workers.join_next().await {
            if let Err(error) = result.unwrap_or(Err(AppError::WorkerFailed)) {
                if failure.is_none() {
                    cancellation.store(true, Ordering::Release);
                    failure = Some(error);
                }
            }
        }
        if let Some(error) = failure {
            return Err(error);
        }
        self.task_repository
            .refresh_status(task_id, now_ms()?)
            .await
            .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))
    }

    /// Owns one isolated cell from claim through scoring while holding a shared execution slot.
    async fn execute_cell(
        &self,
        cell: BenchmarkCellWork,
        cancellation: Arc<AtomicBool>,
        runner: Arc<
            impl Fn(BenchmarkAgentInvocation) -> Result<AgentSessionRunOutput, AppError>
            + Send
            + Sync
            + 'static,
        >,
    ) -> Result<(), AppError> {
        let BenchmarkCellWork {
            task_id,
            case,
            agent,
            execution,
            permissions,
            runner: benchmark_runner,
            baseline_error,
        } = cell;
        let _slot = self
            .execution_slots
            .clone()
            .acquire_owned()
            .await
            .map_err(|error| AppError::WorkerFailed.with_source(error))?;
        if !self
            .task_repository
            .claim_execution(&execution.id)
            .await
            .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))?
        {
            return Ok(());
        }
        if let Some(error) = baseline_error {
            self.finish_error(&execution.id, &error).await?;
            return self
                .task_repository
                .refresh_status(&task_id, now_ms()?)
                .await
                .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error));
        }
        let workspace = match self.prepare_execution(&task_id, &case, &execution).await {
            Ok(workspace) => workspace,
            Err(error) => {
                self.finish_error(&execution.id, &error).await?;
                return self
                    .task_repository
                    .refresh_status(&task_id, now_ms()?)
                    .await
                    .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error));
            }
        };
        if !self
            .task_repository
            .mark_execution_running(&execution.id, now_ms()?)
            .await
            .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))?
        {
            return Ok(());
        }
        if cancellation.load(Ordering::Acquire) {
            self.finish_cancelled(&execution.id).await?;
            return self
                .task_repository
                .refresh_status(&task_id, now_ms()?)
                .await
                .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error));
        }
        if matches!(benchmark_runner, BenchmarkRunner::Harbor { .. }) {
            let harbor_executable = crate::libs::harbor::executable(&self.app_data_directory);
            let external_profile = agent.profile;
            let external_task = case.content.name;
            let external_cancellation = cancellation.clone();
            let timeout =
                std::time::Duration::from_secs(u64::from(case.content.timeout_minutes) * 60);
            let result = tokio::task::spawn_blocking(move || {
                crate::libs::harbor::run_trial(
                    &harbor_executable,
                    &benchmark_runner,
                    &external_task,
                    &external_profile,
                    &workspace,
                    timeout,
                    &external_cancellation,
                )
            })
            .await
            .map_err(|error| AppError::WorkerFailed.with_source(error))?;
            match result {
                Ok(result) => self
                    .task_repository
                    .finish_execution(&execution.id, result)
                    .await
                    .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))?,
                Err(_) if cancellation.load(Ordering::Acquire) => {
                    self.finish_cancelled(&execution.id).await?
                }
                Err(error) => self.finish_error(&execution.id, &error).await?,
            }
            return self
                .task_repository
                .refresh_status(&task_id, now_ms()?)
                .await
                .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error));
        }
        let invocation = BenchmarkAgentInvocation {
            agent_kind: agent.agent_kind,
            prompt: case.content.prompt,
            working_directory: workspace.clone(),
            file_access: permissions.file_access.as_str().to_owned(),
            command_execution: permissions.command_execution.as_str().to_owned(),
            model: agent.profile.model,
            mode: agent.profile.mode,
            session_id: None,
            timeout: std::time::Duration::from_secs(u64::from(case.content.timeout_minutes) * 60),
            cancellation: cancellation.clone(),
        };
        let output = tokio::task::spawn_blocking(move || runner(invocation))
            .await
            .map_err(|error| AppError::WorkerFailed.with_source(error))?;
        match output {
            Ok(output) if output.outcome == AgentTurnOutcome::Completed => {
                let checks = case.content.checks;
                let response = output.output.response;
                let asset_directory = self.asset_directory.clone();
                let verifier = self.verifier.clone();
                let (report, response) = tokio::task::spawn_blocking(move || {
                    let report = evaluate_checks(
                        &checks,
                        &response,
                        &workspace,
                        &asset_directory,
                        verifier.as_ref(),
                    );
                    (report, response)
                })
                .await
                .map_err(|error| AppError::WorkerFailed.with_source(error))?;
                let metrics = execution_metrics(&output.output.metrics);
                match report {
                    Ok(report) => self
                        .task_repository
                        .finish_execution(
                            &execution.id,
                            BenchmarkExecutionResult {
                                session_id: output.session_id,
                                response_text: Some(response),
                                metrics: Some(metrics),
                                termination_reason: None,
                                report: Some(report),
                                finished_at_ms: now_ms()?,
                            },
                        )
                        .await
                        .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))?,
                    Err(error) => self.finish_error(&execution.id, &error).await?,
                }
            }
            Ok(_) if cancellation.load(Ordering::Acquire) => {
                self.finish_cancelled(&execution.id).await?;
            }
            Ok(output) => {
                let metrics = execution_metrics(&output.output.metrics);
                self.task_repository
                    .finish_execution(
                        &execution.id,
                        BenchmarkExecutionResult {
                            session_id: output.session_id,
                            response_text: Some(output.output.response),
                            metrics: Some(metrics),
                            termination_reason: Some("interaction_required".into()),
                            report: None,
                            finished_at_ms: now_ms()?,
                        },
                    )
                    .await
                    .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))?;
            }
            Err(error) if agent_timed_out(&error) => {
                self.finish_error(&execution.id, &error).await?;
            }
            Err(_) if cancellation.load(Ordering::Acquire) => {
                self.finish_cancelled(&execution.id).await?;
            }
            Err(error) => self.finish_error(&execution.id, &error).await?,
        }
        self.task_repository
            .refresh_status(&task_id, now_ms()?)
            .await
            .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))
    }

    async fn finish_cancelled(&self, execution_id: &str) -> Result<(), AppError> {
        self.task_repository
            .finish_execution(
                execution_id,
                BenchmarkExecutionResult {
                    session_id: None,
                    response_text: None,
                    metrics: None,
                    termination_reason: Some("cancelled".into()),
                    report: None,
                    finished_at_ms: now_ms()?,
                },
            )
            .await
            .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))
    }

    async fn finish_error(&self, execution_id: &str, error: &AppError) -> Result<(), AppError> {
        let reason = match error.kind() {
            AppError::ClaudeTimedOut
            | AppError::CodexTimedOut
            | AppError::OpenCodeTimedOut
            | AppError::WorkBuddyTimedOut => "timed_out",
            AppError::ClaudeTaskFailed
            | AppError::CodexTaskFailed
            | AppError::CodexModelUnavailable
            | AppError::OpenCodeTaskFailed
            | AppError::WorkBuddyTaskFailed => "agent_error",
            AppError::BenchmarkVerifierUnavailable | AppError::TaskPreparationFailed => {
                "environment_error"
            }
            _ => "evaluation_error",
        };
        let display_error = crate::errors::DisplayError::from(error.clone());
        self.task_repository
            .finish_execution(
                execution_id,
                BenchmarkExecutionResult {
                    session_id: None,
                    response_text: Some(display_error.message),
                    metrics: None,
                    termination_reason: Some(reason.into()),
                    report: None,
                    finished_at_ms: now_ms()?,
                },
            )
            .await
            .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))
    }

    /// Creates one immutable input baseline before its cells can copy it concurrently.
    async fn prepare_case_baseline(
        &self,
        task_id: &str,
        case: &crate::models::domain::benchmark_task::BenchmarkTaskCase,
    ) -> Result<(), AppError> {
        let app_data = self.app_data_directory.clone();
        let assets = self.asset_directory.clone();
        let task_id = task_id.to_string();
        let case_id = case.id.clone();
        let inputs = case.content.input_files.clone();
        tokio::task::spawn_blocking(move || {
            let case_root = app_data
                .join("task-runs")
                .join(&task_id)
                .join("cases")
                .join(&case_id);
            let baseline = case_root.join("baseline");
            if !baseline.exists() {
                // Publish only a complete baseline, even if a copy fails midway.
                std::fs::create_dir_all(&case_root)
                    .map_err(|error| AppError::TaskPreparationFailed.with_source(error))?;
                let staging = tempfile::tempdir_in(&case_root)
                    .map_err(|error| AppError::TaskPreparationFailed.with_source(error))?;
                for file in &inputs {
                    if !safe_relative_path(&file.path) || !safe_asset_id(&file.asset_id) {
                        return Err(AppError::TaskPreparationFailed);
                    }
                    let source = assets.join(&file.asset_id);
                    let metadata = std::fs::symlink_metadata(&source)
                        .map_err(|error| AppError::BenchmarkAssetUnavailable.with_source(error))?;
                    if !metadata.is_file() || metadata.file_type().is_symlink() {
                        return Err(AppError::BenchmarkAssetUnavailable);
                    }
                    let destination = staging.path().join(&file.path);
                    if let Some(parent) = destination.parent() {
                        std::fs::create_dir_all(parent)
                            .map_err(|error| AppError::TaskPreparationFailed.with_source(error))?;
                    }
                    std::fs::copy(source, destination)
                        .map_err(|error| AppError::TaskPreparationFailed.with_source(error))?;
                }
                std::fs::rename(staging.path(), &baseline)
                    .map_err(|error| AppError::TaskPreparationFailed.with_source(error))?;
            }
            Ok(())
        })
        .await
        .map_err(|error| AppError::WorkerFailed.with_source(error))?
    }

    /// Copies the prepared baseline into one cell-owned workspace.
    async fn prepare_execution(
        &self,
        task_id: &str,
        case: &crate::models::domain::benchmark_task::BenchmarkTaskCase,
        execution: &crate::models::domain::benchmark_task::BenchmarkCaseExecution,
    ) -> Result<PathBuf, AppError> {
        let app_data = self.app_data_directory.clone();
        let task_id = task_id.to_string();
        let case_id = case.id.clone();
        let execution_id = execution.id.clone();
        tokio::task::spawn_blocking(move || {
            let case_root = app_data
                .join("task-runs")
                .join(&task_id)
                .join("cases")
                .join(&case_id);
            let baseline = case_root.join("baseline");
            let workspace = case_root
                .join("executions")
                .join(execution_id)
                .join("workspace");
            if workspace.exists() {
                std::fs::remove_dir_all(&workspace)
                    .map_err(|error| AppError::TaskPreparationFailed.with_source(error))?;
            }
            copy_directory(&baseline, &workspace)?;
            Ok(workspace)
        })
        .await
        .map_err(|error| AppError::WorkerFailed.with_source(error))?
    }

    /// Probes the external product boundary on a blocking worker without loading model settings.
    pub(crate) async fn preview(
        &self,
        configuration: BenchmarkTaskConfiguration,
        mut probe: impl FnMut(AgentKind) -> Result<AgentLoginStatus, AppError> + Send + 'static,
    ) -> Result<BenchmarkTaskPreview, AppError> {
        validate_configuration(&configuration)?;
        let mount = self
            .repository
            .workspace_mount(&configuration.workspace_id, &configuration.mount_id)
            .await
            .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))?
            .ok_or(AppError::BenchmarkNotFound)?;
        if mount.version_id != configuration.expected_version_id {
            return Err(AppError::BenchmarkConflict);
        }
        let benchmark = self
            .repository
            .detail(&mount.benchmark_id, Some(&mount.version_id))
            .await
            .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))?
            .ok_or(AppError::BenchmarkNotFound)?;
        // Catalog metadata changes do not invalidate a published version.
        if benchmark.document.schema_version != 1
            || benchmark.document.cases.is_empty()
            || benchmark.document.cases.len() > 100
        {
            return Err(AppError::InvalidBenchmark);
        }
        configuration
            .run_options
            .validate(benchmark.document.cases.len())?;
        if configuration.run_options.runner != benchmark.document.runner {
            return Err(AppError::InvalidBenchmark);
        }
        let uses_python = benchmark.document.cases.iter().any(|case| {
            case.checks
                .iter()
                .any(|check| matches!(check, BenchmarkCheck::Python { .. }))
        });
        let verifier_available = if uses_python {
            let verifier = self.verifier.clone();
            tokio::task::spawn_blocking(move || verifier.available())
                .await
                .map_err(|error| AppError::WorkerFailed.with_source(error))?
        } else {
            true
        };
        let mut issues = Vec::new();
        for (position, case) in benchmark.document.cases.iter().enumerate() {
            if configuration
                .run_options
                .case_positions
                .as_ref()
                .is_some_and(|positions| !positions.contains(&position))
            {
                continue;
            }
            let mut missing_asset = false;
            for file in case
                .input_files
                .iter()
                .chain(case.checks.iter().filter_map(|check| match check {
                    BenchmarkCheck::Python { script } => Some(script),
                    _ => None,
                }))
            {
                if !safe_asset_id(&file.asset_id) {
                    missing_asset = true;
                    break;
                }
                match tokio::fs::symlink_metadata(self.asset_directory.join(&file.asset_id)).await {
                    Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => {}
                    _ => {
                        missing_asset = true;
                        break;
                    }
                }
            }
            if missing_asset {
                issues.push(BenchmarkPreflightIssue {
                    kind: BenchmarkPreflightIssueKind::AssetUnavailable,
                    agent_kind: None,
                    case_position: Some(position),
                });
            }
            if !verifier_available
                && case
                    .checks
                    .iter()
                    .any(|check| matches!(check, BenchmarkCheck::Python { .. }))
            {
                issues.push(BenchmarkPreflightIssue {
                    kind: BenchmarkPreflightIssueKind::VerifierUnavailable,
                    agent_kind: None,
                    case_position: Some(position),
                });
            }
        }
        if matches!(
            configuration.run_options.runner,
            BenchmarkRunner::Harbor { .. }
        ) {
            let harbor_executable = crate::libs::harbor::executable(&self.app_data_directory);
            if let Err(kind) = tokio::task::spawn_blocking(move || {
                crate::libs::harbor::preflight(&harbor_executable, &AtomicBool::new(false))
            })
            .await
            .map_err(|error| AppError::WorkerFailed.with_source(error))?
            {
                issues.push(BenchmarkPreflightIssue {
                    kind,
                    agent_kind: None,
                    case_position: None,
                });
            }
            return Ok(BenchmarkTaskPreview {
                configuration,
                benchmark,
                issues,
            });
        }
        let agent_kinds = configuration.agent_kinds.clone();
        let agent_issues = tokio::task::spawn_blocking(move || {
            agent_kinds
                .into_iter()
                .filter_map(|agent_kind| {
                    let kind = match probe(agent_kind) {
                        Ok(login) if !login.installed => {
                            BenchmarkPreflightIssueKind::AgentNotInstalled
                        }
                        Ok(login) if !login.logged_in => {
                            BenchmarkPreflightIssueKind::AgentNotAuthenticated
                        }
                        Err(_) => BenchmarkPreflightIssueKind::AgentCheckFailed,
                        Ok(_) => return None,
                    };
                    Some(BenchmarkPreflightIssue {
                        kind,
                        agent_kind: Some(agent_kind),
                        case_position: None,
                    })
                })
                .collect::<Vec<_>>()
        })
        .await
        .map_err(|error| AppError::WorkerFailed.with_source(error))?;
        issues.extend(agent_issues);
        Ok(BenchmarkTaskPreview {
            configuration,
            benchmark,
            issues,
        })
    }
}

fn validate_configuration(configuration: &BenchmarkTaskConfiguration) -> Result<(), AppError> {
    if configuration.run_options.profiles.iter().any(|profile| {
        !configuration
            .agent_kinds
            .iter()
            .any(|kind| kind.as_str() == profile.agent_kind)
    }) {
        return Err(AppError::InvalidBenchmark);
    }
    if [
        &configuration.workspace_id,
        &configuration.mount_id,
        &configuration.expected_version_id,
    ]
    .iter()
    .any(|id| id.is_empty() || id.len() > 200)
        || configuration.agent_kinds.is_empty()
        || configuration.agent_kinds.len() > 4
        || configuration
            .agent_kinds
            .iter()
            .collect::<HashSet<_>>()
            .len()
            != configuration.agent_kinds.len()
    {
        Err(AppError::InvalidBenchmark)
    } else {
        Ok(())
    }
}

fn validate_rerun_configuration(
    configuration: &BenchmarkRerunConfiguration,
) -> Result<(), AppError> {
    if configuration.source_task_id.is_empty()
        || configuration.source_task_id.len() > 200
        || configuration.agent_kinds.is_empty()
        || configuration.agent_kinds.len() > 4
        || configuration
            .agent_kinds
            .iter()
            .collect::<HashSet<_>>()
            .len()
            != configuration.agent_kinds.len()
    {
        Err(AppError::InvalidBenchmark)
    } else {
        Ok(())
    }
}

/// Keeps a Case deadline distinct from a user-requested Task cancellation.
fn agent_timed_out(error: &AppError) -> bool {
    matches!(
        error.kind(),
        AppError::ClaudeTimedOut
            | AppError::CodexTimedOut
            | AppError::OpenCodeTimedOut
            | AppError::WorkBuddyTimedOut
    )
}

fn configuration_json(configuration: &BenchmarkTaskConfiguration) -> Result<String, AppError> {
    serde_json::to_string(&serde_json::json!({
        "workspaceId": configuration.workspace_id,
        "mountId": configuration.mount_id,
        "expectedVersionId": configuration.expected_version_id,
        "agentKinds": configuration.agent_kinds.iter().map(|kind| kind.as_str()).collect::<Vec<_>>(),
        "fileAccess": configuration.permissions.file_access,
        "commandExecution": configuration.permissions.command_execution,
        "runOptions": configuration.run_options,
    }))
    .map_err(|error| AppError::InvalidBenchmark.with_source(error))
}

fn rerun_configuration_json(
    configuration: &BenchmarkRerunConfiguration,
    run_options: &crate::models::domain::benchmark_task::BenchmarkRunOptions,
) -> Result<String, AppError> {
    serde_json::to_string(&serde_json::json!({
        "sourceTaskId": configuration.source_task_id,
        "agentKinds": configuration.agent_kinds.iter().map(|kind| kind.as_str()).collect::<Vec<_>>(),
        "fileAccess": configuration.permissions.file_access,
        "commandExecution": configuration.permissions.command_execution,
        "restoreMount": configuration.restore_mount,
        "runOptions": run_options,
    }))
    .map_err(|error| AppError::InvalidBenchmark.with_source(error))
}

fn next_id(prefix: &str) -> Result<String, AppError> {
    Ok(format!(
        "{prefix}-{}-{}",
        now_ms()?,
        IDENTIFIER_SEQUENCE.fetch_add(1, Ordering::Relaxed)
    ))
}

/// Thread-safe registry shared by background execution and Cancel actions.
#[derive(Clone, Default)]
struct ActiveBenchmarkTasks {
    /// Task identifiers paired with cooperative cancellation flags.
    items: Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>,
}

impl ActiveBenchmarkTasks {
    /// Registers one worker without replacing an already running Task's cancellation signal.
    fn register(&self, task_id: &str) -> Option<Arc<AtomicBool>> {
        let mut items = self.lock();
        if items.contains_key(task_id) {
            return None;
        }
        let cancellation = Arc::new(AtomicBool::new(false));
        items.insert(task_id.to_string(), cancellation.clone());
        Some(cancellation)
    }

    /// Signals an active or queued Task if its worker is still registered.
    fn stop(&self, task_id: &str) -> bool {
        let cancellation = self.lock().get(task_id).cloned();
        if let Some(cancellation) = cancellation {
            cancellation.store(true, Ordering::Release);
            true
        } else {
            false
        }
    }

    /// Removes the signal only after the background worker has returned.
    fn remove(&self, task_id: &str) {
        self.lock().remove(task_id);
    }

    /// Recovers a poisoned lock because losing cancellation could strand a child process.
    fn lock(&self) -> MutexGuard<'_, HashMap<String, Arc<AtomicBool>>> {
        match self.items.lock() {
            Ok(items) => items,
            Err(poisoned) => poisoned.into_inner(),
        }
    }
}

#[cfg(test)]
mod tests;
