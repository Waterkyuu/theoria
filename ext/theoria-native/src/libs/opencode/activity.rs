use crate::libs::activity::{opaque_activity_id, readable_transcript_title};
use crate::models::domain::agent_activity::{AgentActivity, AgentActivityStatus, ContextUsage};
use crate::models::domain::agent_kind::AgentKind;
use rusqlite::{Connection, OpenFlags};
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

const MAX_MODEL_CATALOG_BYTES: u64 = 16 * 1024 * 1024;
#[derive(Debug, Deserialize)]
struct OpenCodeMessageData {
    /// OpenCode message role used to ignore empty sessions.
    role: String,
    /// Completion time is present only after the assistant turn settles.
    time: OpenCodeMessageTime,
    /// Structured provider or interruption error retained on failed assistant messages.
    error: Option<serde_json::Value>,
    /// Provider key used to find the effective model in OpenCode's local catalog.
    #[serde(rename = "providerID")]
    provider_id: Option<String>,
    /// Model key used to find the effective context-window limit.
    #[serde(rename = "modelID")]
    model_id: Option<String>,
    /// Latest request accounting, split by uncached and cached input.
    tokens: Option<OpenCodeTokenUsage>,
}

#[derive(Debug, Deserialize)]
struct OpenCodeTokenUsage {
    /// Uncached input tokens in this model request.
    input: u64,
    /// Cached input token categories, when the provider reports them.
    cache: Option<OpenCodeCachedInput>,
}

#[derive(Debug, Deserialize)]
struct OpenCodeCachedInput {
    /// Previously cached input tokens.
    #[serde(default)]
    read: u64,
    /// Input tokens written to the provider cache.
    #[serde(default)]
    write: u64,
}

#[derive(Debug, Deserialize)]
struct OpenCodeCatalogProvider {
    /// Models known to this provider, keyed by the persisted model ID.
    models: HashMap<String, OpenCodeCatalogModel>,
}

#[derive(Debug, Deserialize)]
struct OpenCodeCatalogModel {
    /// Maximum model context advertised by the cached catalog.
    limit: OpenCodeModelLimit,
}

#[derive(Debug, Deserialize)]
struct OpenCodeModelLimit {
    /// Maximum input and output tokens in one model context.
    context: u64,
}

#[derive(Debug, Deserialize)]
struct OpenCodeMessageTime {
    /// Unix milliseconds when the assistant turn completed.
    completed: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct OpenCodePartData {
    /// Part discriminator such as text, tool, or reasoning.
    #[serde(rename = "type")]
    part_type: String,
    /// User-authored prompt text for text parts.
    text: Option<String>,
    /// Synthetic tool echoes must not become task titles.
    #[serde(default)]
    synthetic: bool,
}

/// Reads recent OpenCode sessions from its product-owned database without starting a server.
pub(crate) fn opencode_activities_from_database(
    database_path: &Path,
    model_catalog_path: Option<&Path>,
    process_running: bool,
) -> Vec<AgentActivity> {
    let Ok(database) = Connection::open_with_flags(
        database_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) else {
        return Vec::new();
    };
    let Ok(mut statement) = database.prepare(
        "SELECT session.id, session.title, session.time_updated, message.data \
         FROM session JOIN message ON message.id = (\
             SELECT latest.id FROM message AS latest \
             WHERE latest.session_id = session.id \
             ORDER BY latest.time_created DESC, latest.id DESC LIMIT 1\
         ) \
         WHERE session.parent_id IS NULL AND session.time_archived IS NULL \
         ORDER BY session.time_updated DESC LIMIT 16",
    ) else {
        return Vec::new();
    };
    let Ok(rows) = statement.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, i64>(2)?,
            row.get::<_, String>(3)?,
        ))
    }) else {
        return Vec::new();
    };
    let sessions: Vec<_> = rows.filter_map(Result::ok).collect();
    drop(statement);
    let models = model_catalog_path.and_then(read_opencode_model_catalog);

    sessions
        .into_iter()
        .filter_map(|(session_id, stored_title, updated_at_ms, message_json)| {
            let updated_at_ms = u64::try_from(updated_at_ms).ok()?;
            let message = serde_json::from_str::<OpenCodeMessageData>(&message_json).ok()?;
            let title = (!stored_title.trim().is_empty()
                && !stored_title.starts_with("New session -"))
            .then(|| stored_title.trim().to_string())
            .or_else(|| opencode_first_user_title(&database, &session_id));
            let status = if message.error.is_some() {
                AgentActivityStatus::Error
            } else if message.role == "assistant" && message.time.completed.is_some() {
                AgentActivityStatus::Finish
            } else if process_running {
                AgentActivityStatus::Running
            } else {
                AgentActivityStatus::Error
            };

            Some(AgentActivity {
                id: opaque_activity_id(AgentKind::OpenCode, &session_id),
                title,
                agent: AgentKind::OpenCode,
                status,
                updated_at_ms,
                context_usage: models.as_ref().and_then(|models| {
                    opencode_latest_context_usage(&database, &session_id, models)
                }),
            })
        })
        .collect()
}

/// Reads only OpenCode's bounded local catalog; custom or missing models degrade to no metric.
fn read_opencode_model_catalog(path: &Path) -> Option<HashMap<String, OpenCodeCatalogProvider>> {
    let metadata = fs::symlink_metadata(path).ok()?;
    if !metadata.is_file()
        || metadata.file_type().is_symlink()
        || metadata.len() > MAX_MODEL_CATALOG_BYTES
    {
        return None;
    }
    let contents = fs::read_to_string(path).ok()?;
    serde_json::from_str(&contents).ok()
}

/// Finds the most recent assistant request, even when a user prompt is the latest message.
fn opencode_latest_context_usage(
    database: &Connection,
    session_id: &str,
    models: &HashMap<String, OpenCodeCatalogProvider>,
) -> Option<ContextUsage> {
    let mut statement = database
        .prepare(
            "SELECT data FROM message WHERE session_id = ?1 \
             ORDER BY time_created DESC, id DESC LIMIT 32",
        )
        .ok()?;
    let rows = statement
        .query_map([session_id], |row| row.get::<_, String>(0))
        .ok()?;
    let latest = rows
        .filter_map(Result::ok)
        .filter_map(|data| serde_json::from_str::<OpenCodeMessageData>(&data).ok())
        .find(|message| message.role == "assistant" && message.tokens.is_some());
    let message = latest?;
    let provider = models.get(message.provider_id.as_deref()?)?;
    let window_tokens = provider
        .models
        .get(message.model_id.as_deref()?)?
        .limit
        .context;
    if window_tokens == 0 {
        return None;
    }
    let tokens = message.tokens?;
    let cached = tokens
        .cache
        .unwrap_or(OpenCodeCachedInput { read: 0, write: 0 });
    Some(ContextUsage {
        used_tokens: tokens
            .input
            .saturating_add(cached.read)
            .saturating_add(cached.write),
        window_tokens,
    })
}

/// Falls back to OpenCode's first real text part before exposing an empty generated title.
fn opencode_first_user_title(database: &Connection, session_id: &str) -> Option<String> {
    let mut statement = database
        .prepare(
            "SELECT message.data, part.data FROM message \
             JOIN part ON part.message_id = message.id \
             WHERE message.session_id = ?1 \
             ORDER BY message.time_created, part.time_created, part.id",
        )
        .ok()?;
    let rows = statement
        .query_map([session_id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .ok()?;
    let mut parts = rows.filter_map(Result::ok);
    parts.find_map(|(message_json, part_json)| {
        let message = serde_json::from_str::<OpenCodeMessageData>(&message_json).ok()?;
        let part = serde_json::from_str::<OpenCodePartData>(&part_json).ok()?;
        (message.role == "user" && part.part_type == "text" && !part.synthetic)
            .then_some(part.text)
            .flatten()
            .and_then(|text| readable_transcript_title(&text))
    })
}
