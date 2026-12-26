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
mod db {
    pub(crate) mod connection;
    pub(crate) mod migration;
}
mod domain {
    pub(crate) mod agent_activity;
    pub(crate) mod agent_kind;
    pub(crate) mod agent_run;
    pub(crate) mod agent_status;
    pub(crate) mod benchmark;
    pub(crate) mod benchmark_import;
    pub(crate) mod benchmark_task;
    pub(crate) mod skill;
    pub(crate) mod task;
    pub(crate) mod workspace;
}
mod error;
mod i18n;
mod platform {
    pub(crate) mod claude_config;
    pub(crate) mod codex_config;
    pub(crate) mod process;
}
mod models {
    pub(crate) mod benchmark;
    pub(crate) mod skill;
    pub(crate) mod task;
    pub(crate) mod workspace;
}
mod repositories {
    pub(crate) mod benchmark;
    pub(crate) mod benchmark_task;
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

mod bridge {
    pub(crate) mod benchmark;
    pub(crate) mod desktop;
    pub(crate) mod services;
    pub(crate) mod shell;
    pub(crate) mod skills;
    pub(crate) mod work;
}

use nsh_core::prelude::*;

/// Registers the native service API imported by the TSX application.
#[native_module("theoria-native")]
fn native(registry: &mut Registry) {
    registry
        .module::<bridge::desktop::Desktop>()
        .module::<bridge::shell::Shell>()
        .module::<bridge::work::Work>()
        .module::<bridge::benchmark::Benchmarks>()
        .module::<bridge::skills::Skills>();
}

/// Shared executor for SQLite and agent work outside the NSH engine thread.
static RUNTIME: std::sync::LazyLock<tokio::runtime::Runtime> = std::sync::LazyLock::new(|| {
    tokio::runtime::Runtime::new().expect("Theoria requires a Tokio worker runtime")
});
