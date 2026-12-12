mod adapters {
    pub(crate) mod activity;
    pub(crate) mod agent;
    pub(crate) mod benchmark_environment;
    pub(crate) mod benchmark_verifier;
    pub(crate) mod claude;
    pub(crate) mod codex;
    pub(crate) mod harbor;
    pub(crate) mod opencode;
    pub(crate) mod process;
    pub(crate) mod workbuddy;
}
#[cfg(feature = "legacy-tauri")]
mod commands {
    pub(crate) mod activity;
    pub(crate) mod agent;
    pub(crate) mod benchmark;
    pub(crate) mod benchmark_task;
    pub(crate) mod claude;
    pub(crate) mod codex;
    pub(crate) mod comparison;
    pub(crate) mod i18n;
    pub(crate) mod opencode;
    pub(crate) mod skill;
    pub(crate) mod task;
    pub(crate) mod workbuddy;
    pub(crate) mod workspace;
}
mod db {
    pub(crate) mod connection;
    pub(crate) mod migration;
}
#[cfg(feature = "legacy-tauri")]
mod dto {
    pub(crate) mod agent;
    pub(crate) mod benchmark;
    pub(crate) mod benchmark_task;
    pub(crate) mod comparison;
    pub(crate) mod skill;
    pub(crate) mod task;
    pub(crate) mod workspace;
}
mod domain {
    pub(crate) mod agent_activity;
    pub(crate) mod agent_kind;
    pub(crate) mod agent_run;
    pub(crate) mod agent_status;
    pub(crate) mod benchmark;
    pub(crate) mod benchmark_import;
    pub(crate) mod benchmark_task;
    #[cfg(feature = "legacy-tauri")]
    pub(crate) mod comparison;
    pub(crate) mod skill;
    pub(crate) mod task;
    pub(crate) mod workspace;
}
mod error;
mod i18n;
mod platform {
    pub(crate) mod claude_config;
    pub(crate) mod codex_config;
    #[cfg(feature = "legacy-tauri")]
    pub(crate) mod opencode_config;
    pub(crate) mod process;
    #[cfg(feature = "legacy-tauri")]
    pub(crate) mod skill_folder_picker;
    #[cfg(feature = "legacy-tauri")]
    pub(crate) mod workbuddy_config;
}
mod models {
    pub(crate) mod benchmark;
    #[cfg(feature = "legacy-tauri")]
    pub(crate) mod comparison;
    pub(crate) mod skill;
    pub(crate) mod task;
    pub(crate) mod workspace;
}
mod repositories {
    pub(crate) mod benchmark;
    pub(crate) mod benchmark_task;
    #[cfg(feature = "legacy-tauri")]
    pub(crate) mod comparison;
    pub(crate) mod skill;
    pub(crate) mod task;
    pub(crate) mod workspace;
}
mod services {
    pub(crate) mod activity;
    pub(crate) mod agent;
    pub(crate) mod agent_runtime;
    pub(crate) mod benchmark;
    pub(crate) mod benchmark_task;
    pub(crate) mod cleanup;
    #[cfg(feature = "legacy-tauri")]
    pub(crate) mod comparison;
    pub(crate) mod process;
    pub(crate) mod result;
    pub(crate) mod skill;
    pub(crate) mod snapshot;
    pub(crate) mod task;
    pub(crate) mod task_execution;
    pub(crate) mod workspace;
}
mod utils {
    pub(crate) mod debounce;
}

mod desktop;
pub use desktop::run;

#[cfg(feature = "legacy-tauri")]
pub mod legacy;

/// Shared executor for SQLite and agent work outside the NSH engine thread.
static RUNTIME: std::sync::LazyLock<tokio::runtime::Runtime> = std::sync::LazyLock::new(|| {
    tokio::runtime::Runtime::new().expect("Theoria requires a Tokio worker runtime")
});
