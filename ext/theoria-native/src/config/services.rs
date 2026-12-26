use crate::config::{
    claude_config::{ClaudeConfigWatchEvent, ClaudeConfigWatcher, claude_settings_path},
    codex_config::{CodexConfigWatchEvent, CodexConfigWatcher, codex_config_paths},
};
use crate::db::{connection::connect_sqlite_path, migration::Migrator};
use crate::errors::AppError;
use crate::libs::benchmark_verifier::SystemBenchmarkVerifier;
use crate::libs::claude::ClaudeRuntimeSettingsCache;
use crate::libs::codex::CodexRuntimeDefaultsCache;
use crate::libs::{claude::SystemClaudeAdapter, codex::SystemCodexAdapter};
use crate::repositories::{
    benchmark::BenchmarkRepository, benchmark_task::BenchmarkTaskRepository,
    skill::SkillRepository, task::TaskRepository, workspace::WorkspaceRepository,
};
use crate::services::agent_runtime::AgentRuntime;
use crate::services::{
    benchmark::BenchmarkService,
    benchmark_task::BenchmarkTaskService,
    cleanup::{TaskCleanupService, WorkspaceCleanupService},
    result::ResultCollector,
    skill::SkillLibraryService,
    snapshot::SnapshotService,
    task::TaskService,
    task_execution::TaskExecutionService,
    workspace::WorkspaceService,
};
use sea_orm_migration::MigratorTrait;
use std::{path::PathBuf, sync::Arc};

pub(crate) struct Services {
    /// Keep subscriptions alive for as long as their caches are used.
    _codex_watcher: Option<CodexConfigWatcher>,
    /// Invalidates Claude settings on atomic file replacement.
    _claude_watcher: Option<ClaudeConfigWatcher>,
    /// Workspace registrations and managed directories.
    pub(crate) workspaces: WorkspaceService,
    /// Frozen task inputs and history.
    pub(crate) tasks: TaskService,
    /// Shared cancellation tokens and isolated agent sessions.
    pub(crate) execution: TaskExecutionService,
    /// Managed skills and workspace mounts.
    pub(crate) skills: SkillLibraryService,
    /// Benchmark versions and drafts.
    pub(crate) benchmarks: BenchmarkService,
    /// Execution slots shared across benchmark runs.
    pub(crate) runs: BenchmarkTaskService,
    /// Stops work before removing task data.
    pub(crate) task_cleanup: TaskCleanupService,
    /// Coordinates removal of all tasks in a workspace.
    pub(crate) workspace_cleanup: WorkspaceCleanupService,
    /// One provider runtime for probes and execution.
    pub(crate) runtime: AgentRuntime,
    /// A headless profile lives until its last service job completes.
    _profile: Option<tempfile::TempDir>,
}

impl Services {
    pub(crate) async fn open(
        root: PathBuf,
        profile: Option<tempfile::TempDir>,
    ) -> Result<Self, AppError> {
        tokio::fs::create_dir_all(&root)
            .await
            .map_err(|error| AppError::WorkspaceFilesystemFailed.with_source(error))?;
        let db = connect_sqlite_path(&root.join("theoria.sqlite3"))
            .await
            .map_err(|error| AppError::WorkspaceDatabaseFailed.with_source(error))?;
        Migrator::up(&db, None)
            .await
            .map_err(|error| AppError::WorkspaceDatabaseFailed.with_source(error))?;
        let verifier = Arc::new(SystemBenchmarkVerifier::default());
        let runs = BenchmarkTaskService::new(
            BenchmarkRepository::new(db.clone()),
            BenchmarkTaskRepository::new(db.clone()),
            root.clone(),
            verifier.clone(),
        );
        runs.recover_interrupted().await?;
        let tasks = TaskRepository::new(db.clone());
        tasks
            .recover_interrupted(crate::now_ms()?)
            .await
            .map_err(|error| AppError::TaskDatabaseFailed.with_source(error))?;
        let workspaces = WorkspaceRepository::new(db.clone());
        let skills = SkillRepository::new(db.clone());
        let snapshots = SnapshotService::new(root.clone());
        let execution = TaskExecutionService::new(
            tasks.clone(),
            ResultCollector::new(root.clone()),
            root.clone(),
        );
        let task_cleanup =
            TaskCleanupService::new(tasks.clone(), snapshots.clone(), execution.clone());
        let codex = CodexRuntimeDefaultsCache::default();
        let cache = codex.clone();
        // If a file cannot be watched, its adapter reads settings on each run.
        let codex_watcher =
            CodexConfigWatcher::start(codex_config_paths(), move |event| match event {
                CodexConfigWatchEvent::Changed => cache.invalidate(),
                CodexConfigWatchEvent::Failed => cache.disable(),
            })
            .ok()
            .flatten();
        if codex_watcher.is_some() {
            codex.enable();
        }
        let claude = ClaudeRuntimeSettingsCache::default();
        let cache = claude.clone();
        let claude_watcher = claude_settings_path().and_then(|path| {
            ClaudeConfigWatcher::start(path, move |event| match event {
                ClaudeConfigWatchEvent::Changed => cache.invalidate(),
                ClaudeConfigWatchEvent::Failed => cache.disable(),
            })
            .ok()
            .flatten()
        });
        if claude_watcher.is_some() {
            claude.enable();
        }
        Ok(Self {
            workspaces: WorkspaceService::new(workspaces.clone(), root.clone()),
            tasks: TaskService::new(
                tasks.clone(),
                workspaces.clone(),
                skills.clone(),
                snapshots,
                root.clone(),
            ),
            execution,
            skills: SkillLibraryService::new(skills, root.clone()),
            benchmarks: BenchmarkService::new(BenchmarkRepository::new(db), root.clone(), verifier),
            runs,
            workspace_cleanup: WorkspaceCleanupService::new(
                workspaces,
                tasks,
                task_cleanup.clone(),
                root,
            ),
            task_cleanup,
            runtime: AgentRuntime {
                codex: SystemCodexAdapter::new(codex),
                claude: SystemClaudeAdapter::new(claude),
            },
            _profile: profile,
            _codex_watcher: codex_watcher,
            _claude_watcher: claude_watcher,
        })
    }
}

#[test]
fn reopening_reconciles_abandoned_work() {
    crate::RUNTIME.block_on(async {
        use crate::models::domain::{agent_kind::AgentKind, task::TaskStatus};
        use crate::services::task::{CreateTaskAgentInput, CreateTaskInput};
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().to_owned();
        let app = Services::open(root.clone(), None).await.unwrap();
        let record = app
            .tasks
            .create(CreateTaskInput {
                workspace_id: None,
                title: "Test".into(),
                prompt: "Test".into(),
                agents: vec![CreateTaskAgentInput {
                    agent_kind: AgentKind::Codex,
                    model: None,
                    mode: None,
                }],
                permissions: crate::models::domain::task::TaskPermissions::parse(
                    "read_only",
                    "deny",
                )
                .unwrap(),
                skill_ids: vec![],
            })
            .await
            .unwrap();
        let db = connect_sqlite_path(&root.join("theoria.sqlite3"))
            .await
            .unwrap();
        TaskRepository::new(db.clone())
            .mark_running(&record.task.id, 1000)
            .await
            .unwrap();
        db.close().await.unwrap();
        drop(app);
        let reopened = Services::open(root, None).await.unwrap();
        let detail = reopened.tasks.get(&record.task.id).await.unwrap();
        assert_ne!(detail.agents[0].status, TaskStatus::Running);
        reopened
            .task_cleanup
            .delete_task(&record.task.id)
            .await
            .unwrap();
        assert_ne!(detail.task.status, TaskStatus::Running);
    });
}
