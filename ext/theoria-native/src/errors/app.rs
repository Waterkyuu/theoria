use serde::Serialize;
use std::path::PathBuf;

use crate::i18n;
use crate::models::domain::benchmark::BenchmarkValidationIssue;

#[derive(Debug, Clone)]
pub(crate) enum AppError {
    Caused {
        /// Stable category used by the desktop and recovery policies.
        category: Box<Self>,
        /// Private diagnostic retained only on the Rust side.
        source: std::sync::Arc<dyn std::error::Error + Send + Sync>,
    },
    ClaudeNotInstalled,
    ClaudeProbeFailed,
    ClaudeProtocolFailed,
    ClaudeTaskFailed,
    ClaudeTimedOut,
    CodexProbeFailed,
    CodexProtocolFailed,
    CodexTaskFailed,
    CodexModelUnavailable,
    CodexTimedOut,
    OpenCodeNotInstalled,
    OpenCodeProbeFailed,
    OpenCodeProtocolFailed,
    OpenCodeTaskFailed,
    OpenCodeTimedOut,
    ProcessProbeFailed,
    WorkBuddyNotInstalled,
    WorkBuddyConfigReadFailed,
    WorkBuddyProbeFailed,
    WorkBuddyProtocolFailed,
    WorkBuddyTaskFailed,
    WorkBuddyTimedOut,
    InvalidQuery,
    InvalidWorkspace,
    WorkspaceDatabaseFailed,
    WorkspaceFilesystemFailed,
    SkillGitBusy,
    SkillGitCancelled,
    SkillGitTimedOut,
    InvalidSkill,
    SkillDatabaseFailed,
    SkillFilesystemFailed,
    TaskDatabaseFailed,
    InvalidTask,
    InvalidBenchmark,
    BenchmarkValidationFailed(Vec<BenchmarkValidationIssue>),
    BenchmarkDatabaseFailed,
    BenchmarkNotFound,
    BenchmarkConflict,
    BenchmarkMountRequired,
    BenchmarkReadOnly,
    BenchmarkAssetUnavailable,
    BenchmarkVerifierUnavailable,

    TaskNotFound,
    TaskPreparationFailed,
    TaskResultFailed,
    UnsafeWorkspaceLink(PathBuf),
    WorkerFailed,
}

impl AppError {
    /// Retain the original boundary failure without disclosing it through NSH.
    pub(crate) fn with_source(
        self,
        source: impl std::error::Error + Send + Sync + 'static,
    ) -> Self {
        Self::Caused {
            category: Box::new(self),
            source: std::sync::Arc::new(source),
        }
    }

    /// Business decisions use the category, independently of platform diagnostics.
    pub(crate) fn kind(&self) -> &Self {
        match self {
            Self::Caused { category, .. } => category.kind(),
            other => other,
        }
    }
}

impl std::error::Error for AppError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Caused { source, .. } => Some(source.as_ref()),
            _ => None,
        }
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&DisplayError::from(self.clone()).message)
    }
}

impl PartialEq for AppError {
    fn eq(&self, other: &Self) -> bool {
        match (self.kind(), other.kind()) {
            (Self::BenchmarkValidationFailed(a), Self::BenchmarkValidationFailed(b)) => a == b,
            (Self::UnsafeWorkspaceLink(a), Self::UnsafeWorkspaceLink(b)) => a == b,
            (a, b) => std::mem::discriminant(a) == std::mem::discriminant(b),
        }
    }
}

impl Eq for AppError {}

/// Stable, redacted error for the desktop and persisted task results.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DisplayError {
    /// Machine-readable category used by the desktop.
    pub(crate) code: &'static str,
    /// Safe user-facing explanation without local paths or process details.
    pub(crate) message: String,
    /// Optional typed context used by a matching product surface.
    pub(crate) details: Option<DisplayErrorDetails>,
}

/// Bounded product-specific context that is safe to expose to the desktop UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum DisplayErrorDetails {
    /// Field-addressable Benchmark publication failures.
    BenchmarkValidation {
        /// Stable field paths and validation codes produced by the domain model.
        issues: Vec<BenchmarkValidationIssue>,
    },
}

impl From<AppError> for DisplayError {
    fn from(error: AppError) -> Self {
        Self::from_app_error(error, i18n::current_locale())
    }
}

impl DisplayError {
    fn from_app_error(error: AppError, locale: &str) -> Self {
        let code = match error {
            AppError::Caused { category, .. } => return Self::from_app_error(*category, locale),
            AppError::ClaudeNotInstalled => "CLAUDE_NOT_INSTALLED",
            AppError::ClaudeProbeFailed => "CLAUDE_PROBE_FAILED",
            AppError::ClaudeProtocolFailed => "CLAUDE_PROTOCOL_FAILED",
            AppError::ClaudeTaskFailed => "CLAUDE_TASK_FAILED",
            AppError::ClaudeTimedOut => "CLAUDE_TIMED_OUT",
            AppError::CodexProbeFailed => "CODEX_PROBE_FAILED",
            AppError::CodexProtocolFailed => "CODEX_PROTOCOL_FAILED",
            AppError::CodexTaskFailed => "CODEX_TASK_FAILED",
            AppError::CodexModelUnavailable => "CODEX_MODEL_UNAVAILABLE",
            AppError::CodexTimedOut => "CODEX_TIMED_OUT",
            AppError::OpenCodeNotInstalled => "OPENCODE_NOT_INSTALLED",
            AppError::OpenCodeProbeFailed => "OPENCODE_PROBE_FAILED",
            AppError::OpenCodeProtocolFailed => "OPENCODE_PROTOCOL_FAILED",
            AppError::OpenCodeTaskFailed => "OPENCODE_TASK_FAILED",
            AppError::OpenCodeTimedOut => "OPENCODE_TIMED_OUT",
            AppError::ProcessProbeFailed => "PROCESS_PROBE_FAILED",
            AppError::WorkBuddyNotInstalled => "WORKBUDDY_NOT_INSTALLED",
            AppError::WorkBuddyConfigReadFailed => "WORKBUDDY_CONFIG_READ_FAILED",
            AppError::WorkBuddyProbeFailed => "WORKBUDDY_PROBE_FAILED",
            AppError::WorkBuddyProtocolFailed => "WORKBUDDY_PROTOCOL_FAILED",
            AppError::WorkBuddyTaskFailed => "WORKBUDDY_TASK_FAILED",
            AppError::WorkBuddyTimedOut => "WORKBUDDY_TIMED_OUT",
            AppError::InvalidQuery => "INVALID_QUERY",
            AppError::InvalidWorkspace => "INVALID_WORKSPACE",
            AppError::WorkspaceDatabaseFailed => "WORKSPACE_DATABASE_FAILED",
            AppError::WorkspaceFilesystemFailed => "WORKSPACE_FILESYSTEM_FAILED",
            AppError::SkillGitBusy => "SKILL_GIT_BUSY",
            AppError::SkillGitCancelled => "SKILL_GIT_CANCELLED",
            AppError::SkillGitTimedOut => "SKILL_GIT_TIMED_OUT",
            AppError::InvalidSkill => "INVALID_SKILL",
            AppError::SkillDatabaseFailed => "SKILL_DATABASE_FAILED",
            AppError::SkillFilesystemFailed => "SKILL_FILESYSTEM_FAILED",
            AppError::TaskDatabaseFailed => "TASK_DATABASE_FAILED",
            AppError::InvalidBenchmark => "INVALID_BENCHMARK",
            AppError::BenchmarkValidationFailed(_) => "BENCHMARK_VALIDATION_FAILED",
            AppError::BenchmarkDatabaseFailed => "BENCHMARK_DATABASE_FAILED",
            AppError::BenchmarkNotFound => "BENCHMARK_NOT_FOUND",
            AppError::BenchmarkConflict => "BENCHMARK_CONFLICT",
            AppError::BenchmarkMountRequired => "BENCHMARK_MOUNT_REQUIRED",
            AppError::BenchmarkReadOnly => "BENCHMARK_READ_ONLY",
            AppError::BenchmarkAssetUnavailable => "BENCHMARK_ASSET_UNAVAILABLE",
            AppError::BenchmarkVerifierUnavailable => "BENCHMARK_VERIFIER_UNAVAILABLE",
            AppError::InvalidTask => "INVALID_TASK",
            AppError::TaskNotFound => "TASK_NOT_FOUND",
            AppError::TaskPreparationFailed => "TASK_PREPARATION_FAILED",
            AppError::TaskResultFailed => "TASK_RESULT_FAILED",
            AppError::UnsafeWorkspaceLink(_) => "UNSAFE_WORKSPACE_LINK",
            AppError::WorkerFailed => "WORKER_FAILED",
        };
        let details = match error {
            AppError::BenchmarkValidationFailed(issues) => {
                Some(DisplayErrorDetails::BenchmarkValidation { issues })
            }
            _ => None,
        };

        Self {
            code,
            message: i18n::ERRORS.translate(locale, &format!("errors.{code}"), &[]),
            details,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{AppError, DisplayError};

    #[test]
    fn translates_a_display_error_to_english() {
        let error = DisplayError::from_app_error(AppError::TaskNotFound, "en-US");

        assert_eq!(error.code, "TASK_NOT_FOUND");
        assert_eq!(error.message, "The requested task was not found");
    }

    #[test]
    fn translates_a_display_error_to_chinese() {
        let error = DisplayError::from_app_error(AppError::TaskNotFound, "zh-CN");

        assert_eq!(error.code, "TASK_NOT_FOUND");
        assert_eq!(error.message, "未找到对应的任务记录");
    }

    #[test]
    fn keeps_local_paths_out_of_translated_workspace_errors() {
        let error = DisplayError::from_app_error(
            AppError::UnsafeWorkspaceLink("/private/workspace/links/secret".into()),
            "zh-CN",
        );

        assert_eq!(error.code, "UNSAFE_WORKSPACE_LINK");
        assert_eq!(error.message, "Workspace 中的符号链接超出来源目录");
    }

    #[test]
    fn native_error_catalogs_have_matching_nonempty_translations() {
        let english: std::collections::BTreeMap<String, String> =
            serde_json::from_str(include_str!("../config/locales/en-US.json"))
                .expect("Valid error catalog");
        let chinese: std::collections::BTreeMap<String, String> =
            serde_json::from_str(include_str!("../config/locales/zh-CN.json"))
                .expect("Valid error catalog");
        assert!(english.keys().eq(chinese.keys()));
        for text in english.values().chain(chinese.values()) {
            assert!(!text.is_empty());
        }
    }

    #[test]
    fn identifies_a_missing_rerun_mount_separately_from_a_write_conflict() {
        let error = DisplayError::from_app_error(AppError::BenchmarkMountRequired, "en-US");

        assert_eq!(error.code, "BENCHMARK_MOUNT_REQUIRED");
        assert_eq!(
            error.message,
            "This historical Benchmark must be mounted before it can be rerun"
        );
    }

    #[test]
    fn preserves_benchmark_validation_paths_in_display_details() {
        let error = DisplayError::from_app_error(
            AppError::BenchmarkValidationFailed(vec![
                crate::models::domain::benchmark::BenchmarkValidationIssue {
                    field: "cases.2.prompt".to_string(),
                    code: "invalid_prompt",
                },
            ]),
            "en-US",
        );

        assert_eq!(error.code, "BENCHMARK_VALIDATION_FAILED");
        let value = serde_json::to_value(error).expect("Display error should serialize");
        assert_eq!(value["details"]["issues"][0]["field"], "cases.2.prompt");
    }
}

#[test]
fn database_cause_stays_private() {
    use std::error::Error;
    let cause = sea_orm::DbErr::Custom("private path".into());
    let error = AppError::TaskDatabaseFailed.with_source(cause);
    assert!(error.source().unwrap().is::<sea_orm::DbErr>());
    let display = DisplayError::from(error);
    assert_eq!(display.code, "TASK_DATABASE_FAILED");
    assert!(
        !serde_json::to_string(&display)
            .unwrap()
            .contains("private path")
    );
}
