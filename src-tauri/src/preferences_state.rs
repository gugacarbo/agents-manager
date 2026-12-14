use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};

use agents_manager_core::domain::AppPreferences;

/// In-memory desktop preference state shared with window event handlers.
#[derive(Debug)]
pub struct PreferencesState {
    minimize_to_tray: AtomicBool,
    tray_shortcut: Mutex<Option<String>>,
    launch_on_startup: AtomicBool,
    os_shortcut_sync_enabled: AtomicBool,
    quota_refresh_interval_mins: Mutex<Option<u32>>,
}

impl PreferencesState {
    /// Creates a new [`PreferencesState`] initialized from persisted preferences.
    pub fn new(preferences: AppPreferences, os_shortcut_sync_enabled: bool) -> Self {
        Self {
            minimize_to_tray: AtomicBool::new(preferences.minimize_to_tray),
            tray_shortcut: Mutex::new(preferences.tray_shortcut),
            launch_on_startup: AtomicBool::new(preferences.launch_on_startup),
            os_shortcut_sync_enabled: AtomicBool::new(os_shortcut_sync_enabled),
            quota_refresh_interval_mins: Mutex::new(preferences.quota_refresh_interval_mins),
        }
    }

    /// Returns the configured quota refresh interval in minutes (`None` = disabled).
    pub fn quota_refresh_interval_mins(&self) -> Option<u32> {
        self.quota_refresh_interval_mins
            .lock()
            .ok()
            .and_then(|guard| *guard)
    }

    /// Returns whether closing the main window should hide to the system tray.
    pub fn minimize_to_tray(&self) -> bool {
        self.minimize_to_tray.load(Ordering::Relaxed)
    }

    /// Returns the currently configured tray menu shortcut, if any.
    pub fn tray_shortcut(&self) -> Option<String> {
        self.tray_shortcut
            .lock()
            .ok()
            .and_then(|guard| guard.clone())
    }

    /// Returns whether launching at login/system startup is configured.
    pub fn launch_on_startup(&self) -> bool {
        self.launch_on_startup.load(Ordering::Relaxed)
    }

    /// Returns whether OS-level global shortcut synchronization is active.
    pub fn os_shortcut_sync_enabled(&self) -> bool {
        self.os_shortcut_sync_enabled.load(Ordering::Relaxed)
    }

    /// Updates cached desktop preferences.
    pub fn update(&self, preferences: &AppPreferences) {
        self.minimize_to_tray
            .store(preferences.minimize_to_tray, Ordering::Relaxed);
        self.launch_on_startup
            .store(preferences.launch_on_startup, Ordering::Relaxed);
        if let Ok(mut guard) = self.tray_shortcut.lock() {
            *guard = preferences.tray_shortcut.clone();
        }
        if let Ok(mut guard) = self.quota_refresh_interval_mins.lock() {
            *guard = preferences.quota_refresh_interval_mins;
        }
    }
}
