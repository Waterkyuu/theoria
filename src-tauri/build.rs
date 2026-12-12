fn main() {
    #[cfg(feature = "legacy-tauri")]
    tauri_build::build()
}
