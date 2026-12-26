use serde::Serialize;
use std::path::PathBuf;

use crate::domain::benchmark::BenchmarkValidationIssue;
use crate::i18n;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum AppError {
    ClaudeNotInstalled,
    ClaudeProbeFailed,
    ClaudeProtocolFailed,
    ClaudeNeedsInput,
    ClaudeTaskFailed,
    ClaudeTimedOut,
    CodexProbeFailed,
    CodexProtocolFailed,
    CodexNeedsInput,
    CodexTaskFailed,
    CodexModelUnavailable,
    CodexTimedOut,
    OpenCodeNotInstalled,
    OpenCodeProbeFailed,
    OpenCodeProtocolFailed,
    OpenCodeNeedsInput,
    OpenCodeTaskFailed,
    OpenCodeTimedOut,
    ProcessProbeFailed,
    WorkBuddyNotInstalled,
    WorkBuddyConfigReadFailed,
    WorkBuddyProbeFailed,
    WorkBuddyProtocolFailed,
    WorkBuddyNeedsInput,
    WorkBuddyTaskFailed,
    WorkBuddyTimedOut,
    InvalidQuery,
    InvalidWorkspace,
    WorkspaceDatabaseFailed,
    WorkspaceFilesystemFailed,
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
        let code = match &error {
            AppError::ClaudeNotInstalled => "CLAUDE_NOT_INSTALLED",
            AppError::ClaudeProbeFailed => "CLAUDE_PROBE_FAILED",
            AppError::ClaudeProtocolFailed => "CLAUDE_PROTOCOL_FAILED",
            AppError::ClaudeNeedsInput => "CLAUDE_NEEDS_INPUT",
            AppError::ClaudeTaskFailed => "CLAUDE_TASK_FAILED",
            AppError::ClaudeTimedOut => "CLAUDE_TIMED_OUT",
            AppError::CodexProbeFailed => "CODEX_PROBE_FAILED",
            AppError::CodexProtocolFailed => "CODEX_PROTOCOL_FAILED",
            AppError::CodexNeedsInput => "CODEX_NEEDS_INPUT",
            AppError::CodexTaskFailed => "CODEX_TASK_FAILED",
            AppError::CodexModelUnavailable => "CODEX_MODEL_UNAVAILABLE",
            AppError::CodexTimedOut => "CODEX_TIMED_OUT",
            AppError::OpenCodeNotInstalled => "OPENCODE_NOT_INSTALLED",
            AppError::OpenCodeProbeFailed => "OPENCODE_PROBE_FAILED",
            AppError::OpenCodeProtocolFailed => "OPENCODE_PROTOCOL_FAILED",
            AppError::OpenCodeNeedsInput => "OPENCODE_NEEDS_INPUT",
            AppError::OpenCodeTaskFailed => "OPENCODE_TASK_FAILED",
            AppError::OpenCodeTimedOut => "OPENCODE_TIMED_OUT",
            AppError::ProcessProbeFailed => "PROCESS_PROBE_FAILED",
            AppError::WorkBuddyNotInstalled => "WORKBUDDY_NOT_INSTALLED",
            AppError::WorkBuddyConfigReadFailed => "WORKBUDDY_CONFIG_READ_FAILED",
            AppError::WorkBuddyProbeFailed => "WORKBUDDY_PROBE_FAILED",
            AppError::WorkBuddyProtocolFailed => "WORKBUDDY_PROTOCOL_FAILED",
            AppError::WorkBuddyNeedsInput => "WORKBUDDY_NEEDS_INPUT",
            AppError::WorkBuddyTaskFailed => "WORKBUDDY_TASK_FAILED",
            AppError::WorkBuddyTimedOut => "WORKBUDDY_TIMED_OUT",
            AppError::InvalidQuery => "INVALID_QUERY",
            AppError::InvalidWorkspace => "INVALID_WORKSPACE",
            AppError::WorkspaceDatabaseFailed => "WORKSPACE_DATABASE_FAILED",
            AppError::WorkspaceFilesystemFailed => "WORKSPACE_FILESYSTEM_FAILED",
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
            serde_json::from_str(include_str!("../../../locales/errors.en.json"))
                .expect("Valid error catalog");
        let chinese: std::collections::BTreeMap<String, String> =
            serde_json::from_str(include_str!("../../../locales/errors.zh-CN.json"))
                .expect("Valid error catalog");
        assert!(english.keys().eq(chinese.keys()));
        assert!(english
            .values()
            .chain(chinese.values())
            .all(|text| !text.is_empty()));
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
                crate::domain::benchmark::BenchmarkValidationIssue {
                    field: "cases.2.prompt".to_string(),
                    code: "invalid_prompt",
                },
            ]),
            "en-US",
        );

        assert_eq!(error.code, "BENCHMARK_VALIDATION_FAILED");
        assert_eq!(
            serde_json::to_value(error).expect("Display error should serialize")["details"]
                ["issues"][0]["field"],
            "cases.2.prompt"
        );
    }
}
