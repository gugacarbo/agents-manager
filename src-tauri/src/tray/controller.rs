//! State behind every tray icon: accounts, preferences and the live items.

use std::collections::HashMap;
#[cfg(target_os = "linux")]
use std::sync::Arc;
use std::sync::Mutex;

use agents_manager_claude_accounts::switcher::SwitcherStateView;

use super::PrimaryTrayTarget;
use super::ledger::Ledger;
#[cfg(target_os = "linux")]
use crate::system_monitor::recorder::RecorderControl;

#[cfg(unix)]
pub(super) struct TrayController {
    pub(super) primary: PrimaryTrayTarget,
    pub(super) ledger: Ledger,
    pub(super) primary_key_rendered: Option<String>,
    pub(super) primary_weekly_bottleneck: bool,
    pub(super) store: crate::tray_accounts::MultiProviderTrayStore,
    pub(super) config: crate::tray_accounts::PersistedTrayIconsConfig,
    pub(super) gauge_palettes: HashMap<String, crate::tray_accounts::ProviderGaugePalette>,
    pub(super) gauge_thresholds: Option<crate::tray_accounts::ProviderGaugeThresholds>,
    #[cfg(target_os = "linux")]
    pub(super) extra_handles: Vec<(String, crate::sni_tray::SniTrayHandle)>,
    #[cfg(target_os = "linux")]
    pub(super) extra_bottlenecks: HashMap<String, bool>,
    #[cfg(target_os = "linux")]
    pub(super) monitor_planned: Vec<String>,
    /// The monitor switch; sensor icons are hidden while it is off.
    #[cfg(target_os = "linux")]
    pub(super) monitor_switch: Option<Arc<RecorderControl>>,
    #[cfg(target_os = "linux")]
    pub(super) monitor_handles: Vec<(String, crate::sni_tray::SniTrayHandle)>,
    #[cfg(target_os = "linux")]
    pub(super) monitor_snapshot: crate::system_monitor::SystemMetricsSnapshot,
    #[cfg(target_os = "linux")]
    pub(super) toggle_cb: crate::sni_tray::ToggleCallback,
    #[cfg(target_os = "linux")]
    pub(super) open_main_cb: crate::sni_tray::OpenMainCallback,
}

#[cfg(unix)]
pub(super) fn load_tray_icons_config() -> crate::tray_accounts::PersistedTrayIconsConfig {
    crate::tray_accounts::tray_icons_config_path()
        .map(|path| crate::tray_accounts::load_tray_icons_config_from(&path))
        .unwrap_or_default()
}

#[cfg(unix)]
pub(super) fn persist_tray_icons_config(config: &crate::tray_accounts::PersistedTrayIconsConfig) {
    if let Some(path) = crate::tray_accounts::tray_icons_config_path() {
        let _ = crate::tray_accounts::save_tray_icons_config_to(&path, config);
    }
}

#[cfg(unix)]
impl TrayController {
    #[cfg(target_os = "linux")]
    pub(super) fn new(
        primary: PrimaryTrayTarget,
        toggle_cb: crate::sni_tray::ToggleCallback,
        open_main_cb: crate::sni_tray::OpenMainCallback,
    ) -> Self {
        Self {
            primary,
            ledger: Ledger::default(),
            primary_key_rendered: None,
            primary_weekly_bottleneck: false,
            store: crate::tray_accounts::MultiProviderTrayStore::default(),
            config: load_tray_icons_config(),
            gauge_palettes: load_tray_icons_config().gauge_palettes,
            gauge_thresholds: load_tray_icons_config().gauge_thresholds,
            extra_handles: Vec::new(),
            extra_bottlenecks: HashMap::new(),
            monitor_planned: Vec::new(),
            monitor_switch: None,
            monitor_handles: Vec::new(),
            monitor_snapshot: crate::system_monitor::SystemMetricsSnapshot::default(),
            toggle_cb,
            open_main_cb,
        }
    }

    #[cfg(not(target_os = "linux"))]
    pub(super) fn new(primary: PrimaryTrayTarget) -> Self {
        Self {
            primary,
            ledger: Ledger::default(),
            primary_key_rendered: None,
            primary_weekly_bottleneck: false,
            store: crate::tray_accounts::MultiProviderTrayStore::default(),
            config: load_tray_icons_config(),
            gauge_palettes: load_tray_icons_config().gauge_palettes,
            gauge_thresholds: load_tray_icons_config().gauge_thresholds,
        }
    }

    pub(super) fn sync_state(&mut self, state: SwitcherStateView) {
        self.store.claude = Some(state);
    }

    pub(super) fn sync_codex(&mut self, accounts: Vec<crate::codex_accounts::CodexAccount>) {
        self.store.codex = accounts;
    }

    pub(super) fn sync_platon(&mut self, accounts: Vec<crate::platon_accounts::PlatonAccount>) {
        self.store.platon = accounts;
    }

    pub(super) fn sync_meta(&mut self, accounts: Vec<crate::meta_accounts::MetaAccount>) {
        self.store.meta = accounts;
    }

    pub(super) fn sync_openrouter(
        &mut self,
        accounts: Vec<crate::openrouter_accounts::OpenRouterAccount>,
    ) {
        self.store.openrouter = accounts;
    }

    pub(super) fn set_primary_account(&mut self, account_key: Option<String>) {
        let normalized = crate::tray_accounts::normalize_account_key(account_key);
        if self.config.primary_account_key != normalized {
            self.config.primary_account_key = normalized;
            persist_tray_icons_config(&self.config);
        }
    }

    pub(super) fn set_gauge_palettes(
        &mut self,
        palettes: HashMap<String, crate::tray_accounts::ProviderGaugePalette>,
    ) {
        let normalized = crate::tray_accounts::normalize_gauge_palettes(palettes);
        if self.gauge_palettes != normalized {
            self.gauge_palettes = normalized.clone();
            self.config.gauge_palettes = normalized;
            persist_tray_icons_config(&self.config);
        }
    }

    pub(super) fn set_gauge_thresholds(
        &mut self,
        thresholds: crate::tray_accounts::ProviderGaugeThresholds,
    ) {
        let normalized = thresholds.normalized();
        let next = if normalized.is_default() {
            None
        } else {
            Some(normalized)
        };
        if self.gauge_thresholds != next {
            self.gauge_thresholds = next;
            self.config.gauge_thresholds = next;
            persist_tray_icons_config(&self.config);
        }
    }

    pub(super) fn quota_thresholds(
        &self,
    ) -> agents_manager_claude_accounts::quota_icon::QuotaThresholds {
        match self.gauge_thresholds.as_ref() {
            Some(thresholds) => thresholds.to_quota_thresholds(),
            None => agents_manager_claude_accounts::quota_icon::QuotaThresholds::default(),
        }
    }

    pub(super) fn set_weekly_bottleneck_providers(&mut self, providers: Vec<String>) {
        let normalized = crate::tray_accounts::normalize_weekly_bottleneck_providers(providers);
        if self.config.weekly_bottleneck_providers.as_deref() != Some(normalized.as_slice()) {
            self.config.weekly_bottleneck_providers = Some(normalized);
            persist_tray_icons_config(&self.config);
        }
        // Hysteresis state is only valid under the provider set it was resolved with.
        self.primary_weekly_bottleneck = false;
        #[cfg(target_os = "linux")]
        self.extra_bottlenecks.clear();
    }

    pub(super) fn set_favorites(&mut self, favorites: Vec<String>) {
        let normalized = crate::tray_accounts::normalize_favorite_keys(favorites);
        if self.config.favorite_account_keys != normalized {
            self.config.favorite_account_keys = normalized;
            persist_tray_icons_config(&self.config);
        }
    }

    pub(super) fn set_monitor_metrics(&mut self, metrics: Vec<String>) {
        let normalized = crate::tray_accounts::normalize_monitor_metric_keys(metrics);
        if self.config.monitor_metric_keys != normalized {
            self.config.monitor_metric_keys = normalized;
            persist_tray_icons_config(&self.config);
        }
    }

    #[cfg(target_os = "linux")]
    pub(super) fn update_monitor_snapshot(
        &mut self,
        snapshot: &crate::system_monitor::SystemMetricsSnapshot,
    ) {
        self.monitor_snapshot = snapshot.clone();
    }

    #[cfg(target_os = "linux")]
    pub(super) fn toggle_extras(&mut self) {
        self.config.extras_expanded = !self.config.extras_expanded;
        persist_tray_icons_config(&self.config);
    }

    #[cfg(target_os = "linux")]
    pub(super) fn toggle_monitor_icons(&mut self) {
        self.config.monitor_icons_expanded = !self.config.monitor_icons_expanded;
        persist_tray_icons_config(&self.config);
    }

    pub(super) fn current_icon_state(&self) -> crate::tray_accounts::TrayIconState {
        let effective = self
            .store
            .resolve_primary(
                self.config.primary_account_key.as_deref(),
                Some(&self.config),
            )
            .map(|entry| entry.key);
        let extras = self.store.resolve_extras(
            effective.as_deref(),
            &self.config.favorite_account_keys,
            Some(&self.config),
        );
        crate::tray_accounts::TrayIconState {
            primary_account_key: self.config.primary_account_key.clone(),
            effective_primary_account_key: effective,
            extras_expanded: cfg!(target_os = "linux") && self.config.extras_expanded,
            can_expand_extras: cfg!(target_os = "linux") && !extras.is_empty(),
            monitor_icons_expanded: cfg!(target_os = "linux") && self.config.monitor_icons_expanded,
            can_expand_monitor_icons: cfg!(target_os = "linux")
                && !self.config.monitor_metric_keys.is_empty(),
        }
    }
}

#[cfg(unix)]
pub(super) static TRAY_CONTROLLER: Mutex<Option<TrayController>> = Mutex::new(None);
