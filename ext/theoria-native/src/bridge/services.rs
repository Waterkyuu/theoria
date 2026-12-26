use crate::adapters::benchmark_verifier::SystemBenchmarkVerifier;
use crate::adapters::claude::ClaudeRuntimeSettingsCache;
use crate::adapters::codex::CodexRuntimeDefaultsCache;
use crate::adapters::{
    claude::SystemClaudeAdapter, codex::SystemCodexAdapter, opencode::SystemOpenCodeAdapter,
    workbuddy::SystemWorkBuddyAdapter,
};
use crate::db::{connection::connect_sqlite_path, migration::Migrator};
use crate::domain::{agent_kind::AgentKind, agent_status::AgentInitStatus};
use crate::error::AppError;
use crate::platform::{
    claude_config::{claude_settings_path, ClaudeConfigWatchEvent, ClaudeConfigWatcher},
    codex_config::{codex_config_paths, CodexConfigWatchEvent, CodexConfigWatcher},
};
use crate::repositories::{
    benchmark::BenchmarkRepository, benchmark_task::BenchmarkTaskRepository,
    skill::SkillRepository, task::TaskRepository, workspace::WorkspaceRepository,
};
use crate::services::agent::check_agent_init_status;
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

pub(super) struct Services {
    /// Keep subscriptions alive for as long as their caches are used.
    _codex_watcher: Option<CodexConfigWatcher>,
    /// Invalidates Claude settings on atomic file replacement.
    _claude_watcher: Option<ClaudeConfigWatcher>,
    /// Workspace registrations and managed directories.
    pub(super) workspaces: WorkspaceService,
    /// Frozen task inputs and history.
    pub(super) tasks: TaskService,
    /// Shared cancellation tokens and isolated agent sessions.
    pub(super) execution: TaskExecutionService,
    /// Managed skills and workspace mounts.
    pub(super) skills: SkillLibraryService,
    /// Benchmark versions and drafts.
    pub(super) benchmarks: BenchmarkService,
    /// Execution slots shared across benchmark runs.
    pub(super) runs: BenchmarkTaskService,
    /// Stops work before removing task data.
    pub(super) task_cleanup: TaskCleanupService,
    /// Coordinates removal of all tasks in a workspace.
    pub(super) workspace_cleanup: WorkspaceCleanupService,
    /// Local Codex runtime configuration.
    pub(super) codex: CodexRuntimeDefaultsCache,
    /// Local Claude runtime configuration.
    pub(super) claude: ClaudeRuntimeSettingsCache,
    /// A headless profile lives until its last service job completes.
    _profile: Option<tempfile::TempDir>,
}

impl Services {
    pub(super) async fn open(
        root: PathBuf,
        profile: Option<tempfile::TempDir>,
    ) -> Result<Self, AppError> {
        tokio::fs::create_dir_all(&root)
            .await
            .map_err(|_| AppError::WorkspaceFilesystemFailed)?;
        let db = connect_sqlite_path(&root.join("theoria.sqlite3"))
            .await
            .map_err(|_| AppError::WorkspaceDatabaseFailed)?;
        Migrator::up(&db, None)
            .await
            .map_err(|_| AppError::WorkspaceDatabaseFailed)?;
        let verifier = Arc::new(SystemBenchmarkVerifier::default());
        let runs = BenchmarkTaskService::new(
            BenchmarkRepository::new(db.clone()),
            BenchmarkTaskRepository::new(db.clone()),
            root.clone(),
            verifier.clone(),
        );
        runs.recover_interrupted().await?;
        let tasks = TaskRepository::new(db.clone());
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
            codex,
            claude,
            _profile: profile,
            _codex_watcher: codex_watcher,
            _claude_watcher: claude_watcher,
        })
    }
}

pub(super) async fn inspect_agent(
    s: Arc<Services>,
    kind: AgentKind,
) -> Result<AgentInitStatus, AppError> {
    tokio::task::spawn_blocking(move || match kind {
        AgentKind::Codex => check_agent_init_status(&SystemCodexAdapter::new(s.codex.clone())),
        AgentKind::Claude => check_agent_init_status(&SystemClaudeAdapter::new(s.claude.clone())),
        AgentKind::OpenCode => check_agent_init_status(&SystemOpenCodeAdapter),
        AgentKind::WorkBuddy => check_agent_init_status(&SystemWorkBuddyAdapter),
    })
    .await
    .map_err(|_| AppError::WorkerFailed)?
}
