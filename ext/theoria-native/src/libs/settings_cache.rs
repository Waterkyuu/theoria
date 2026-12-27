use crate::errors::AppError;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher, recommended_watcher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

/// Watched settings shared by probes for one provider.
#[derive(Clone)]
pub(super) struct SettingsCache<T> {
    /// Share the OS subscription until the last adapter drops its cache.
    watcher: Option<Arc<Mutex<RecommendedWatcher>>>,
    /// Clones refer to the same watcher and loaded settings.
    state: Arc<Mutex<SettingsState<T>>>,
}

#[derive(Debug)]
struct SettingsState<T> {
    /// File notifications must be active before a probe can reuse settings.
    enabled: bool,
    /// Invalidates loads that were in progress when a notification arrived.
    revision: u64,
    /// Latest settings read while this revision was stable.
    value: Option<T>,
}

impl<T> Default for SettingsCache<T> {
    fn default() -> Self {
        Self {
            watcher: None,
            state: Arc::new(Mutex::new(SettingsState {
                enabled: false,
                revision: 0,
                value: None,
            })),
        }
    }
}

impl<T: Clone> SettingsCache<T> {
    fn state(&self) -> MutexGuard<'_, SettingsState<T>> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Watch parent directories so replacing a settings file also invalidates the cache.
    pub(super) fn watch(paths: impl IntoIterator<Item = PathBuf>) -> Self
    where
        T: Send + 'static,
    {
        let paths: Vec<_> = paths.into_iter().collect();
        let mut cache = Self::default();
        let directories: Vec<_> = paths
            .iter()
            .filter_map(|path| path.parent().map(Path::to_owned))
            .collect();
        if directories.is_empty() || directories.iter().any(|path| !path.is_dir()) {
            return cache;
        }
        // The callback holds the shared state only, never its own watcher.
        let changes = cache.clone();
        cache.enable();
        let watcher = recommended_watcher(move |result: notify::Result<Event>| match result {
            Ok(event) if event_affects_config(&event, &paths) => changes.invalidate(),
            Ok(_) => {}
            Err(_) => changes.disable(),
        })
        .and_then(|mut watcher| {
            for directory in directories {
                watcher.watch(&directory, RecursiveMode::NonRecursive)?;
            }
            Ok(watcher)
        });
        match watcher {
            Ok(watcher) => cache.watcher = Some(Arc::new(Mutex::new(watcher))),
            Err(_) => {
                eprintln!("Settings watcher unavailable, reading files on each probe");
                cache.disable();
            }
        }
        cache
    }

    /// The watcher has started delivering notifications.
    pub(super) fn enable(&self) {
        self.state().enabled = true;
    }

    /// Watcher failure makes all pending and cached settings stale.
    pub(super) fn disable(&self) {
        let mut state = self.state();
        state.enabled = false;
        state.revision += 1;
        state.value = None;
    }

    /// A settings file was changed or replaced.
    pub(super) fn invalidate(&self) {
        let mut state = self.state();
        state.revision += 1;
        state.value = None;
    }

    /// Read outside the lock and only publish a value if its watcher stayed current.
    pub(super) fn load(
        &self,
        mut read: impl FnMut() -> Result<T, AppError>,
    ) -> Result<T, AppError> {
        for _ in 0..2 {
            let revision = {
                let state = self.state();
                if !state.enabled {
                    break;
                }
                if let Some(value) = &state.value {
                    return Ok(value.clone());
                }
                state.revision
            };
            let value = read()?;
            let mut state = self.state();
            if state.revision == revision {
                state.value = Some(value.clone());
                return Ok(value);
            }
        }
        // While writes continue, let the next probe establish a stable snapshot.
        read()
    }
}

fn event_affects_config(event: &Event, config_paths: &[PathBuf]) -> bool {
    let mutating_event = matches!(
        event.kind,
        EventKind::Any | EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
    );

    mutating_event
        && event
            .paths
            .iter()
            .any(|changed_path| config_paths.iter().any(|path| path == changed_path))
}

#[cfg(test)]
mod tests {
    use super::{SettingsCache, event_affects_config};
    use notify::event::{AccessKind, AccessMode};
    use notify::{Event, EventKind};
    use std::path::PathBuf;

    #[test]
    fn accepts_mutations_for_an_exact_claude_settings_path() {
        let settings_path = PathBuf::from("/home/test/.claude/settings.json");
        let event = Event::new(EventKind::Modify(notify::event::ModifyKind::Any))
            .add_path(settings_path.clone());

        assert!(event_affects_config(&event, &[settings_path]));
    }

    #[test]
    fn ignores_reads_and_unrelated_claude_files() {
        let settings_path = PathBuf::from("/home/test/.claude/settings.json");
        let read_event = Event::new(EventKind::Access(AccessKind::Close(AccessMode::Read)))
            .add_path(settings_path.clone());
        let unrelated_event = Event::new(EventKind::Any)
            .add_path(PathBuf::from("/home/test/.claude/.credentials.json"));

        assert!(!event_affects_config(
            &read_event,
            std::slice::from_ref(&settings_path)
        ));
        assert!(!event_affects_config(&unrelated_event, &[settings_path]));
    }

    #[test]
    fn unavailable_settings_directories_do_not_enable_caching() {
        let root = tempfile::tempdir().unwrap();
        let cache = SettingsCache::watch([root.path().join("missing/settings.json")]);
        assert_eq!(cache.load(|| Ok(1)).unwrap(), 1);
        assert_eq!(cache.load(|| Ok(2)).unwrap(), 2);
    }
    #[test]
    fn accepts_mutations_for_an_exact_codex_config_path() {
        let config_path = PathBuf::from("/home/test/.codex/config.toml");
        let event = Event::new(EventKind::Any).add_path(config_path.clone());

        assert!(event_affects_config(&event, &[config_path]));
    }

    #[test]
    fn ignores_reads_and_unrelated_files_in_the_codex_directory() {
        let config_path = PathBuf::from("/home/test/.codex/config.toml");
        let read_event = Event::new(EventKind::Access(AccessKind::Close(AccessMode::Read)))
            .add_path(config_path.clone());
        let unrelated_event =
            Event::new(EventKind::Any).add_path(PathBuf::from("/home/test/.codex/auth.json"));

        assert!(!event_affects_config(
            &read_event,
            std::slice::from_ref(&config_path)
        ));
        assert!(!event_affects_config(&unrelated_event, &[config_path]));
    }
}
