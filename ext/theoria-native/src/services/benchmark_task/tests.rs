use super::{BenchmarkTaskService, execution_metrics};
use crate::db::{connection::connect_sqlite, migration::Migrator};
use crate::errors::AppError;
use crate::libs::agent::{AgentSessionRunOutput, AgentTurnOutcome};
use crate::libs::benchmark_verifier::{BenchmarkVerifier, SystemBenchmarkVerifier};
use crate::models::domain::agent_kind::AgentKind;
use crate::models::domain::agent_run::{AgentRunMetricsCollector, AgentRunOutput};
use crate::models::domain::agent_status::AgentLoginStatus;
use crate::models::domain::benchmark::{
    BenchmarkCase, BenchmarkCheck, BenchmarkDocument, BenchmarkFile,
};
use crate::models::domain::benchmark_task::{
    BenchmarkPreflightIssueKind, BenchmarkRerunConfiguration, BenchmarkTaskConfiguration,
};
use crate::models::domain::task::{CommandExecution, FileAccess, TaskPermissions, TaskStatus};
use crate::models::domain::workspace::{NewWorkspace, WorkspaceSourceKind};
use crate::models::{
    benchmark::{
        evaluation as benchmark_evaluation, execution as benchmark_execution,
        task as benchmark_task,
    },
    task as task_model,
};
use crate::repositories::{
    benchmark::BenchmarkRepository, benchmark_task::BenchmarkTaskRepository, task::TaskRepository,
    workspace::WorkspaceRepository,
};
use crate::services::benchmark::BenchmarkService;
use sea_orm::{EntityTrait, PaginatorTrait};
use sea_orm_migration::MigratorTrait;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

fn verifier() -> Arc<dyn BenchmarkVerifier> {
    Arc::new(SystemBenchmarkVerifier::default())
}

#[test]
fn redacts_tool_details_in_benchmark_metrics() {
    let mut collector = AgentRunMetricsCollector::default();
    collector.record_tool_started_with_details(
        "tool-1",
        "write_file",
        Some(serde_json::json!({"path": "summary.json"})),
        Duration::ZERO,
    );
    collector.record_tool_finished_with_details(
        "tool-1",
        Some(serde_json::json!("workspace is read-only")),
        true,
        Duration::from_millis(20),
    );

    let metrics = execution_metrics(&collector.finish(Duration::from_millis(20)));

    assert_eq!(
        metrics.tool_calls[0].arguments,
        Some(serde_json::json!({"path": "[redacted]"}))
    );
    assert_eq!(
        metrics.tool_calls[0].result,
        Some(serde_json::json!("[redacted]"))
    );
    assert_eq!(metrics.tool_calls[0].status.as_deref(), Some("failed"));
}

#[test]
fn preview_keeps_all_cases_and_permissions_without_creating_tasks() {
    crate::RUNTIME.block_on(async {
        let database = connect_sqlite("sqlite::memory:").await.expect("database");
        Migrator::up(&database, None).await.expect("schema");
        WorkspaceRepository::new(database.clone())
            .create(NewWorkspace {
                id: "workspace".into(),
                name: "Workspace".into(),
                source_kind: WorkspaceSourceKind::External,
                source_path: PathBuf::from("unused-workspace-input"),
                created_at_ms: 1,
            })
            .await
            .expect("workspace");
        let repository = BenchmarkRepository::new(database.clone());
        let catalog = BenchmarkService::new(repository.clone(), PathBuf::new(), verifier());
        let tag = catalog.create_tag("Coding", "Code").await.expect("tag");
        let directory =
            std::env::temp_dir().join(format!("theoria-benchmark-preflight-{}", tag.id));
        tokio::fs::create_dir(&directory)
            .await
            .expect("owned fixture directory");
        tokio::fs::create_dir(directory.join("benchmark-assets"))
            .await
            .expect("asset directory");
        let asset = directory.join("benchmark-assets").join("fixture-input");
        tokio::fs::write(&asset, "starting material")
            .await
            .expect("input asset");
        let catalog = BenchmarkService::new(repository.clone(), directory.clone(), verifier());
        let document = BenchmarkDocument {
            runner: Default::default(),
            schema_version: 1,
            name: "Two cases".into(),
            description: "Fixed suite".into(),
            tag_id: Some(tag.id),
            source: None,
            cases: ["First", "Second"]
                .into_iter()
                .map(|name| BenchmarkCase {
                    name: name.into(),
                    prompt: "Return 42".into(),
                    timeout_minutes: 1,
                    input_files: vec![BenchmarkFile {
                        path: "input.txt".into(),
                        asset_id: "fixture-input".into(),
                    }],
                    checks: vec![BenchmarkCheck::Answer {
                        expected: "42".into(),
                    }],
                })
                .collect(),
        };
        let draft = catalog
            .save_draft(None, None, None, document.clone())
            .await
            .expect("draft");
        let detail = catalog
            .publish(&draft.id, draft.revision)
            .await
            .expect("publish");
        let mount = catalog
            .mount(
                "workspace".into(),
                detail.summary.id.clone(),
                detail.version_id.clone(),
            )
            .await
            .expect("mount");
        let configuration = BenchmarkTaskConfiguration {
            workspace_id: "workspace".into(),
            mount_id: mount.id,
            expected_version_id: detail.version_id,
            run_options: Default::default(),
            agent_kinds: vec![AgentKind::Claude, AgentKind::Codex],
            permissions: TaskPermissions {
                file_access: FileAccess::ReadOnly,
                command_execution: CommandExecution::Deny,
            },
        };
        let service = BenchmarkTaskService::new(
            repository,
            BenchmarkTaskRepository::new(database.clone()),
            directory.clone(),
            verifier(),
        );
        let preview = service
            .preview(configuration.clone(), |_| {
                Ok(AgentLoginStatus {
                    installed: true,
                    logged_in: true,
                    authentication_method: None,
                })
            })
            .await
            .expect("valid mount should produce a preview");
        assert_eq!(preview.configuration, configuration);
        assert_eq!(preview.benchmark.document.cases, document.cases);
        assert!(preview.issues.is_empty());
        assert!(
            TaskRepository::new(database.clone())
                .list(Some("workspace"))
                .await
                .expect("tasks")
                .is_empty()
        );

        let mut stale = configuration.clone();
        stale.expected_version_id = "stale-version".into();
        assert!(matches!(
            service
                .preview(stale, |_| panic!("stale request must not probe agents"))
                .await,
            Err(AppError::BenchmarkConflict)
        ));
        let mut foreign = configuration.clone();
        foreign.workspace_id = "another-workspace".into();
        assert!(matches!(
            service
                .preview(foreign, |_| panic!("foreign mount must not probe agents"))
                .await,
            Err(AppError::BenchmarkNotFound)
        ));
        let mut duplicate = configuration.clone();
        duplicate.agent_kinds = vec![AgentKind::Codex, AgentKind::Codex];
        assert!(matches!(
            service
                .preview(duplicate, |_| panic!("duplicate products must be rejected"))
                .await,
            Err(AppError::InvalidBenchmark)
        ));
        let unavailable = service
            .preview(configuration.clone(), |kind| match kind {
                AgentKind::Claude => Ok(AgentLoginStatus::default()),
                _ => Err(AppError::WorkerFailed),
            })
            .await
            .expect("probe failures should remain displayable");
        assert_eq!(unavailable.issues.len(), 2);
        assert_eq!(unavailable.benchmark.document.cases.len(), 2);
        tokio::fs::remove_file(&asset)
            .await
            .expect("remove published input");
        let missing = service
            .preview(configuration, |_| {
                Ok(AgentLoginStatus {
                    installed: true,
                    logged_in: true,
                    authentication_method: None,
                })
            })
            .await
            .expect("missing materials must remain visible");
        assert_eq!(
            missing
                .issues
                .iter()
                .map(|issue| (issue.kind, issue.case_position))
                .collect::<Vec<_>>(),
            vec![
                (BenchmarkPreflightIssueKind::AssetUnavailable, Some(0)),
                (BenchmarkPreflightIssueKind::AssetUnavailable, Some(1)),
            ]
        );
        database.close().await.expect("close database");
        tokio::fs::remove_dir_all(directory)
            .await
            .expect("clean fixture");
    });
}

async fn two_case_plan() -> (
    sea_orm::DatabaseConnection,
    BenchmarkTaskService,
    BenchmarkTaskConfiguration,
) {
    let database = connect_sqlite("sqlite::memory:").await.expect("database");
    Migrator::up(&database, None).await.expect("schema");
    WorkspaceRepository::new(database.clone())
        .create(NewWorkspace {
            id: "workspace".into(),
            name: "Workspace".into(),
            source_kind: WorkspaceSourceKind::External,
            source_path: PathBuf::from("unused-workspace-input"),
            created_at_ms: 1,
        })
        .await
        .expect("workspace");
    let repository = BenchmarkRepository::new(database.clone());
    let catalog = BenchmarkService::new(repository.clone(), PathBuf::new(), verifier());
    let tag = catalog.create_tag("Coding", "Code").await.expect("tag");
    let document = BenchmarkDocument {
        runner: Default::default(),
        schema_version: 1,
        name: "Two cases".into(),
        description: "Fixed suite".into(),
        tag_id: Some(tag.id),
        source: None,
        cases: ["First", "Second"]
            .into_iter()
            .map(|name| BenchmarkCase {
                name: name.into(),
                prompt: "Return 42".into(),
                timeout_minutes: 1,
                input_files: Vec::new(),
                checks: vec![BenchmarkCheck::Answer {
                    expected: "42".into(),
                }],
            })
            .collect(),
    };
    let draft = catalog
        .save_draft(None, None, None, document)
        .await
        .expect("draft");
    let detail = catalog
        .publish(&draft.id, draft.revision)
        .await
        .expect("publish");
    let mount = catalog
        .mount(
            "workspace".into(),
            detail.summary.id,
            detail.version_id.clone(),
        )
        .await
        .expect("mount");
    let configuration = BenchmarkTaskConfiguration {
        workspace_id: "workspace".into(),
        mount_id: mount.id,
        expected_version_id: detail.version_id,
        run_options: Default::default(),
        agent_kinds: vec![AgentKind::Claude, AgentKind::Codex],
        permissions: TaskPermissions {
            file_access: FileAccess::ReadOnly,
            command_execution: CommandExecution::Deny,
        },
    };

    let service = BenchmarkTaskService::new(
        repository,
        BenchmarkTaskRepository::new(database.clone()),
        PathBuf::new(),
        verifier(),
    );

    (database, service, configuration)
}

#[test]
fn failed_baseline_copy_is_not_reused_after_restart() {
    crate::RUNTIME.block_on(async {
        let (database, mut service, configuration) = two_case_plan().await;
        let root = tempfile::tempdir().unwrap();
        service.app_data_directory = root.path().to_owned();
        service.asset_directory = root.path().join("assets");
        let plan = service.start(configuration, "baseline").await.unwrap();
        let mut case = plan.cases[0].clone();
        case.content.input_files.push(BenchmarkFile {
            path: "input.txt".into(),
            asset_id: "missing".into(),
        });
        let baseline = root
            .path()
            .join("task-runs")
            .join(&plan.task.id)
            .join("cases")
            .join(&case.id)
            .join("baseline");
        assert!(
            service
                .prepare_case_baseline(&plan.task.id, &case)
                .await
                .is_err()
        );
        assert!(!baseline.exists());
        std::fs::create_dir(&service.asset_directory).unwrap();
        std::fs::write(service.asset_directory.join("missing"), "restored").unwrap();
        service
            .prepare_case_baseline(&plan.task.id, &case)
            .await
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(baseline.join("input.txt")).unwrap(),
            "restored"
        );
        database.close().await.unwrap();
    });
}

#[test]
fn only_one_scheduler_claims_the_plan() {
    crate::RUNTIME.block_on(async {
        let (database, service, configuration) = two_case_plan().await;
        let plan = service.start(configuration, "claim").await.unwrap();
        let repo = &service.task_repository;
        let task = &plan.task.id;
        assert!(repo.mark_running(task, 1000).await.unwrap());
        assert!(!repo.mark_running(task, 1001).await.unwrap());
        service
            .execute_with(task, |_| {
                panic!("a second scheduler must not execute a trial")
            })
            .await
            .unwrap();
        assert_eq!(
            service.get(task).await.unwrap().task.status,
            TaskStatus::Running
        );
        database.close().await.unwrap();
    });
}

#[test]
fn late_refresh_cannot_overwrite_an_interrupted_result() {
    crate::RUNTIME.block_on(async {
        let (database, service, configuration) = two_case_plan().await;
        let plan = service.start(configuration, "refresh").await.unwrap();
        let task = &plan.task.id;
        service.recover_interrupted().await.unwrap();
        service
            .task_repository
            .refresh_status(task, 1001)
            .await
            .unwrap();
        let saved = service.get(task).await.unwrap();
        assert_eq!(saved.completion_reason.as_deref(), Some("interrupted"));
        database.close().await.unwrap();
    });
}

#[test]
fn restart_preserves_pending_cancellation() {
    crate::RUNTIME.block_on(async {
        let (database, service, configuration) = two_case_plan().await;
        let plan = service.start(configuration, "cancel").await.unwrap();
        let repo = &service.task_repository;
        let task = &plan.task.id;
        let cell = &plan.executions[0].id;
        repo.mark_running(task, 1000).await.unwrap();
        assert!(repo.claim_execution(cell).await.unwrap());
        assert!(repo.mark_execution_running(cell, 1000).await.unwrap());
        let stopping = service.cancel(task).await.unwrap();
        assert!(stopping.cancel_requested);
        assert_eq!(stopping.task.status, TaskStatus::Running);
        assert_eq!(service.recover_interrupted().await.unwrap(), 1);
        let recovered = service.get(task).await.unwrap();
        assert_eq!(recovered.task.status, TaskStatus::Stopped);
        assert_eq!(recovered.completion_reason.as_deref(), Some("cancelled"));
        assert!(
            recovered
                .executions
                .iter()
                .all(
                    |cell| cell.termination_reason.as_deref() == Some("cancelled")
                        && cell.phase == "finished"
                )
        );
        assert!(!repo.resume_interrupted(task, 1001).await.unwrap());
        assert_eq!(service.recover_interrupted().await.unwrap(), 0);
        database.close().await.unwrap();
    });
}

#[test]
fn result_page_reads_only_the_selected_trial_payload() {
    crate::RUNTIME.block_on(async {
        use sea_orm::ConnectionTrait;
        let (database, service, mut configuration) = two_case_plan().await;
        configuration.run_options.repetitions = 6;
        let plan = service.start(configuration, "page").await.unwrap();
        let id = &plan.task.id;
        database
            .execute_unprepared(
                "UPDATE benchmark_case_executions SET metrics_json='{}' WHERE attempt = 6",
            )
            .await
            .unwrap();
        let first = service
            .results(id, 0, None)
            .await
            .expect("uninspected metrics must not be decoded");
        assert_eq!(first.trials.len(), 20);
        assert_eq!(first.trial_count, 24);
        assert_eq!(first.case_count, 2);
        assert_eq!(first.agents[0].total, 12);
        assert_eq!(first.trials[0].case, "First");
        assert_eq!(first.trials[12].case, "Second");
        assert_eq!(first.trials[0].attempt, 1);
        assert!(first.trials.iter().all(|trial| trial.detail.is_none()));
        let inspect = &first.trials[0].id;
        let selected = service.results(id, 0, Some(inspect)).await.unwrap();
        assert_eq!(
            selected.trials[0].detail.as_ref().unwrap().prompt,
            "Return 42"
        );
        assert!(
            selected.trials[1..]
                .iter()
                .all(|trial| trial.detail.is_none())
        );
        let second = service.results(id, 1, Some(inspect)).await.unwrap();
        assert_eq!(second.trials.len(), 4);
        assert!(second.trials.iter().all(|trial| trial.detail.is_none()));
        assert_eq!(second.trials[0].attempt, 3);
        assert!(
            service
                .results(id, u32::MAX, None)
                .await
                .unwrap()
                .trials
                .is_empty()
        );
        assert!(
            service
                .execution_artifacts(id, inspect)
                .await
                .unwrap()
                .is_empty()
        );
        database.close().await.unwrap();
    });
}

#[test]
fn launch_distinguishes_idempotency_conflicts_from_storage_failures() {
    crate::RUNTIME.block_on(async {
        let (database, service, mut configuration) = two_case_plan().await;
        service
            .start(configuration.clone(), "request")
            .await
            .unwrap();
        configuration.agent_kinds.pop();
        assert_eq!(
            service.start(configuration.clone(), "request").await,
            Err(AppError::BenchmarkConflict)
        );
        database.close().await.unwrap();
        let failure = service.start(configuration, "request").await.unwrap_err();
        assert_eq!(failure.kind(), &AppError::BenchmarkDatabaseFailed);
        assert!(std::error::Error::source(&failure).is_some());
    });
}

#[test]
fn start_atomically_creates_one_task_and_the_complete_execution_matrix() {
    crate::RUNTIME.block_on(async {
        let (database, service, configuration) = two_case_plan().await;
        let experiment_configuration = configuration.clone();
        let first = service
            .start(configuration.clone(), "request-1")
            .await
            .expect("task plan");
        let repeated = service
            .start(configuration, "request-1")
            .await
            .expect("idempotent task plan");

        assert_eq!(first.task.id, repeated.task.id);
        assert_eq!(
            first.task.kind,
            crate::models::domain::task::TaskKind::Benchmark
        );
        assert_eq!(first.agents.len(), 2);
        assert_eq!(first.cases.len(), 2);
        assert_eq!(first.executions.len(), 4);
        let rows = task_model::Entity::find()
            .count(&database)
            .await
            .expect("task count");
        assert_eq!(rows, 1);
        service
            .recover_interrupted()
            .await
            .expect("restart recovery");
        let recovered = service.get(&first.task.id).await.expect("recovered task");
        assert_eq!(recovered.task.status, TaskStatus::Failed);
        assert_eq!(recovered.result_completeness, "incomplete");
        assert_eq!(recovered.completion_reason.as_deref(), Some("interrupted"));
        assert!(recovered.executions.iter().all(|execution| {
            execution.phase == "finished"
                && execution.termination_reason.as_deref() == Some("interrupted")
        }));
        let mut experiment = experiment_configuration;
        experiment.run_options = serde_json::from_value(serde_json::json!({
            "casePositions":[1], "repetitions":3, "profiles":[
                {"agentKind":"codex","label":"Baseline","model":"model-a","mode":"high"},
                {"agentKind":"codex","label":"Candidate","model":"model-b"}
            ]
        }))
        .expect("experiment options");
        let experiment = service
            .start(experiment, "experiment")
            .await
            .expect("experiment plan");
        assert_eq!(experiment.cases.len(), 1);
        assert_eq!(experiment.cases[0].position, 1);
        assert_eq!(experiment.agents.len(), 2);
        assert_eq!(
            experiment.agents[1].profile.model.as_deref(),
            Some("model-b")
        );
        assert_eq!(experiment.executions.len(), 6);
        assert_eq!(
            experiment
                .executions
                .iter()
                .filter(|cell| cell.attempt == 3)
                .count(),
            2
        );
        database.close().await.expect("close database");
    });
}

#[test]
fn built_in_evaluator_requires_every_answer_file_text_and_json_check() {
    let root = std::env::temp_dir().join(format!(
        "theoria-benchmark-evaluator-{}",
        super::next_id("fixture").expect("fixture id")
    ));
    std::fs::create_dir_all(&root).expect("workspace");
    std::fs::write(root.join("report.txt"), "complete\n").expect("text output");
    std::fs::write(root.join("report.json"), "{\"items\":[1,2],\"ok\":true}").expect("json output");
    let checks = vec![
        BenchmarkCheck::Answer {
            expected: "42".into(),
        },
        BenchmarkCheck::FileExists {
            path: "report.txt".into(),
        },
        BenchmarkCheck::FileText {
            path: "report.txt".into(),
            expected: "complete\n".into(),
        },
        BenchmarkCheck::FileJson {
            path: "report.json".into(),
            expected: "{\"ok\":true,\"items\":[1,2]}".into(),
        },
    ];

    let verifier = verifier();
    let passed = super::evaluate_checks(&checks, " 42\n", &root, &root, verifier.as_ref())
        .expect("evaluation");
    assert!(passed.passed);
    assert_eq!(passed.checks.len(), 4);
    let failed = super::evaluate_checks(&checks, "forty-two", &root, &root, verifier.as_ref())
        .expect("evaluation");
    assert!(!failed.passed);
    assert!(!failed.checks[0].passed);

    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn executor_runs_matrix_cells_in_parallel_with_frozen_permissions() {
    crate::RUNTIME.block_on(async {
        let database = connect_sqlite("sqlite::memory:").await.expect("database");
        Migrator::up(&database, None).await.expect("schema");
        WorkspaceRepository::new(database.clone())
            .create(NewWorkspace {
                id: "workspace".into(),
                name: "Workspace".into(),
                source_kind: WorkspaceSourceKind::External,
                source_path: PathBuf::from("unused"),
                created_at_ms: 1,
            })
            .await
            .expect("workspace");
        let root = std::env::temp_dir().join(super::next_id("executor").expect("id"));
        std::fs::create_dir_all(&root).expect("app data");
        let repository = BenchmarkRepository::new(database.clone());
        let catalog = BenchmarkService::new(repository.clone(), root.clone(), verifier());
        let tag = catalog.create_tag("Coding", "Code").await.expect("tag");
        let draft = catalog
            .save_draft(
                None,
                None,
                None,
                BenchmarkDocument {
                    runner: Default::default(),
                    schema_version: 1,
                    name: "Two cases".into(),
                    description: "Fixed suite".into(),
                    tag_id: Some(tag.id),
                    source: None,
                    cases: ["First", "Second"]
                        .into_iter()
                        .map(|name| BenchmarkCase {
                            name: name.into(),
                            prompt: "Return 42".into(),
                            timeout_minutes: 1,
                            input_files: Vec::new(),
                            checks: vec![BenchmarkCheck::Answer {
                                expected: "42".into(),
                            }],
                        })
                        .collect(),
                },
            )
            .await
            .expect("draft");
        let published = catalog
            .publish(&draft.id, draft.revision)
            .await
            .expect("publish");
        let mount = catalog
            .mount(
                "workspace".into(),
                published.summary.id,
                published.version_id.clone(),
            )
            .await
            .expect("mount");
        let service = BenchmarkTaskService::new(
            repository,
            BenchmarkTaskRepository::new(database.clone()),
            root.clone(),
            verifier(),
        );
        let planned = service
            .start(
                BenchmarkTaskConfiguration {
                    workspace_id: "workspace".into(),
                    mount_id: mount.id.clone(),
                    expected_version_id: published.version_id,
                    run_options: Default::default(),
                    agent_kinds: vec![AgentKind::Claude, AgentKind::Codex],
                    permissions: TaskPermissions {
                        file_access: FileAccess::ReadOnly,
                        command_execution: CommandExecution::Deny,
                    },
                },
                "execution-request",
            )
            .await
            .expect("plan");
        let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let runner_calls = calls.clone();
        let (started_sender, started_receiver) = std::sync::mpsc::channel();
        let release = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let runner_release = release.clone();
        let worker = service.clone();
        let task_id = planned.task.id.clone();
        let handle = tokio::spawn(async move {
            worker
                .execute_with(&task_id, move |request| {
                    let call = runner_calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                    assert_eq!(request.file_access, "read_only");
                    assert_eq!(request.command_execution, "deny");
                    assert!(request.model.is_none());
                    assert!(request.session_id.is_none());
                    started_sender.send(()).expect("announce started execution");
                    while !runner_release.load(Ordering::Acquire) {
                        std::thread::yield_now();
                    }
                    std::fs::write(request.working_directory.join("result.txt"), "42")
                        .expect("result artifact");
                    Ok(AgentSessionRunOutput {
                        output: AgentRunOutput {
                            response: "42".into(),
                            metrics: AgentRunMetricsCollector::default()
                                .finish(Duration::from_millis(5)),
                        },
                        session_id: Some(format!("session-{call}")),
                        outcome: AgentTurnOutcome::Completed,
                    })
                })
                .await
        });
        let (simultaneous_starts, _started_receiver) = tokio::task::spawn_blocking(move || {
            let simultaneous_starts = started_receiver
                .recv_timeout(Duration::from_secs(2))
                .is_ok()
                && started_receiver
                    .recv_timeout(Duration::from_secs(2))
                    .is_ok();
            (simultaneous_starts, started_receiver)
        })
        .await
        .expect("wait for parallel starts");
        service
            .execute_with(&planned.task.id, |_| {
                panic!("duplicate dispatch must not run an Agent")
            })
            .await
            .expect("duplicate dispatch ignored");
        release.store(true, Ordering::Release);
        handle.await.expect("join executor").expect("execution");

        assert!(simultaneous_starts, "two matrix cells must start together");
        assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 4);
        let completed = service.get(&planned.task.id).await.expect("detail");
        assert_eq!(completed.task.status, TaskStatus::Completed);
        assert_eq!(completed.result_completeness, "complete");
        assert!(
            completed
                .executions
                .iter()
                .all(|execution| execution.verdict.as_deref() == Some("passed"))
        );
        let selected = &completed.executions[0];
        let page = service
            .results(&completed.task.id, 0, Some(&selected.id))
            .await
            .unwrap();
        assert_eq!(page.agents.iter().map(|agent| agent.passed).sum::<i64>(), 4);
        let detail = page
            .trials
            .iter()
            .find_map(|trial| trial.detail.as_ref())
            .unwrap();
        assert_eq!(detail.response.as_deref(), Some("42"));
        assert!(detail.report.as_ref().unwrap().passed);
        assert_eq!(detail.metrics.as_ref().unwrap().total_duration_ms, 5);
        let artifacts = service
            .execution_artifacts(&completed.task.id, &selected.id)
            .await
            .expect("artifact list");
        assert!(artifacts.iter().any(|artifact| {
            artifact.path == "result.txt" && artifact.change == "added" && artifact.size_bytes == 2
        }));
        let preview = service
            .execution_artifact_preview(&completed.task.id, &selected.id, "result.txt")
            .await
            .expect("artifact preview");
        assert_eq!(preview.text.as_deref(), Some("42"));
        // Simulate one process-owned cell interrupted before its evaluation committed.
        let pending_id = &completed.executions[0].id;
        benchmark_evaluation::Entity::delete_by_id(pending_id)
            .exec(&database)
            .await
            .expect("uncommitted score");
        use sea_orm::{ColumnTrait, ConnectionTrait, QueryFilter};
        database
            .execute_unprepared("UPDATE tasks SET status = 'running' WHERE kind = 'benchmark'")
            .await
            .expect("active run");
        benchmark_execution::Entity::update_many()
            .col_expr(
                benchmark_execution::Column::Phase,
                sea_orm::sea_query::Expr::value("running"),
            )
            .filter(benchmark_execution::Column::Id.eq(pending_id))
            .exec(&database)
            .await
            .expect("interrupted cell");
        service.recover_interrupted().await.expect("restart");
        let recovered_calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let resumed_calls = recovered_calls.clone();
        let resumed = service
            .execute_with(&completed.task.id, move |request| {
                resumed_calls.fetch_add(1, Ordering::Relaxed);
                assert!(
                    !request.working_directory.join("result.txt").exists(),
                    "unfinished native trials must restart from their baseline"
                );
                Ok(AgentSessionRunOutput {
                    output: AgentRunOutput {
                        response: "42".into(),
                        metrics: AgentRunMetricsCollector::default()
                            .finish(Duration::from_millis(5)),
                    },
                    session_id: None,
                    outcome: AgentTurnOutcome::Completed,
                })
            })
            .await;
        assert!(
            resumed.is_ok(),
            "interrupted trials should resume: {resumed:?}"
        );
        assert_eq!(
            recovered_calls.load(Ordering::Relaxed),
            1,
            "finished trials must never run again"
        );
        let restored = service.get(&completed.task.id).await.expect("restored run");
        assert_eq!(restored.task.status, TaskStatus::Completed);
        assert!(
            restored
                .executions
                .iter()
                .all(|cell| cell.verdict.as_deref() == Some("passed"))
        );
        catalog
            .unmount("workspace", &mount.id)
            .await
            .expect("remove source mount");
        let rerun_configuration = BenchmarkRerunConfiguration {
            run_options: None,
            source_task_id: completed.task.id.clone(),
            agent_kinds: vec![AgentKind::Codex],
            permissions: TaskPermissions {
                file_access: FileAccess::AllowEdits,
                command_execution: CommandExecution::Ask,
            },
            restore_mount: false,
        };
        assert_eq!(
            service
                .rerun(rerun_configuration.clone(), "rerun-request")
                .await,
            Err(AppError::BenchmarkMountRequired)
        );
        let rerun = service
            .rerun(
                BenchmarkRerunConfiguration {
                    restore_mount: true,
                    ..rerun_configuration
                },
                "rerun-request",
            )
            .await
            .expect("confirmed rerun");
        assert_ne!(rerun.task.id, completed.task.id);
        assert_eq!(rerun.rerun_of_task_id, Some(completed.task.id));
        assert_eq!(rerun.version_id, completed.version_id);
        assert_eq!(rerun.cases.len(), completed.cases.len());
        assert_eq!(rerun.executions.len(), completed.cases.len());
        assert_eq!(
            catalog
                .mounts("workspace", 0)
                .await
                .expect("restored mount")[0]
                .version_id,
            completed.version_id
        );
        let count = benchmark_evaluation::Entity::find()
            .count(&database)
            .await
            .expect("evaluation count");
        assert_eq!(count, 4);
        database.close().await.expect("close");
        std::fs::remove_dir_all(root).expect("cleanup");
    });
}

#[test]
fn executor_failure_finalizes_the_persisted_task() {
    crate::RUNTIME.block_on(async {
        let database = connect_sqlite("sqlite::memory:").await.expect("database");
        Migrator::up(&database, None).await.expect("schema");
        WorkspaceRepository::new(database.clone())
            .create(NewWorkspace {
                id: "workspace".into(),
                name: "Workspace".into(),
                source_kind: WorkspaceSourceKind::External,
                source_path: PathBuf::from("unused"),
                created_at_ms: 1,
            })
            .await
            .expect("workspace");
        let root = std::env::temp_dir().join(super::next_id("worker-failure").expect("id"));
        std::fs::create_dir_all(&root).expect("app data");
        let repository = BenchmarkRepository::new(database.clone());
        let catalog = BenchmarkService::new(repository.clone(), root.clone(), verifier());
        let tag = catalog.create_tag("Coding", "Code").await.expect("tag");
        let draft = catalog
            .save_draft(
                None,
                None,
                None,
                BenchmarkDocument {
                    runner: Default::default(),
                    schema_version: 1,
                    name: "Worker failure".into(),
                    description: "Finalizes detached execution".into(),
                    tag_id: Some(tag.id),
                    source: None,
                    cases: vec![BenchmarkCase {
                        name: "Case".into(),
                        prompt: "Return 42".into(),
                        timeout_minutes: 1,
                        input_files: Vec::new(),
                        checks: vec![BenchmarkCheck::Answer {
                            expected: "42".into(),
                        }],
                    }],
                },
            )
            .await
            .expect("draft");
        let published = catalog
            .publish(&draft.id, draft.revision)
            .await
            .expect("publish");
        let mount = catalog
            .mount(
                "workspace".into(),
                published.summary.id,
                published.version_id.clone(),
            )
            .await
            .expect("mount");
        let service = BenchmarkTaskService::new(
            repository,
            BenchmarkTaskRepository::new(database.clone()),
            root.clone(),
            verifier(),
        );
        let planned = service
            .start(
                BenchmarkTaskConfiguration {
                    workspace_id: "workspace".into(),
                    mount_id: mount.id,
                    expected_version_id: published.version_id,
                    run_options: Default::default(),
                    agent_kinds: vec![AgentKind::Codex],
                    permissions: TaskPermissions {
                        file_access: FileAccess::ReadOnly,
                        command_execution: CommandExecution::Deny,
                    },
                },
                "worker-failure-request",
            )
            .await
            .expect("plan");
        task_model::permissions::Entity::delete_by_id(&planned.task.id)
            .exec(&database)
            .await
            .expect("remove required aggregate row");

        assert_eq!(
            service
                .execute_with(&planned.task.id, |_| {
                    panic!("an invalid aggregate must fail before Agent execution")
                })
                .await,
            Err(AppError::BenchmarkDatabaseFailed)
        );
        let task = task_model::Entity::find_by_id(&planned.task.id)
            .one(&database)
            .await
            .expect("task query")
            .expect("task row");
        let extension = benchmark_task::Entity::find_by_id(&planned.task.id)
            .one(&database)
            .await
            .expect("extension query")
            .expect("extension row");
        let executions = benchmark_execution::Entity::find()
            .all(&database)
            .await
            .expect("execution query");

        assert_eq!(task.status, "failed");
        assert_eq!(extension.result_completeness, "incomplete");
        assert_eq!(extension.completion_reason.as_deref(), Some("interrupted"));
        assert!(executions.iter().all(|execution| {
            execution.phase == "finished"
                && execution.termination_reason.as_deref() == Some("interrupted")
        }));

        database.close().await.expect("close");
        std::fs::remove_dir_all(root).expect("cleanup");
    });
}

#[test]
fn cancel_stops_the_active_execution_and_finishes_the_remaining_matrix() {
    crate::RUNTIME.block_on(async {
        let database = connect_sqlite("sqlite::memory:").await.expect("database");
        Migrator::up(&database, None).await.expect("schema");
        WorkspaceRepository::new(database.clone())
            .create(NewWorkspace {
                id: "workspace".into(),
                name: "Workspace".into(),
                source_kind: WorkspaceSourceKind::External,
                source_path: PathBuf::from("unused"),
                created_at_ms: 1,
            })
            .await
            .expect("workspace");
        let root = std::env::temp_dir().join(super::next_id("cancel").expect("id"));
        std::fs::create_dir_all(&root).expect("app data");
        let repository = BenchmarkRepository::new(database.clone());
        let catalog = BenchmarkService::new(repository.clone(), root.clone(), verifier());
        let tag = catalog.create_tag("Coding", "Code").await.expect("tag");
        let draft = catalog
            .save_draft(
                None,
                None,
                None,
                BenchmarkDocument {
                    runner: Default::default(),
                    schema_version: 1,
                    name: "Two cases".into(),
                    description: "Fixed suite".into(),
                    tag_id: Some(tag.id),
                    source: None,
                    cases: ["First", "Second"]
                        .into_iter()
                        .map(|name| BenchmarkCase {
                            name: name.into(),
                            prompt: "Return 42".into(),
                            timeout_minutes: 1,
                            input_files: Vec::new(),
                            checks: vec![BenchmarkCheck::Answer {
                                expected: "42".into(),
                            }],
                        })
                        .collect(),
                },
            )
            .await
            .expect("draft");
        let published = catalog
            .publish(&draft.id, draft.revision)
            .await
            .expect("publish");
        let mount = catalog
            .mount(
                "workspace".into(),
                published.summary.id,
                published.version_id.clone(),
            )
            .await
            .expect("mount");
        let service = BenchmarkTaskService::new(
            repository,
            BenchmarkTaskRepository::new(database.clone()),
            root.clone(),
            verifier(),
        );
        let planned = service
            .start(
                BenchmarkTaskConfiguration {
                    workspace_id: "workspace".into(),
                    mount_id: mount.id,
                    expected_version_id: published.version_id,
                    run_options: Default::default(),
                    agent_kinds: vec![AgentKind::Codex],
                    permissions: TaskPermissions {
                        file_access: FileAccess::ReadOnly,
                        command_execution: CommandExecution::Deny,
                    },
                },
                "cancel-request",
            )
            .await
            .expect("plan");
        let task_id = planned.task.id.clone();
        let worker = service.clone();
        let (started_sender, started_receiver) = std::sync::mpsc::channel();
        let handle = tokio::spawn(async move {
            worker
                .execute_with(&task_id, move |request| {
                    started_sender.send(()).expect("announce active execution");
                    while !request.cancellation.load(Ordering::Acquire) {
                        std::thread::yield_now();
                    }
                    Ok(AgentSessionRunOutput {
                        output: AgentRunOutput {
                            response: String::new(),
                            metrics: AgentRunMetricsCollector::default()
                                .finish(Duration::from_millis(1)),
                        },
                        session_id: None,
                        outcome: AgentTurnOutcome::Waiting,
                    })
                })
                .await
        });
        let (parallel_starts, _started_receiver) = tokio::task::spawn_blocking(move || {
            let parallel_starts = started_receiver
                .recv_timeout(Duration::from_secs(2))
                .is_ok()
                && started_receiver
                    .recv_timeout(Duration::from_secs(2))
                    .is_ok();
            (parallel_starts, started_receiver)
        })
        .await
        .expect("wait worker");

        let cancelled = service.cancel(&planned.task.id).await.expect("cancel task");
        assert!(cancelled.cancel_requested);
        handle
            .await
            .expect("join executor")
            .expect("finish executor");

        assert!(parallel_starts, "separate Cases must run concurrently");
        let stopped = service.get(&planned.task.id).await.expect("stopped task");
        assert_eq!(stopped.task.status, TaskStatus::Stopped);
        assert_eq!(stopped.result_completeness, "incomplete");
        assert_eq!(stopped.executions.len(), 2);
        assert!(stopped.executions.iter().all(|execution| {
            execution.phase == "finished"
                && execution.termination_reason.as_deref() == Some("cancelled")
        }));

        database.close().await.expect("close database");
        std::fs::remove_dir_all(root).expect("cleanup");
    });
}
