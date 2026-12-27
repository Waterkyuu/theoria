//! Deterministic check evaluation and persisted measurement projection.
use crate::errors::AppError;
use crate::libs::benchmark_verifier::BenchmarkVerifier;
use crate::models::domain::benchmark::{BenchmarkCheck, safe_asset_id, safe_relative_path};
use crate::models::domain::benchmark_task::{
    BenchmarkEvaluationCheck, BenchmarkEvaluationReport, BenchmarkExecutionMetrics,
    BenchmarkTokenUsage, BenchmarkToolCall,
};
use std::path::{Path, PathBuf};

/// Runs deterministic built-in checks against one immutable execution workspace.
pub(super) fn evaluate_checks(
    checks: &[BenchmarkCheck],
    response: &str,
    workspace: &Path,
    asset_directory: &Path,
    verifier: &dyn BenchmarkVerifier,
) -> Result<BenchmarkEvaluationReport, AppError> {
    let mut results = Vec::with_capacity(checks.len());
    for check in checks {
        let result = match check {
            BenchmarkCheck::Answer { expected } => BenchmarkEvaluationCheck {
                kind: "answer".into(),
                path: None,
                passed: response.trim() == expected.trim(),
                message: if response.trim() == expected.trim() {
                    "answer_matched"
                } else {
                    "answer_mismatch"
                }
                .into(),
            },
            BenchmarkCheck::FileExists { path } => {
                let exists = checked_output_file(workspace, path)?.is_some();
                BenchmarkEvaluationCheck {
                    kind: "file_exists".into(),
                    path: Some(path.clone()),
                    passed: exists,
                    message: if exists {
                        "file_exists"
                    } else {
                        "file_missing"
                    }
                    .into(),
                }
            }
            BenchmarkCheck::FileText { path, expected } => {
                let actual = checked_output_file(workspace, path)?
                    .map(std::fs::read_to_string)
                    .transpose()
                    .map_err(|error| AppError::BenchmarkAssetUnavailable.with_source(error))?;
                let passed = actual.as_deref() == Some(expected);
                BenchmarkEvaluationCheck {
                    kind: "file_text".into(),
                    path: Some(path.clone()),
                    passed,
                    message: if passed {
                        "text_matched"
                    } else {
                        "text_mismatch"
                    }
                    .into(),
                }
            }
            BenchmarkCheck::FileJson { path, expected } => {
                let expected: serde_json::Value = serde_json::from_str(expected)
                    .map_err(|error| AppError::InvalidBenchmark.with_source(error))?;
                let actual = checked_output_file(workspace, path)?
                    .map(std::fs::read_to_string)
                    .transpose()
                    .map_err(|error| AppError::BenchmarkAssetUnavailable.with_source(error))?
                    .map(|value| serde_json::from_str::<serde_json::Value>(&value))
                    .transpose()
                    .ok()
                    .flatten();
                let passed = actual.as_ref() == Some(&expected);
                BenchmarkEvaluationCheck {
                    kind: "file_json".into(),
                    path: Some(path.clone()),
                    passed,
                    message: if passed {
                        "json_matched"
                    } else {
                        "json_mismatch"
                    }
                    .into(),
                }
            }
            BenchmarkCheck::Python { script } => {
                if !safe_asset_id(&script.asset_id) {
                    return Err(AppError::BenchmarkAssetUnavailable);
                }
                let report =
                    verifier.evaluate(&asset_directory.join(&script.asset_id), workspace)?;
                results.extend(report.checks);
                continue;
            }
        };
        results.push(result);
    }
    Ok(BenchmarkEvaluationReport {
        rewards: None,
        runner_version: None,
        task_checksum: None,
        passed: results.iter().all(|check| check.passed),
        checks: results,
    })
}

/// Resolves only regular files contained by the execution workspace.
fn checked_output_file(workspace: &Path, relative: &str) -> Result<Option<PathBuf>, AppError> {
    if !safe_relative_path(relative) {
        return Err(AppError::InvalidBenchmark);
    }
    let path = workspace.join(relative);
    let metadata = match std::fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(AppError::BenchmarkAssetUnavailable.with_source(error)),
    };
    if !metadata.is_file() || metadata.file_type().is_symlink() || metadata.len() > 1024 * 1024 {
        return Err(AppError::BenchmarkAssetUnavailable);
    }
    let root = std::fs::canonicalize(workspace)
        .map_err(|error| AppError::BenchmarkAssetUnavailable.with_source(error))?;
    let canonical = std::fs::canonicalize(&path)
        .map_err(|error| AppError::BenchmarkAssetUnavailable.with_source(error))?;
    if !canonical.starts_with(root) {
        return Err(AppError::BenchmarkAssetUnavailable);
    }
    Ok(Some(canonical))
}

/// Converts source runtime measurements into the stable Benchmark persistence contract.
pub(super) fn execution_metrics(
    metrics: &crate::models::domain::agent_run::AgentRunMetrics,
) -> BenchmarkExecutionMetrics {
    BenchmarkExecutionMetrics {
        cost_nano_usd: None,
        runtime: None,
        total_duration_ms: u64::try_from(metrics.total_duration.as_millis()).unwrap_or(u64::MAX),
        time_to_first_token_ms: metrics
            .time_to_first_token
            .map(|value| u64::try_from(value.as_millis()).unwrap_or(u64::MAX)),
        token_usage: metrics
            .token_usage
            .as_ref()
            .map(|usage| BenchmarkTokenUsage {
                total_tokens: usage.total_tokens,
                input_tokens: usage.input_tokens,
                cached_input_tokens: usage.cached_input_tokens,
                cache_write_input_tokens: usage.cache_write_input_tokens,
                output_tokens: usage.output_tokens,
                reasoning_output_tokens: usage.reasoning_output_tokens,
            }),
        tool_call_count: u64::try_from(metrics.tool_calls.len()).unwrap_or(u64::MAX),
        tool_calls: metrics
            .tool_calls
            .iter()
            .map(|call| BenchmarkToolCall {
                name: call.name.clone(),
                arguments: call.arguments.clone(),
                result: call.result.clone(),
                status: Some(call.status.clone()),
                duration_ms: u64::try_from(call.duration.as_millis()).unwrap_or(u64::MAX),
            })
            .collect(),
    }
}
