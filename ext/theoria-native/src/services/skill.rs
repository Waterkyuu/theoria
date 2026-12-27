mod git;

use crate::errors::AppError;
use crate::models::domain::skill::EditorSkillFiles;
use crate::models::domain::skill::{NewSkill, Skill, SkillSourceType};
use crate::now_ms;
use crate::repositories::skill::SkillRepository;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};

static SKILL_ID_SEQUENCE: AtomicU64 = AtomicU64::new(1);

/// Coordinates copied Skill Library storage and metadata persistence.
#[derive(Clone)]
pub(crate) struct SkillLibraryService {
    /// Persisted Skill metadata boundary.
    repository: SkillRepository,
    /// Root directory that owns copied Skill contents.
    app_data_directory: PathBuf,
    /// The active Git operation holds the strong token until its staging area closes.
    git_operation: Arc<Mutex<Weak<AtomicBool>>>,
}

impl SkillLibraryService {
    /// Creates a Skill Library rooted in application-owned storage.
    pub(crate) fn new(repository: SkillRepository, app_data_directory: PathBuf) -> Self {
        Self {
            repository,
            app_data_directory,
            git_operation: Default::default(),
        }
    }

    /// Copies one valid local Skill directory into managed storage.
    pub(crate) async fn import_local_folder(
        &self,
        source_path: PathBuf,
    ) -> Result<Skill, AppError> {
        let source_path = tokio::fs::canonicalize(source_path)
            .await
            .map_err(|error| AppError::InvalidSkill.with_source(error))?;
        if !tokio::fs::metadata(&source_path)
            .await
            .map_err(|error| AppError::InvalidSkill.with_source(error))?
            .is_dir()
        {
            return Err(AppError::InvalidSkill);
        }
        let folder_name = source_path
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| is_valid_folder_name(name))
            .ok_or(AppError::InvalidSkill)?
            .to_string();
        let manifest = tokio::fs::read_to_string(source_path.join("SKILL.md"))
            .await
            .map_err(|error| AppError::InvalidSkill.with_source(error))?;
        let (display_name, description) = parse_skill_metadata(&manifest)?;
        self.store_directory(
            source_path.clone(),
            folder_name,
            display_name,
            description,
            SkillSourceType::LocalFolder,
            Some(source_path),
        )
        .await
    }

    /// Creates a minimal Skill manifest directly in managed storage.
    pub(crate) async fn create_platform_skill(
        &self,
        display_name: String,
        description: String,
        content: String,
    ) -> Result<Skill, AppError> {
        let display_name = display_name.trim();
        let description = description.trim();
        let content = content.trim();
        if !is_valid_display_name(display_name) {
            return Err(AppError::InvalidSkill);
        }
        let folder_name =
            folder_name_from_display_name(display_name).ok_or(AppError::InvalidSkill)?;
        if display_name.len() > 120 || description.is_empty() || content.is_empty() {
            return Err(AppError::InvalidSkill);
        }
        let manifest = format!(
            "---\nname: {}\ndescription: {}\n---\n\n{}\n",
            serde_json::to_string(display_name)
                .map_err(|error| AppError::InvalidSkill.with_source(error))?,
            serde_json::to_string(description)
                .map_err(|error| AppError::InvalidSkill.with_source(error))?,
            content
        );
        let staging = self.staging_directory().await?;
        let result = async {
            tokio::fs::write(staging.path().join("SKILL.md"), manifest)
                .await
                .map_err(|error| AppError::SkillFilesystemFailed.with_source(error))?;
            self.store_directory(
                staging.path().to_owned(),
                folder_name,
                display_name.to_string(),
                description.to_string(),
                SkillSourceType::Platform,
                None,
            )
            .await
        }
        .await;
        close_staging(staging).await;
        result
    }

    /// Validates the complete draft before any filesystem writes; files never escape staging.
    pub(crate) async fn create_editor_skill(
        &self,
        files: std::collections::BTreeMap<String, String>,
        directories: Vec<String>,
    ) -> Result<Skill, AppError> {
        self.save_editor_skill(files, directories, None, Default::default())
            .await
    }

    /// Reads only the managed copy; hidden files and empty directories are part of the snapshot.
    pub(crate) async fn read_editor_skill(
        &self,
        skill_id: &str,
    ) -> Result<EditorSkillFiles, AppError> {
        let skill = self
            .repository
            .find(skill_id)
            .await
            .map_err(|error| AppError::SkillDatabaseFailed.with_source(error))?
            .ok_or(AppError::InvalidSkill)?;
        let root = self.app_data_directory.join(skill.storage_relative_path);
        tokio::task::spawn_blocking(move || read_editor_directory(&root))
            .await
            .map_err(|error| AppError::SkillFilesystemFailed.with_source(error))?
    }

    /// Validates a full replacement before publishing it; database failure leaves the old directory intact.
    pub(crate) async fn save_editor_skill(
        &self,
        files: std::collections::BTreeMap<String, String>,
        directories: Vec<String>,
        skill_id: Option<&str>,
        retained_files: std::collections::BTreeMap<String, String>,
    ) -> Result<Skill, AppError> {
        if files.is_empty()
            || files.len() + directories.len() + retained_files.len()
                > if skill_id.is_some() { 10_000 } else { 100 }
            || files.values().map(String::len).sum::<usize>() > 10 * 1024 * 1024
        {
            return Err(AppError::InvalidSkill);
        }
        let mut paths = std::collections::BTreeSet::new();
        for (path, content) in &files {
            if path.len() > 240
                || content.len() > 1024 * 1024
                || !path.split('/').all(is_portable_file_component)
                || !paths.insert(path.to_lowercase())
            {
                return Err(AppError::InvalidSkill);
            }
        }
        for path in retained_files.keys() {
            if path.len() > 240
                || !path.split('/').all(is_portable_file_component)
                || !paths.insert(path.to_lowercase())
            {
                return Err(AppError::InvalidSkill);
            }
        }
        let mut directory_paths = std::collections::BTreeSet::new();
        for directory in &directories {
            let path = directory.to_lowercase();
            if directory.len() > 240
                || !directory.split('/').all(is_portable_file_component)
                || paths.contains(&path)
                || !directory_paths.insert(path)
            {
                return Err(AppError::InvalidSkill);
            }
        }
        for path in paths.iter().chain(directory_paths.iter()) {
            let mut parent = Path::new(path).parent();
            while let Some(directory) = parent {
                if directory.to_str().is_some_and(|name| paths.contains(name)) {
                    return Err(AppError::InvalidSkill);
                }
                parent = directory.parent();
            }
        }
        let manifest = files.get("SKILL.md").ok_or(AppError::InvalidSkill)?;
        let mut lines = manifest.lines();
        if lines.next() != Some("---") {
            return Err(AppError::InvalidSkill);
        }
        let mut metadata = String::new();
        let mut closed = false;
        for line in lines {
            if line == "---" {
                closed = true;
                break;
            }
            metadata.push_str(line);
            metadata.push('\n');
        }
        if !closed {
            return Err(AppError::InvalidSkill);
        }
        let (name, description) = parse_skill_metadata(&metadata)?;
        let name = parse_editor_scalar(&name)?;
        let description = parse_editor_scalar(&description)?;
        if !is_valid_folder_name(&name)
            || !is_portable_file_component(&name)
            || description.trim().is_empty()
        {
            return Err(AppError::InvalidSkill);
        }
        let existing = match skill_id {
            Some(id) => Some(
                self.repository
                    .find(id)
                    .await
                    .map_err(|error| AppError::SkillDatabaseFailed.with_source(error))?
                    .ok_or(AppError::InvalidSkill)?,
            ),
            None => None,
        };
        if !retained_files.is_empty() {
            let skill = existing.as_ref().ok_or(AppError::InvalidSkill)?;
            let snapshot = self.read_editor_skill(&skill.id).await?;
            if retained_files
                .values()
                .any(|source| !snapshot.retained_files.contains_key(source))
            {
                return Err(AppError::InvalidSkill);
            }
        }
        let temp = self.staging_directory().await?;
        let staging = temp.path();
        let result = async {
            for directory in directories {
                tokio::fs::create_dir_all(staging.join(directory))
                    .await
                    .map_err(|error| AppError::SkillFilesystemFailed.with_source(error))?;
            }
            for (path, content) in files {
                let target = staging.join(&path);
                if let Some(parent) = target.parent() {
                    tokio::fs::create_dir_all(parent)
                        .await
                        .map_err(|error| AppError::SkillFilesystemFailed.with_source(error))?;
                }
                tokio::fs::write(&target, content)
                    .await
                    .map_err(|error| AppError::SkillFilesystemFailed.with_source(error))?;
                if let Some(skill) = &existing {
                    let source = self
                        .app_data_directory
                        .join(&skill.storage_relative_path)
                        .join(&path);
                    match tokio::fs::symlink_metadata(source).await {
                        Ok(metadata) if metadata.is_file() => {
                            // Replacing text must not remove executable permissions from existing scripts.
                            tokio::fs::set_permissions(&target, metadata.permissions())
                                .await
                                .map_err(|error| {
                                    AppError::SkillFilesystemFailed.with_source(error)
                                })?;
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                        _ => return Err(AppError::SkillFilesystemFailed),
                    }
                }
            }
            if let Some(skill) = existing {
                let original = self.app_data_directory.join(&skill.storage_relative_path);
                for (target, source) in retained_files {
                    let destination = staging.join(target);
                    if let Some(parent) = destination.parent() {
                        tokio::fs::create_dir_all(parent)
                            .await
                            .map_err(|error| AppError::SkillFilesystemFailed.with_source(error))?;
                    }
                    let source = original.join(source);
                    let canonical = tokio::fs::canonicalize(&source)
                        .await
                        .map_err(|error| AppError::InvalidSkill.with_source(error))?;
                    let root = tokio::fs::canonicalize(&original)
                        .await
                        .map_err(|error| AppError::InvalidSkill.with_source(error))?;
                    if !canonical.starts_with(root)
                        || tokio::fs::symlink_metadata(&source)
                            .await
                            .map_err(|error| AppError::InvalidSkill.with_source(error))?
                            .file_type()
                            .is_symlink()
                    {
                        return Err(AppError::InvalidSkill);
                    }
                    tokio::fs::copy(source, destination)
                        .await
                        .map_err(|error| AppError::SkillFilesystemFailed.with_source(error))?;
                }
                let updated_at_ms = now_ms()?;
                let relative = PathBuf::from("skills")
                    .join(&skill.id)
                    .join(format!(
                        "edit-{updated_at_ms}-{}",
                        SKILL_ID_SEQUENCE.fetch_add(1, Ordering::Relaxed)
                    ))
                    .join(&name);
                let destination = self.app_data_directory.join(&relative);
                tokio::fs::create_dir_all(destination.parent().ok_or(AppError::InvalidSkill)?)
                    .await
                    .map_err(|error| AppError::SkillFilesystemFailed.with_source(error))?;
                tokio::fs::rename(staging, &destination)
                    .await
                    .map_err(|error| AppError::SkillFilesystemFailed.with_source(error))?;
                let result = self
                    .repository
                    .update_from_editor(&skill.id, name, description, relative, updated_at_ms)
                    .await;
                match result {
                    Ok(saved) => {
                        // The published database path owns the new snapshot; cleanup cannot undo a successful save.
                        if tokio::fs::remove_dir_all(original).await.is_err() {
                            eprintln!("Could not retire the previous skill snapshot");
                        }
                        return Ok(saved);
                    }
                    Err(error) => {
                        tokio::fs::remove_dir_all(destination)
                            .await
                            .map_err(|error| AppError::SkillFilesystemFailed.with_source(error))?;
                        return Err(AppError::SkillDatabaseFailed.with_source(error));
                    }
                }
            }
            self.store_directory(
                staging.to_owned(),
                name.clone(),
                name,
                description,
                SkillSourceType::Platform,
                None,
            )
            .await
        }
        .await;
        close_staging(temp).await;
        result
    }

    /// Keep staging on the publication filesystem for atomic directory renames.
    async fn staging_directory(&self) -> Result<tempfile::TempDir, AppError> {
        let root = self.app_data_directory.join("skill-staging");
        tokio::task::spawn_blocking(move || {
            std::fs::create_dir_all(&root)?;
            tempfile::tempdir_in(root)
        })
        .await
        .map_err(|error| AppError::WorkerFailed.with_source(error))?
        .map_err(|error| AppError::SkillFilesystemFailed.with_source(error))
    }

    async fn store_directory(
        &self,
        source_path: PathBuf,
        folder_name: String,
        display_name: String,
        description: String,
        source_type: SkillSourceType,
        original_source: Option<PathBuf>,
    ) -> Result<Skill, AppError> {
        let created_at_ms = now_ms()?;
        let id = format!(
            "skill-{created_at_ms}-{}",
            SKILL_ID_SEQUENCE.fetch_add(1, Ordering::Relaxed)
        );
        let storage_relative_path = PathBuf::from("skills").join(&id).join(&folder_name);
        let managed_path = self.app_data_directory.join(&storage_relative_path);
        let copy_target = managed_path.clone();
        let copy =
            tokio::task::spawn_blocking(move || copy_skill_directory(&source_path, &copy_target))
                .await
                .unwrap_or_else(|error| Err(AppError::WorkerFailed.with_source(error)));
        if let Err(error) = copy {
            if let Err(cleanup) = tokio::fs::remove_dir_all(&managed_path).await {
                if cleanup.kind() != std::io::ErrorKind::NotFound {
                    return Err(AppError::SkillFilesystemFailed.with_source(cleanup));
                }
            }
            return Err(error);
        }
        let saved = self
            .repository
            .create(NewSkill {
                id,
                folder_name,
                display_name,
                description,
                source_type,
                storage_relative_path,
                source_path: original_source,
                created_at_ms,
            })
            .await;
        match saved {
            Ok(skill) => Ok(skill),
            Err(error) => {
                tokio::fs::remove_dir_all(managed_path)
                    .await
                    .map_err(|error| AppError::SkillFilesystemFailed.with_source(error))?;
                Err(AppError::SkillDatabaseFailed.with_source(error))
            }
        }
    }

    /// Lists Skill Library entries.
    pub(crate) async fn list(&self) -> Result<Vec<Skill>, AppError> {
        self.repository
            .list()
            .await
            .map_err(|error| AppError::SkillDatabaseFailed.with_source(error))
    }

    /// Returns the library with workspace associations used by the desktop.
    pub(crate) async fn list_with_mounts(&self) -> Result<Vec<(Skill, Vec<String>)>, AppError> {
        self.repository
            .list_with_mounts()
            .await
            .map_err(|error| AppError::SkillDatabaseFailed.with_source(error))
    }

    /// Removes one managed Skill and every Workspace mount without touching import sources.
    pub(crate) async fn remove(&self, skill_id: &str) -> Result<(), AppError> {
        if skill_id.is_empty()
            || skill_id.len() > 128
            || !skill_id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
        {
            return Err(AppError::InvalidSkill);
        }
        let Some(skill) = self
            .repository
            .find(skill_id)
            .await
            .map_err(|error| AppError::SkillDatabaseFailed.with_source(error))?
        else {
            return Ok(());
        };
        let expected_relative_path = PathBuf::from("skills").join(skill_id);
        let relative = skill
            .storage_relative_path
            .strip_prefix(&expected_relative_path)
            .map_err(|error| AppError::SkillFilesystemFailed.with_source(error))?;
        // Snapshots may be directly under the ID, in the imported folder, or in one edit revision.
        if !relative.as_os_str().is_empty() {
            if !is_valid_folder_name(&skill.folder_name)
                || relative.file_name() != Some(skill.folder_name.as_ref())
            {
                return Err(AppError::SkillFilesystemFailed);
            }
            if let Some(revision) = relative
                .parent()
                .filter(|path| !path.as_os_str().is_empty())
            {
                let name = revision.to_str().ok_or(AppError::SkillFilesystemFailed)?;
                if !name.starts_with("edit-") || !is_valid_folder_name(name) {
                    return Err(AppError::SkillFilesystemFailed);
                }
            }
        }
        let managed_path = self.app_data_directory.join(expected_relative_path);
        match tokio::fs::remove_dir_all(managed_path).await {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(AppError::SkillFilesystemFailed.with_source(error)),
        }
        self.repository
            .delete(skill_id)
            .await
            .map_err(|error| AppError::SkillDatabaseFailed.with_source(error))
    }

    /// Mounts a Library Skill for future Tasks from one Workspace.
    pub(crate) async fn mount_to_workspace(
        &self,
        workspace_id: &str,
        skill_id: &str,
    ) -> Result<Skill, AppError> {
        let skill = self
            .repository
            .find(skill_id)
            .await
            .map_err(|error| AppError::SkillDatabaseFailed.with_source(error))?
            .ok_or(AppError::InvalidSkill)?;
        self.repository
            .mount(workspace_id, &skill, now_ms()?)
            .await
            .map_err(|error| AppError::SkillDatabaseFailed.with_source(error))?;
        Ok(skill)
    }

    /// Removes one Workspace mount without modifying Workspace or Library files.
    pub(crate) async fn unmount_from_workspace(
        &self,
        workspace_id: &str,
        skill_id: &str,
    ) -> Result<(), AppError> {
        self.repository
            .unmount(workspace_id, skill_id)
            .await
            .map_err(|error| AppError::SkillDatabaseFailed.with_source(error))
    }

    /// Lists active Library Skills mounted to one Workspace.
    pub(crate) async fn list_for_workspace(
        &self,
        workspace_id: &str,
    ) -> Result<Vec<Skill>, AppError> {
        self.repository
            .list_for_workspace(workspace_id)
            .await
            .map_err(|error| AppError::SkillDatabaseFailed.with_source(error))
    }
}

/// Cleanup cannot undo a published skill. Keep diagnostic messages free of local paths.
async fn close_staging(temp: tempfile::TempDir) {
    match tokio::task::spawn_blocking(move || temp.close()).await {
        Ok(Ok(())) => {}
        Ok(Err(error)) if error.kind() == std::io::ErrorKind::NotFound => {}
        _ => eprintln!("Could not remove temporary skill files"),
    }
}

/// Bounds text payloads while retaining every regular file, including binary assets, on disk.
fn read_editor_directory(root: &Path) -> Result<EditorSkillFiles, AppError> {
    use std::io::Read;
    let mut draft = EditorSkillFiles {
        files: Default::default(),
        directories: Vec::new(),
        retained_files: Default::default(),
    };
    let mut pending = vec![root.to_path_buf()];
    let mut text_bytes = 0;
    while let Some(directory) = pending.pop() {
        if std::fs::symlink_metadata(&directory)
            .map_err(|error| AppError::SkillFilesystemFailed.with_source(error))?
            .file_type()
            .is_symlink()
        {
            return Err(AppError::InvalidSkill);
        }
        for entry in std::fs::read_dir(directory)
            .map_err(|error| AppError::SkillFilesystemFailed.with_source(error))?
        {
            let entry =
                entry.map_err(|error| AppError::SkillFilesystemFailed.with_source(error))?;
            let path = entry.path();
            let relative = path
                .strip_prefix(root)
                .map_err(|error| AppError::InvalidSkill.with_source(error))?
                .to_str()
                .ok_or(AppError::InvalidSkill)?
                .replace(std::path::MAIN_SEPARATOR, "/");
            let kind = entry
                .file_type()
                .map_err(|error| AppError::SkillFilesystemFailed.with_source(error))?;
            if kind.is_symlink() || relative.len() > 240 {
                return Err(AppError::InvalidSkill);
            }
            if kind.is_dir() {
                draft.directories.push(relative);
                pending.push(path);
            } else if kind.is_file() {
                let mut bytes = Vec::new();
                std::fs::File::open(path)
                    .map_err(|error| AppError::SkillFilesystemFailed.with_source(error))?
                    .take(1024 * 1024 + 1)
                    .read_to_end(&mut bytes)
                    .map_err(|error| AppError::SkillFilesystemFailed.with_source(error))?;
                let editable = bytes.len() <= 1024 * 1024
                    && !bytes.contains(&0)
                    && text_bytes + bytes.len() <= 10 * 1024 * 1024;
                match String::from_utf8(bytes) {
                    Ok(content) if editable => {
                        text_bytes += content.len();
                        draft.files.insert(relative, content);
                    }
                    _ => {
                        draft.retained_files.insert(relative.clone(), relative);
                    }
                }
            } else {
                return Err(AppError::InvalidSkill);
            }
            if draft.files.len() + draft.directories.len() + draft.retained_files.len() > 10_000 {
                return Err(AppError::InvalidSkill);
            }
        }
    }
    draft.directories.sort();
    Ok(draft)
}

/// Accepts portable project Skill directory names only.
fn is_valid_folder_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

/// Accepts English Skill names that remain portable when converted to a folder name.
fn is_valid_display_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .any(|character| character.is_ascii_alphabetic())
        && name.chars().all(|character| {
            character.is_ascii_alphanumeric()
                || character == ' '
                || character == '-'
                || character == '_'
        })
}

/// Produces a portable project directory from a user-visible name.
fn folder_name_from_display_name(name: &str) -> Option<String> {
    let folder_name = name
        .trim()
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    is_valid_folder_name(&folder_name).then_some(folder_name)
}

/// Rejects names that alias or escape files on either macOS or Windows.
fn is_portable_file_component(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && matches!(stem.as_bytes()[3], b'1'..=b'9'));
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.ends_with(['.', ' '])
        && !name
            .chars()
            .any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
        && !reserved
}

/// Supports plain and quoted single-line frontmatter values without altering saved Markdown.
fn parse_editor_scalar(value: &str) -> Result<String, AppError> {
    if value.starts_with('"') {
        return serde_json::from_str::<String>(value)
            .map_err(|error| AppError::InvalidSkill.with_source(error));
    }
    if value.starts_with('\'') {
        return value
            .strip_prefix('\'')
            .and_then(|s| s.strip_suffix('\''))
            .map(|s| s.replace("''", "'"))
            .ok_or(AppError::InvalidSkill);
    }
    if matches!(value, "|" | ">" | "null" | "~") {
        return Err(AppError::InvalidSkill);
    }
    Ok(value.to_string())
}

/// Reads the required name and description from Skill frontmatter.
fn parse_skill_metadata(manifest: &str) -> Result<(String, String), AppError> {
    let name = manifest
        .lines()
        .find_map(|line| line.strip_prefix("name:"))
        .map(str::trim)
        .filter(|value| !value.is_empty() && value.len() <= 120);
    let description = manifest
        .lines()
        .find_map(|line| line.strip_prefix("description:"))
        .map(str::trim)
        .filter(|value| !value.is_empty());
    match (name, description) {
        (Some(name), Some(description)) => Ok((name.to_string(), description.to_string())),
        _ => Err(AppError::InvalidSkill),
    }
}

/// Recursively copies regular Skill files while rejecting links that can escape the source.
fn copy_skill_directory(
    source: &std::path::Path,
    target: &std::path::Path,
) -> Result<(), AppError> {
    std::fs::create_dir_all(target)
        .map_err(|error| AppError::SkillFilesystemFailed.with_source(error))?;
    for entry in std::fs::read_dir(source)
        .map_err(|error| AppError::SkillFilesystemFailed.with_source(error))?
    {
        let entry = entry.map_err(|error| AppError::SkillFilesystemFailed.with_source(error))?;
        let file_type = entry
            .file_type()
            .map_err(|error| AppError::SkillFilesystemFailed.with_source(error))?;
        let destination = target.join(entry.file_name());
        if entry.file_name() == ".git" {
            continue;
        }
        if file_type.is_symlink() {
            return Err(AppError::InvalidSkill);
        }
        if file_type.is_dir() {
            copy_skill_directory(&entry.path(), &destination)?;
        } else if file_type.is_file() {
            std::fs::copy(entry.path(), destination)
                .map_err(|error| AppError::SkillFilesystemFailed.with_source(error))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::SkillLibraryService;
    use crate::db::connection::connect_sqlite;
    use crate::db::migration::Migrator;
    use crate::models::domain::workspace::{NewWorkspace, WorkspaceSourceKind};
    use crate::repositories::skill::SkillRepository;
    use crate::repositories::workspace::WorkspaceRepository;
    use sea_orm_migration::MigratorTrait;
    use std::sync::atomic::{AtomicU64, Ordering};

    static RESOURCE_SEQUENCE: AtomicU64 = AtomicU64::new(1);

    #[test]
    fn removes_a_managed_skill_and_its_mounts_without_touching_the_import_source() {
        crate::RUNTIME.block_on(async {
            let sequence = RESOURCE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!(
                "theoria-remove-skill-test-{}-{sequence}",
                std::process::id()
            ));
            let source = root.join("source/repository-map");
            std::fs::create_dir_all(&source).expect("Skill source should be created");
            std::fs::write(
                source.join("SKILL.md"),
                "---\nname: Repository Map\ndescription: Maps repository structure.\n---\n",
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
            WorkspaceRepository::new(database.clone())
                .create(NewWorkspace {
                    id: "workspace-1".to_string(),
                    name: "Docs".to_string(),
                    source_kind: WorkspaceSourceKind::External,
                    source_path: root.join("workspace-source"),
                    created_at_ms: 100,
                })
                .await
                .expect("Workspace should save");
            let repository = SkillRepository::new(database.clone());
            let service = SkillLibraryService::new(repository.clone(), root.join("app-data"));
            let skill = service
                .import_local_folder(source.clone())
                .await
                .expect("Skill should import");
            service
                .mount_to_workspace("workspace-1", &skill.id)
                .await
                .expect("Skill should mount");
            assert_eq!(
                service.list_with_mounts().await.unwrap(),
                vec![(skill.clone(), vec!["workspace-1".to_string()])]
            );
            service
                .unmount_from_workspace("workspace-1", &skill.id)
                .await
                .unwrap();
            assert_eq!(
                service.list_with_mounts().await.unwrap(),
                vec![(skill.clone(), vec![])]
            );
            service
                .mount_to_workspace("workspace-1", &skill.id)
                .await
                .unwrap();
            let managed_path = root.join("app-data").join(&skill.storage_relative_path);

            service
                .remove(&skill.id)
                .await
                .expect("Skill should be removed");

            assert!(source.join("SKILL.md").is_file());
            assert!(!managed_path.exists());
            assert!(service.list().await.expect("Skills should list").is_empty());
            assert!(
                repository
                    .list_for_workspace("workspace-1")
                    .await
                    .expect("Workspace mounts should list")
                    .is_empty()
            );
            service
                .remove(&skill.id)
                .await
                .expect("repeated removal should remain successful");

            database.close().await.expect("database should close");
            std::fs::remove_dir_all(root).expect("fixture should be removable");
        });
    }

    #[test]
    fn creates_a_platform_skill_in_managed_storage() {
        crate::RUNTIME.block_on(async {
            let sequence = RESOURCE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!(
                "theoria-platform-skill-test-{}-{sequence}",
                std::process::id()
            ));
            std::fs::create_dir_all(&root).expect("fixture should be created");
            let database_path = root.join("theoria.sqlite3");
            let database =
                connect_sqlite(&format!("sqlite://{}?mode=rwc", database_path.display()))
                    .await
                    .expect("database should connect");
            Migrator::up(&database, None)
                .await
                .expect("migration should run");
            let service = SkillLibraryService::new(
                SkillRepository::new(database.clone()),
                root.join("app-data"),
            );

            let skill = service
                .create_platform_skill(
                    "Release Notes".to_string(),
                    "Creates release notes.".to_string(),
                    "Summarize the changes for users.".to_string(),
                )
                .await
                .expect("Skill should be created");
            let manifest = std::fs::read_to_string(
                root.join("app-data")
                    .join(skill.storage_relative_path.clone())
                    .join("SKILL.md"),
            )
            .expect("managed manifest should exist");

            assert_eq!(skill.source_type.as_str(), "platform");
            assert!(manifest.contains("name: \"Release Notes\""));
            assert!(manifest.contains("Summarize the changes for users."));

            let localized_result = service
                .create_platform_skill(
                    "发布-Notes".to_string(),
                    "为用户生成发布说明。".to_string(),
                    "总结变更并突出用户可见的改进。".to_string(),
                )
                .await;
            assert!(
                localized_result.is_err(),
                "Skill names must use English characters"
            );

            database.close().await.expect("database should close");
            std::fs::remove_dir_all(root).expect("fixture should be removable");
        });
    }

    #[test]
    fn reopens_and_edits_a_skill_without_losing_files_or_identity() {
        crate::RUNTIME.block_on(async {
            let sequence = RESOURCE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir()
                .join(format!("theoria-reedit-{}-{sequence}", std::process::id()));
            std::fs::create_dir_all(&root).unwrap();
            let database = connect_sqlite(&format!(
                "sqlite://{}?mode=rwc",
                root.join("db.sqlite").display()
            ))
            .await
            .unwrap();
            Migrator::up(&database, None).await.unwrap();
            let service =
                SkillLibraryService::new(SkillRepository::new(database.clone()), root.join("app"));
            let skill = service
                .create_editor_skill(
                    std::collections::BTreeMap::from([
                        (
                            "SKILL.md".into(),
                            "---\nname: demo\ndescription: Before\n---\n".into(),
                        ),
                        ("scripts/run.py".into(), "print('before')".into()),
                        (".hidden".into(), "hidden".into()),
                    ]),
                    vec!["empty".into()],
                )
                .await
                .unwrap();
            let old_path = root.join("app").join(&skill.storage_relative_path);
            std::fs::write(old_path.join("image.bin"), [0, 255, 1]).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(
                    old_path.join(".hidden"),
                    std::fs::Permissions::from_mode(0o755),
                )
                .unwrap();
            }
            let mut draft = service.read_editor_skill(&skill.id).await.unwrap();
            assert_eq!(draft.files["scripts/run.py"], "print('before')");
            assert_eq!(draft.files[".hidden"], "hidden");
            assert!(draft.directories.contains(&"empty".to_string()));
            assert_eq!(draft.retained_files["image.bin"], "image.bin");
            draft.files.insert(
                "SKILL.md".into(),
                "---\nname: renamed\ndescription: After\n---\n".into(),
            );
            draft.files.remove("scripts/run.py");
            draft
                .files
                .insert("scripts/new.py".into(), "print('after')".into());
            draft.retained_files =
                std::collections::BTreeMap::from([("assets/image.bin".into(), "image.bin".into())]);
            let saved = service
                .save_editor_skill(
                    draft.files.clone(),
                    draft.directories.clone(),
                    Some(&skill.id),
                    draft.retained_files.clone(),
                )
                .await
                .unwrap();
            assert_eq!(saved.id, skill.id);
            assert_eq!(saved.created_at_ms, skill.created_at_ms);
            assert_eq!(saved.folder_name, "renamed");
            assert_eq!(saved.description, "After");
            assert_eq!(service.list().await.unwrap().len(), 1);
            let saved_path = root.join("app").join(&saved.storage_relative_path);
            assert_eq!(saved_path.file_name().unwrap(), "renamed");
            assert!(!saved_path.join("scripts/run.py").exists());
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                assert_eq!(
                    std::fs::metadata(saved_path.join(".hidden"))
                        .unwrap()
                        .permissions()
                        .mode()
                        & 0o777,
                    0o755
                );
            }
            assert_eq!(
                std::fs::read(saved_path.join("assets/image.bin")).unwrap(),
                [0, 255, 1]
            );
            assert_eq!(
                service.read_editor_skill(&skill.id).await.unwrap().files["scripts/new.py"],
                "print('after')"
            );
            draft.files.insert(
                "SKILL.md".into(),
                "---\nname: \ndescription: \n---\n".into(),
            );
            assert!(
                service
                    .save_editor_skill(
                        draft.files,
                        draft.directories,
                        Some(&skill.id),
                        Default::default()
                    )
                    .await
                    .is_err()
            );
            assert_eq!(
                service.read_editor_skill(&skill.id).await.unwrap().files["SKILL.md"],
                "---\nname: renamed\ndescription: After\n---\n"
            );
            let current = service.read_editor_skill(&skill.id).await.unwrap();
            assert!(
                service
                    .save_editor_skill(
                        current.files,
                        current.directories,
                        Some(&skill.id),
                        std::collections::BTreeMap::from([(
                            "escape".into(),
                            "../db.sqlite".into()
                        )])
                    )
                    .await
                    .is_err()
            );
            service
                .remove(&saved.id)
                .await
                .expect("edited Skill should be removable");
            assert!(!saved_path.exists());
            database.close().await.unwrap();
            std::fs::remove_dir_all(root).unwrap();
        });
    }

    #[test]
    fn saves_editor_files_with_exact_name_and_rejects_unsafe_paths() {
        crate::RUNTIME.block_on(async {
            let sequence = RESOURCE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir()
                .join(format!("theoria-editor-{}-{sequence}", std::process::id()));
            std::fs::create_dir_all(&root).expect("fixture");
            let database = connect_sqlite(&format!(
                "sqlite://{}?mode=rwc",
                root.join("db.sqlite").display()
            ))
            .await
            .expect("database");
            Migrator::up(&database, None).await.expect("migration");
            let service =
                SkillLibraryService::new(SkillRepository::new(database.clone()), root.join("app"));
            let manifest = "---\nname: Release_Notes\ndescription: Write release notes\n---\n";
            let files = std::collections::BTreeMap::from([
                ("SKILL.md".to_string(), manifest.to_string()),
                ("references/guide.md".to_string(), "# Guide\n".to_string()),
            ]);
            let skill = service
                .create_editor_skill(files.clone(), vec!["scripts".to_string()])
                .await
                .expect("editor skill");
            assert_eq!(skill.folder_name, "Release_Notes");
            let saved = root.join("app").join(skill.storage_relative_path);
            assert!(
                saved.join("scripts").is_dir(),
                "empty folders must be saved"
            );
            assert_eq!(
                saved.file_name().and_then(|name| name.to_str()),
                Some("Release_Notes")
            );
            assert_eq!(
                std::fs::read_to_string(saved.join("SKILL.md")).expect("manifest"),
                manifest
            );
            assert_eq!(
                std::fs::read_to_string(saved.join("references/guide.md")).expect("guide"),
                "# Guide\n"
            );
            for path in [
                "../escape.md",
                "/absolute.md",
                "a/../../escape",
                "a\\b",
                "CON",
                "a/CON.txt",
                "a.",
                "SKILL.md/child",
            ] {
                assert!(
                    matches!(
                        service
                            .create_editor_skill(files.clone(), vec![path.to_string()])
                            .await,
                        Err(crate::errors::AppError::InvalidSkill)
                    ),
                    "invalid directory: {path}"
                );
                let mut invalid = files.clone();
                invalid.insert(path.to_string(), "content".to_string());
                assert!(
                    matches!(
                        service.create_editor_skill(invalid, Vec::new()).await,
                        Err(crate::errors::AppError::InvalidSkill)
                    ),
                    "{path}"
                );
            }
            let invalid_manifest = std::collections::BTreeMap::from([(
                "SKILL.md".to_string(),
                "---\nname: ../escape\ndescription: test\n---".to_string(),
            )]);
            assert!(
                service
                    .create_editor_skill(invalid_manifest, Vec::new())
                    .await
                    .is_err()
            );
            database.close().await.expect("close");
            std::fs::remove_dir_all(root).expect("cleanup");
        });
    }

    #[test]
    fn cancellation_belongs_only_to_the_active_git_operation() {
        let temp = tempfile::tempdir().unwrap();
        let service = SkillLibraryService::new(
            SkillRepository::new(Default::default()),
            temp.path().to_owned(),
        );
        let current = service.begin_git().unwrap();
        assert_eq!(
            service.begin_git().unwrap_err(),
            crate::errors::AppError::SkillGitBusy
        );
        service.clone().cancel_git();
        assert!(current.load(Ordering::Acquire));
        drop(current);
        let next = service.begin_git().unwrap();
        assert!(!next.load(Ordering::Acquire));
    }

    #[test]
    fn imports_a_skill_from_a_git_repository() {
        crate::RUNTIME.block_on(async {
            let sequence = RESOURCE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!(
                "theoria-git-skill-test-{}-{sequence}",
                std::process::id()
            ));
            let source = root.join("git-source");
            std::fs::create_dir_all(&source).expect("fixture should be created");
            std::fs::write(
                source.join("SKILL.md"),
                "---\nname: Git Skill\ndescription: Imported from Git.\n---\n\nUse the repository.\n",
            )
            .expect("Skill manifest should be written");
            for arguments in [
                vec!["init"],
                vec!["add", "SKILL.md"],
                vec![
                    "-c",
                    "user.name=Theoria Tests",
                    "-c",
                    "user.email=tests@theoria.local",
                    "commit",
                    "-m",
                    "test skill",
                ],
            ] {
                assert!(std::process::Command::new("git")
                    .args(arguments)
                    .current_dir(&source)
                    .status()
                    .expect("git should run")
                    .success());
            }
            let database_path = root.join("theoria.sqlite3");
            let database =
                connect_sqlite(&format!("sqlite://{}?mode=rwc", database_path.display()))
                    .await
                    .expect("database should connect");
            Migrator::up(&database, None)
                .await
                .expect("migration should run");
            let service = SkillLibraryService::new(
                SkillRepository::new(database.clone()),
                root.join("app-data"),
            );

            let empty = root.join("empty");
            std::fs::create_dir(&empty).unwrap();
            assert!(std::process::Command::new("git").arg("init").current_dir(&empty).status().unwrap().success());
            assert!(service.import_git_repository(empty.to_string_lossy().to_string()).await.is_err());
            let staging = root.join("app-data/skill-staging");
            assert!(!staging.exists() || std::fs::read_dir(staging).unwrap().next().is_none());

            let imported = service
                .import_git_repository(source.to_string_lossy().to_string())
                .await
                .expect("Git Skill should import");
            let skill = imported
                .first()
                .expect("single-Skill repository should import one Skill");
            let managed = root
                .join("app-data")
                .join(skill.storage_relative_path.clone());

            assert_eq!(skill.source_type.as_str(), "git");
            assert!(managed.join("SKILL.md").is_file());
            assert!(!managed.join(".git").exists());

            std::fs::write(
                source.join("SKILL.md"),
                "---\nname: Updated Git Skill\ndescription: Updated from Git.\n---\n\nUse the latest repository.\n",
            )
            .expect("updated manifest should be written");
            for arguments in [
                vec!["add", "SKILL.md"],
                vec![
                    "-c",
                    "user.name=Theoria Tests",
                    "-c",
                    "user.email=tests@theoria.local",
                    "commit",
                    "-m",
                    "update skill",
                ],
            ] {
                assert!(std::process::Command::new("git")
                    .args(arguments)
                    .current_dir(&source)
                    .status()
                    .expect("git should run")
                    .success());
            }

            use sea_orm::ConnectionTrait;
            database.execute_unprepared("CREATE TRIGGER reject_update BEFORE UPDATE ON skills BEGIN SELECT RAISE(FAIL, 'test'); END;").await.unwrap();
            assert!(service.update_git_skill(&skill.id).await.is_err());
            assert!(std::fs::read_to_string(managed.join("SKILL.md")).unwrap().contains("Use the repository."));
            assert!(!managed.with_extension("backup").exists());
            database.execute_unprepared("DROP TRIGGER reject_update").await.unwrap();

            let updated = service
                .update_git_skill(&skill.id)
                .await
                .expect("Git Skill should update");

            assert_eq!(updated.display_name, "Updated Git Skill");
            assert!(std::fs::read_to_string(managed.join("SKILL.md"))
                .expect("managed manifest should remain readable")
                .contains("Use the latest repository."));

            database.close().await.expect("database should close");
            std::fs::remove_dir_all(root).expect("fixture should be removable");
        });
    }

    #[test]
    fn imports_every_skill_from_a_git_repository_skills_directory() {
        crate::RUNTIME.block_on(async {
            let sequence = RESOURCE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!(
                "theoria-git-skill-collection-test-{}-{sequence}",
                std::process::id()
            ));
            let source = root.join("git-source");
            for (folder_name, display_name) in
                [("design-taste", "Design Taste"), ("imagegen", "Imagegen")]
            {
                let skill_directory = source.join("skills").join(folder_name);
                std::fs::create_dir_all(&skill_directory).expect("fixture should be created");
                std::fs::write(
                    skill_directory.join("SKILL.md"),
                    format!(
                        "---\nname: {display_name}\ndescription: Imported from a collection.\n---\n"
                    ),
                )
                .expect("Skill manifest should be written");
            }
            for arguments in [
                vec!["init"],
                vec!["add", "skills"],
                vec![
                    "-c",
                    "user.name=Theoria Tests",
                    "-c",
                    "user.email=tests@theoria.local",
                    "commit",
                    "-m",
                    "test skill collection",
                ],
            ] {
                assert!(
                    std::process::Command::new("git")
                        .args(arguments)
                        .current_dir(&source)
                        .status()
                        .expect("git should run")
                        .success()
                );
            }
            let database_path = root.join("theoria.sqlite3");
            let database =
                connect_sqlite(&format!("sqlite://{}?mode=rwc", database_path.display()))
                    .await
                    .expect("database should connect");
            Migrator::up(&database, None)
                .await
                .expect("migration should run");
            let service = SkillLibraryService::new(
                SkillRepository::new(database.clone()),
                root.join("app-data"),
            );

            service
                .import_git_repository(source.to_string_lossy().to_string())
                .await
                .expect("Git Skill collection should import");
            let imported = service.list().await.expect("Skills should list");

            assert_eq!(
                imported
                    .iter()
                    .map(|skill| skill.folder_name.as_str())
                    .collect::<Vec<_>>(),
                vec!["design-taste", "imagegen"]
            );
            for skill in &imported {
                let managed = root
                    .join("app-data")
                    .join(skill.storage_relative_path.clone());
                assert!(managed.join("SKILL.md").is_file());
                assert!(!managed.join("skills").exists());
            }

            std::fs::write(
                source.join("skills/design-taste/SKILL.md"),
                "---\nname: Design Taste\ndescription: Updated from a collection.\n---\n",
            )
            .expect("updated manifest should be written");
            for arguments in [
                vec!["add", "skills/design-taste/SKILL.md"],
                vec![
                    "-c",
                    "user.name=Theoria Tests",
                    "-c",
                    "user.email=tests@theoria.local",
                    "commit",
                    "-m",
                    "update collection skill",
                ],
            ] {
                assert!(
                    std::process::Command::new("git")
                        .args(arguments)
                        .current_dir(&source)
                        .status()
                        .expect("git should run")
                        .success()
                );
            }
            let design_skill = imported
                .iter()
                .find(|skill| skill.folder_name == "design-taste")
                .expect("Design Skill should be imported");

            let updated = service
                .update_git_skill(&design_skill.id)
                .await
                .expect("nested Git Skill should update");

            assert_eq!(updated.description, "Updated from a collection.");

            database.close().await.expect("database should close");
            std::fs::remove_dir_all(root).expect("fixture should be removable");
        });
    }

    #[test]
    fn imports_an_independent_copy_of_the_complete_skill_folder() {
        crate::RUNTIME.block_on(async {
            let sequence = RESOURCE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!(
                "theoria-skill-service-test-{}-{sequence}",
                std::process::id()
            ));
            let source = root.join("source/repository-map");
            std::fs::create_dir_all(source.join("references"))
                .expect("Skill fixture should be created");
            std::fs::write(
                source.join("SKILL.md"),
                "---\nname: Repository Map\ndescription: Maps repository structure.\n---\n",
            )
            .expect("Skill manifest should be written");
            std::fs::write(source.join("references/guide.md"), "original")
                .expect("Skill reference should be written");
            let database_path = root.join("theoria.sqlite3");
            let database =
                connect_sqlite(&format!("sqlite://{}?mode=rwc", database_path.display()))
                    .await
                    .expect("database should connect");
            Migrator::up(&database, None)
                .await
                .expect("migration should run");
            let service = SkillLibraryService::new(
                SkillRepository::new(database.clone()),
                root.join("app-data"),
            );

            let skill = service
                .import_local_folder(source.clone())
                .await
                .expect("Skill should import");
            std::fs::write(source.join("references/guide.md"), "changed")
                .expect("source should remain user-editable");
            let managed = root.join("app-data").join(skill.storage_relative_path);

            assert_eq!(skill.folder_name, "repository-map");
            assert_eq!(skill.display_name, "Repository Map");
            assert_eq!(
                std::fs::read_to_string(managed.join("references/guide.md")).unwrap(),
                "original"
            );

            database.close().await.expect("database should close");
            std::fs::remove_dir_all(root).expect("fixture should be removable");
        });
    }
}
