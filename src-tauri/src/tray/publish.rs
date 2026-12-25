//! Draws changed icons without holding the controller lock, then publishes the ones that are
//! still wanted.

#[cfg(target_os = "linux")]
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

use agents_manager_claude_accounts::quota_icon::QuotaThresholds;

use super::ledger::Slot;
use super::{TRAY_CONTROLLER, TrayController, TrayFrame, is_tray_animating, render_primary_frame};
use crate::tray_icon::TrayUsageSnapshot;

#[cfg(target_os = "linux")]
static NEXT_SNI_BUS_SEQ: AtomicU64 = AtomicU64::new(2);

/// Everything needed to draw one picture, copied out of the controller.
pub(super) enum Art {
    Gauge {
        snapshot: Box<TrayUsageSnapshot>,
        bottleneck: bool,
        palette: Option<Box<crate::tray_accounts::ProviderGaugePalette>>,
        thresholds: QuotaThresholds,
    },
    #[cfg(target_os = "linux")]
    Metric {
        metric: String,
        percent: Option<f64>,
        value: String,
    },
}

impl Art {
    fn draw(&self) -> TrayFrame {
        match self {
            Self::Gauge {
                snapshot,
                bottleneck,
                palette,
                thresholds,
            } => render_primary_frame(snapshot, *bottleneck, palette.as_deref(), *thresholds),
            #[cfg(target_os = "linux")]
            Self::Metric {
                metric,
                percent,
                value,
            } => crate::sni_tray::rgba_rect_set_to_argb_icons(
                crate::tray_monitor_icon::render_metric_icon_set(metric, *percent, value),
            ),
        }
    }
}

pub(super) enum Job {
    Draw {
        slot: Slot,
        image: u64,
        art: Art,
        /// Title of the item, used when it does not exist yet.
        title: String,
    },
    Tooltip {
        slot: Slot,
        image: u64,
    },
}

pub(super) enum Drawn {
    Icon {
        slot: Slot,
        image: u64,
        frame: TrayFrame,
        title: String,
    },
    Tooltip {
        slot: Slot,
        image: u64,
    },
}

pub(super) fn draw(jobs: Vec<Job>) -> Vec<Drawn> {
    jobs.into_iter()
        .map(|job| match job {
            Job::Draw {
                slot,
                image,
                art,
                title,
            } => Drawn::Icon {
                slot,
                image,
                frame: art.draw(),
                title,
            },
            Job::Tooltip { slot, image } => Drawn::Tooltip { slot, image },
        })
        .collect()
}

/// Applies `change` under the lock, draws what it left outdated with the lock released and
/// publishes it. Returns `None` while there is no tray.
pub(super) fn update_controller<T>(change: impl FnOnce(&mut TrayController) -> T) -> Option<T> {
    let (out, jobs) = {
        let mut guard = TRAY_CONTROLLER.lock().ok()?;
        let controller = guard.as_mut()?;
        let out = change(controller);
        (out, controller.plan())
    };
    if jobs.is_empty() {
        return Some(out);
    }
    let drawn = draw(jobs);
    if let Ok(mut guard) = TRAY_CONTROLLER.lock()
        && let Some(controller) = guard.as_mut()
    {
        controller.publish(drawn);
    }
    Some(out)
}

impl TrayController {
    pub(super) fn publish(&mut self, drawn: Vec<Drawn>) {
        for item in drawn {
            match item {
                Drawn::Icon {
                    slot,
                    image,
                    frame,
                    title,
                } => {
                    let Some(tooltip) = self.ledger.current(&slot, image).map(str::to_owned) else {
                        continue;
                    };
                    self.publish_icon(slot, frame, tooltip, title);
                }
                Drawn::Tooltip { slot, image } => {
                    if let Some(tooltip) = self.ledger.current(&slot, image).map(str::to_owned) {
                        self.publish_tooltip(&slot, tooltip);
                    }
                }
            }
        }
    }

    fn publish_icon(&mut self, slot: Slot, frame: TrayFrame, tooltip: String, title: String) {
        match slot {
            Slot::Primary => {
                let _ = title;
                if is_tray_animating() {
                    // The spinner owns the icon; draw again once it stops.
                    self.ledger.forget(&Slot::Primary);
                } else {
                    self.primary.update_frame(&frame, &tooltip);
                }
            }
            #[cfg(target_os = "linux")]
            Slot::Extra(key) => {
                if let Some((_, handle)) = self.extra_handles.iter().find(|(k, _)| *k == key) {
                    handle.update(frame, tooltip);
                } else {
                    let id = crate::tray_accounts::sni_id_for_account_key(&key);
                    let handle = self.spawn_item(id, title, frame, tooltip);
                    self.extra_handles.push((key, handle));
                }
            }
            #[cfg(target_os = "linux")]
            Slot::Monitor(metric) => {
                if let Some((_, handle)) = self.monitor_handles.iter().find(|(k, _)| *k == metric) {
                    handle.update(frame, tooltip);
                } else {
                    let id = crate::tray_accounts::sni_id_for_monitor_metric(&metric);
                    let handle = self.spawn_item(id, title, frame, tooltip);
                    self.monitor_handles.push((metric, handle));
                }
            }
        }
    }

    fn publish_tooltip(&mut self, slot: &Slot, tooltip: String) {
        match slot {
            Slot::Primary => {
                if !is_tray_animating() {
                    self.primary.set_tooltip(tooltip);
                }
            }
            #[cfg(target_os = "linux")]
            Slot::Extra(key) => {
                if let Some((_, handle)) = self.extra_handles.iter().find(|(k, _)| k == key) {
                    handle.set_tooltip(tooltip);
                }
            }
            #[cfg(target_os = "linux")]
            Slot::Monitor(metric) => {
                if let Some((_, handle)) = self.monitor_handles.iter().find(|(k, _)| k == metric) {
                    handle.set_tooltip(tooltip);
                }
            }
        }
    }

    #[cfg(target_os = "linux")]
    fn spawn_item(
        &self,
        id: String,
        title: String,
        frame: TrayFrame,
        tooltip: String,
    ) -> crate::sni_tray::SniTrayHandle {
        let seq = NEXT_SNI_BUS_SEQ.fetch_add(1, Ordering::Relaxed);
        crate::sni_tray::SniTrayHandle::spawn_named(
            id,
            title,
            seq.to_string(),
            frame,
            tooltip,
            Arc::clone(&self.toggle_cb),
            Arc::clone(&self.open_main_cb),
        )
    }

    /// Makes every tray host read its menu again.
    pub(super) fn refresh_menus(&self) {
        #[cfg(target_os = "linux")]
        {
            self.primary.0.menu_changed();
            for (_, handle) in self.extra_handles.iter().chain(&self.monitor_handles) {
                handle.menu_changed();
            }
        }
    }

    /// Plans, draws and publishes in one go, for tests without the global controller.
    #[cfg(all(test, not(target_os = "linux")))]
    pub(super) fn redraw(&mut self) {
        let jobs = self.plan();
        self.publish(draw(jobs));
    }
}
