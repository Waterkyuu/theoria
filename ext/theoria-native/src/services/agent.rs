use crate::errors::AppError;
use crate::libs::agent::AgentStatusAdapter;
use crate::models::domain::agent_status::{AgentInitStatus, AgentRuntimeConfig};

/// Composes the complete first-load snapshot while avoiding configuration IO for logged-out agents.
pub(crate) fn check_agent_init_status(
    adapter: &dyn AgentStatusAdapter,
) -> Result<AgentInitStatus, AppError> {
    let login = adapter.check_login()?;
    let config = if login.logged_in {
        adapter.load_runtime_config()?
    } else {
        AgentRuntimeConfig::default()
    };

    Ok(AgentInitStatus { login, config })
}

#[cfg(test)]
mod tests {
    use super::check_agent_init_status;
    use crate::errors::AppError;
    use crate::libs::agent::AgentStatusAdapter;
    use crate::models::domain::agent_status::{AgentLoginStatus, AgentRuntimeConfig};

    struct LoggedInStatusAdapter;

    impl AgentStatusAdapter for LoggedInStatusAdapter {
        fn check_login(&self) -> Result<AgentLoginStatus, AppError> {
            Ok(AgentLoginStatus {
                installed: true,
                logged_in: true,
                authentication_method: Some("account".to_string()),
            })
        }

        fn load_runtime_config(&self) -> Result<AgentRuntimeConfig, AppError> {
            Ok(AgentRuntimeConfig {
                model: Some("runtime-model".to_string()),
                reasoning_effort: Some("high".to_string()),
            })
        }
    }

    struct LoggedOutStatusAdapter;

    impl AgentStatusAdapter for LoggedOutStatusAdapter {
        fn check_login(&self) -> Result<AgentLoginStatus, AppError> {
            Ok(AgentLoginStatus {
                installed: true,
                logged_in: false,
                authentication_method: None,
            })
        }

        fn load_runtime_config(&self) -> Result<AgentRuntimeConfig, AppError> {
            Err(AppError::CodexProtocolFailed)
        }
    }

    #[test]
    fn initial_status_combines_login_and_runtime_configuration() {
        let status = check_agent_init_status(&LoggedInStatusAdapter)
            .expect("initial status should combine both snapshots");

        assert!(status.login.logged_in);
        assert_eq!(status.config.model.as_deref(), Some("runtime-model"));
        assert_eq!(status.config.reasoning_effort.as_deref(), Some("high"));
    }

    #[test]
    fn initial_status_skips_runtime_configuration_while_logged_out() {
        let status = check_agent_init_status(&LoggedOutStatusAdapter)
            .expect("logged-out initialization should not request configuration");

        assert!(!status.login.logged_in);
        assert_eq!(status.config, AgentRuntimeConfig::default());
    }
}
