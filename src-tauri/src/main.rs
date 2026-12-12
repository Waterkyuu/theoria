#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(feature = "legacy-tauri"))]
fn main() -> impl std::process::Termination {
    agent_gauge_lib::run()
}

#[cfg(feature = "legacy-tauri")]
fn main() {
    agent_gauge_lib::legacy::run()
}
