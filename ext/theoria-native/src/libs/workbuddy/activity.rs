use crate::libs::activity::{opaque_activity_id, system_time_millis};
use crate::models::domain::agent_activity::{AgentActivity, AgentActivityStatus};
use crate::models::domain::agent_kind::AgentKind;
use leveldb_forensic::{LocalStorageRecord, decode_local_storage};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

const WORKBUDDY_STATUS_SNAPSHOT_KEY: &str = "codebuddy-conversation-status-snapshot";
/// Maps WorkBuddy's documented conversation protocol states to the shared four-state board.
pub(crate) fn workbuddy_status_from_protocol(status: &str) -> Option<AgentActivityStatus> {
    match status.to_ascii_lowercase().as_str() {
        "working" | "running" | "planning" | "connecting" => Some(AgentActivityStatus::Running),
        "pending" => Some(AgentActivityStatus::Waiting),
        "idle" | "completed" | "archived" => Some(AgentActivityStatus::Finish),
        "failed" | "error" | "terminated" | "cancelled" | "canceled" => {
            Some(AgentActivityStatus::Error)
        }
        _ => None,
    }
}

/// Decodes WorkBuddy's conversation-status map without exposing conversation identifiers.
pub(crate) fn workbuddy_activities_from_snapshot(
    contents: &str,
    updated_at_ms: u64,
    titles: &HashMap<String, String>,
) -> Vec<AgentActivity> {
    let Ok(statuses) = serde_json::from_str::<HashMap<String, String>>(contents) else {
        return Vec::new();
    };
    let mut activities: Vec<_> = statuses
        .into_iter()
        .filter_map(|(source_id, protocol_status)| {
            Some(AgentActivity {
                id: opaque_activity_id(AgentKind::WorkBuddy, &source_id),
                title: titles.get(&source_id).cloned(),
                agent: AgentKind::WorkBuddy,
                status: workbuddy_status_from_protocol(&protocol_status)?,
                updated_at_ms,
                context_usage: None,
            })
        })
        .collect();
    activities.sort_by(|left, right| left.id.cmp(&right.id));
    activities
}

/// Finds the latest non-deleted WorkBuddy status snapshot retained by Chromium LevelDB.
pub(crate) fn latest_workbuddy_snapshot(path: &Path) -> Option<(String, u64)> {
    if !fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_dir()) {
        return None;
    }
    let records = decode_local_storage(path).ok()?;
    let (_, value) = records
        .into_iter()
        .filter_map(|record| match record {
            LocalStorageRecord::Data {
                script_key,
                value,
                seq,
                deleted: false,
                ..
            } if !script_key.lossy
                && !value.lossy
                && script_key.text == WORKBUDDY_STATUS_SNAPSHOT_KEY =>
            {
                Some((seq, value.text))
            }
            _ => None,
        })
        .max_by_key(|(seq, _)| *seq)?;
    let updated_at_ms = directory_modified_millis(path)?;
    Some((value, updated_at_ms))
}

/// Returns the newest data-file modification time inside the WorkBuddy LevelDB directory.
fn directory_modified_millis(path: &Path) -> Option<u64> {
    fs::read_dir(path)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let file_type = entry.file_type().ok()?;
            if !file_type.is_file() || file_type.is_symlink() {
                return None;
            }
            entry
                .metadata()
                .ok()?
                .modified()
                .ok()
                .and_then(system_time_millis)
        })
        .max()
}
