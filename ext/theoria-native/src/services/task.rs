use crate::errors::AppError;
use crate::models::domain::agent_kind::AgentKind;
use crate::models::domain::task::{Task, TaskAgent, TaskDetail, TaskPermissions, TaskStatus};
use crate::now_ms;
use crate::repositories::skill::SkillRepository;
use crate::repositories::task::TaskRepository;
use crate::repositories::workspace::WorkspaceRepository;
use crate::services::snapshot::{SnapshotAgentInput, SnapshotService, SnapshotSkillInput};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static TASK_ID_SEQUENCE: AtomicU64 = AtomicU64::new(1);

/// Frozen Agent choice accepted when a Task is first created.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CreateTaskAgentInput {
    /// Local Agent product.
    pub(crate) agent_kind: AgentKind,
    /// Optional explicit model choice.
    pub(crate) model: Option<String>,
    /// Optional mode or reasoning choice.
    pub(crate) mode: Option<String>,
}

/// Complete Composer configuration accepted exactly once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CreateTaskInput {
    /// Optional owning Workspace.
    pub(crate) workspace_id: Option<String>,
    /// User-visible Task title.
    pub(crate) title: String,
    /// Initial natural-language request.
    pub(crate) prompt: String,
    /// One through six ordered Agent choices.
    pub(crate) agents: Vec<CreateTaskAgentInput>,
    /// File and command policies validated by the caller.
    pub(crate) permissions: TaskPermissions,
    /// Managed Skill choices allowed only for a normal Task.
    pub(crate) skill_ids: Vec<String>,
}

/// Sources used to freeze a Task workspace and its selected Skills.
struct TaskSources {
    /// Optional external Workspace copied into the Baseline.
    workspace_source: Option<PathBuf>,
    /// Managed Skills included in the snapshot.
    library_skills: Vec<crate::models::domain::skill::Skill>,
    /// Persisted provenance shared by the selected Skills.
    skill_origin: &'static str,
}

/// Restores immutable Task conditions and scoped Task lists from local storage.
#[derive(Clone)]
pub(crate) struct TaskService {
    /// Persisted Task aggregate boundary.
    repository: TaskRepository,
    /// Workspace source metadata boundary.
    workspace_repository: WorkspaceRepository,
    /// Managed Skill and Workspace mount metadata boundary.
    skill_repository: SkillRepository,
    /// Filesystem isolation boundary.
    snapshot_service: SnapshotService,
    /// Root used to locate managed Skill sources.
    app_data_directory: PathBuf,
}

impl TaskService {
    /// Creates a Task service over the shared repository.
    pub(crate) fn new(
        repository: TaskRepository,
        workspace_repository: WorkspaceRepository,
        skill_repository: SkillRepository,
        snapshot_service: SnapshotService,
        app_data_directory: PathBuf,
    ) -> Self {
        Self {
            repository,
            workspace_repository,
            skill_repository,
            snapshot_service,
            app_data_directory,
        }
    }

    /// Validates and freezes a Composer into one Baseline and isolated Executions.
    pub(crate) async fn create(&self, input: CreateTaskInput) -> Result<TaskDetail, AppError> {
        let title = validate_text(input.title, 120)?;
        let prompt = validate_text(input.prompt, 16_000)?;
        if input.agents.is_empty() || input.agents.len() > 6 {
            return Err(AppError::InvalidTask);
        }
        let mut choices = input.agents;
        for choice in &mut choices {
            choice.model = validate_optional_text(choice.model.take(), 200)?;
            choice.mode = validate_optional_text(choice.mode.take(), 200)?;
        }
        let sources = self
            .task_sources(input.workspace_id.as_deref(), &input.skill_ids)
            .await?;
        let created_at_ms = now_ms()?;
        let sequence = TASK_ID_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let task_id = format!("task-{created_at_ms}-{sequence}");
        let snapshot_agents = choices
            .iter()
            .enumerate()
            .map(|(slot, agent)| SnapshotAgentInput {
                id: format!("task-agent-{created_at_ms}-{sequence}-{slot}"),
                agent_kind: agent.agent_kind,
            })
            .collect::<Vec<_>>();
        let snapshot_skills = sources
            .library_skills
            .into_iter()
            .map(|skill| SnapshotSkillInput {
                folder_name: skill.folder_name,
                source_path: self.app_data_directory.join(skill.storage_relative_path),
                origin: sources.skill_origin.to_string(),
                library_skill_id: skill.id,
            })
            .collect();
        let prepared = self
            .snapshot_service
            .prepare(
                &task_id,
                sources.workspace_source.as_deref(),
                snapshot_skills,
                &snapshot_agents,
            )
            .await?;
        // SnapshotService creates one workspace per choice in the original slot order.
        let agents = choices
            .into_iter()
            .zip(prepared.executions)
            .enumerate()
            .map(|(slot, (choice, execution))| TaskAgent {
                id: execution.task_agent_id,
                task_id: task_id.clone(),
                slot_index: slot as i64,
                agent_kind: choice.agent_kind,
                model_snapshot: choice.model,
                mode_snapshot: choice.mode,
                session_id: None,
                execution_relative_path: execution.relative_path,
                status: TaskStatus::Preparing,
                created_at_ms,
                updated_at_ms: created_at_ms,
            })
            .collect();
        let detail = TaskDetail {
            prompt,
            baseline_relative_path: prepared.baseline_relative_path,
            task: Task {
                kind: crate::models::domain::task::TaskKind::Work,
                id: task_id.clone(),
                workspace_id: input.workspace_id,
                title,
                status: TaskStatus::Preparing,
                configuration_locked_at_ms: Some(created_at_ms),
                pinned_at_ms: None,
                created_at_ms,
                updated_at_ms: created_at_ms,
            },
            agents,
            permissions: input.permissions,
            skills: prepared.skills,
            results: Vec::new(),
            turns: Vec::new(),
        };
        match self.repository.create(detail).await {
            Ok(detail) => Ok(detail),
            Err(error) => {
                self.snapshot_service.remove_task_files(&task_id).await?;
                Err(AppError::TaskDatabaseFailed.with_source(error))
            }
        }
    }

    /// Lists global Recent or one Workspace's Tasks as distinct scopes.
    pub(crate) async fn list(&self, workspace_id: Option<&str>) -> Result<Vec<Task>, AppError> {
        self.repository
            .list(workspace_id)
            .await
            .map_err(|error| AppError::TaskDatabaseFailed.with_source(error))
    }

    /// Restores one Task including all locked conditions and collected results.
    pub(crate) async fn get(&self, task_id: &str) -> Result<TaskDetail, AppError> {
        self.repository
            .get(task_id)
            .await
            .map_err(|error| AppError::TaskDatabaseFailed.with_source(error))?
            .ok_or(AppError::TaskNotFound)
    }

    /// Validates and persists a user-visible Task title.
    pub(crate) async fn rename(&self, task_id: &str, title: String) -> Result<Task, AppError> {
        let title = validate_text(title, 120)?;
        self.repository
            .rename(task_id, &title, now_ms()?)
            .await
            .map_err(|error| AppError::TaskDatabaseFailed.with_source(error))?
            .ok_or(AppError::TaskNotFound)
    }

    /// Pins or unpins a global Recent Task using a persisted ordering timestamp.
    pub(crate) async fn set_pin(&self, task_id: &str, is_pinned: bool) -> Result<Task, AppError> {
        let pinned_at_ms = if is_pinned { Some(now_ms()?) } else { None };
        self.repository
            .set_pin(task_id, pinned_at_ms)
            .await
            .map_err(|error| AppError::TaskDatabaseFailed.with_source(error))?
            .ok_or(AppError::TaskNotFound)
    }

    /// Selects an immutable Workspace source and its mounted Skills, or normal Task Skills.
    async fn task_sources(
        &self,
        workspace_id: Option<&str>,
        selected_skill_ids: &[String],
    ) -> Result<TaskSources, AppError> {
        match workspace_id {
            Some(workspace_id) => {
                if !selected_skill_ids.is_empty() {
                    return Err(AppError::InvalidTask);
                }
                let workspace = self
                    .workspace_repository
                    .find(workspace_id)
                    .await
                    .map_err(|error| AppError::TaskDatabaseFailed.with_source(error))?
                    .ok_or(AppError::InvalidWorkspace)?;
                let skills = self
                    .skill_repository
                    .list_for_workspace(workspace_id)
                    .await
                    .map_err(|error| AppError::TaskDatabaseFailed.with_source(error))?;
                Ok(TaskSources {
                    workspace_source: Some(workspace.source_path),
                    library_skills: skills,
                    skill_origin: "workspace_mount",
                })
            }
            None => {
                let selected = selected_skill_ids.iter().collect::<HashSet<_>>();
                if selected.len() != selected_skill_ids.len() {
                    return Err(AppError::InvalidTask);
                }
                let skills = self
                    .skill_repository
                    .list()
                    .await
                    .map_err(|error| AppError::TaskDatabaseFailed.with_source(error))?
                    .into_iter()
                    .filter(|skill| selected.contains(&skill.id))
                    .collect::<Vec<_>>();
                if skills.len() != selected.len() {
                    return Err(AppError::InvalidSkill);
                }
                Ok(TaskSources {
                    workspace_source: None,
                    library_skills: skills,
                    skill_origin: "task_selection",
                })
            }
        }
    }
}

/// Trims one required Task field while enforcing its persisted bound.
fn validate_text(value: String, maximum: usize) -> Result<String, AppError> {
    let value = value.trim();
    if value.is_empty() || value.len() > maximum {
        return Err(AppError::InvalidTask);
    }
    Ok(value.to_string())
}

/// Trims one optional Agent snapshot and rejects oversized explicit values.
fn validate_optional_text(
    value: Option<String>,
    maximum: usize,
) -> Result<Option<String>, AppError> {
    value.map(|value| validate_text(value, maximum)).transpose()
}

#[cfg(test)]
mod tests {
    use super::{CreateTaskAgentInput, CreateTaskInput, TaskService};
    use crate::db::connection::connect_sqlite;
    use crate::db::migration::Migrator;
    use crate::models::domain::agent_kind::AgentKind;
    use crate::models::domain::skill::{NewSkill, SkillSourceType};
    use crate::models::domain::task::{
        CommandExecution, FileAccess, TaskDetail, TaskPermissions, TaskStatus,
    };
    use crate::models::domain::workspace::{NewWorkspace, WorkspaceSourceKind};
    use crate::repositories::skill::SkillRepository;
    use crate::repositories::task::TaskRepository;
    use crate::repositories::workspace::WorkspaceRepository;
    use crate::services::snapshot::SnapshotService;
    use sea_orm_migration::MigratorTrait;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static RESOURCE_SEQUENCE: AtomicU64 = AtomicU64::new(1);

    #[test]
    fn rejects_invalid_agent_choices_before_creating_a_snapshot() {
        crate::RUNTIME.block_on(async {
            let root = tempfile::tempdir().unwrap();
            let data = root.path().to_path_buf();
            let db = connect_sqlite("sqlite::memory:").await.unwrap();
            Migrator::up(&db, None).await.unwrap();
            let service = TaskService::new(
                TaskRepository::new(db.clone()),
                WorkspaceRepository::new(db.clone()),
                SkillRepository::new(db.clone()),
                SnapshotService::new(data.clone()),
                data.clone(),
            );
            for (model, mode) in [(Some("x".repeat(201)), None), (None, Some(" ".into()))] {
                let input = CreateTaskInput {
                    workspace_id: None,
                    title: "Test".into(),
                    prompt: "Test".into(),
                    agents: vec![CreateTaskAgentInput {
                        agent_kind: AgentKind::Codex,
                        model,
                        mode,
                    }],
                    permissions: TaskPermissions {
                        file_access: FileAccess::ReadOnly,
                        command_execution: CommandExecution::Deny,
                    },
                    skill_ids: Vec::new(),
                };
                assert_eq!(
                    service.create(input).await,
                    Err(crate::errors::AppError::InvalidTask)
                );
                assert!(!data.join("task-runs").exists());
            }
            assert!(service.list(None).await.unwrap().is_empty());
            db.close().await.unwrap();
        });
    }

    #[test]
    fn creates_locked_tasks_from_fresh_workspace_snapshots() {
        crate::RUNTIME.block_on(async {
            let sequence = RESOURCE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!(
                "theoria-task-service-test-{}-{sequence}",
                std::process::id()
            ));
            let source = root.join("workspace");
            let app_data = root.join("app-data");
            let managed_skill = app_data.join("skills/skill-1");
            std::fs::create_dir_all(&source).expect("Workspace fixture should be created");
            std::fs::create_dir_all(&managed_skill).expect("Skill fixture should be created");
            std::fs::write(source.join("input.txt"), "task-a")
                .expect("Workspace input should be written");
            std::fs::write(
                managed_skill.join("SKILL.md"),
                "name: Map\ndescription: Maps files\n",
            )
            .expect("Skill manifest should be written");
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
                    id: "workspace-1".to_string(),
                    name: "Docs".to_string(),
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
                .mount("workspace-1", &skill, 100)
                .await
                .expect("Skill should mount");
            let snapshot_service = SnapshotService::new(app_data.clone());
            let service = TaskService::new(
                TaskRepository::new(database.clone()),
                workspace_repository,
                skill_repository,
                snapshot_service.clone(),
                app_data.clone(),
            );
            let input = || CreateTaskInput {
                workspace_id: Some("workspace-1".to_string()),
                title: "Compare agents".to_string(),
                prompt: "Read the input".to_string(),
                agents: vec![
                    CreateTaskAgentInput {
                        agent_kind: AgentKind::Codex,
                        model: Some("codex-model".to_string()),
                        mode: None,
                    },
                    CreateTaskAgentInput {
                        agent_kind: AgentKind::Claude,
                        model: Some("claude-model".to_string()),
                        mode: Some("high".to_string()),
                    },
                ],
                permissions: TaskPermissions {
                    file_access: FileAccess::AllowEdits,
                    command_execution: CommandExecution::Ask,
                },
                skill_ids: Vec::new(),
            };

            let task_a = service
                .create(input())
                .await
                .expect("Task A should prepare");
            let task_a_baseline = app_data.join(&task_a.baseline_relative_path);
            let first_execution = app_data.join(&task_a.agents[0].execution_relative_path);
            let second_execution = app_data.join(&task_a.agents[1].execution_relative_path);
            std::fs::write(first_execution.join("input.txt"), "agent-a")
                .expect("Execution should be writable");
            std::fs::write(source.join("input.txt"), "task-b")
                .expect("Workspace should remain user-editable");
            let task_b = service
                .create(input())
                .await
                .expect("Task B should prepare");
            let task_b_baseline = app_data.join(&task_b.baseline_relative_path);

            assert_eq!(task_a.task.status, TaskStatus::Preparing);
            assert!(task_a.task.configuration_locked_at_ms.is_some());
            assert_ne!(first_execution, second_execution);
            assert_eq!(
                std::fs::read_to_string(second_execution.join("input.txt")).unwrap(),
                "task-a"
            );
            assert_eq!(
                std::fs::read_to_string(task_a_baseline.join("input.txt")).unwrap(),
                "task-a"
            );
            assert_eq!(
                std::fs::read_to_string(task_b_baseline.join("input.txt")).unwrap(),
                "task-b"
            );
            assert_eq!(
                std::fs::read_to_string(source.join("input.txt")).unwrap(),
                "task-b"
            );
            assert!(
                task_a_baseline
                    .join(".agents/skills/map/SKILL.md")
                    .is_file()
            );
            assert_eq!(service.get(&task_a.task.id).await.unwrap(), task_a);

            snapshot_service
                .remove_task_files(&task_a.task.id)
                .await
                .expect("Task A files should clean up");
            snapshot_service
                .remove_task_files(&task_b.task.id)
                .await
                .expect("Task B files should clean up");
            database.close().await.expect("database should close");
            std::fs::remove_dir_all(root).expect("fixture should be removable");
        });
    }

    #[test]
    fn freezes_normal_task_skills_against_later_library_changes() {
        crate::RUNTIME.block_on(async {
            let sequence = RESOURCE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!(
                "theoria-normal-task-skill-lock-test-{}-{sequence}",
                std::process::id()
            ));
            let app_data = root.join("app-data");
            let managed_skill = app_data.join("skills/skill-normal");
            std::fs::create_dir_all(&managed_skill).expect("Skill fixture should be created");
            std::fs::write(
                managed_skill.join("SKILL.md"),
                "name: Frozen\ndescription: version one\n",
            )
            .expect("Skill manifest should be written");
            let database_path = root.join("theoria.sqlite3");
            let database =
                connect_sqlite(&format!("sqlite://{}?mode=rwc", database_path.display()))
                    .await
                    .expect("database should connect");
            Migrator::up(&database, None)
                .await
                .expect("migration should run");
            let skill_repository = SkillRepository::new(database.clone());
            skill_repository
                .create(NewSkill {
                    id: "skill-normal".to_string(),
                    folder_name: "frozen".to_string(),
                    display_name: "Frozen".to_string(),
                    description: "version one".to_string(),
                    source_type: SkillSourceType::LocalFolder,
                    storage_relative_path: PathBuf::from("skills/skill-normal"),
                    source_path: None,
                    created_at_ms: 100,
                })
                .await
                .expect("Skill should save");
            let snapshot_service = SnapshotService::new(app_data.clone());
            let service = TaskService::new(
                TaskRepository::new(database.clone()),
                WorkspaceRepository::new(database.clone()),
                skill_repository,
                snapshot_service.clone(),
                app_data.clone(),
            );
            let input = || CreateTaskInput {
                workspace_id: None,
                title: "Freeze Skill".to_string(),
                prompt: "Use the selected Skill".to_string(),
                agents: vec![CreateTaskAgentInput {
                    agent_kind: AgentKind::Codex,
                    model: Some("codex-model".to_string()),
                    mode: None,
                }],
                permissions: TaskPermissions {
                    file_access: FileAccess::AllowEdits,
                    command_execution: CommandExecution::Ask,
                },
                skill_ids: vec!["skill-normal".to_string()],
            };

            let task_a = service
                .create(input())
                .await
                .expect("Task A should prepare");
            std::fs::write(
                managed_skill.join("SKILL.md"),
                "name: Frozen\ndescription: version two\n",
            )
            .expect("Library Skill should remain independently editable");
            let task_b = service
                .create(input())
                .await
                .expect("Task B should prepare");
            let manifest = |task: &TaskDetail| {
                std::fs::read_to_string(
                    app_data
                        .join(&task.baseline_relative_path)
                        .join(".agents/skills/frozen/SKILL.md"),
                )
                .expect("frozen manifest should exist")
            };

            assert!(manifest(&task_a).contains("version one"));
            assert!(manifest(&task_b).contains("version two"));
            assert_eq!(task_a.skills[0].origin, "task_selection");

            snapshot_service
                .remove_task_files(&task_a.task.id)
                .await
                .expect("Task A files should clean up");
            snapshot_service
                .remove_task_files(&task_b.task.id)
                .await
                .expect("Task B files should clean up");
            database.close().await.expect("database should close");
            std::fs::remove_dir_all(root).expect("fixture should be removable");
        });
    }
}
