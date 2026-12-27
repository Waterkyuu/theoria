//! Native service boundary. Only safe, localized errors cross into the desktop.
use crate::services::desktop::Services;
use crate::{
    RUNTIME,
    errors::{AppError, DisplayError},
};
use nsh_core::prelude::*;
use std::{future::Future, sync::Arc};

impl From<AppError> for JsError {
    fn from(error: AppError) -> Self {
        let display = DisplayError::from(error);
        let mut exception = Self::Error(display.message).with_code(display.code);
        if let Some(details) = display.details {
            exception = exception.with("details", serde_json::json!(details));
        }
        exception
    }
}

/// Keep database and process work on Tokio, including service initialization.
pub(super) async fn run<T, F>(
    job: impl FnOnce(Arc<Services>) -> F + Send + 'static,
) -> Result<T, JsError>
where
    T: Send + 'static,
    F: Future<Output = Result<T, AppError>> + Send + 'static,
{
    let services = global::<Option<Arc<Services>>>()
        .get_untracked()
        .ok_or(AppError::WorkerFailed)?;
    RUNTIME
        .spawn(job(services))
        .await
        .map_err(|error| AppError::WorkerFailed.with_source(error))?
        .map_err(JsError::from)
}

/// Application initialization and the locale for service failures.
#[module]
pub struct Desktop;

#[module]
impl Desktop {
    /// Start recovery before a screen queries the task list.
    pub async fn open(temporary: bool) -> Result<(), JsError> {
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
                    .map_err(|error| AppError::WorkspaceFilesystemFailed.with_source(error))?;
                let root = match &profile {
                    Some(dir) => dir.path().to_owned(),
                    None => directory.ok_or(AppError::WorkspaceFilesystemFailed)?,
                };
                Services::open(root, profile).await
            })
            .await
            .map_err(|error| AppError::WorkerFailed.with_source(error))?
            .map_err(JsError::from)?;
        session.set(Some(Arc::new(services)));
        Ok(())
    }

    /// Keep service messages in the language selected by the user.
    pub fn set_locale(tag: String) {
        crate::i18n::set_locale(&tag);
    }
}

#[test]
fn native_errors_expose_safe_codes_and_validation_issues() {
    let issue = crate::models::domain::benchmark::BenchmarkValidationIssue {
        field: "cases.0.prompt".into(),
        code: "invalid_prompt",
    };
    let error = JsError::from(AppError::BenchmarkValidationFailed(vec![issue]));
    assert_eq!(error.code(), Some("BENCHMARK_VALIDATION_FAILED"));
    let JsError::Fields(fields) = error else {
        panic!("missing error properties")
    };
    assert_eq!(
        fields.field("details").unwrap()["issues"][0]["field"],
        "cases.0.prompt"
    );
}
