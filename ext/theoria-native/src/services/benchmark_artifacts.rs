//! Bounded artifact inspection and isolated workspace copies.
use crate::errors::AppError;
use crate::models::domain::benchmark::safe_relative_path;
use crate::models::domain::benchmark_task::{BenchmarkArtifactFile, BenchmarkArtifactPreview};
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

const MAX_ARTIFACT_FILES: usize = 2_000;
const MAX_ARTIFACT_PREVIEW_BYTES: u64 = 256 * 1024;

/// Compare the final trial output with its frozen baseline.
pub(super) fn compare_artifacts(
    baseline: &Path,
    workspace: &Path,
) -> Result<Vec<BenchmarkArtifactFile>, AppError> {
    let baseline_files = list_regular_files(baseline)?;
    let workspace_files = list_regular_files(workspace)?;
    let mut artifacts = workspace_files
        .iter()
        .map(|(path, size)| {
            let change = match baseline_files.get(path) {
                None => "added",
                Some(_) if files_equal(&baseline.join(path), &workspace.join(path))? => "unchanged",
                Some(_) => "modified",
            };
            Ok(BenchmarkArtifactFile {
                path: path.clone(),
                size_bytes: *size,
                change: change.to_string(),
            })
        })
        .collect::<Result<Vec<_>, AppError>>()?;
    artifacts.extend(
        baseline_files
            .iter()
            .filter(|(path, _)| !workspace_files.contains_key(*path))
            .map(|(path, size)| BenchmarkArtifactFile {
                path: path.clone(),
                size_bytes: *size,
                change: "deleted".to_string(),
            }),
    );
    artifacts.sort_by(|left, right| left.path.cmp(&right.path));
    Ok(artifacts)
}

fn list_regular_files(root: &Path) -> Result<HashMap<String, u64>, AppError> {
    if !root.exists() {
        return Ok(HashMap::new());
    }
    let root = std::fs::canonicalize(root)
        .map_err(|error| AppError::TaskResultFailed.with_source(error))?;
    let mut directories = vec![root.clone()];
    let mut files = HashMap::new();
    while let Some(directory) = directories.pop() {
        for entry in std::fs::read_dir(&directory)
            .map_err(|error| AppError::TaskResultFailed.with_source(error))?
        {
            let entry = entry.map_err(|error| AppError::TaskResultFailed.with_source(error))?;
            let metadata = std::fs::symlink_metadata(entry.path())
                .map_err(|error| AppError::TaskResultFailed.with_source(error))?;
            if metadata.file_type().is_symlink() {
                continue;
            }
            if metadata.is_dir() {
                directories.push(entry.path());
                continue;
            }
            if !metadata.is_file() {
                continue;
            }
            let relative = entry
                .path()
                .strip_prefix(&root)
                .map_err(|error| AppError::TaskResultFailed.with_source(error))?
                .to_str()
                .ok_or(AppError::TaskResultFailed)?
                .replace(std::path::MAIN_SEPARATOR, "/");
            if !safe_relative_path(&relative) || files.len() >= MAX_ARTIFACT_FILES {
                return Err(AppError::TaskResultFailed);
            }
            files.insert(relative, metadata.len());
        }
    }
    Ok(files)
}

fn files_equal(left: &Path, right: &Path) -> Result<bool, AppError> {
    let left_metadata =
        std::fs::metadata(left).map_err(|error| AppError::TaskResultFailed.with_source(error))?;
    let right_metadata =
        std::fs::metadata(right).map_err(|error| AppError::TaskResultFailed.with_source(error))?;
    if left_metadata.len() != right_metadata.len() {
        return Ok(false);
    }
    let mut left =
        std::fs::File::open(left).map_err(|error| AppError::TaskResultFailed.with_source(error))?;
    let mut right = std::fs::File::open(right)
        .map_err(|error| AppError::TaskResultFailed.with_source(error))?;
    let mut left_chunk = [0_u8; 64 * 1024];
    let mut right_chunk = [0_u8; 64 * 1024];
    loop {
        let left_read = left
            .read(&mut left_chunk)
            .map_err(|error| AppError::TaskResultFailed.with_source(error))?;
        let right_read = right
            .read(&mut right_chunk)
            .map_err(|error| AppError::TaskResultFailed.with_source(error))?;
        if left_read != right_read || left_chunk[..left_read] != right_chunk[..right_read] {
            return Ok(false);
        }
        if left_read == 0 {
            return Ok(true);
        }
    }
}

/// Read one bounded text sample, leaving binary files opaque.
pub(super) fn preview_artifact(
    root: &Path,
    path: &str,
) -> Result<BenchmarkArtifactPreview, AppError> {
    let root = std::fs::canonicalize(root)
        .map_err(|error| AppError::TaskResultFailed.with_source(error))?;
    let candidate = root.join(path);
    let metadata = std::fs::symlink_metadata(&candidate)
        .map_err(|error| AppError::BenchmarkAssetUnavailable.with_source(error))?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err(AppError::BenchmarkAssetUnavailable);
    }
    let candidate = std::fs::canonicalize(candidate)
        .map_err(|error| AppError::BenchmarkAssetUnavailable.with_source(error))?;
    if !candidate.starts_with(&root) {
        return Err(AppError::BenchmarkAssetUnavailable);
    }
    let mut bytes = Vec::new();
    std::fs::File::open(candidate)
        .map_err(|error| AppError::BenchmarkAssetUnavailable.with_source(error))?
        .take(MAX_ARTIFACT_PREVIEW_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| AppError::BenchmarkAssetUnavailable.with_source(error))?;
    let truncated = bytes.len() as u64 > MAX_ARTIFACT_PREVIEW_BYTES;
    bytes.truncate(MAX_ARTIFACT_PREVIEW_BYTES as usize);
    Ok(BenchmarkArtifactPreview {
        path: path.to_string(),
        size_bytes: metadata.len(),
        text: String::from_utf8(bytes).ok(),
        truncated,
    })
}

/// Copy each file into a fresh trial directory, rejecting links.
pub(super) fn copy_directory(source: &Path, target: &Path) -> Result<(), AppError> {
    if target.exists() {
        return Err(AppError::TaskPreparationFailed);
    }
    std::fs::create_dir_all(target)
        .map_err(|error| AppError::TaskPreparationFailed.with_source(error))?;
    for entry in std::fs::read_dir(source)
        .map_err(|error| AppError::TaskPreparationFailed.with_source(error))?
    {
        let entry = entry.map_err(|error| AppError::TaskPreparationFailed.with_source(error))?;
        let file_type = entry
            .file_type()
            .map_err(|error| AppError::TaskPreparationFailed.with_source(error))?;
        let destination = target.join(entry.file_name());
        if file_type.is_dir() {
            copy_directory(&entry.path(), &destination)?;
        } else if file_type.is_file() && !file_type.is_symlink() {
            std::fs::copy(entry.path(), destination)
                .map_err(|error| AppError::TaskPreparationFailed.with_source(error))?;
        } else {
            return Err(AppError::TaskPreparationFailed);
        }
    }
    Ok(())
}
