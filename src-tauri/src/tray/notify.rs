//! Entry points that feed account and sensor updates into the tray icons.

#[cfg(unix)]
use agents_manager_claude_accounts::switcher::SwitcherStateView;

#[cfg(unix)]
use super::TRAY_CONTROLLER;

#[cfg(unix)]
pub(super) fn emit_tray_icon_state<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    state: &crate::tray_accounts::TrayIconState,
) {
    use tauri::Emitter;
    let _ = app.emit("tray-icon-state-changed", state);
}

/// Updates the system tray icon and tooltip if the tray has been initialized.
#[cfg(unix)]
pub fn notify_switcher_state(state: &SwitcherStateView) {
    if let Ok(mut guard) = TRAY_CONTROLLER.lock()
        && let Some(controller) = guard.as_mut()
    {
        controller.sync_state(state.clone());
    }
}

/// Updates cached Codex accounts for tray icons.
#[cfg(unix)]
pub fn notify_codex_accounts(accounts: &[crate::codex_accounts::CodexAccount]) {
    if let Ok(mut guard) = TRAY_CONTROLLER.lock()
        && let Some(controller) = guard.as_mut()
    {
        controller.sync_codex(accounts.to_vec());
    }
}

/// Updates cached Platon accounts for tray icons.
#[cfg(unix)]
pub fn notify_platon_accounts(accounts: &[crate::platon_accounts::PlatonAccount]) {
    if let Ok(mut guard) = TRAY_CONTROLLER.lock()
        && let Some(controller) = guard.as_mut()
    {
        controller.sync_platon(accounts.to_vec());
    }
}

/// Updates cached Meta accounts for tray icons.
#[cfg(unix)]
pub fn notify_meta_accounts(accounts: &[crate::meta_accounts::MetaAccount]) {
    if let Ok(mut guard) = TRAY_CONTROLLER.lock()
        && let Some(controller) = guard.as_mut()
    {
        controller.sync_meta(accounts.to_vec());
    }
}

/// Updates cached OpenRouter accounts for tray icons.
#[cfg(unix)]
pub fn notify_openrouter_accounts(accounts: &[crate::openrouter_accounts::OpenRouterAccount]) {
    if let Ok(mut guard) = TRAY_CONTROLLER.lock()
        && let Some(controller) = guard.as_mut()
    {
        controller.sync_openrouter(accounts.to_vec());
    }
}

/// Refreshes native system-monitor tray icons from the latest local telemetry sample.
#[cfg(target_os = "linux")]
pub fn notify_system_monitor_snapshot(snapshot: &crate::system_monitor::SystemMetricsSnapshot) {
    if let Ok(mut guard) = TRAY_CONTROLLER.lock()
        && let Some(controller) = guard.as_mut()
    {
        controller.update_monitor_snapshot(snapshot);
    }
}

/// No-op system-monitor tray update outside Linux.
#[cfg(not(target_os = "linux"))]
pub fn notify_system_monitor_snapshot(_snapshot: &crate::system_monitor::SystemMetricsSnapshot) {}
