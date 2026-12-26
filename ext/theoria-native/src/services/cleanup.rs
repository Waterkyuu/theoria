use crate::errors::AppError;
use crate::models::domain::task::{TaskKind, TaskStatus};
use crate::models::domain::workspace::WorkspaceSourceKind;
use crate::repositories::task::TaskRepository;
use crate::repositories::workspace::WorkspaceRepository;
use crate::services::snapshot::SnapshotService;
use crate::services::task_execution::TaskExecutionService;
use std::path::PathBuf;

/// Stops Agent processes and removes Task files before deleting database records.
#[derive(Clone)]
pub(crate) struct TaskCleanupService {
    /// Persisted Task aggregate boundary.
    repository: TaskRepository,
    /// Complete Task filesystem removal boundary.
    snapshot_service: SnapshotService,
    /// Active Agent cancellation and wait boundary.
    execution_service: TaskExecutionService,
}

/// Removes a Workspace collection while preserving user-owned external sources.
#[derive(Clone)]
pub(crate) struct WorkspaceCleanupService {
    /// Persisted Workspace and mount cascade boundary.
    workspace_repository: WorkspaceRepository,
    /// Workspace-scoped Task lookup boundary.
    task_repository: TaskRepository,
    /// Ordered per-Task cleanup boundary.
    task_cleanup_service: TaskCleanupService,
    /// Root used to validate managed template ownership.
    app_data_directory: PathBuf,
}

impl WorkspaceCleanupService {
    /// Creates a Workspace cleanup coordinator over Task cleanup and local storage.
    pub(crate) fn new(
        workspace_repository: WorkspaceRepository,
        task_repository: TaskRepository,
        task_cleanup_service: TaskCleanupService,
        app_data_directory: PathBuf,
    ) -> Self {
        Self {
            workspace_repository,
            task_repository,
            task_cleanup_service,
            app_data_directory,
        }
    }

    /// Removes all Tasks, managed files when confirmed, mounts, and the Workspace record.
    pub(crate) async fn remove_workspace(
        &self,
        workspace_id: &str,
        confirmation: &str,
    ) -> Result<(), AppError> {
        let Some(workspace) = self
            .workspace_repository
            .find(workspace_id)
            .await
            .map_err(|error| AppError::WorkspaceDatabaseFailed.with_source(error))?
        else {
            return Ok(());
        };
        let managed_directory = if workspace.source_kind == WorkspaceSourceKind::Managed {
            if workspace.name != confirmation {
                return Err(AppError::InvalidWorkspace);
            }
            let directory = self
                .app_data_directory
                .join("workspaces")
                .join(workspace_id);
            if workspace.source_path != directory.join("files") {
                return Err(AppError::WorkspaceFilesystemFailed);
            }
            Some(directory)
        } else {
            None
        };
        let tasks = self
            .task_repository
            .list(Some(workspace_id))
            .await
            .map_err(|error| AppError::WorkspaceDatabaseFailed.with_source(error))?;
        for task in tasks {
            self.task_cleanup_service.delete_task(&task.id).await?;
        }
        if let Some(managed_directory) = managed_directory {
            match tokio::fs::remove_dir_all(&managed_directory).await {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(AppError::WorkspaceFilesystemFailed.with_source(error)),
            }
        }
        self.workspace_repository
            .delete(workspace_id)
            .await
            .map_err(|error| AppError::WorkspaceDatabaseFailed.with_source(error))
    }
}

impl TaskCleanupService {
    /// Creates an ordered Task cleanup coordinator.
    pub(crate) fn new(
        repository: TaskRepository,
        snapshot_service: SnapshotService,
        execution_service: TaskExecutionService,
    ) -> Self {
        Self {
            repository,
            snapshot_service,
            execution_service,
        }
    }

    /// Deletes one Task idempotently after its supported writers and files are gone.
    pub(crate) async fn delete_task(&self, task_id: &str) -> Result<(), AppError> {
        let Some(task) = self
            .repository
            .header(task_id)
            .await
            .map_err(|error| AppError::TaskDatabaseFailed.with_source(error))?
        else {
            return Ok(());
        };
        match task.kind {
            TaskKind::Work => self.execution_service.stop_task_and_wait(task_id).await?,
            TaskKind::Benchmark
                if !matches!(
                    task.status,
                    TaskStatus::Completed | TaskStatus::Failed | TaskStatus::Stopped
                ) =>
            {
                return Err(AppError::InvalidTask);
            }
            TaskKind::Benchmark => {}
        }
        self.snapshot_service.remove_task_files(task_id).await?;
        self.repository
            .delete(task_id)
            .await
            .map_err(|error| AppError::TaskDatabaseFailed.with_source(error))
    }
}

#[cfg(test)]
mod tests {
    use super::{TaskCleanupService, WorkspaceCleanupService};
    use crate::db::connection::connect_sqlite;
    use crate::db::migration::Migrator;
    use crate::models::domain::agent_kind::AgentKind;
    use crate::models::domain::skill::{NewSkill, SkillSourceType};
    use crate::models::domain::task::{
        Task, TaskAgent, TaskAgentResult, TaskDetail, TaskPermissions, TaskSkill, TaskStatus,
    };
    use crate::models::domain::workspace::{NewWorkspace, WorkspaceSourceKind};
    use crate::models::task as task_model;
    use crate::repositories::skill::SkillRepository;
    use crate::repositories::task::TaskRepository;
    use crate::repositories::workspace::WorkspaceRepository;
    use crate::services::result::ResultCollector;
    use crate::services::snapshot::SnapshotService;
    use crate::services::task_execution::TaskExecutionService;
    use sea_orm::{
        ActiveModelTrait, ActiveValue::Set, ConnectionTrait, DatabaseBackend, EntityTrait,
        Statement,
    };
    use sea_orm_migration::MigratorTrait;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static RESOURCE_SEQUENCE: AtomicU64 = AtomicU64::new(1);

    /// Builds one locked Task aggregate for cleanup contract tests.
    fn task_detail(id: &str, workspace_id: Option<&str>, created_at_ms: i64) -> TaskDetail {
        let agent_id = format!("{id}-agent");
        TaskDetail {
            prompt: "Remove files".to_string(),
            baseline_relative_path: format!("task-runs/{id}/baseline"),
            task: Task {
                kind: crate::models::domain::task::TaskKind::Work,
                id: id.to_string(),
                workspace_id: workspace_id.map(str::to_string),
                title: "Cleanup".to_string(),
                status: TaskStatus::Preparing,
                configuration_locked_at_ms: Some(created_at_ms),
                pinned_at_ms: None,
                created_at_ms,
                updated_at_ms: created_at_ms,
            },
            agents: vec![TaskAgent {
                id: agent_id,
                task_id: id.to_string(),
                slot_index: 0,
                agent_kind: AgentKind::Codex,
                model_snapshot: None,
                mode_snapshot: None,
                session_id: None,
                execution_relative_path: format!("task-runs/{id}/executions/{id}-agent/workspace"),
                status: TaskStatus::Preparing,
                created_at_ms,
                updated_at_ms: created_at_ms,
            }],
            permissions: TaskPermissions {
                file_access: crate::models::domain::task::FileAccess::AllowEdits,
                command_execution: crate::models::domain::task::CommandExecution::Ask,
            },
            skills: vec![TaskSkill {
                folder_name: "cleanup".to_string(),
                origin: "task_selection".to_string(),
                library_skill_id: None,
                relative_path: format!("task-runs/{id}/baseline/.agents/skills/cleanup"),
            }],
            results: Vec::new(),
            turns: Vec::new(),
        }
    }

    /// Counts persisted children for one parent key without hiding cascade failures.
    async fn child_count(
        database: &sea_orm::DatabaseConnection,
        table: &str,
        column: &str,
        parent_id: &str,
    ) -> i64 {
        database
            .query_one_raw(Statement::from_sql_and_values(
                DatabaseBackend::Sqlite,
                format!("SELECT COUNT(*) AS count FROM {table} WHERE {column} = ?"),
                [parent_id.into()],
            ))
            .await
            .expect("cascade count should query")
            .expect("cascade count should return")
            .try_get("", "count")
            .expect("cascade count should decode")
    }

    #[test]
    fn removes_task_files_before_cascading_database_records() {
        crate::RUNTIME.block_on(async {
            let sequence = RESOURCE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!(
                "theoria-task-cleanup-test-{}-{sequence}",
                std::process::id()
            ));
            let app_data = root.join("app-data");
            let task_root = app_data.join("task-runs/task-1");
            std::fs::create_dir_all(task_root.join("baseline"))
                .expect("Task files should be created");
            std::fs::create_dir_all(task_root.join("executions/agent-1/workspace"))
                .expect("Execution should be created");
            std::fs::write(task_root.join("baseline/input.txt"), "baseline")
                .expect("Baseline should be written");
            let database_path = root.join("theoria.sqlite3");
            let database =
                connect_sqlite(&format!("sqlite://{}?mode=rwc", database_path.display()))
                    .await
                    .expect("database should connect");
            Migrator::up(&database, None)
                .await
                .expect("migration should run");
            let repository = TaskRepository::new(database.clone());
            repository
                .create(task_detail("task-1", None, 100))
                .await
                .expect("Task should save");
            repository
                .finish_agent_turn(
                    TaskAgentResult {
                        task_agent_id: "task-1-agent".to_string(),
                        final_status: TaskStatus::Completed,
                        response_text: Some("done".to_string()),
                        changes_relative_path: Some(
                            "task-runs/task-1/results/task-1-agent/changes.patch".to_string(),
                        ),
                        metrics_json: "{}".to_string(),
                    },
                    "Remove files",
                    Some("session-1"),
                    110,
                )
                .await
                .expect("Task result and turn should save");
            let snapshot_service = SnapshotService::new(app_data.clone());
            let execution_service = TaskExecutionService::new(
                repository.clone(),
                ResultCollector::new(app_data.clone()),
                app_data,
            );
            let service =
                TaskCleanupService::new(repository.clone(), snapshot_service, execution_service);

            service
                .delete_task("task-1")
                .await
                .expect("Task should delete");
            service
                .delete_task("task-1")
                .await
                .expect("Task deletion should be idempotent");

            assert!(!task_root.exists());
            assert!(repository.get("task-1").await.unwrap().is_none());
            for (table, column, parent_id) in [
                ("task_agents", "task_id", "task-1"),
                ("task_permissions", "task_id", "task-1"),
                ("task_skills", "task_id", "task-1"),
                ("task_agent_results", "task_agent_id", "task-1-agent"),
                ("task_agent_turns", "task_agent_id", "task-1-agent"),
            ] {
                assert_eq!(child_count(&database, table, column, parent_id).await, 0);
            }
            database.close().await.expect("database should close");
            std::fs::remove_dir_all(root).expect("fixture should be removable");
        });
    }

    #[test]
    fn removes_external_workspace_mounts_without_touching_user_files() {
        crate::RUNTIME.block_on(async {
            let sequence = RESOURCE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!(
                "theoria-workspace-cleanup-test-{}-{sequence}",
                std::process::id()
            ));
            let source = root.join("external");
            let app_data = root.join("app-data");
            std::fs::create_dir_all(&source).expect("external source should be created");
            std::fs::write(source.join("input.txt"), "preserve")
                .expect("external source should be written");
            let database_path = root.join("theoria.sqlite3");
            let database =
                connect_sqlite(&format!("sqlite://{}?mode=rwc", database_path.display()))
                    .await
                    .expect("database should connect");
            Migrator::up(&database, None)
                .await
                .expect("migration should run");
            let workspace_repository = WorkspaceRepository::new(database.clone());
            workspace_repository
                .create(NewWorkspace {
                    id: "workspace-external".to_string(),
                    name: "External".to_string(),
                    source_kind: WorkspaceSourceKind::External,
                    source_path: source.clone(),
                    created_at_ms: 100,
                })
                .await
                .expect("Workspace should save");
            let skill_repository = SkillRepository::new(database.clone());
            let skill = skill_repository
                .create(NewSkill {
                    id: "skill-1".to_string(),
                    folder_name: "map".to_string(),
                    display_name: "Map".to_string(),
                    description: "Maps files".to_string(),
                    source_type: SkillSourceType::LocalFolder,
                    storage_relative_path: PathBuf::from("skills/skill-1"),
                    source_path: None,
                    created_at_ms: 100,
                })
                .await
                .expect("Skill should save");
            skill_repository
                .mount("workspace-external", &skill, 100)
                .await
                .expect("Skill should mount");
            let task_repository = TaskRepository::new(database.clone());
            task_repository
                .create(task_detail(
                    "workspace-task",
                    Some("workspace-external"),
                    120,
                ))
                .await
                .expect("Workspace Task should save");
            let task_root = app_data.join("task-runs/workspace-task");
            std::fs::create_dir_all(task_root.join("baseline"))
                .expect("Workspace Task files should exist");
            let execution_service = TaskExecutionService::new(
                task_repository.clone(),
                ResultCollector::new(app_data.clone()),
                app_data.clone(),
            );
            let task_cleanup = TaskCleanupService::new(
                task_repository.clone(),
                SnapshotService::new(app_data.clone()),
                execution_service,
            );
            let service = WorkspaceCleanupService::new(
                workspace_repository.clone(),
                task_repository.clone(),
                task_cleanup,
                app_data,
            );

            service
                .remove_workspace("workspace-external", "")
                .await
                .expect("external Workspace should remove");
            service
                .remove_workspace("workspace-external", "")
                .await
                .expect("removal should be idempotent");

            assert_eq!(
                std::fs::read_to_string(source.join("input.txt")).unwrap(),
                "preserve"
            );
            assert!(workspace_repository.list().await.unwrap().is_empty());
            assert!(
                task_repository
                    .get("workspace-task")
                    .await
                    .unwrap()
                    .is_none()
            );
            assert!(!task_root.exists());
            assert!(
                skill_repository
                    .list_for_workspace("workspace-external")
                    .await
                    .unwrap()
                    .is_empty()
            );
            assert_eq!(skill_repository.list().await.unwrap(), vec![skill]);

            database.close().await.expect("database should close");
            std::fs::remove_dir_all(root).expect("fixture should be removable");
        });
    }

    #[test]
    fn retains_managed_workspace_and_mounts_when_template_cleanup_is_unsafe() {
        crate::RUNTIME.block_on(async {
            let sequence = RESOURCE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!(
                "theoria-workspace-retry-test-{}-{sequence}",
                std::process::id()
            ));
            let app_data = root.join("app-data");
            let unsafe_source = root.join("outside/files");
            std::fs::create_dir_all(&unsafe_source).expect("unsafe fixture should be created");
            let database_path = root.join("theoria.sqlite3");
            let database =
                connect_sqlite(&format!("sqlite://{}?mode=rwc", database_path.display()))
                    .await
                    .expect("database should connect");
            Migrator::up(&database, None)
                .await
                .expect("migration should run");
            let workspace_repository = WorkspaceRepository::new(database.clone());
            workspace_repository
                .create(NewWorkspace {
                    id: "workspace-managed".to_string(),
                    name: "Managed".to_string(),
                    source_kind: WorkspaceSourceKind::Managed,
                    source_path: unsafe_source.clone(),
                    created_at_ms: 100,
                })
                .await
                .expect("Workspace should save");
            let skill_repository = SkillRepository::new(database.clone());
            let skill = skill_repository
                .create(NewSkill {
                    id: "skill-retry".to_string(),
                    folder_name: "retry".to_string(),
                    display_name: "Retry".to_string(),
                    description: "Retained mount".to_string(),
                    source_type: SkillSourceType::LocalFolder,
                    storage_relative_path: PathBuf::from("skills/skill-retry"),
                    source_path: None,
                    created_at_ms: 100,
                })
                .await
                .expect("Skill should save");
            skill_repository
                .mount("workspace-managed", &skill, 100)
                .await
                .expect("Skill should mount");
            let task_repository = TaskRepository::new(database.clone());
            let execution_service = TaskExecutionService::new(
                task_repository.clone(),
                ResultCollector::new(app_data.clone()),
                app_data.clone(),
            );
            let service = WorkspaceCleanupService::new(
                workspace_repository.clone(),
                task_repository.clone(),
                TaskCleanupService::new(
                    task_repository,
                    SnapshotService::new(app_data.clone()),
                    execution_service,
                ),
                app_data,
            );

            assert_eq!(
                service
                    .remove_workspace("workspace-managed", "Old Name")
                    .await,
                Err(crate::errors::AppError::InvalidWorkspace)
            );
            let result = service
                .remove_workspace("workspace-managed", "Managed")
                .await;

            assert_eq!(
                result,
                Err(crate::errors::AppError::WorkspaceFilesystemFailed)
            );
            assert_eq!(workspace_repository.list().await.unwrap().len(), 1);
            assert_eq!(
                skill_repository
                    .list_for_workspace("workspace-managed")
                    .await
                    .unwrap(),
                vec![skill]
            );
            assert!(unsafe_source.is_dir());

            database.close().await.expect("database should close");
            std::fs::remove_dir_all(root).expect("fixture should be removable");
        });
    }

    #[test]
    fn retries_workspace_cleanup_after_completed_tasks_and_a_filesystem_failure() {
        crate::RUNTIME.block_on(async {
            let sequence = RESOURCE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!(
                "theoria-workspace-partial-retry-test-{}-{sequence}",
                std::process::id()
            ));
            let source = root.join("external");
            let app_data = root.join("app-data");
            std::fs::create_dir_all(&source).expect("external source should exist");
            std::fs::write(source.join("input.txt"), "preserve")
                .expect("external source should be written");
            let database_path = root.join("theoria.sqlite3");
            let database =
                connect_sqlite(&format!("sqlite://{}?mode=rwc", database_path.display()))
                    .await
                    .expect("database should connect");
            Migrator::up(&database, None)
                .await
                .expect("migration should run");
            let workspace_repository = WorkspaceRepository::new(database.clone());
            workspace_repository
                .create(NewWorkspace {
                    id: "workspace-retry".to_string(),
                    name: "Retry".to_string(),
                    source_kind: WorkspaceSourceKind::External,
                    source_path: source.clone(),
                    created_at_ms: 100,
                })
                .await
                .expect("Workspace should save");
            let skill_repository = SkillRepository::new(database.clone());
            let skill = skill_repository
                .create(NewSkill {
                    id: "skill-retry-task".to_string(),
                    folder_name: "retry_task".to_string(),
                    display_name: "Retry Task".to_string(),
                    description: "Verifies cleanup continuation".to_string(),
                    source_type: SkillSourceType::LocalFolder,
                    storage_relative_path: PathBuf::from("skills/skill-retry-task"),
                    source_path: None,
                    created_at_ms: 100,
                })
                .await
                .expect("Skill should save");
            skill_repository
                .mount("workspace-retry", &skill, 100)
                .await
                .expect("Skill should mount");
            let task_repository = TaskRepository::new(database.clone());
            task_repository
                .create(task_detail("task-clean", Some("workspace-retry"), 200))
                .await
                .expect("first Task should save");
            task_repository
                .create(task_detail("task-blocked", Some("workspace-retry"), 100))
                .await
                .expect("second Task should save");
            std::fs::create_dir_all(app_data.join("task-runs/task-clean/baseline"))
                .expect("first Task files should exist");
            std::fs::create_dir_all(app_data.join("task-runs")).expect("Task root should exist");
            let blocked_root = app_data.join("task-runs/task-blocked");
            std::fs::write(&blocked_root, "malformed task root")
                .expect("malformed Task root should be created");
            let execution_service = TaskExecutionService::new(
                task_repository.clone(),
                ResultCollector::new(app_data.clone()),
                app_data.clone(),
            );
            let service = WorkspaceCleanupService::new(
                workspace_repository.clone(),
                task_repository.clone(),
                TaskCleanupService::new(
                    task_repository.clone(),
                    SnapshotService::new(app_data.clone()),
                    execution_service,
                ),
                app_data,
            );

            let first_attempt = service.remove_workspace("workspace-retry", "").await;

            assert_eq!(
                first_attempt,
                Err(crate::errors::AppError::TaskPreparationFailed)
            );
            assert!(task_repository.get("task-clean").await.unwrap().is_none());
            assert!(task_repository.get("task-blocked").await.unwrap().is_some());
            assert_eq!(workspace_repository.list().await.unwrap().len(), 1);
            assert_eq!(
                skill_repository
                    .list_for_workspace("workspace-retry")
                    .await
                    .unwrap(),
                vec![skill]
            );

            std::fs::remove_file(blocked_root).expect("filesystem failure should be corrected");
            service
                .remove_workspace("workspace-retry", "")
                .await
                .expect("retry should finish remaining cleanup");

            assert!(
                task_repository
                    .list(Some("workspace-retry"))
                    .await
                    .unwrap()
                    .is_empty()
            );
            assert!(workspace_repository.list().await.unwrap().is_empty());
            assert!(
                skill_repository
                    .list_for_workspace("workspace-retry")
                    .await
                    .unwrap()
                    .is_empty()
            );
            assert_eq!(
                std::fs::read_to_string(source.join("input.txt")).unwrap(),
                "preserve"
            );

            database.close().await.expect("database should close");
            std::fs::remove_dir_all(root).expect("fixture should be removable");
        });
    }

    #[test]
    fn removes_completed_benchmark_history_and_owned_files() {
        crate::RUNTIME.block_on(async {
            let sequence = RESOURCE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!(
                "theoria-benchmark-cleanup-test-{}-{sequence}",
                std::process::id()
            ));
            let app_data = root.join("app-data");
            let task_root = app_data.join("task-runs/benchmark-history");
            std::fs::create_dir_all(task_root.join("executions/execution-1/workspace"))
                .expect("Benchmark files should be created");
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
            task_model::ActiveModel {
                id: Set("benchmark-history".into()),
                workspace_id: Set(Some("workspace".into())),
                title: Set("History".into()),
                kind: Set("benchmark".into()),
                status: Set("completed".into()),
                configuration_locked_at_ms: Set(Some(2)),
                pinned_at_ms: Set(None),
                created_at_ms: Set(2),
                updated_at_ms: Set(2),
            }
            .insert(&database)
            .await
            .expect("benchmark task header");
            let repository = TaskRepository::new(database.clone());
            let service = TaskCleanupService::new(
                repository.clone(),
                SnapshotService::new(app_data.clone()),
                TaskExecutionService::new(
                    repository,
                    ResultCollector::new(app_data.clone()),
                    app_data,
                ),
            );

            service
                .delete_task("benchmark-history")
                .await
                .expect("completed Benchmark Task should delete");

            assert!(!task_root.exists());
            assert!(
                task_model::Entity::find_by_id("benchmark-history")
                    .one(&database)
                    .await
                    .expect("task query")
                    .is_none()
            );
            std::fs::remove_dir_all(root).expect("fixture should be removable");
        });
    }
}
