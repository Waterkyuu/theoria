//! Skill documents, imports and workspace associations.
use crate::dto::skills::{LibrarySkill, SkillDocument};
use nsh_core::prelude::*;

/// Managed skills and their editable text files.
#[module]
pub struct Skills;

#[module]
impl Skills {
    /// List managed skills with the workspaces using them.
    pub async fn list() -> Result<Vec<LibrarySkill>, JsError> {
        super::desktop::run(|s| async move {
            Ok(s.skills
                .list_with_mounts()
                .await?
                .into_iter()
                .map(|(skill, mounts)| LibrarySkill {
                    id: skill.id,
                    name: skill.display_name,
                    folder: skill.folder_name,
                    description: skill.description,
                    source: skill.source_type.as_str().to_owned(),
                    mounts,
                })
                .collect())
        })
        .await
    }

    /// Set the workspace association for a skill.
    pub async fn set_mount(workspace: String, id: String, mounted: bool) -> Result<(), JsError> {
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
    pub async fn create(name: String, description: String, content: String) -> Result<(), JsError> {
        super::desktop::run(move |s| async move {
            s.skills
                .create_platform_skill(name, description, content)
                .await
                .map(drop)
        })
        .await
    }

    /// Load editable text and opaque file references.
    pub async fn read(id: String) -> Result<SkillDocument, JsError> {
        super::desktop::run(move |s| async move {
            let doc = s.skills.read_editor_skill(&id).await?;
            Ok(SkillDocument {
                files: doc.files,
                directories: doc.directories,
                retained_files: doc.retained_files,
            })
        })
        .await
    }

    /// Save a complete editor snapshot, preserving retained files.
    pub async fn save(draft: SkillDocument, id: Option<String>) -> Result<(), JsError> {
        super::desktop::run(move |s| async move {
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
    pub async fn import_folder(path: String) -> Result<(), JsError> {
        super::desktop::run(move |s| async move {
            s.skills.import_local_folder(path.into()).await.map(drop)
        })
        .await
    }

    /// Import supported skills from a Git repository.
    pub async fn import_git(url: String) -> Result<(), JsError> {
        super::desktop::run(
            move |s| async move { s.skills.import_git_repository(url).await.map(drop) },
        )
        .await
    }

    /// Signal the active clone without waiting for a network timeout.
    pub async fn cancel_git() -> Result<(), JsError> {
        super::desktop::run(|s| async move {
            s.skills.cancel_git();
            Ok(())
        })
        .await
    }

    /// Refresh a managed Git checkout.
    pub async fn update_git(id: String) -> Result<(), JsError> {
        super::desktop::run(move |s| async move { s.skills.update_git_skill(&id).await.map(drop) })
            .await
    }

    /// Remove the selected entries and their mounts.
    pub async fn remove(ids: Vec<String>) -> Result<(), JsError> {
        super::desktop::run(move |s| async move {
            for id in ids {
                s.skills.remove(&id).await?;
            }
            Ok(())
        })
        .await
    }
}
