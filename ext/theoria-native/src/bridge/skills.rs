//! Skill documents, imports and workspace associations.
use crate::{domain::skill::EditorSkillFiles, error::AppError};
use nsh_core::{prelude::*, JsonValue};
use serde_json::json;

#[derive(Clone, JsObject)]
pub struct LibrarySkill {
    /// Stable key for edits and mount operations.
    pub id: String,
    /// Name from the manifest.
    pub name: String,
    /// Directory name used in project snapshots.
    pub folder: String,
    /// Searchable summary.
    pub description: String,
    /// Stable origin code.
    pub source: String,
    /// Workspace IDs where the skill is mounted.
    pub mounts: Vec<String>,
}

/// Managed skills and their editable text files.
#[module]
pub struct Skills;

#[module]
impl Skills {
    /// List managed skills with the workspaces using them.
    pub async fn list() -> Result<Vec<LibrarySkill>, String> {
        super::desktop::run(|s| async move {
            let mut rows = s
                .skills
                .list()
                .await?
                .into_iter()
                .map(|skill| LibrarySkill {
                    id: skill.id,
                    name: skill.display_name,
                    folder: skill.folder_name,
                    description: skill.description,
                    source: skill.source_type.as_str().to_owned(),
                    mounts: Vec::new(),
                })
                .collect::<Vec<_>>();
            let mut by_id = rows
                .iter_mut()
                .map(|row| (row.id.as_str(), &mut row.mounts))
                .collect::<std::collections::HashMap<_, _>>();
            for space in s.workspaces.list().await? {
                for skill in s.skills.list_for_workspace(&space.id).await? {
                    if let Some(mounts) = by_id.get_mut(skill.id.as_str()) {
                        mounts.push(space.id.clone());
                    }
                }
            }
            Ok(rows)
        })
        .await
    }

    /// Set the workspace association for a skill.
    pub async fn set_mount(workspace: String, id: String, mounted: bool) -> Result<(), String> {
        super::desktop::run(move |s| async move {
            if mounted {
                s.skills.mount_to_workspace(&workspace, &id).await.map(drop)
            } else {
                s.skills.unmount_from_workspace(&workspace, &id).await
            }
        })
        .await
    }

    /// Create a skill from a name, summary and Markdown instructions.
    pub async fn create(name: String, description: String, content: String) -> Result<(), String> {
        super::desktop::run(move |s| async move {
            s.skills
                .create_platform_skill(name, description, content)
                .await
                .map(drop)
        })
        .await
    }

    /// Load editable text and opaque file references.
    pub async fn read(id: String) -> Result<JsonValue, String> {
        super::desktop::run(
            move |s| async move { Ok(json!(s.skills.read_editor_skill(&id).await?)) },
        )
        .await
    }

    /// Save a complete editor snapshot, preserving retained files.
    pub async fn save(document: JsonValue, id: Option<String>) -> Result<(), String> {
        super::desktop::run(move |s| async move {
            let draft: EditorSkillFiles =
                serde_json::from_value(document).map_err(|_| AppError::InvalidSkill)?;
            match id {
                Some(id) => {
                    s.skills
                        .save_editor_skill(
                            draft.files,
                            draft.directories,
                            Some(&id),
                            draft.retained_files,
                        )
                        .await
                }
                None => {
                    s.skills
                        .create_editor_skill(draft.files, draft.directories)
                        .await
                }
            }
            .map(drop)
        })
        .await
    }

    /// Import the directory selected by the native picker.
    pub async fn import_folder(path: String) -> Result<(), String> {
        super::desktop::run(move |s| async move {
            s.skills.import_local_folder(path.into()).await.map(drop)
        })
        .await
    }

    /// Import supported skills from a Git repository.
    pub async fn import_git(url: String) -> Result<(), String> {
        super::desktop::run(
            move |s| async move { s.skills.import_git_repository(url).await.map(drop) },
        )
        .await
    }

    /// Refresh a managed Git checkout.
    pub async fn update_git(id: String) -> Result<(), String> {
        super::desktop::run(move |s| async move { s.skills.update_git_skill(&id).await.map(drop) })
            .await
    }

    /// Remove the selected entries and their mounts.
    pub async fn remove(ids: Vec<String>) -> Result<(), String> {
        super::desktop::run(move |s| async move {
            for id in ids {
                s.skills.remove(&id).await?;
            }
            Ok(())
        })
        .await
    }
}
