use super::{
    SkillLibraryService, close_staging, copy_skill_directory, folder_name_from_display_name,
    parse_skill_metadata,
};
use crate::errors::AppError;
use crate::libs::process::{CommandFailure, run_owned_command};
use crate::models::domain::skill::{Skill, SkillSourceType};
use crate::now_ms;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

const CLONE_TIMEOUT: Duration = Duration::from_secs(120);

struct Candidate {
    /// Checkout directory containing a manifest.
    source: PathBuf,
    /// Portable name of this copy in task snapshots.
    folder: String,
    /// Library label supplied by the manifest.
    name: String,
    /// User-facing description supplied by the manifest.
    description: String,
}

impl SkillLibraryService {
    /// A single active checkout gives the desktop one unambiguous cancellation target.
    pub(super) fn begin_git(&self) -> Result<Arc<AtomicBool>, AppError> {
        let mut current = self
            .git_operation
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if current.upgrade().is_some() {
            return Err(AppError::SkillGitBusy);
        }
        let cancelled = Arc::new(AtomicBool::new(false));
        *current = Arc::downgrade(&cancelled);
        Ok(cancelled)
    }

    /// Stops the active clone without cancelling future imports.
    pub(crate) fn cancel_git(&self) {
        if let Some(cancelled) = self
            .git_operation
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .upgrade()
        {
            cancelled.store(true, Ordering::Release);
        }
    }

    /// Import the root Skill or each manifest in the repository's skills directory.
    pub(crate) async fn import_git_repository(
        &self,
        git_url: String,
    ) -> Result<Vec<Skill>, AppError> {
        let git_url = git_url.trim();
        if git_url.is_empty() || git_url.len() > 2048 {
            return Err(AppError::InvalidSkill);
        }
        let cancelled = self.begin_git()?;
        let temp = self.staging_directory().await?;
        let result = async {
            let candidates = checkout(git_url, temp.path(), &cancelled).await?;
            let mut imported = Vec::with_capacity(candidates.len());
            for candidate in candidates {
                imported.push(
                    self.store_directory(
                        candidate.source,
                        candidate.folder,
                        candidate.name,
                        candidate.description,
                        SkillSourceType::Git,
                        Some(PathBuf::from(git_url)),
                    )
                    .await?,
                );
            }
            Ok(imported)
        }
        .await;
        close_staging(temp).await;
        result
    }

    /// Refresh one managed checkout and restore its previous files on publication failure.
    pub(crate) async fn update_git_skill(&self, skill_id: &str) -> Result<Skill, AppError> {
        let cancelled = self.begin_git()?;
        let skill = self
            .repository
            .find(skill_id)
            .await
            .map_err(|error| AppError::SkillDatabaseFailed.with_source(error))?
            .filter(|skill| skill.source_type == SkillSourceType::Git)
            .ok_or(AppError::InvalidSkill)?;
        let url = skill
            .source_path
            .as_ref()
            .and_then(|path| path.to_str())
            .ok_or(AppError::InvalidSkill)?;
        let temp = self.staging_directory().await?;
        let result = async {
            let candidate = checkout(url, temp.path(), &cancelled)
                .await?
                .into_iter()
                .find(|item| item.folder.eq_ignore_ascii_case(&skill.folder_name))
                .ok_or(AppError::InvalidSkill)?;
            let replacement = temp.path().join("replacement");
            let target = replacement.clone();
            tokio::task::spawn_blocking(move || copy_skill_directory(&candidate.source, &target))
                .await
                .map_err(|error| AppError::WorkerFailed.with_source(error))??;
            if cancelled.load(Ordering::Acquire) {
                return Err(AppError::SkillGitCancelled);
            }
            let updated_at = now_ms()?;
            let managed = self.app_data_directory.join(skill.storage_relative_path);
            // Keep the previous copy outside staging until the metadata commit succeeds.
            let backup = managed.with_extension("backup");
            tokio::fs::rename(&managed, &backup)
                .await
                .map_err(|error| AppError::SkillFilesystemFailed.with_source(error))?;
            if let Err(error) = tokio::fs::rename(&replacement, &managed).await {
                tokio::fs::rename(&backup, &managed)
                    .await
                    .map_err(|error| AppError::SkillFilesystemFailed.with_source(error))?;
                return Err(AppError::SkillFilesystemFailed.with_source(error));
            }
            let saved = self
                .repository
                .update_from_git(
                    skill_id,
                    candidate.folder,
                    candidate.name,
                    candidate.description,
                    updated_at,
                )
                .await;
            match saved {
                Ok(updated) => {
                    if tokio::fs::remove_dir_all(backup).await.is_err() {
                        eprintln!("Could not retire the previous Git skill snapshot");
                    }
                    Ok(updated)
                }
                Err(error) => {
                    tokio::fs::rename(&managed, replacement)
                        .await
                        .map_err(|error| AppError::SkillFilesystemFailed.with_source(error))?;
                    tokio::fs::rename(backup, managed)
                        .await
                        .map_err(|error| AppError::SkillFilesystemFailed.with_source(error))?;
                    Err(AppError::SkillDatabaseFailed.with_source(error))
                }
            }
        }
        .await;
        close_staging(temp).await;
        result
    }
}

/// Keep network prompts and repository locations out of the parent terminal.
async fn checkout(
    url: &str,
    staging: &Path,
    cancelled: &Arc<AtomicBool>,
) -> Result<Vec<Candidate>, AppError> {
    let path = staging.join("checkout");
    let mut command = Command::new("git");
    command
        .args(["clone", "--depth", "1", "--", url])
        .arg(&path)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdout(Stdio::null());
    let signal = cancelled.clone();
    tokio::task::spawn_blocking(move || run_owned_command(&mut command, CLONE_TIMEOUT, &signal))
        .await
        .map_err(|error| AppError::WorkerFailed.with_source(error))?
        .map_err(|error| match error {
            CommandFailure::Cancelled => AppError::SkillGitCancelled,
            CommandFailure::TimedOut => AppError::SkillGitTimedOut,
            CommandFailure::Io(error) => AppError::SkillFilesystemFailed.with_source(error),
            CommandFailure::Failed => AppError::InvalidSkill,
        })?;
    let name = url
        .trim_end_matches('/')
        .rsplit(['/', ':'])
        .next()
        .ok_or(AppError::InvalidSkill)?
        .trim_end_matches(".git");
    let candidates = collect_git_skill_candidates(&path, name).await?;
    if cancelled.load(Ordering::Acquire) {
        return Err(AppError::SkillGitCancelled);
    }
    Ok(candidates)
}

/// Finds the root Skill first, otherwise the independently installable Skills under `skills/`.
async fn collect_git_skill_candidates(
    repository_path: &Path,
    repository_name: &str,
) -> Result<Vec<Candidate>, AppError> {
    let root_manifest_path = repository_path.join("SKILL.md");
    if tokio::fs::symlink_metadata(&root_manifest_path)
        .await
        .is_ok_and(|metadata| metadata.is_file())
    {
        let manifest = tokio::fs::read_to_string(root_manifest_path)
            .await
            .map_err(|error| AppError::InvalidSkill.with_source(error))?;
        let (display_name, description) = parse_skill_metadata(&manifest)?;
        let folder_name =
            folder_name_from_display_name(repository_name).ok_or(AppError::InvalidSkill)?;
        return Ok(vec![Candidate {
            source: repository_path.to_path_buf(),
            folder: folder_name,
            name: display_name,
            description,
        }]);
    }

    let collection = repository_path.join("skills");
    if !tokio::fs::symlink_metadata(&collection)
        .await
        .map_err(|error| AppError::InvalidSkill.with_source(error))?
        .is_dir()
    {
        return Err(AppError::InvalidSkill);
    }
    let mut directories = tokio::fs::read_dir(collection)
        .await
        .map_err(|error| AppError::InvalidSkill.with_source(error))?;
    let mut candidates = Vec::new();
    while let Some(entry) = directories
        .next_entry()
        .await
        .map_err(|error| AppError::SkillFilesystemFailed.with_source(error))?
    {
        if !entry
            .file_type()
            .await
            .map_err(|error| AppError::SkillFilesystemFailed.with_source(error))?
            .is_dir()
        {
            continue;
        }
        let manifest_path = entry.path().join("SKILL.md");
        if !tokio::fs::symlink_metadata(&manifest_path)
            .await
            .is_ok_and(|metadata| metadata.is_file())
        {
            continue;
        }
        let manifest = tokio::fs::read_to_string(manifest_path)
            .await
            .map_err(|error| AppError::InvalidSkill.with_source(error))?;
        let (display_name, description) = parse_skill_metadata(&manifest)?;
        let folder_name =
            folder_name_from_display_name(&display_name).ok_or(AppError::InvalidSkill)?;
        candidates.push(Candidate {
            source: entry.path(),
            folder: folder_name,
            name: display_name,
            description,
        });
    }
    candidates.sort_by(|left, right| left.folder.cmp(&right.folder));
    if candidates.is_empty() {
        return Err(AppError::InvalidSkill);
    }
    Ok(candidates)
}

#[cfg(all(test, unix))]
mod tests {
    #[test]
    fn rejects_linked_collections_before_traversal() {
        let root = tempfile::tempdir().unwrap();
        let outside = root.path().join("outside");
        let checkout = root.path().join("checkout");
        std::fs::create_dir(&checkout).unwrap();
        std::fs::create_dir_all(outside.join("example")).unwrap();
        std::fs::write(
            outside.join("example/SKILL.md"),
            "---\nname: Example\ndescription: Fixture\n---\n",
        )
        .unwrap();
        std::os::unix::fs::symlink(outside, checkout.join("skills")).unwrap();
        let result =
            crate::RUNTIME.block_on(super::collect_git_skill_candidates(&checkout, "repo"));
        assert!(matches!(result, Err(super::AppError::InvalidSkill)));
    }
}
