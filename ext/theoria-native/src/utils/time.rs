use crate::errors::AppError;
use std::time::{SystemTime, UNIX_EPOCH};

/// SQLite timestamps use signed milliseconds since the Unix epoch.
pub(crate) fn now_ms() -> Result<i64, AppError> {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| AppError::WorkerFailed.with_source(error))?;
    i64::try_from(elapsed.as_millis()).map_err(|error| AppError::WorkerFailed.with_source(error))
}
