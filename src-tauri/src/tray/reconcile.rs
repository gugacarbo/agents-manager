//! Decides what every tray icon should show and which of them are out of date.

use std::sync::atomic::Ordering;

use super::ledger::{Change, Slot, image_key};
use super::publish::{Art, Job};
use super::{
    ANIM_GEN, HAS_PRIMARY_USAGE_DATA, LOADING_COUNT, SWITCHING_COUNT, TrayController,
    is_tray_animating,
};
use crate::tray_icon::{TrayUsageSnapshot, format_tray_tooltip, resolve_weekly_bottleneck};

impl TrayController {
    /// Updates the icon bookkeeping and returns the drawing left to do. Extra icons that are no
    /// longer wanted are removed right away.
    pub(super) fn plan(&mut self) -> Vec<Job> {
        let mut jobs = Vec::new();
        let primary_entry = self.store.resolve_primary(
            self.config.primary_account_key.as_deref(),
            Some(&self.config),
        );
        let effective_key = primary_entry.as_ref().map(|entry| entry.key.clone());
        if effective_key != self.primary_key_rendered {
            self.primary_weekly_bottleneck = false;
            self.primary_key_rendered = effective_key.clone();
        }
        let (snapshot, tooltip) = match primary_entry {
            Some(entry) => (entry.snapshot, entry.tooltip),
            None => (
                TrayUsageSnapshot::Offline,
                format_tray_tooltip(&TrayUsageSnapshot::Offline),
            ),
        };
        let has_usage_data = snapshot.has_usage_data();
        let prev_has_usage_data = HAS_PRIMARY_USAGE_DATA.swap(has_usage_data, Ordering::SeqCst);
        if has_usage_data
            && !prev_has_usage_data
            && SWITCHING_COUNT.load(Ordering::SeqCst) == 0
            && LOADING_COUNT.load(Ordering::SeqCst) > 0
        {
            // Stop any active loading spinner immediately now that usage data is available.
            ANIM_GEN.fetch_add(1, Ordering::SeqCst);
        }
        let bottleneck = resolve_weekly_bottleneck(&snapshot, self.primary_weekly_bottleneck);
        self.primary_weekly_bottleneck = bottleneck;
        if !is_tray_animating() {
            self.plan_gauge(
                &mut jobs,
                Slot::Primary,
                effective_key.as_deref(),
                (snapshot, bottleneck),
                &tooltip,
                String::new(),
            );
        }
        #[cfg(target_os = "linux")]
        {
            self.plan_extras(&mut jobs, effective_key.as_deref());
            self.plan_monitor_icons(&mut jobs);
        }
        jobs
    }

    fn plan_gauge(
        &mut self,
        jobs: &mut Vec<Job>,
        slot: Slot,
        account_key: Option<&str>,
        (snapshot, bottleneck): (TrayUsageSnapshot, bool),
        tooltip: &str,
        title: String,
    ) {
        let palette = account_key.and_then(|key| {
            crate::tray_accounts::palette_for_key(&self.gauge_palettes, key).cloned()
        });
        let thresholds = self.quota_thresholds();
        // Labels only reach the tooltip, so they are left out of the picture's identity.
        let windows = match &snapshot {
            TrayUsageSnapshot::Offline => None,
            TrayUsageSnapshot::Active {
                five_hour,
                seven_day,
                ..
            } => Some((*five_hour, *seven_day)),
        };
        let image = image_key(&(
            windows,
            bottleneck,
            palette.as_ref(),
            self.gauge_thresholds.as_ref(),
        ));
        match self.ledger.request(&slot, image, tooltip) {
            Change::Draw => jobs.push(Job::Draw {
                slot,
                image,
                art: Art::Gauge {
                    snapshot: Box::new(snapshot),
                    bottleneck,
                    palette: palette.map(Box::new),
                    thresholds,
                },
                title,
            }),
            Change::Tooltip => jobs.push(Job::Tooltip { slot, image }),
            Change::Nothing => {}
        }
    }

    #[cfg(target_os = "linux")]
    fn plan_extras(&mut self, jobs: &mut Vec<Job>, effective_primary_key: Option<&str>) {
        let desired = if self.config.extras_expanded {
            self.store.resolve_extras(
                effective_primary_key,
                &self.config.favorite_account_keys,
                Some(&self.config),
            )
        } else {
            Vec::new()
        };

        let previous = std::mem::take(&mut self.extra_bottlenecks);
        for key in previous.keys() {
            if !desired.iter().any(|entry| entry.key == *key) {
                self.ledger.forget(&Slot::Extra(key.clone()));
            }
        }
        self.extra_handles.retain(|(key, handle)| {
            let keep = desired.iter().any(|entry| entry.key == *key);
            if !keep {
                handle.shutdown();
            }
            keep
        });

        for entry in desired {
            let was_active = previous.get(&entry.key).copied().unwrap_or(false);
            let bottleneck = resolve_weekly_bottleneck(&entry.snapshot, was_active);
            self.extra_bottlenecks.insert(entry.key.clone(), bottleneck);
            self.plan_gauge(
                jobs,
                Slot::Extra(entry.key.clone()),
                Some(&entry.key),
                (entry.snapshot, bottleneck),
                &entry.tooltip,
                format!("Agents Manager — {}", entry.label),
            );
        }
    }

    #[cfg(target_os = "linux")]
    fn plan_monitor_icons(&mut self, jobs: &mut Vec<Job>) {
        use crate::tray_monitor_icon::{
            metric_image_key, metric_percent, metric_tooltip, metric_value,
        };

        let enabled = self
            .monitor_switch
            .as_ref()
            .is_none_or(|control| control.is_enabled());
        let metrics = sensor_icons(
            enabled,
            self.config.monitor_icons_expanded,
            &self.config.monitor_metric_keys,
        );
        for metric in std::mem::replace(&mut self.monitor_planned, metrics.clone()) {
            if !metrics.contains(&metric) {
                self.ledger.forget(&Slot::Monitor(metric));
            }
        }
        self.monitor_handles.retain(|(metric, handle)| {
            let keep = metrics.contains(metric);
            if !keep {
                handle.shutdown();
            }
            keep
        });

        for metric in metrics {
            let percent = metric_percent(&metric, &self.monitor_snapshot);
            let tooltip = metric_tooltip(
                &metric,
                &self.monitor_snapshot,
                crate::native_text::current(),
            );
            let value = metric_value(&metric, &self.monitor_snapshot).unwrap_or_default();
            let slot = Slot::Monitor(metric.clone());
            let image = image_key(&metric_image_key(&metric, percent, &value));
            match self.ledger.request(&slot, image, &tooltip) {
                Change::Draw => jobs.push(Job::Draw {
                    slot,
                    image,
                    title: format!("Agents Manager — {}", metric.to_uppercase()),
                    art: Art::Metric {
                        metric,
                        percent,
                        value,
                    },
                }),
                Change::Tooltip => jobs.push(Job::Tooltip { slot, image }),
                Change::Nothing => {}
            }
        }
    }
}

/// The sensor icons to show: the chosen metrics, while the monitor is on and they are expanded.
#[cfg(target_os = "linux")]
fn sensor_icons(monitor_on: bool, expanded: bool, chosen: &[String]) -> Vec<String> {
    if monitor_on && expanded {
        chosen.to_vec()
    } else {
        Vec::new()
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::sensor_icons;
    use crate::system_monitor::recorder::RecorderControl;

    #[test]
    fn sensor_icons_hide_while_the_monitor_is_off_and_come_back_when_on() {
        let chosen = vec!["cpu".to_owned(), "ram".to_owned()];
        let control = RecorderControl::new(true);
        let shown = |control: &RecorderControl| sensor_icons(control.is_enabled(), true, &chosen);
        assert_eq!(shown(&control), chosen);
        control.set_enabled(false);
        assert!(shown(&control).is_empty());
        control.set_enabled(true);
        assert_eq!(shown(&control), chosen);
        assert!(sensor_icons(true, false, &chosen).is_empty());
    }
}
