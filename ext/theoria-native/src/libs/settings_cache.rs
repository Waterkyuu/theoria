use crate::errors::AppError;
use std::sync::{Arc, Mutex, MutexGuard};

/// Watched settings shared by probes for one provider.
#[derive(Clone, Debug)]
pub(crate) struct SettingsCache<T> {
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

    /// The watcher has started delivering notifications.
    pub(crate) fn enable(&self) {
        self.state().enabled = true;
    }

    /// Watcher failure makes all pending and cached settings stale.
    pub(crate) fn disable(&self) {
        let mut state = self.state();
        state.enabled = false;
        state.revision += 1;
        state.value = None;
    }

    /// A settings file was changed or replaced.
    pub(crate) fn invalidate(&self) {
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
