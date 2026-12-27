use crate::errors::AppError;
use crate::libs::benchmark_verifier::BenchmarkVerifier;
use crate::models::domain::benchmark::{
    BenchmarkAssetPreview, BenchmarkCase, BenchmarkCheck, BenchmarkDetail, BenchmarkDocument,
    BenchmarkDraft, BenchmarkDraftSummary, BenchmarkFile, BenchmarkImportPreview,
    BenchmarkImportPreviewCase, BenchmarkMount, BenchmarkMountSummary, BenchmarkSummary,
    BenchmarkTag, BenchmarkValidationIssue, safe_asset_id, safe_relative_path,
};
use crate::models::domain::benchmark_import::{
    BenchmarkImportCheck, BenchmarkImportFile, BenchmarkImportTemplate,
};
use crate::now_ms;
use crate::repositories::benchmark::BenchmarkRepository;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

static IDENTIFIER_SEQUENCE: AtomicU64 = AtomicU64::new(1);
const MAX_TEMPLATE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_ASSET_BYTES: u64 = 5 * 1024 * 1024;
const MAX_IMPORT_BYTES: u64 = 20 * 1024 * 1024;
const MAX_PREVIEW_BYTES: usize = 256 * 1024;

/// Catalog use cases own publication rules; they do not start Agent processes.
#[derive(Clone)]
pub(crate) struct BenchmarkService {
    /// Transactional catalog persistence.
    repository: BenchmarkRepository,
    /// Application-owned immutable assets.
    asset_directory: PathBuf,
    /// Host capability required before Python validator drafts may be published.
    verifier: Arc<dyn BenchmarkVerifier>,
}
impl BenchmarkService {
    /// Keeps all material under the application data directory.
    pub(crate) fn new(
        repository: BenchmarkRepository,
        app_data: PathBuf,
        verifier: Arc<dyn BenchmarkVerifier>,
    ) -> Self {
        Self {
            repository,
            asset_directory: app_data.join("benchmark-assets"),
            verifier,
        }
    }

    /// Picker values contain no files or executable configuration.
    pub(crate) async fn tags(&self) -> Result<Vec<BenchmarkTag>, AppError> {
        self.repository
            .tags()
            .await
            .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))
    }

    /// The UI selects a Gravity export name; arbitrary paths and markup are rejected.
    pub(crate) async fn create_tag(
        &self,
        name: &str,
        icon: &str,
    ) -> Result<BenchmarkTag, AppError> {
        validate_tag_fields(name, icon)?;
        self.repository
            .create_tag(BenchmarkTag {
                id: new_id("tag")?,
                name: name.trim().to_string(),
                icon: icon.to_string(),
            })
            .await
            .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))
    }

    /// Validates one portable folder and returns only display-safe metadata.
    pub(crate) async fn preview_import(
        &self,
        source_path: PathBuf,
    ) -> Result<BenchmarkImportPreview, AppError> {
        let (root, template) = load_import_template(source_path).await?;
        let document = preview_document(&template);
        let mut issues = document
            .publication_issues()
            .into_iter()
            .filter(|issue| issue.code != "tag_required")
            .collect::<Vec<_>>();
        let mut total_bytes = 0_u64;
        let mut file_count = 0_usize;
        for (case_index, case) in template.cases.iter().enumerate() {
            for (file_index, file) in case.input_files.iter().enumerate() {
                file_count += 1;
                match inspect_template_file(&root, file).await {
                    Ok(size) => total_bytes = total_bytes.saturating_add(size),
                    Err(code) => {
                        issues.push(crate::models::domain::benchmark::BenchmarkValidationIssue {
                            field: format!("cases.{case_index}.inputFiles.{file_index}"),
                            code,
                        })
                    }
                }
            }
            for (check_index, check) in case.checks.iter().enumerate() {
                if let BenchmarkImportCheck::Python { script } = check {
                    file_count += 1;
                    match inspect_template_file(&root, script).await {
                        Ok(size) => total_bytes = total_bytes.saturating_add(size),
                        Err(code) => issues.push(
                            crate::models::domain::benchmark::BenchmarkValidationIssue {
                                field: format!("cases.{case_index}.checks.{check_index}.script"),
                                code,
                            },
                        ),
                    }
                }
            }
        }
        if file_count > 256 {
            issues.push(crate::models::domain::benchmark::BenchmarkValidationIssue {
                field: "cases".to_string(),
                code: "too_many_files",
            });
        }
        if total_bytes > MAX_IMPORT_BYTES {
            issues.push(crate::models::domain::benchmark::BenchmarkValidationIssue {
                field: "cases".to_string(),
                code: "import_too_large",
            });
        }
        Ok(BenchmarkImportPreview {
            name: template.name,
            description: template.description,
            source: template.source,
            cases: template
                .cases
                .into_iter()
                .map(|case| BenchmarkImportPreviewCase {
                    name: case.name,
                    timeout_minutes: case.timeout_minutes,
                    input_file_count: case.input_files.len(),
                    check_kinds: case
                        .checks
                        .iter()
                        .map(|check| check.kind().to_string())
                        .collect(),
                })
                .collect(),
            file_count,
            issues,
        })
    }

    /// Copies valid references and creates one editable draft from a recognized folder.
    pub(crate) async fn import_folder(
        &self,
        source_path: PathBuf,
        tag_id: &str,
    ) -> Result<BenchmarkDraft, AppError> {
        validate_id(tag_id)?;
        self.repository
            .tag(tag_id)
            .await
            .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))?
            .ok_or(AppError::BenchmarkNotFound)?;
        let (root, template) = load_import_template(source_path).await?;
        if template.cases.len() > 100 {
            return Err(AppError::InvalidBenchmark);
        }
        let mut copied_ids = Vec::new();
        let mut copied_bytes = 0_u64;
        let result = async {
            let mut cases = Vec::with_capacity(template.cases.len());
            for case in template.cases {
                let mut input_files = Vec::with_capacity(case.input_files.len());
                for file in case.input_files {
                    input_files.push(
                        self.copy_template_reference(
                            &root,
                            file,
                            &mut copied_ids,
                            &mut copied_bytes,
                        )
                        .await?,
                    );
                }
                let mut checks = Vec::with_capacity(case.checks.len());
                for check in case.checks {
                    checks.push(match check {
                        BenchmarkImportCheck::Answer { expected } => {
                            BenchmarkCheck::Answer { expected }
                        }
                        BenchmarkImportCheck::FileExists { path } => {
                            BenchmarkCheck::FileExists { path }
                        }
                        BenchmarkImportCheck::FileText { path, expected } => {
                            BenchmarkCheck::FileText { path, expected }
                        }
                        BenchmarkImportCheck::FileJson { path, expected } => {
                            BenchmarkCheck::FileJson { path, expected }
                        }
                        BenchmarkImportCheck::Python { script } => BenchmarkCheck::Python {
                            script: self
                                .copy_template_reference(
                                    &root,
                                    script,
                                    &mut copied_ids,
                                    &mut copied_bytes,
                                )
                                .await?,
                        },
                    });
                }
                cases.push(BenchmarkCase {
                    name: case.name,
                    prompt: case.prompt,
                    timeout_minutes: case.timeout_minutes,
                    input_files,
                    checks,
                });
            }
            self.save_draft(
                None,
                None,
                None,
                BenchmarkDocument {
                    runner: template.runner,
                    schema_version: template.schema_version,
                    name: template.name,
                    description: template.description,
                    tag_id: Some(tag_id.to_string()),
                    source: template.source.or_else(|| {
                        root.file_name()
                            .and_then(|name| name.to_str())
                            .map(|name| format!("Imported from {name}"))
                    }),
                    cases,
                },
            )
            .await
        }
        .await;
        match result {
            Ok(draft) => Ok(draft),
            Err(error) => {
                remove_managed_files(
                    copied_ids
                        .into_iter()
                        .map(|asset_id| self.asset_directory.join(asset_id)),
                )
                .await?;
                Err(error)
            }
        }
    }

    /// Copies one explicitly selected file into opaque application-owned storage.
    pub(crate) async fn import_asset(
        &self,
        source_path: PathBuf,
        path: &str,
    ) -> Result<BenchmarkFile, AppError> {
        if !safe_relative_path(path) {
            return Err(AppError::InvalidBenchmark);
        }
        let metadata = tokio::fs::symlink_metadata(&source_path)
            .await
            .map_err(|error| AppError::BenchmarkAssetUnavailable.with_source(error))?;
        if !metadata.is_file()
            || metadata.file_type().is_symlink()
            || metadata.len() > MAX_ASSET_BYTES
        {
            return Err(AppError::BenchmarkAssetUnavailable);
        }
        let canonical = tokio::fs::canonicalize(source_path)
            .await
            .map_err(|error| AppError::BenchmarkAssetUnavailable.with_source(error))?;
        self.copy_managed_asset(&canonical, path).await
    }

    /// Stores text edits as a new immutable asset instead of mutating published content.
    pub(crate) async fn save_text_asset(
        &self,
        path: &str,
        text: &str,
    ) -> Result<BenchmarkFile, AppError> {
        if !safe_relative_path(path) || text.len() as u64 > MAX_ASSET_BYTES {
            return Err(AppError::InvalidBenchmark);
        }
        tokio::fs::create_dir_all(&self.asset_directory)
            .await
            .map_err(|error| AppError::BenchmarkAssetUnavailable.with_source(error))?;
        let asset_id = new_id("asset")?;
        let staging = self.asset_directory.join(format!(".{asset_id}.tmp"));
        let destination = self.asset_directory.join(&asset_id);
        if tokio::fs::write(&staging, text.as_bytes()).await.is_err()
            || tokio::fs::rename(&staging, destination).await.is_err()
        {
            remove_managed_file(&staging).await?;
            return Err(AppError::BenchmarkAssetUnavailable);
        }
        Ok(BenchmarkFile {
            path: path.to_string(),
            asset_id,
        })
    }

    /// Returns a bounded preview and never exposes a managed filesystem path.
    pub(crate) async fn asset_preview(
        &self,
        asset_id: &str,
    ) -> Result<BenchmarkAssetPreview, AppError> {
        if !safe_asset_id(asset_id) {
            return Err(AppError::InvalidBenchmark);
        }
        let path = self.asset_directory.join(asset_id);
        let metadata = tokio::fs::symlink_metadata(&path)
            .await
            .map_err(|error| AppError::BenchmarkAssetUnavailable.with_source(error))?;
        if !metadata.is_file()
            || metadata.file_type().is_symlink()
            || metadata.len() > MAX_ASSET_BYTES
        {
            return Err(AppError::BenchmarkAssetUnavailable);
        }
        let bytes = tokio::fs::read(path)
            .await
            .map_err(|error| AppError::BenchmarkAssetUnavailable.with_source(error))?;
        let truncated = bytes.len() > MAX_PREVIEW_BYTES;
        let prefix = &bytes[..bytes.len().min(MAX_PREVIEW_BYTES)];
        Ok(BenchmarkAssetPreview {
            asset_id: asset_id.to_string(),
            size_bytes: metadata.len(),
            text: std::str::from_utf8(prefix).ok().map(str::to_string),
            truncated,
        })
    }

    async fn copy_template_reference(
        &self,
        root: &std::path::Path,
        file: BenchmarkImportFile,
        copied_ids: &mut Vec<String>,
        copied_bytes: &mut u64,
    ) -> Result<BenchmarkFile, AppError> {
        let size = match inspect_template_file(root, &file).await {
            Ok(size) => size,
            Err(_) => {
                return Ok(BenchmarkFile {
                    path: file.path,
                    asset_id: String::new(),
                });
            }
        };
        if copied_bytes.saturating_add(size) > MAX_IMPORT_BYTES {
            return Ok(BenchmarkFile {
                path: file.path,
                asset_id: String::new(),
            });
        }
        let source = tokio::fs::canonicalize(root.join(&file.source))
            .await
            .map_err(|error| AppError::BenchmarkAssetUnavailable.with_source(error))?;
        let managed = self.copy_managed_asset(&source, &file.path).await?;
        *copied_bytes += size;
        copied_ids.push(managed.asset_id.clone());
        Ok(managed)
    }

    async fn copy_managed_asset(
        &self,
        source: &std::path::Path,
        path: &str,
    ) -> Result<BenchmarkFile, AppError> {
        tokio::fs::create_dir_all(&self.asset_directory)
            .await
            .map_err(|error| AppError::BenchmarkAssetUnavailable.with_source(error))?;
        let asset_id = new_id("asset")?;
        let staging = self.asset_directory.join(format!(".{asset_id}.tmp"));
        let destination = self.asset_directory.join(&asset_id);
        if tokio::fs::copy(source, &staging).await.is_err() {
            remove_managed_file(&staging).await?;
            return Err(AppError::BenchmarkAssetUnavailable);
        }
        if tokio::fs::rename(&staging, &destination).await.is_err() {
            remove_managed_file(&staging).await?;
            return Err(AppError::BenchmarkAssetUnavailable);
        }
        Ok(BenchmarkFile {
            path: path.to_string(),
            asset_id,
        })
    }

    /// Drafts may be incomplete but remain bounded and use the supported template format.
    pub(crate) async fn save_draft(
        &self,
        id: Option<String>,
        expected: Option<i64>,
        benchmark_id: Option<String>,
        document: BenchmarkDocument,
    ) -> Result<BenchmarkDraft, AppError> {
        if id.is_some() != expected.is_some()
            || expected.is_some_and(|n| n < 1 || n == i64::MAX)
            || document.schema_version != 1
            || document.cases.len() > 100
        {
            return Err(AppError::InvalidBenchmark);
        }
        if serde_json::to_vec(&document)
            .map_err(|error| AppError::InvalidBenchmark.with_source(error))?
            .len()
            > 2 * 1024 * 1024
        {
            return Err(AppError::InvalidBenchmark);
        }
        let previous = match &id {
            Some(id) => Some(self.draft(id).await?),
            None => None,
        };
        let benchmark_id = match previous {
            Some(previous) => {
                if benchmark_id
                    .as_ref()
                    .is_some_and(|id| Some(id) != previous.benchmark_id.as_ref())
                {
                    return Err(AppError::InvalidBenchmark);
                }
                previous.benchmark_id
            }
            None => match benchmark_id {
                Some(benchmark_id) => {
                    let definition = self.detail(&benchmark_id, None).await?;
                    if definition.summary.author != "myself" || definition.summary.archived {
                        return Err(AppError::BenchmarkReadOnly);
                    }
                    if let Some(draft) = self
                        .repository
                        .draft_for_benchmark(&benchmark_id)
                        .await
                        .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))?
                    {
                        return Ok(draft);
                    }
                    Some(benchmark_id)
                }
                None => None,
            },
        };
        let draft = BenchmarkDraft {
            id: match id {
                Some(id) => id,
                None => new_id("draft")?,
            },
            benchmark_id,
            revision: expected.map_or(1, |n| n + 1),
            document,
            updated_at_ms: now_ms()?,
        };
        self.repository
            .save_draft(draft, expected)
            .await
            .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))?
            .ok_or(AppError::BenchmarkConflict)
    }

    /// The editor loads one draft body on selection rather than all bodies at once.
    pub(crate) async fn draft(&self, id: &str) -> Result<BenchmarkDraft, AppError> {
        self.repository
            .draft(id)
            .await
            .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))?
            .ok_or(AppError::BenchmarkNotFound)
    }
    /// Pages are bounded even when the user keeps many incomplete drafts.
    pub(crate) async fn drafts(&self, page: u32) -> Result<Vec<BenchmarkDraftSummary>, AppError> {
        self.repository
            .drafts(page)
            .await
            .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))
    }

    /// Publication reads the saved revision; the client cannot inject different case content.
    pub(crate) async fn publish(
        &self,
        id: &str,
        expected: i64,
    ) -> Result<BenchmarkDetail, AppError> {
        let draft = self.draft(id).await?;
        if draft.revision != expected {
            return Err(AppError::BenchmarkConflict);
        }
        let issues = draft.document.publication_issues();
        if !issues.is_empty() {
            return Err(AppError::BenchmarkValidationFailed(issues));
        }
        let uses_python = draft.document.cases.iter().any(|case| {
            case.checks
                .iter()
                .any(|check| matches!(check, BenchmarkCheck::Python { .. }))
        });
        if uses_python {
            let verifier = self.verifier.clone();
            if !tokio::task::spawn_blocking(move || verifier.available())
                .await
                .map_err(|error| AppError::WorkerFailed.with_source(error))?
            {
                return Err(AppError::BenchmarkVerifierUnavailable);
            }
        }
        let mut script_issues = Vec::new();
        for (case_index, case) in draft.document.cases.iter().enumerate() {
            for file in &case.input_files {
                if !safe_asset_id(&file.asset_id) {
                    return Err(AppError::BenchmarkAssetUnavailable);
                }
                let metadata =
                    tokio::fs::symlink_metadata(self.asset_directory.join(&file.asset_id))
                        .await
                        .map_err(|error| AppError::BenchmarkAssetUnavailable.with_source(error))?;
                if !metadata.is_file() || metadata.file_type().is_symlink() {
                    return Err(AppError::BenchmarkAssetUnavailable);
                }
            }
            for (check_index, check) in case.checks.iter().enumerate() {
                if let BenchmarkCheck::Python { script } = check {
                    if !safe_asset_id(&script.asset_id) {
                        return Err(AppError::BenchmarkAssetUnavailable);
                    }
                    let metadata =
                        tokio::fs::symlink_metadata(self.asset_directory.join(&script.asset_id))
                            .await
                            .map_err(|error| {
                                AppError::BenchmarkAssetUnavailable.with_source(error)
                            })?;
                    if !metadata.is_file() || metadata.file_type().is_symlink() {
                        return Err(AppError::BenchmarkAssetUnavailable);
                    }
                    let verifier = self.verifier.clone();
                    let script_path = self.asset_directory.join(&script.asset_id);
                    match tokio::task::spawn_blocking(move || verifier.validate(&script_path))
                        .await
                        .map_err(|error| AppError::WorkerFailed.with_source(error))?
                    {
                        Ok(()) => {}
                        Err(error) if matches!(error.kind(), AppError::InvalidBenchmark) => {
                            script_issues.push(BenchmarkValidationIssue {
                                field: format!("cases.{case_index}.checks.{check_index}.script"),
                                code: "invalid_python",
                            });
                        }
                        Err(error) => return Err(error),
                    }
                }
            }
        }
        if !script_issues.is_empty() {
            return Err(AppError::BenchmarkValidationFailed(script_issues));
        }
        let benchmark_id = match &draft.benchmark_id {
            Some(id) => id.clone(),
            None => new_id("benchmark")?,
        };
        let version = self
            .repository
            .publish(&draft, &benchmark_id, &new_id("version")?, now_ms()?)
            .await
            .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))?
            .ok_or(AppError::BenchmarkConflict)?;
        self.detail(&benchmark_id, Some(&version)).await
    }

    /// Validates bounded catalog filters and the supported ordering choices.
    pub(crate) async fn list(
        &self,
        search: &str,
        tags: &[String],
        author: Option<&str>,
        sort: &str,
        page: u32,
    ) -> Result<Vec<BenchmarkSummary>, AppError> {
        if search.len() > 1000
            || tags.len() > 100
            || tags.iter().any(|tag| tag.len() > 200)
            || !matches!(sort, "newest" | "updated" | "oldest" | "alphabetical")
            || author.is_some_and(|author| !matches!(author, "platform" | "myself"))
        {
            return Err(AppError::InvalidBenchmark);
        }
        self.repository
            .list(search.trim(), tags, author, sort, page)
            .await
            .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))
    }
    /// Both the public catalog and a workspace open this same immutable version detail.
    pub(crate) async fn detail(
        &self,
        id: &str,
        version: Option<&str>,
    ) -> Result<BenchmarkDetail, AppError> {
        self.repository
            .detail(id, version)
            .await
            .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))?
            .ok_or(AppError::BenchmarkNotFound)
    }

    /// Archives one personal definition without removing mounts, versions, or Task history.
    pub(crate) async fn archive(&self, id: &str) -> Result<BenchmarkDetail, AppError> {
        validate_id(id)?;
        let current = self.detail(id, None).await?;
        if current.summary.author != "myself" {
            return Err(AppError::BenchmarkReadOnly);
        }
        if !current.summary.archived
            && !self
                .repository
                .archive(id, now_ms()?)
                .await
                .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))?
        {
            return Err(AppError::BenchmarkConflict);
        }
        self.detail(id, None).await
    }
    /// A workspace mount pins content without copying it into workspace source files.
    pub(crate) async fn mount(
        &self,
        workspace: String,
        benchmark: String,
        version: String,
    ) -> Result<BenchmarkMount, AppError> {
        self.repository
            .mount(BenchmarkMount {
                id: new_id("mount")?,
                workspace_id: workspace,
                benchmark_id: benchmark,
                version_id: version,
                pinned_at_ms: None,
                created_at_ms: now_ms()?,
            })
            .await
            .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))?
            .ok_or(AppError::BenchmarkReadOnly)
    }
    /// Mount lists are independent of global catalog filtering.
    pub(crate) async fn mounts(
        &self,
        workspace: &str,
        page: u32,
    ) -> Result<Vec<BenchmarkMountSummary>, AppError> {
        self.repository
            .mounts(workspace, page)
            .await
            .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))
    }

    /// Explicitly moves an existing mount to another version of the same definition.
    pub(crate) async fn update_mount(
        &self,
        workspace: &str,
        mount: &str,
        version: &str,
    ) -> Result<BenchmarkMount, AppError> {
        validate_id(workspace)?;
        validate_id(mount)?;
        validate_id(version)?;
        self.repository
            .update_mount(workspace, mount, version)
            .await
            .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))?
            .ok_or(AppError::BenchmarkNotFound)
    }
    /// Pins or unpins one Workspace mount while preserving its selected version.
    pub(crate) async fn set_mount_pin(
        &self,
        workspace: &str,
        mount: &str,
        is_pinned: bool,
    ) -> Result<BenchmarkMount, AppError> {
        validate_id(workspace)?;
        validate_id(mount)?;
        let pinned_at_ms = if is_pinned { Some(now_ms()?) } else { None };
        self.repository
            .set_mount_pin(workspace, mount, pinned_at_ms)
            .await
            .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))?
            .ok_or(AppError::BenchmarkNotFound)
    }
    /// Unmount changes only the workspace relationship.
    pub(crate) async fn unmount(&self, workspace: &str, id: &str) -> Result<(), AppError> {
        self.repository
            .unmount(workspace, id)
            .await
            .map_err(|error| AppError::BenchmarkDatabaseFailed.with_source(error))
    }
}

/// Treats an already-absent staging file as cleaned while surfacing real filesystem failures.
async fn remove_managed_file(path: &Path) -> Result<(), AppError> {
    match tokio::fs::remove_file(path).await {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(AppError::BenchmarkAssetUnavailable.with_source(error)),
    }
}

/// Attempts every managed-file deletion and reports whether any cleanup failed.
async fn remove_managed_files(paths: impl IntoIterator<Item = PathBuf>) -> Result<(), AppError> {
    let mut first_error = None;
    for path in paths {
        if let Err(error) = remove_managed_file(&path).await {
            first_error.get_or_insert(error);
        }
    }
    match first_error {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

async fn load_import_template(
    source_path: PathBuf,
) -> Result<(PathBuf, BenchmarkImportTemplate), AppError> {
    let source_metadata = tokio::fs::symlink_metadata(&source_path)
        .await
        .map_err(|error| AppError::BenchmarkAssetUnavailable.with_source(error))?;
    if !source_metadata.is_dir() || source_metadata.file_type().is_symlink() {
        return Err(AppError::BenchmarkAssetUnavailable);
    }
    let root = tokio::fs::canonicalize(source_path)
        .await
        .map_err(|error| AppError::BenchmarkAssetUnavailable.with_source(error))?;
    let manifest = root.join("benchmark.json");
    let manifest_metadata = tokio::fs::symlink_metadata(&manifest)
        .await
        .map_err(|error| AppError::InvalidBenchmark.with_source(error))?;
    if !manifest_metadata.is_file()
        || manifest_metadata.file_type().is_symlink()
        || manifest_metadata.len() > MAX_TEMPLATE_BYTES
    {
        return Err(AppError::InvalidBenchmark);
    }
    let contents = tokio::fs::read(manifest)
        .await
        .map_err(|error| AppError::InvalidBenchmark.with_source(error))?;
    let template = serde_json::from_slice(&contents)
        .map_err(|error| AppError::InvalidBenchmark.with_source(error))?;
    Ok((root, template))
}

async fn inspect_template_file(
    root: &std::path::Path,
    file: &BenchmarkImportFile,
) -> Result<u64, &'static str> {
    if !safe_relative_path(&file.path) || !safe_relative_path(&file.source) {
        return Err("unsafe_path");
    }
    let source = root.join(&file.source);
    let metadata = tokio::fs::symlink_metadata(&source)
        .await
        .map_err(|_| "missing_file")?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err("unsafe_path");
    }
    if metadata.len() > MAX_ASSET_BYTES {
        return Err("file_too_large");
    }
    let canonical = tokio::fs::canonicalize(source)
        .await
        .map_err(|_| "missing_file")?;
    if !canonical.starts_with(root) {
        return Err("unsafe_path");
    }
    Ok(metadata.len())
}

fn preview_document(template: &BenchmarkImportTemplate) -> BenchmarkDocument {
    BenchmarkDocument {
        runner: template.runner.clone(),
        schema_version: template.schema_version,
        name: template.name.clone(),
        description: template.description.clone(),
        tag_id: Some("preview".to_string()),
        source: template.source.clone(),
        cases: template
            .cases
            .iter()
            .map(|case| BenchmarkCase {
                name: case.name.clone(),
                prompt: case.prompt.clone(),
                timeout_minutes: case.timeout_minutes,
                input_files: case.input_files.iter().map(preview_file).collect(),
                checks: case.checks.iter().map(preview_check).collect(),
            })
            .collect(),
    }
}

fn preview_file(file: &BenchmarkImportFile) -> BenchmarkFile {
    BenchmarkFile {
        path: file.path.clone(),
        asset_id: "pending".to_string(),
    }
}

fn preview_check(check: &BenchmarkImportCheck) -> BenchmarkCheck {
    match check {
        BenchmarkImportCheck::Answer { expected } => BenchmarkCheck::Answer {
            expected: expected.clone(),
        },
        BenchmarkImportCheck::FileExists { path } => {
            BenchmarkCheck::FileExists { path: path.clone() }
        }
        BenchmarkImportCheck::FileText { path, expected } => BenchmarkCheck::FileText {
            path: path.clone(),
            expected: expected.clone(),
        },
        BenchmarkImportCheck::FileJson { path, expected } => BenchmarkCheck::FileJson {
            path: path.clone(),
            expected: expected.clone(),
        },
        BenchmarkImportCheck::Python { script } => BenchmarkCheck::Python {
            script: preview_file(script),
        },
    }
}

fn validate_tag_fields(name: &str, icon: &str) -> Result<(), AppError> {
    if name.trim().is_empty()
        || name.trim().chars().count() > 40
        || icon.is_empty()
        || icon.len() > 80
        || !icon.bytes().all(|c| c.is_ascii_alphanumeric())
    {
        Err(AppError::InvalidBenchmark)
    } else {
        Ok(())
    }
}

fn validate_id(id: &str) -> Result<(), AppError> {
    if id.is_empty() || id.len() > 200 {
        Err(AppError::InvalidBenchmark)
    } else {
        Ok(())
    }
}

/// Timestamp plus process-local sequence avoids coupling business identifiers to SQL row ids.
fn new_id(prefix: &str) -> Result<String, AppError> {
    Ok(format!(
        "{prefix}-{}-{}",
        now_ms()?,
        IDENTIFIER_SEQUENCE.fetch_add(1, Ordering::Relaxed)
    ))
}

#[cfg(test)]
mod tests;
