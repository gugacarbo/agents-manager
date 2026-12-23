//! State behind every tray icon and the reconciliation that redraws them.

use std::collections::HashMap;
#[cfg(target_os = "linux")]
use std::sync::{Arc, atomic::AtomicU64};
use std::sync::{Mutex, atomic::Ordering};

use agents_manager_claude_accounts::switcher::SwitcherStateView;

use super::{
    ANIM_GEN, HAS_PRIMARY_USAGE_DATA, LOADING_COUNT, PrimaryTrayTarget, SWITCHING_COUNT,
    is_tray_animating,
};
#[cfg(target_os = "linux")]
use crate::tray_icon::render_tray_icon_set_with_palette;
use crate::tray_icon::{TrayUsageSnapshot, format_tray_tooltip, resolve_weekly_bottleneck};

#[cfg(target_os = "linux")]
pub(super) static NEXT_SNI_BUS_SEQ: AtomicU64 = AtomicU64::new(2);

#[cfg(unix)]
pub(super) struct TrayController {
    pub(super) primary: PrimaryTrayTarget,
    pub(super) primary_key_rendered: Option<String>,
    pub(super) primary_weekly_bottleneck: bool,
    pub(super) store: crate::tray_accounts::MultiProviderTrayStore,
    pub(super) config: crate::tray_accounts::PersistedTrayIconsConfig,
    pub(super) gauge_palettes: HashMap<String, crate::tray_accounts::ProviderGaugePalette>,
    pub(super) gauge_thresholds: Option<crate::tray_accounts::ProviderGaugeThresholds>,
    #[cfg(target_os = "linux")]
    pub(super) extra_handles: Vec<(String, crate::sni_tray::SniTrayHandle)>,
    #[cfg(target_os = "linux")]
    pub(super) extra_weekly_bottlenecks: HashMap<String, bool>,
    /// Fingerprint of the inputs last rendered for each extra icon; unchanged icons are not redrawn.
    #[cfg(target_os = "linux")]
    pub(super) extra_fingerprints: HashMap<String, u64>,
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
            primary_key_rendered: None,
            primary_weekly_bottleneck: false,
            store: crate::tray_accounts::MultiProviderTrayStore::default(),
            config: load_tray_icons_config(),
            gauge_palettes: load_tray_icons_config().gauge_palettes,
            gauge_thresholds: load_tray_icons_config().gauge_thresholds,
            extra_handles: Vec::new(),
            extra_weekly_bottlenecks: HashMap::new(),
            extra_fingerprints: HashMap::new(),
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
        self.reconcile_all();
    }

    pub(super) fn sync_codex(&mut self, accounts: Vec<crate::codex_accounts::CodexAccount>) {
        self.store.codex = accounts;
        self.reconcile_all();
    }

    pub(super) fn sync_platon(&mut self, accounts: Vec<crate::platon_accounts::PlatonAccount>) {
        self.store.platon = accounts;
        self.reconcile_all();
    }

    pub(super) fn sync_meta(&mut self, accounts: Vec<crate::meta_accounts::MetaAccount>) {
        self.store.meta = accounts;
        self.reconcile_all();
    }

    pub(super) fn sync_openrouter(
        &mut self,
        accounts: Vec<crate::openrouter_accounts::OpenRouterAccount>,
    ) {
        self.store.openrouter = accounts;
        self.reconcile_all();
    }

    pub(super) fn set_primary_account(&mut self, account_key: Option<String>) {
        let normalized = crate::tray_accounts::normalize_account_key(account_key);
        if self.config.primary_account_key != normalized {
            self.config.primary_account_key = normalized;
            persist_tray_icons_config(&self.config);
        }
        self.reconcile_all();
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
        self.reconcile_all();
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
        self.reconcile_all();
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
        self.extra_weekly_bottlenecks.clear();
        self.reconcile_all();
    }

    pub(super) fn set_favorites(&mut self, favorites: Vec<String>) {
        let normalized = crate::tray_accounts::normalize_favorite_keys(favorites);
        if self.config.favorite_account_keys != normalized {
            self.config.favorite_account_keys = normalized;
            persist_tray_icons_config(&self.config);
        }
        self.reconcile_all();
    }

    pub(super) fn set_monitor_metrics(&mut self, metrics: Vec<String>) {
        let normalized = crate::tray_accounts::normalize_monitor_metric_keys(metrics);
        if self.config.monitor_metric_keys != normalized {
            self.config.monitor_metric_keys = normalized;
            persist_tray_icons_config(&self.config);
        }
        self.reconcile_all();
    }

    #[cfg(target_os = "linux")]
    pub(super) fn update_monitor_snapshot(
        &mut self,
        snapshot: &crate::system_monitor::SystemMetricsSnapshot,
    ) {
        self.monitor_snapshot = snapshot.clone();
        self.reconcile_monitor_icons();
    }

    #[cfg(target_os = "linux")]
    pub(super) fn toggle_extras(&mut self) {
        self.config.extras_expanded = !self.config.extras_expanded;
        persist_tray_icons_config(&self.config);
        self.reconcile_all();
    }

    #[cfg(target_os = "linux")]
    pub(super) fn toggle_monitor_icons(&mut self) {
        self.config.monitor_icons_expanded = !self.config.monitor_icons_expanded;
        persist_tray_icons_config(&self.config);
        self.reconcile_all();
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

    pub(super) fn reconcile_all(&mut self) {
        let primary_entry = self.store.resolve_primary(
            self.config.primary_account_key.as_deref(),
            Some(&self.config),
        );
        let effective_key = primary_entry.as_ref().map(|entry| entry.key.clone());
        if effective_key != self.primary_key_rendered {
            self.primary_weekly_bottleneck = false;
            self.primary_key_rendered = effective_key.clone();
        }
        let primary_palette = primary_entry.as_ref().and_then(|entry| {
            crate::tray_accounts::palette_for_key(&self.gauge_palettes, &entry.key).cloned()
        });
        let thresholds = self.quota_thresholds();
        let (primary_snapshot, primary_tooltip) = match primary_entry {
            Some(entry) => (entry.snapshot, entry.tooltip),
            None => (
                TrayUsageSnapshot::Offline,
                format_tray_tooltip(&TrayUsageSnapshot::Offline),
            ),
        };
        let has_usage_data = primary_snapshot.has_usage_data();
        let prev_has_usage_data = HAS_PRIMARY_USAGE_DATA.swap(has_usage_data, Ordering::SeqCst);
        if has_usage_data
            && !prev_has_usage_data
            && SWITCHING_COUNT.load(Ordering::SeqCst) == 0
            && LOADING_COUNT.load(Ordering::SeqCst) > 0
        {
            // Stop any active loading spinner immediately now that usage data is available.
            ANIM_GEN.fetch_add(1, Ordering::SeqCst);
        }
        let bottleneck =
            resolve_weekly_bottleneck(&primary_snapshot, self.primary_weekly_bottleneck);
        self.primary_weekly_bottleneck = bottleneck;
        if !is_tray_animating() {
            self.primary.update_snapshot(
                &primary_snapshot,
                bottleneck,
                primary_tooltip,
                primary_palette.as_ref(),
                thresholds,
            );
        }
        #[cfg(target_os = "linux")]
        self.reconcile_extras(effective_key.as_deref());
        #[cfg(target_os = "linux")]
        self.reconcile_monitor_icons();
    }

    #[cfg(target_os = "linux")]
    pub(super) fn reconcile_extras(&mut self, effective_primary_key: Option<&str>) {
        if !self.config.extras_expanded {
            for (_, handle) in self.extra_handles.drain(..) {
                handle.shutdown();
            }
            self.extra_weekly_bottlenecks.clear();
            self.extra_fingerprints.clear();
            return;
        }

        let desired = self.store.resolve_extras(
            effective_primary_key,
            &self.config.favorite_account_keys,
            Some(&self.config),
        );

        let mut existing: HashMap<String, crate::sni_tray::SniTrayHandle> =
            self.extra_handles.drain(..).collect();
        let mut next_bottlenecks = HashMap::with_capacity(desired.len());

        for entry in desired {
            let prev_bottleneck = self
                .extra_weekly_bottlenecks
                .get(&entry.key)
                .copied()
                .unwrap_or(false);
            let bottleneck = resolve_weekly_bottleneck(&entry.snapshot, prev_bottleneck);
            next_bottlenecks.insert(entry.key.clone(), bottleneck);
            let palette =
                crate::tray_accounts::palette_for_key(&self.gauge_palettes, &entry.key).cloned();
            let fingerprint = fingerprint_of(&(
                &entry.snapshot,
                bottleneck,
                palette.as_ref(),
                self.gauge_thresholds.as_ref(),
                &entry.tooltip,
            ));
            let unchanged = self.extra_fingerprints.get(&entry.key) == Some(&fingerprint);
            if let Some(handle) = existing.remove(&entry.key) {
                if !unchanged {
                    let icons = render_extra_icons(
                        &entry.snapshot,
                        bottleneck,
                        palette.as_ref(),
                        self.quota_thresholds(),
                    );
                    handle.update(icons, entry.tooltip.clone());
                }
                self.extra_handles.push((entry.key.clone(), handle));
            } else {
                let icons = render_extra_icons(
                    &entry.snapshot,
                    bottleneck,
                    palette.as_ref(),
                    self.quota_thresholds(),
                );
                let seq = NEXT_SNI_BUS_SEQ.fetch_add(1, Ordering::Relaxed);
                let handle = crate::sni_tray::SniTrayHandle::spawn_named(
                    crate::tray_accounts::sni_id_for_account_key(&entry.key),
                    format!("Agents Manager — {}", entry.label),
                    seq.to_string(),
                    icons,
                    entry.tooltip.clone(),
                    Arc::clone(&self.toggle_cb),
                    Arc::clone(&self.open_main_cb),
                );
                self.extra_handles.push((entry.key.clone(), handle));
            }
            self.extra_fingerprints.insert(entry.key, fingerprint);
        }
        self.extra_weekly_bottlenecks = next_bottlenecks;
        self.extra_fingerprints
            .retain(|key, _| self.extra_weekly_bottlenecks.contains_key(key));

        for (_, stale) in existing {
            stale.shutdown();
        }
    }

    #[cfg(target_os = "linux")]
    pub(super) fn reconcile_monitor_icons(&mut self) {
        if !self.config.monitor_icons_expanded {
            for (_, handle) in self.monitor_handles.drain(..) {
                handle.shutdown();
            }
            return;
        }

        let mut existing: HashMap<String, crate::sni_tray::SniTrayHandle> =
            self.monitor_handles.drain(..).collect();
        for metric in self.config.monitor_metric_keys.clone() {
            let icons = crate::sni_tray::rgba_set_to_argb_icons(
                crate::tray_monitor_icon::render_metric_icon_set(&metric, &self.monitor_snapshot),
            );
            let tooltip = crate::tray_monitor_icon::metric_tooltip(&metric, &self.monitor_snapshot);
            if let Some(handle) = existing.remove(&metric) {
                handle.update(icons, tooltip);
                self.monitor_handles.push((metric, handle));
            } else {
                let seq = NEXT_SNI_BUS_SEQ.fetch_add(1, Ordering::Relaxed);
                let handle = crate::sni_tray::SniTrayHandle::spawn_named(
                    crate::tray_accounts::sni_id_for_monitor_metric(&metric),
                    format!("Agents Manager — {}", metric.to_uppercase()),
                    seq.to_string(),
                    icons,
                    tooltip,
                    Arc::clone(&self.toggle_cb),
                    Arc::clone(&self.open_main_cb),
                );
                self.monitor_handles.push((metric, handle));
            }
        }
        for (_, stale) in existing {
            stale.shutdown();
        }
    }
}

#[cfg(target_os = "linux")]
pub(super) fn render_extra_icons(
    snapshot: &TrayUsageSnapshot,
    bottleneck: bool,
    palette: Option<&crate::tray_accounts::ProviderGaugePalette>,
    thresholds: agents_manager_claude_accounts::quota_icon::QuotaThresholds,
) -> Vec<crate::sni_tray::ArgbIcon> {
    crate::sni_tray::rgba_set_to_argb_icons(render_tray_icon_set_with_palette(
        snapshot, bottleneck, palette, thresholds,
    ))
}

#[cfg(target_os = "linux")]
pub(super) fn fingerprint_of<T: std::fmt::Debug>(value: &T) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    format!("{value:?}").hash(&mut hasher);
    hasher.finish()
}

#[cfg(unix)]
pub(super) static TRAY_CONTROLLER: Mutex<Option<TrayController>> = Mutex::new(None);
