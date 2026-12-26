//! Native service boundary. Only safe, localized errors cross into the desktop.
pub(super) mod benchmark;
mod services;
pub(super) mod shell;
pub(super) mod skills;
pub(super) mod work;

use crate::{
    error::{AppError, DisplayError},
    RUNTIME,
};
use nsh_core::prelude::*;
use services::Services;
use std::{future::Future, sync::Arc};

/// Keep database and process work on Tokio, including service initialization.
async fn run<T, F>(job: impl FnOnce(Arc<Services>) -> F + Send + 'static) -> Result<T, String>
where
    T: Send + 'static,
    F: Future<Output = Result<T, AppError>> + Send + 'static,
{
    let services = global::<Option<Arc<Services>>>()
        .get_untracked()
        .ok_or_else(|| DisplayError::from(AppError::WorkerFailed).message)?;
    RUNTIME
        .spawn(job(services))
        .await
        .unwrap_or(Err(AppError::WorkerFailed))
        .map_err(|error| DisplayError::from(error).message)
}

/// Application initialization and the locale for service failures.
#[module]
pub struct Desktop;

#[module]
impl Desktop {
    /// Start recovery before a screen queries the task list.
    pub async fn open(temporary: bool) -> Result<(), String> {
        let session = global::<Option<Arc<Services>>>();
        if session.with_untracked(Option::is_some) {
            return Ok(());
        }
        let directory = data_dir();
        let services = RUNTIME
            .spawn(async move {
                let profile = temporary
                    .then(tempfile::tempdir)
                    .transpose()
                    .map_err(|_| AppError::WorkspaceFilesystemFailed)?;
                let root = match &profile {
                    Some(dir) => dir.path().to_owned(),
                    None => directory.ok_or(AppError::WorkspaceFilesystemFailed)?,
                };
                Services::open(root, profile).await
            })
            .await
            .unwrap_or(Err(AppError::WorkerFailed))
            .map_err(|error| DisplayError::from(error).message)?;
        session.set(Some(Arc::new(services)));
        Ok(())
    }

    /// Keep service messages in the language selected by the user.
    pub fn set_locale(tag: String) {
        crate::i18n::set_locale(&tag);
    }
}
