mod config {
    pub(crate) mod claude_config;
    pub(crate) mod codex_config;
    pub(crate) mod services;
}
mod db {
    pub(crate) mod connection;
    pub(crate) mod migration;
}
mod dto {
    pub(crate) mod benchmark;
    pub(crate) mod shell;
    pub(crate) mod skills;
    pub(crate) mod work;
}
mod errors {
    mod app;
    pub(crate) use app::{AppError, DisplayError};
}
mod handlers {
    pub(crate) mod benchmark;
    pub(crate) mod desktop;
    pub(crate) mod shell;
    pub(crate) mod skills;
    pub(crate) mod work;
}
mod i18n;
mod libs {
    pub(crate) mod activity;
    pub(crate) mod agent;
    pub(crate) mod benchmark_environment;
    pub(crate) mod benchmark_verifier;
    pub(crate) mod claude;
    pub(crate) mod codex;
    pub(crate) mod harbor;
    pub(crate) mod opencode;
    pub(crate) mod process;
    pub(crate) mod settings_cache;
    pub(crate) mod workbuddy;
}
mod models {
    pub(crate) mod domain {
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
    pub(crate) mod benchmark;
    pub(crate) mod skill;
    pub(crate) mod task;
    pub(crate) mod workspace;
}
mod repositories {
    pub(crate) mod benchmark;
    pub(crate) mod benchmark_results;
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
    pub(crate) mod benchmark_artifacts;
    pub(crate) mod benchmark_evaluation;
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
    pub(crate) mod process;
    pub(crate) mod snapshot;
    pub(crate) mod time;
}

use nsh_core::prelude::*;
use utils::time::now_ms;

/// Registers the native service API imported by the TSX application.
#[native_module("theoria-native")]
fn native(registry: &mut Registry) {
    registry
        .module::<handlers::desktop::Desktop>()
        .module::<handlers::shell::Shell>()
        .module::<handlers::work::Work>()
        .module::<handlers::benchmark::Benchmarks>()
        .module::<handlers::skills::Skills>();
}

/// Shared executor for SQLite and agent work outside the NSH engine thread.
static RUNTIME: std::sync::LazyLock<tokio::runtime::Runtime> = std::sync::LazyLock::new(|| {
    tokio::runtime::Runtime::new().expect("Theoria requires a Tokio worker runtime")
});

#[test]
fn native_methods_publish_typed_contracts() {
    let declarations = nsh_core::element::declarations(&registry(), &[]);
    assert!(declarations.contains("interface WorkModule"));
    for line in declarations.lines() {
        assert!(
            !line.contains("Promise<unknown>"),
            "Untyped response: {line}"
        );
        assert!(!line.contains("input: unknown"), "Untyped input: {line}");
    }
}
