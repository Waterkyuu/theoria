use super::claude::activity::{
    claude_context_usage_from_jsonl, claude_status_from_jsonl, transcript_title_from_jsonl,
};
use super::codex::activity::{
    codex_context_usage_from_jsonl, codex_status_from_jsonl, codex_titles_by_rollout_path,
};
use super::opencode::activity::opencode_activities_from_database;
use super::workbuddy::activity::{latest_workbuddy_snapshot, workbuddy_activities_from_snapshot};
use crate::libs::process::AgentProcessStates;
use crate::models::domain::agent_activity::AgentActivity;
use crate::models::domain::agent_kind::AgentKind;
use std::cmp::Reverse;
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::fs::{self, File};
use std::hash::{Hash, Hasher};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_BOARD_ACTIVITIES: usize = 48;
const MAX_SCAN_ENTRIES: usize = 10_000;
const MAX_TRANSCRIPTS_PER_PRODUCT: usize = 16;
const MAX_TRANSCRIPT_BYTES: u64 = 2 * 1024 * 1024;

/// Allowed local roots used by the passive activity adapter.
#[derive(Debug, Clone, Default)]
pub(crate) struct AgentActivitySourcePaths {
    /// Codex rollout directory documented by the local Codex runtime.
    pub(crate) codex_sessions: Option<PathBuf>,
    /// Codex's local thread index, used read-only so generated titles stay product-owned.
    pub(crate) codex_state_db: Option<PathBuf>,
    /// Claude Code transcript directory documented by Claude Code.
    pub(crate) claude_projects: Option<PathBuf>,
    /// OpenCode's documented local data directory containing its session database.
    pub(crate) opencode_data: Option<PathBuf>,
    /// OpenCode's local models.dev cache, used only when a session model has a known limit.
    pub(crate) opencode_models: Option<PathBuf>,
    /// CodeBuddy transcript directory used by WorkBuddy's bundled Agent runtime.
    pub(crate) codebuddy_projects: Option<PathBuf>,
    /// WorkBuddy Chromium Local Storage directory containing conversation status snapshots.
    pub(crate) workbuddy_local_storage: Option<PathBuf>,
}

/// Abstracts read-only task discovery for the activity monitor and deterministic tests.
pub(crate) trait AgentActivityAdapter {
    fn list_activities(&self, processes: AgentProcessStates) -> Vec<AgentActivity>;
    fn watch_paths(&self) -> Vec<PathBuf>;
}

/// Reads bounded structured task records written by supported local Agent products.
#[derive(Debug, Clone)]
pub(crate) struct SystemAgentActivityAdapter {
    /// Product-owned roots selected from the current user's home directory.
    sources: AgentActivitySourcePaths,
}

impl Default for SystemAgentActivityAdapter {
    fn default() -> Self {
        let sources = dirs::home_dir().map_or_else(AgentActivitySourcePaths::default, |home| {
            let codex_root = home.join(".codex");
            AgentActivitySourcePaths {
                codex_sessions: Some(codex_root.join("sessions")),
                codex_state_db: Some(codex_root.join("state_5.sqlite")),
                claude_projects: Some(home.join(".claude").join("projects")),
                opencode_data: Some(home.join(".local").join("share").join("opencode")),
                opencode_models: Some(home.join(".cache").join("opencode").join("models.json")),
                codebuddy_projects: Some(home.join(".codebuddy").join("projects")),
                workbuddy_local_storage: Some(
                    home.join(".workbuddy-ai")
                        .join("app")
                        .join("session")
                        .join("Local Storage")
                        .join("leveldb"),
                ),
            }
        });
        Self { sources }
    }
}

impl AgentActivityAdapter for SystemAgentActivityAdapter {
    /// Collects recent tasks while keeping prompts, output, paths, and source identifiers private.
    fn list_activities(&self, processes: AgentProcessStates) -> Vec<AgentActivity> {
        let mut activities = Vec::new();
        self.collect_transcripts(
            &mut activities,
            self.sources.codex_sessions.as_deref(),
            AgentKind::Codex,
            processes.codex,
        );
        self.collect_transcripts(
            &mut activities,
            self.sources.claude_projects.as_deref(),
            AgentKind::Claude,
            processes.claude,
        );
        if let Some(path) = self.sources.opencode_data.as_deref() {
            activities.extend(opencode_activities_from_database(
                &path.join("opencode.db"),
                self.sources.opencode_models.as_deref(),
                processes.opencode,
            ));
        }
        self.collect_transcripts(
            &mut activities,
            self.sources.codebuddy_projects.as_deref(),
            AgentKind::WorkBuddy,
            processes.workbuddy,
        );

        if let Some(path) = self.sources.workbuddy_local_storage.as_deref() {
            if let Some((snapshot, updated_at_ms)) = latest_workbuddy_snapshot(path) {
                let titles = self
                    .sources
                    .codebuddy_projects
                    .as_deref()
                    .map(transcript_titles_by_file_stem)
                    .unwrap_or_default();
                activities.extend(workbuddy_activities_from_snapshot(
                    &snapshot,
                    updated_at_ms,
                    &titles,
                ));
            }
        }

        activities.sort_by(|left, right| {
            right
                .updated_at_ms
                .cmp(&left.updated_at_ms)
                .then_with(|| left.id.cmp(&right.id))
        });
        activities.dedup_by(|left, right| left.id == right.id);
        activities.truncate(MAX_BOARD_ACTIVITIES);
        activities
    }

    /// Returns only existing product-owned directories suitable for native watching.
    fn watch_paths(&self) -> Vec<PathBuf> {
        let mut paths: Vec<_> = [
            self.sources.codex_sessions.as_ref(),
            self.sources.claude_projects.as_ref(),
            self.sources.opencode_data.as_ref(),
            self.sources.codebuddy_projects.as_ref(),
            self.sources.workbuddy_local_storage.as_ref(),
        ]
        .into_iter()
        .flatten()
        .filter(|path| fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_dir()))
        .cloned()
        .collect();
        if let Some(parent) = self
            .sources
            .opencode_models
            .as_deref()
            .and_then(Path::parent)
            .filter(|path| fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_dir()))
        {
            paths.push(parent.to_path_buf());
        }
        paths
    }
}

impl SystemAgentActivityAdapter {
    /// Adds the latest bounded transcripts from one product root to the shared snapshot.
    fn collect_transcripts(
        &self,
        activities: &mut Vec<AgentActivity>,
        root: Option<&Path>,
        agent: AgentKind,
        process_running: bool,
    ) {
        let Some(root) = root else {
            return;
        };
        let paths = recent_jsonl_files(root);
        // Codex writes generated and manually renamed titles to its thread index, not rollouts.
        let mut titles = if agent == AgentKind::Codex {
            self.sources
                .codex_state_db
                .as_deref()
                .map(|database| codex_titles_by_rollout_path(database, &paths))
                .unwrap_or_default()
        } else {
            HashMap::new()
        };
        for path in paths {
            if let Some(activity) =
                activity_from_transcript(&path, agent, process_running, titles.remove(&path))
            {
                activities.push(activity);
            }
        }
    }
}

/// Reads one bounded transcript tail and returns a privacy-safe latest-task summary.
fn activity_from_transcript(
    path: &Path,
    agent: AgentKind,
    process_running: bool,
    title: Option<String>,
) -> Option<AgentActivity> {
    let contents = read_bounded_file_tail(path)?;
    // Product metadata wins; transcript text is the readable fallback for products without titles.
    let title = title.or_else(|| transcript_title_from_jsonl(&contents));
    let status = match agent {
        AgentKind::Codex => codex_status_from_jsonl(&contents, process_running),
        AgentKind::Claude | AgentKind::WorkBuddy => {
            claude_status_from_jsonl(&contents, process_running)
        }
        AgentKind::OpenCode => None,
    }?;
    let context_usage = match agent {
        AgentKind::Codex => codex_context_usage_from_jsonl(&contents),
        AgentKind::Claude => claude_context_usage_from_jsonl(&contents),
        AgentKind::OpenCode | AgentKind::WorkBuddy => None,
    };
    let updated_at_ms = fs::symlink_metadata(path)
        .ok()?
        .modified()
        .ok()
        .and_then(system_time_millis)?;

    Some(AgentActivity {
        id: opaque_activity_id(agent, &path.to_string_lossy()),
        title,
        agent,
        status,
        updated_at_ms,
        context_usage,
    })
}

/// Keeps task cards compact and rejects XML-wrapped system or slash-command messages.
pub(super) fn readable_transcript_title(text: &str) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty()
        || ["<system-reminder", "<command-name", "<local-command"]
            .iter()
            .any(|prefix| trimmed.starts_with(prefix))
    {
        return None;
    }
    let compact_title = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
    Some(compact_title.chars().take(120).collect())
}

/// Maps WorkBuddy session IDs to readable transcript titles for its separate status snapshot.
fn transcript_titles_by_file_stem(root: &Path) -> HashMap<String, String> {
    recent_jsonl_files(root)
        .into_iter()
        .filter_map(|path| {
            let session_id = path.file_stem()?.to_str()?.to_string();
            let title = transcript_title_from_jsonl(&read_bounded_file_tail(&path)?)?;
            Some((session_id, title))
        })
        .collect()
}

/// Recursively collects only the newest bounded JSONL files below one trusted product root.
fn recent_jsonl_files(root: &Path) -> Vec<PathBuf> {
    if !fs::symlink_metadata(root).is_ok_and(|metadata| metadata.is_dir()) {
        return Vec::new();
    }
    let mut pending = vec![root.to_path_buf()];
    let mut files = Vec::new();
    let mut visited_entries = 0;

    while let Some(directory) = pending.pop() {
        let Ok(entries) = fs::read_dir(directory) else {
            continue;
        };
        for entry in entries.flatten() {
            visited_entries += 1;
            if visited_entries > MAX_SCAN_ENTRIES {
                break;
            }
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() {
                continue;
            }
            if file_type.is_dir() {
                pending.push(entry.path());
            } else if file_type.is_file()
                && entry
                    .path()
                    .extension()
                    .and_then(|extension| extension.to_str())
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("jsonl"))
            {
                let modified = entry
                    .metadata()
                    .ok()
                    .and_then(|metadata| metadata.modified().ok())
                    .and_then(system_time_millis)
                    .unwrap_or_default();
                files.push((modified, entry.path()));
            }
        }
        if visited_entries > MAX_SCAN_ENTRIES {
            break;
        }
    }

    files.sort_by_key(|item| Reverse(item.0));
    files.truncate(MAX_TRANSCRIPTS_PER_PRODUCT);
    files.into_iter().map(|(_, path)| path).collect()
}

/// Reads at most the final two MiB so a growing transcript cannot allocate without bound.
fn read_bounded_file_tail(path: &Path) -> Option<String> {
    let metadata = fs::symlink_metadata(path).ok()?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return None;
    }
    let mut file = File::open(path).ok()?;
    let start = metadata.len().saturating_sub(MAX_TRANSCRIPT_BYTES);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = Vec::with_capacity(
        usize::try_from(metadata.len().saturating_sub(start)).unwrap_or_default(),
    );
    file.take(MAX_TRANSCRIPT_BYTES)
        .read_to_end(&mut bytes)
        .ok()?;
    if start > 0 {
        // The byte limit can split a UTF-8 character in the discarded partial record.
        let first_newline = bytes.iter().position(|byte| *byte == b'\n')?;
        bytes.drain(..=first_newline);
    }
    String::from_utf8(bytes).ok()
}

/// Converts a filesystem timestamp to the bounded Unix-millisecond representation.
pub(super) fn system_time_millis(time: SystemTime) -> Option<u64> {
    let millis = time.duration_since(UNIX_EPOCH).ok()?.as_millis();
    u64::try_from(millis).ok()
}

/// Hashes a sensitive source identifier into an opaque product-scoped display identifier.
pub(super) fn opaque_activity_id(agent: AgentKind, source_id: &str) -> String {
    let mut hasher = DefaultHasher::new();
    source_id.hash(&mut hasher);
    format!("{}-{:016x}", agent.as_str(), hasher.finish())
}

#[cfg(test)]
mod tests {
    use super::{
        AgentActivityAdapter, AgentActivitySourcePaths, SystemAgentActivityAdapter,
        activity_from_transcript, claude_status_from_jsonl, codex_status_from_jsonl,
        opencode_activities_from_database, workbuddy_activities_from_snapshot,
    };
    use crate::libs::process::AgentProcessStates;
    use crate::libs::workbuddy::activity::workbuddy_status_from_protocol;
    use crate::models::domain::agent_activity::{AgentActivityStatus, ContextUsage};
    use crate::models::domain::agent_kind::AgentKind;
    use rusqlite::Connection;
    use std::collections::HashMap;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_TEST_DIRECTORY_ID: AtomicU64 = AtomicU64::new(0);

    fn temporary_test_file(name: &str, contents: &str) -> std::path::PathBuf {
        let unique = NEXT_TEST_DIRECTORY_ID.fetch_add(1, Ordering::Relaxed);
        let directory = std::env::temp_dir().join(format!(
            "agent-gauge-activity-{}-{unique}",
            std::process::id()
        ));
        fs::create_dir_all(&directory).expect("temporary activity directory should be writable");
        let path = directory.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("nested transcript directory should be writable");
        }
        fs::write(&path, contents).expect("temporary transcript should be writable");
        path
    }

    #[test]
    fn keeps_complete_events_after_a_split_utf8_character() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("session.jsonl");
        let text = format!(
            "💬{}\ncomplete",
            "x".repeat(super::MAX_TRANSCRIPT_BYTES as usize - 10)
        );
        std::fs::write(&path, text).unwrap();
        assert_eq!(
            super::read_bounded_file_tail(&path).as_deref(),
            Some("complete")
        );
    }

    #[test]
    fn codex_process_without_an_active_turn_has_no_run_status() {
        assert_eq!(codex_status_from_jsonl("", true), None);
    }

    #[test]
    fn codex_recognizes_an_active_turn_when_its_start_is_before_the_bounded_tail() {
        let tail = r#"{"type":"response_item","payload":{"type":"reasoning"}}
{"type":"event_msg","payload":{"type":"agent_message"}}"#;

        assert_eq!(
            codex_status_from_jsonl(tail, true),
            Some(AgentActivityStatus::Running)
        );
    }

    #[test]
    fn codex_uses_turn_events_and_unanswered_user_input() {
        let running = r#"{"type":"event_msg","payload":{"type":"task_started"}}
{"type":"response_item","payload":{"type":"reasoning"}}"#;
        let waiting = format!(
            "{running}\n{}",
            r#"{"type":"response_item","payload":{"type":"function_call","name":"request_user_input","call_id":"call-1"}}"#
        );
        let resumed = format!(
            "{waiting}\n{}",
            r#"{"type":"response_item","payload":{"type":"function_call_output","call_id":"call-1"}}"#
        );
        let completed = format!(
            "{resumed}\n{}",
            r#"{"type":"event_msg","payload":{"type":"task_complete"}}"#
        );

        assert_eq!(
            codex_status_from_jsonl(running, true),
            Some(AgentActivityStatus::Running)
        );
        assert_eq!(
            codex_status_from_jsonl(&waiting, true),
            Some(AgentActivityStatus::Waiting)
        );
        assert_eq!(
            codex_status_from_jsonl(&resumed, true),
            Some(AgentActivityStatus::Running)
        );
        assert_eq!(
            codex_status_from_jsonl(&completed, true),
            Some(AgentActivityStatus::Finish)
        );
    }

    #[test]
    fn codex_uses_official_thread_and_turn_notifications() {
        let waiting_for_approval = r#"{"method":"turn/started","params":{"turn":{"status":"inProgress"}}}
{"method":"thread/status/changed","params":{"status":{"type":"active","activeFlags":["waitingOnApproval"]}}}"#;
        let waiting_for_answer = r#"{"method":"thread/status/changed","params":{"status":{"type":"active","activeFlags":["waitingOnUserInput"]}}}"#;
        let completed = r#"{"method":"turn/completed","params":{"turn":{"status":"completed"}}}"#;
        let failed = r#"{"method":"turn/completed","params":{"turn":{"status":"failed"}}}"#;

        assert_eq!(
            codex_status_from_jsonl(waiting_for_approval, true),
            Some(AgentActivityStatus::Waiting)
        );
        assert_eq!(
            codex_status_from_jsonl(waiting_for_answer, true),
            Some(AgentActivityStatus::Waiting)
        );
        assert_eq!(
            codex_status_from_jsonl(completed, true),
            Some(AgentActivityStatus::Finish)
        );
        assert_eq!(
            codex_status_from_jsonl(failed, true),
            Some(AgentActivityStatus::Error)
        );
    }

    #[test]
    fn codex_interruption_and_disappeared_active_process_are_errors() {
        let interrupted = r#"{"type":"event_msg","payload":{"type":"task_started"}}
{"type":"event_msg","payload":{"type":"turn_aborted"}}"#;
        let unfinished = r#"{"type":"event_msg","payload":{"type":"task_started"}}"#;

        assert_eq!(
            codex_status_from_jsonl(interrupted, true),
            Some(AgentActivityStatus::Error)
        );
        assert_eq!(
            codex_status_from_jsonl(unfinished, false),
            Some(AgentActivityStatus::Error)
        );
    }

    #[test]
    fn claude_uses_prompt_question_stop_and_failure_events() {
        let running = r#"{"type":"user","message":{"role":"user","content":"do work"}}"#;
        let waiting = format!(
            "{running}\n{}",
            r#"{"type":"assistant","message":{"role":"assistant","stop_reason":"tool_use","content":[{"type":"tool_use","id":"tool-1","name":"AskUserQuestion"}]}}"#
        );
        let completed = format!(
            "{running}\n{}",
            r#"{"type":"assistant","message":{"role":"assistant","stop_reason":"end_turn","content":[{"type":"text","text":"done"}]}}"#
        );
        let failed = format!(
            "{running}\n{}",
            r#"{"type":"system","subtype":"api_error"}"#
        );

        assert_eq!(
            claude_status_from_jsonl(running, true),
            Some(AgentActivityStatus::Running)
        );
        assert_eq!(
            claude_status_from_jsonl(&waiting, true),
            Some(AgentActivityStatus::Waiting)
        );
        assert_eq!(
            claude_status_from_jsonl(&completed, true),
            Some(AgentActivityStatus::Finish)
        );
        assert_eq!(
            claude_status_from_jsonl(&failed, true),
            Some(AgentActivityStatus::Error)
        );
    }

    #[test]
    fn claude_uses_official_hook_lifecycle_events() {
        let waiting_for_permission = r#"{"hook_event_name":"UserPromptSubmit"}
{"hook_event_name":"PermissionRequest"}"#;
        let waiting_after_notification =
            r#"{"hook_event_name":"Notification","notification_type":"permission_prompt"}"#;
        let completed = r#"{"hook_event_name":"Stop"}"#;
        let failed = r#"{"hook_event_name":"StopFailure"}"#;

        assert_eq!(
            claude_status_from_jsonl(waiting_for_permission, true),
            Some(AgentActivityStatus::Waiting)
        );
        assert_eq!(
            claude_status_from_jsonl(waiting_after_notification, true),
            Some(AgentActivityStatus::Waiting)
        );
        assert_eq!(
            claude_status_from_jsonl(completed, true),
            Some(AgentActivityStatus::Finish)
        );
        assert_eq!(
            claude_status_from_jsonl(failed, true),
            Some(AgentActivityStatus::Error)
        );
    }

    #[test]
    fn workbuddy_maps_its_protocol_statuses_to_the_board() {
        for status in ["planning", "working", "running", "connecting"] {
            assert_eq!(
                workbuddy_status_from_protocol(status),
                Some(AgentActivityStatus::Running)
            );
        }
        assert_eq!(
            workbuddy_status_from_protocol("pending"),
            Some(AgentActivityStatus::Waiting)
        );
        for status in ["idle", "completed", "archived"] {
            assert_eq!(
                workbuddy_status_from_protocol(status),
                Some(AgentActivityStatus::Finish)
            );
        }
        for status in ["failed", "error", "terminated", "cancelled", "canceled"] {
            assert_eq!(
                workbuddy_status_from_protocol(status),
                Some(AgentActivityStatus::Error)
            );
        }
        assert_eq!(workbuddy_status_from_protocol("deleted"), None);
    }

    #[test]
    fn transcript_activity_exposes_only_an_opaque_local_identifier() {
        let path = temporary_test_file(
            "rollout-private-session-id.jsonl",
            r#"{"type":"event_msg","payload":{"type":"task_started"}}
{"type":"event_msg","payload":{"type":"task_complete"}}"#,
        );

        let activity = activity_from_transcript(&path, AgentKind::Codex, true, None)
            .expect("completed transcript should produce one activity");

        assert_eq!(activity.status, AgentActivityStatus::Finish);
        assert!(activity.id.starts_with("codex-"));
        assert!(!activity.id.contains("private-session-id"));
        assert_eq!(activity.context_usage, None);
        fs::remove_dir_all(path.parent().expect("test file should have a parent"))
            .expect("temporary activity directory should be removable");
    }

    #[test]
    fn codex_activity_uses_the_latest_input_and_model_window() {
        let path = temporary_test_file(
            "codex-context.jsonl",
            r#"{"type":"event_msg","payload":{"type":"task_started"}}
{"type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":12000},"model_context_window":200000}}}
{"type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":45000},"model_context_window":200000}}}"#,
        );

        let activity = activity_from_transcript(&path, AgentKind::Codex, true, None)
            .expect("active Codex transcript should produce one activity");

        assert_eq!(
            activity.context_usage,
            Some(ContextUsage {
                used_tokens: 45_000,
                window_tokens: 200_000,
            })
        );
        fs::remove_dir_all(path.parent().expect("test file should have a parent"))
            .expect("temporary activity directory should be removable");
    }

    #[test]
    fn claude_activity_counts_cached_input_against_the_model_window() {
        let path = temporary_test_file(
            "claude-context.jsonl",
            r#"{"type":"user","message":{"role":"user","content":"Review the authentication flow"}}
{"type":"assistant","message":{"role":"assistant","model":"claude-sonnet-4-6","stop_reason":"end_turn","usage":{"input_tokens":5000,"cache_creation_input_tokens":3000,"cache_read_input_tokens":12000},"content":"Done"}}"#,
        );

        let activity = activity_from_transcript(&path, AgentKind::Claude, true, None)
            .expect("Claude transcript should produce one activity");

        assert_eq!(
            activity.context_usage,
            Some(ContextUsage {
                used_tokens: 20_000,
                window_tokens: 1_000_000,
            })
        );
        fs::remove_dir_all(path.parent().expect("test file should have a parent"))
            .expect("temporary activity directory should be removable");
    }

    #[test]
    fn claude_hides_context_after_switching_to_an_unknown_model() {
        let path = temporary_test_file(
            "claude-unknown-model.jsonl",
            r#"{"type":"assistant","message":{"role":"assistant","model":"claude-sonnet-4-6","usage":{"input_tokens":20000},"content":"First"}}
{"type":"assistant","message":{"role":"assistant","model":"custom-model","usage":{"input_tokens":25000},"content":"Second"}}"#,
        );

        let activity = activity_from_transcript(&path, AgentKind::Claude, true, None)
            .expect("Claude transcript should produce one activity");

        assert_eq!(activity.context_usage, None);
        fs::remove_dir_all(path.parent().expect("test file should have a parent"))
            .expect("temporary activity directory should be removable");
    }

    #[test]
    fn claude_activity_uses_the_first_user_message_as_its_title() {
        let path = temporary_test_file(
            "claude-title.jsonl",
            r#"{"type":"user","message":{"role":"user","content":"Review the authentication flow"}}
{"type":"assistant","message":{"role":"assistant","stop_reason":"end_turn","content":"Done"}}"#,
        );

        let activity = activity_from_transcript(&path, AgentKind::Claude, true, None)
            .expect("Claude transcript should produce one activity");

        assert_eq!(
            activity.title.as_deref(),
            Some("Review the authentication flow")
        );
        fs::remove_dir_all(path.parent().expect("test file should have a parent"))
            .expect("temporary activity directory should be removable");
    }

    #[test]
    fn workbuddy_activity_uses_the_first_non_command_input_as_its_title() {
        let path = temporary_test_file(
            "workbuddy-title.jsonl",
            r#"{"type":"message","role":"user","content":[{"type":"input_text","text":"<command-name>/model</command-name>"}],"providerData":{"skipRun":true}}
{"type":"message","role":"user","content":[{"type":"input_text","text":"Explain the repository architecture"}]}
{"hook_event_name":"Stop"}"#,
        );

        let activity = activity_from_transcript(&path, AgentKind::WorkBuddy, true, None)
            .expect("WorkBuddy transcript should produce one activity");

        assert_eq!(
            activity.title.as_deref(),
            Some("Explain the repository architecture")
        );
        fs::remove_dir_all(path.parent().expect("test file should have a parent"))
            .expect("temporary activity directory should be removable");
    }

    #[test]
    fn codex_activity_uses_the_title_from_the_local_thread_index() {
        let path = temporary_test_file(
            "sessions/rollout-private-session-id.jsonl",
            r#"{"type":"event_msg","payload":{"type":"task_started"}}"#,
        );
        let codex_root = path
            .parent()
            .expect("test transcript should have a sessions parent");
        let database_path = codex_root
            .parent()
            .expect("sessions should have a Codex data parent")
            .join("state_5.sqlite");
        let database = Connection::open(&database_path).expect("test database should open");
        database
            .execute_batch(
                "CREATE TABLE threads (rollout_path TEXT PRIMARY KEY, title TEXT NOT NULL, name TEXT);",
            )
            .expect("test threads table should be created");
        database
            .execute(
                "INSERT INTO threads (rollout_path, title, name) VALUES (?1, ?2, NULL)",
                (path.to_string_lossy().as_ref(), "优化看板标题显示"),
            )
            .expect("test thread title should be inserted");
        drop(database);
        let adapter = SystemAgentActivityAdapter {
            sources: AgentActivitySourcePaths {
                codex_sessions: Some(codex_root.to_path_buf()),
                codex_state_db: Some(database_path),
                ..AgentActivitySourcePaths::default()
            },
        };

        let activities = adapter.list_activities(AgentProcessStates {
            codex: true,
            ..AgentProcessStates::default()
        });

        // The title is user-facing metadata; the raw session identifier must remain private.
        assert_eq!(activities[0].title.as_deref(), Some("优化看板标题显示"));
        fs::remove_dir_all(
            codex_root
                .parent()
                .expect("sessions should have a removable test parent"),
        )
        .expect("temporary activity directory should be removable");
    }

    #[test]
    fn opencode_activity_uses_its_stored_session_title() {
        let path = temporary_test_file("placeholder", "unused");
        let database_path = path
            .parent()
            .expect("test file should have a parent")
            .join("opencode.db");
        let database = Connection::open(&database_path).expect("test database should open");
        database
            .execute_batch(
                r#"CREATE TABLE session (
                    id TEXT PRIMARY KEY,
                    parent_id TEXT,
                    title TEXT NOT NULL,
                    time_updated INTEGER NOT NULL,
                    time_archived INTEGER
                );
                CREATE TABLE message (
                    id TEXT PRIMARY KEY,
                    session_id TEXT NOT NULL,
                    time_created INTEGER NOT NULL,
                    data TEXT NOT NULL
                );
                CREATE TABLE part (
                    id TEXT PRIMARY KEY,
                    message_id TEXT NOT NULL,
                    session_id TEXT NOT NULL,
                    time_created INTEGER NOT NULL,
                    data TEXT NOT NULL
                );
                INSERT INTO session VALUES ('session-private', NULL, 'Review the release plan', 42, NULL);
                INSERT INTO message VALUES (
                    'message-1',
                    'session-private',
                    41,
                    '{"role":"assistant","time":{"created":40,"completed":42}}'
                );"#,
            )
            .expect("OpenCode fixture should be created");
        drop(database);

        let activities = opencode_activities_from_database(&database_path, None, false);

        assert_eq!(activities.len(), 1);
        assert_eq!(activities[0].agent, AgentKind::OpenCode);
        assert_eq!(
            activities[0].title.as_deref(),
            Some("Review the release plan")
        );
        assert!(!activities[0].id.contains("session-private"));
        fs::remove_dir_all(path.parent().expect("test file should have a parent"))
            .expect("temporary activity directory should be removable");
    }

    #[test]
    fn opencode_activity_uses_latest_assistant_input_and_cached_model_limit() {
        let path = temporary_test_file("placeholder", "unused");
        let directory = path.parent().expect("test file should have a parent");
        let database_path = directory.join("opencode.db");
        let models_path = directory.join("models.json");
        fs::write(
            &models_path,
            r#"{"anthropic":{"models":{"claude-sonnet-4-6":{"limit":{"context":200000}}}}}"#,
        )
        .expect("model catalog should be writable");
        let database = Connection::open(&database_path).expect("test database should open");
        database
            .execute_batch(
                r#"CREATE TABLE session (
                    id TEXT PRIMARY KEY,
                    parent_id TEXT,
                    title TEXT NOT NULL,
                    time_updated INTEGER NOT NULL,
                    time_archived INTEGER
                );
                CREATE TABLE message (
                    id TEXT PRIMARY KEY,
                    session_id TEXT NOT NULL,
                    time_created INTEGER NOT NULL,
                    data TEXT NOT NULL
                );
                INSERT INTO session VALUES ('session-private', NULL, 'Review release plan', 42, NULL);
                INSERT INTO message VALUES (
                    'assistant-1', 'session-private', 40,
                    '{"role":"assistant","time":{"created":39,"completed":40},"providerID":"anthropic","modelID":"claude-sonnet-4-6","tokens":{"input":4000,"cache":{"read":35000,"write":1000}}}'
                );
                INSERT INTO message VALUES (
                    'user-2', 'session-private', 41,
                    '{"role":"user","time":{"created":41}}'
                );"#,
            )
            .expect("OpenCode fixture should be created");
        drop(database);

        let activities =
            opencode_activities_from_database(&database_path, Some(&models_path), true);

        assert_eq!(activities[0].status, AgentActivityStatus::Running);
        assert_eq!(
            activities[0].context_usage,
            Some(ContextUsage {
                used_tokens: 40_000,
                window_tokens: 200_000,
            })
        );
        fs::remove_dir_all(directory).expect("temporary activity directory should be removable");
    }

    #[test]
    fn opencode_hides_context_after_switching_to_an_uncatalogued_model() {
        let path = temporary_test_file("placeholder", "unused");
        let directory = path.parent().expect("test file should have a parent");
        let database_path = directory.join("opencode.db");
        let models_path = directory.join("models.json");
        fs::write(
            &models_path,
            r#"{"anthropic":{"models":{"known":{"limit":{"context":200000}}}}}"#,
        )
        .expect("model catalog should be writable");
        let database = Connection::open(&database_path).expect("test database should open");
        database
            .execute_batch(
                r#"CREATE TABLE session (id TEXT PRIMARY KEY, parent_id TEXT, title TEXT NOT NULL, time_updated INTEGER NOT NULL, time_archived INTEGER);
                CREATE TABLE message (id TEXT PRIMARY KEY, session_id TEXT NOT NULL, time_created INTEGER NOT NULL, data TEXT NOT NULL);
                INSERT INTO session VALUES ('session-private', NULL, 'Review release plan', 42, NULL);
                INSERT INTO message VALUES ('assistant-1', 'session-private', 40, '{"role":"assistant","time":{"created":39,"completed":40},"providerID":"anthropic","modelID":"known","tokens":{"input":20000}}');
                INSERT INTO message VALUES ('assistant-2', 'session-private', 41, '{"role":"assistant","time":{"created":40,"completed":41},"providerID":"anthropic","modelID":"unknown","tokens":{"input":30000}}');"#,
            )
            .expect("OpenCode fixture should be created");
        drop(database);

        let activities =
            opencode_activities_from_database(&database_path, Some(&models_path), false);

        assert_eq!(activities[0].context_usage, None);
        fs::remove_dir_all(directory).expect("temporary activity directory should be removable");
    }

    #[test]
    fn workbuddy_snapshot_keeps_supported_conversations_and_ignores_deleted_entries() {
        let activities = workbuddy_activities_from_snapshot(
            r#"{"conversation-1":"planning","conversation-2":"pending","conversation-3":"failed","conversation-4":"deleted"}"#,
            42,
            &HashMap::from([("conversation-1".to_string(), "Plan release".to_string())]),
        );

        assert_eq!(activities.len(), 3);
        assert_eq!(activities[0].updated_at_ms, 42);
        assert!(
            activities
                .iter()
                .any(|activity| activity.title.as_deref() == Some("Plan release"))
        );
        assert!(
            activities
                .iter()
                .all(|activity| activity.agent == AgentKind::WorkBuddy)
        );
        assert!(
            activities
                .iter()
                .all(|activity| !activity.id.contains("conversation-"))
        );
    }
}
