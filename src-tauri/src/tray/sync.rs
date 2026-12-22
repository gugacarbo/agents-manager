//! Public tray-icon sync entry points: frontend-facing state queries and
//! preference syncs (primary account, favorites, palettes, weekly bottleneck).

#[cfg(unix)]
use super::{
    TRAY_CONTROLLER, emit_tray_icon_state, load_tray_icons_config, persist_tray_icons_config,
};

/// Current tray icon selection and extra-icons expansion state.
#[cfg(unix)]
pub fn get_tray_icon_state() -> crate::tray_accounts::TrayIconState {
    if let Ok(guard) = TRAY_CONTROLLER.lock()
        && let Some(controller) = guard.as_ref()
    {
        return controller.current_icon_state();
    }
    let config = load_tray_icons_config();
    crate::tray_accounts::TrayIconState {
        primary_account_key: config.primary_account_key,
        effective_primary_account_key: None,
        extras_expanded: cfg!(target_os = "linux") && config.extras_expanded,
        can_expand_extras: false,
        monitor_icons_expanded: cfg!(target_os = "linux") && config.monitor_icons_expanded,
        can_expand_monitor_icons: cfg!(target_os = "linux")
            && !config.monitor_metric_keys.is_empty(),
    }
}

/// Returns the current tray icon state on non-Unix targets.
#[cfg(not(unix))]
pub fn get_tray_icon_state() -> crate::tray_accounts::TrayIconState {
    crate::tray_accounts::TrayIconState {
        primary_account_key: None,
        effective_primary_account_key: None,
        extras_expanded: false,
        can_expand_extras: false,
        monitor_icons_expanded: false,
        can_expand_monitor_icons: false,
    }
}

/// Sets which account (`"<provider>:<id>"`) the primary tray icon renders.
#[cfg(unix)]
pub fn set_primary_tray_account<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    account_key: Option<String>,
) -> crate::tray_accounts::TrayIconState {
    let state = if let Ok(mut guard) = TRAY_CONTROLLER.lock()
        && let Some(controller) = guard.as_mut()
    {
        controller.set_primary_account(account_key);
        controller.current_icon_state()
    } else {
        let mut config = load_tray_icons_config();
        config.primary_account_key = crate::tray_accounts::normalize_account_key(account_key);
        persist_tray_icons_config(&config);
        crate::tray_accounts::TrayIconState {
            primary_account_key: config.primary_account_key,
            effective_primary_account_key: None,
            extras_expanded: cfg!(target_os = "linux") && config.extras_expanded,
            can_expand_extras: false,
            monitor_icons_expanded: cfg!(target_os = "linux") && config.monitor_icons_expanded,
            can_expand_monitor_icons: cfg!(target_os = "linux")
                && !config.monitor_metric_keys.is_empty(),
        }
    };
    emit_tray_icon_state(app, &state);
    state
}

/// No-op primary tray account setter on non-Unix targets.
#[cfg(not(unix))]
pub fn set_primary_tray_account<R: tauri::Runtime>(
    _app: &tauri::AppHandle<R>,
    _account_key: Option<String>,
) -> crate::tray_accounts::TrayIconState {
    get_tray_icon_state()
}

/// Syncs favorite account keys (`"<provider>:<id>"`) used for extra system tray icons.
#[cfg(unix)]
pub fn sync_tray_favorites<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    favorites: Vec<String>,
) -> crate::tray_accounts::TrayIconState {
    let state = if let Ok(mut guard) = TRAY_CONTROLLER.lock()
        && let Some(controller) = guard.as_mut()
    {
        controller.set_favorites(favorites);
        controller.current_icon_state()
    } else {
        let mut config = load_tray_icons_config();
        config.favorite_account_keys = crate::tray_accounts::normalize_favorite_keys(favorites);
        persist_tray_icons_config(&config);
        crate::tray_accounts::TrayIconState {
            primary_account_key: config.primary_account_key,
            effective_primary_account_key: None,
            extras_expanded: cfg!(target_os = "linux") && config.extras_expanded,
            can_expand_extras: false,
            monitor_icons_expanded: cfg!(target_os = "linux") && config.monitor_icons_expanded,
            can_expand_monitor_icons: cfg!(target_os = "linux")
                && !config.monitor_metric_keys.is_empty(),
        }
    };
    emit_tray_icon_state(app, &state);
    state
}

/// Syncs custom per-provider gauge palettes from the frontend and re-renders tray icons.
#[cfg(unix)]
pub fn sync_tray_gauge_palettes<R: tauri::Runtime>(
    _app: &tauri::AppHandle<R>,
    palettes: std::collections::HashMap<String, crate::tray_accounts::ProviderGaugePalette>,
) {
    if let Ok(mut guard) = TRAY_CONTROLLER.lock()
        && let Some(controller) = guard.as_mut()
    {
        controller.set_gauge_palettes(palettes);
    } else {
        let mut config = load_tray_icons_config();
        config.gauge_palettes = crate::tray_accounts::normalize_gauge_palettes(palettes);
        persist_tray_icons_config(&config);
    }
}

/// No-op gauge palette sync on non-Unix targets.
#[cfg(not(unix))]
pub fn sync_tray_gauge_palettes<R: tauri::Runtime>(
    _app: &tauri::AppHandle<R>,
    _palettes: std::collections::HashMap<String, crate::tray_accounts::ProviderGaugePalette>,
) {
}

/// Syncs the shared gauge thresholds from the frontend and re-renders tray icons.
#[cfg(unix)]
pub fn sync_tray_gauge_thresholds<R: tauri::Runtime>(
    _app: &tauri::AppHandle<R>,
    thresholds: crate::tray_accounts::ProviderGaugeThresholds,
) {
    if let Ok(mut guard) = TRAY_CONTROLLER.lock()
        && let Some(controller) = guard.as_mut()
    {
        controller.set_gauge_thresholds(thresholds);
    } else {
        let mut config = load_tray_icons_config();
        let normalized = thresholds.normalized();
        config.gauge_thresholds = if normalized.is_default() {
            None
        } else {
            Some(normalized)
        };
        persist_tray_icons_config(&config);
    }
}

/// No-op gauge threshold sync on non-Unix targets.
#[cfg(not(unix))]
pub fn sync_tray_gauge_thresholds<R: tauri::Runtime>(
    _app: &tauri::AppHandle<R>,
    _thresholds: crate::tray_accounts::ProviderGaugeThresholds,
) {
}

/// Syncs the enabled per-provider weekly-bottleneck set from the frontend and re-renders tray icons.
#[cfg(unix)]
pub fn sync_tray_weekly_bottleneck_providers<R: tauri::Runtime>(
    _app: &tauri::AppHandle<R>,
    providers: Vec<String>,
) {
    if let Ok(mut guard) = TRAY_CONTROLLER.lock()
        && let Some(controller) = guard.as_mut()
    {
        controller.set_weekly_bottleneck_providers(providers);
    } else {
        let mut config = load_tray_icons_config();
        config.weekly_bottleneck_providers = Some(
            crate::tray_accounts::normalize_weekly_bottleneck_providers(providers),
        );
        persist_tray_icons_config(&config);
    }
}

/// No-op weekly bottleneck sync on non-Unix targets.
#[cfg(not(unix))]
pub fn sync_tray_weekly_bottleneck_providers<R: tauri::Runtime>(
    _app: &tauri::AppHandle<R>,
    _providers: Vec<String>,
) {
}

/// No-op favorite sync on non-Unix targets.
#[cfg(not(unix))]
pub fn sync_tray_favorites<R: tauri::Runtime>(
    _app: &tauri::AppHandle<R>,
    _favorites: Vec<String>,
) -> crate::tray_accounts::TrayIconState {
    get_tray_icon_state()
}

/// Toggles extra system tray icons for the remaining favorite accounts.
#[cfg(target_os = "linux")]
pub fn toggle_extra_tray_icons<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
) -> crate::tray_accounts::TrayIconState {
    let needs_state = TRAY_CONTROLLER
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().map(|c| c.store.claude.is_none()))
        .unwrap_or(false);
    let fallback_state = if needs_state {
        crate::commands::claude_switcher::read_current_state().ok()
    } else {
        None
    };

    let state = if let Ok(mut guard) = TRAY_CONTROLLER.lock()
        && let Some(controller) = guard.as_mut()
    {
        if controller.store.claude.is_none()
            && let Some(state) = fallback_state
        {
            controller.sync_state(state);
        }
        controller.toggle_extras();
        controller.current_icon_state()
    } else {
        get_tray_icon_state()
    };
    emit_tray_icon_state(app, &state);
    state
}

/// Syncs the enabled system-monitor metric keys used for the native tray sensor icons.
#[cfg(unix)]
pub fn sync_tray_monitor_metrics<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    metrics: Vec<String>,
) -> crate::tray_accounts::TrayIconState {
    let normalized = crate::tray_accounts::normalize_monitor_metric_keys(metrics);
    let state = if let Ok(mut guard) = TRAY_CONTROLLER.lock()
        && let Some(controller) = guard.as_mut()
    {
        controller.set_monitor_metrics(normalized);
        controller.current_icon_state()
    } else {
        let mut config = load_tray_icons_config();
        config.monitor_metric_keys = normalized;
        persist_tray_icons_config(&config);
        get_tray_icon_state()
    };
    emit_tray_icon_state(app, &state);
    state
}

/// No-op system-monitor preference sync on non-Unix targets.
#[cfg(not(unix))]
pub fn sync_tray_monitor_metrics<R: tauri::Runtime>(
    _app: &tauri::AppHandle<R>,
    _metrics: Vec<String>,
) -> crate::tray_accounts::TrayIconState {
    get_tray_icon_state()
}

/// Toggles the additional native tray icons for enabled system-monitor sensors on Linux.
#[cfg(target_os = "linux")]
pub fn toggle_monitor_tray_icons<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
) -> crate::tray_accounts::TrayIconState {
    let state = if let Ok(mut guard) = TRAY_CONTROLLER.lock()
        && let Some(controller) = guard.as_mut()
    {
        controller.toggle_monitor_icons();
        controller.current_icon_state()
    } else {
        let mut config = load_tray_icons_config();
        config.monitor_icons_expanded = !config.monitor_icons_expanded;
        persist_tray_icons_config(&config);
        get_tray_icon_state()
    };
    emit_tray_icon_state(app, &state);
    state
}

/// No-op monitor tray toggle outside Linux.
#[cfg(not(target_os = "linux"))]
pub fn toggle_monitor_tray_icons<R: tauri::Runtime>(
    _app: &tauri::AppHandle<R>,
) -> crate::tray_accounts::TrayIconState {
    get_tray_icon_state()
}

/// No-op extra tray icon toggle on non-Linux targets.
#[cfg(not(target_os = "linux"))]
pub fn toggle_extra_tray_icons<R: tauri::Runtime>(
    _app: &tauri::AppHandle<R>,
) -> crate::tray_accounts::TrayIconState {
    get_tray_icon_state()
}
