//! The primary tray icon on each platform: StatusNotifier on Linux, Tauri elsewhere.

#[cfg(not(target_os = "linux"))]
use std::sync::Arc;

#[cfg(not(target_os = "linux"))]
use tauri::image::Image;

#[cfg(not(target_os = "linux"))]
use super::TRAY_ID;
use agents_manager_claude_accounts::quota_icon::QuotaThresholds;

use crate::tray_icon::TrayUsageSnapshot;
#[cfg(not(target_os = "linux"))]
use crate::tray_icon::{
    ICON_SIZE, render_loading_frame, render_switching_frame, render_tray_icon_rgba_with_palette,
};
#[cfg(target_os = "linux")]
use crate::tray_icon::{
    render_loading_frame_set, render_switching_frame_set, render_tray_icon_set_with_palette,
};

#[cfg(target_os = "linux")]
pub(super) type TrayFrame = Vec<crate::sni_tray::ArgbIcon>;

#[cfg(target_os = "linux")]
#[derive(Clone)]
pub(super) struct PrimaryTrayTarget(pub(super) crate::sni_tray::SniTrayHandle);

#[cfg(target_os = "linux")]
impl PrimaryTrayTarget {
    pub(super) fn set_tooltip(&self, tooltip: String) {
        self.0.set_tooltip(tooltip);
    }

    pub(super) fn update_frame(&self, frame: &TrayFrame, tooltip: &str) {
        self.0.update(frame.clone(), tooltip.to_owned());
    }

    pub(super) fn is_closed(&self) -> bool {
        self.0.is_closed()
    }
}

#[cfg(target_os = "linux")]
pub(super) fn render_primary_frame(
    snapshot: &TrayUsageSnapshot,
    bottleneck: bool,
    palette: Option<&crate::tray_accounts::ProviderGaugePalette>,
    thresholds: QuotaThresholds,
) -> TrayFrame {
    crate::sni_tray::rgba_set_to_argb_icons(render_tray_icon_set_with_palette(
        snapshot, bottleneck, palette, thresholds,
    ))
}

#[cfg(target_os = "linux")]
pub(super) fn render_switching_cached_frame(frame_index: usize) -> TrayFrame {
    crate::sni_tray::rgba_set_to_argb_icons(render_switching_frame_set(frame_index))
}

#[cfg(target_os = "linux")]
pub(super) fn render_loading_cached_frame(frame_index: usize) -> TrayFrame {
    crate::sni_tray::rgba_set_to_argb_icons(render_loading_frame_set(frame_index))
}

#[cfg(all(unix, not(target_os = "linux")))]
pub(super) type TrayFrame = Vec<u8>;

#[cfg(all(unix, not(target_os = "linux")))]
pub(super) trait NativeTraySink: Send + Sync {
    fn update_rgba(&self, rgba: Vec<u8>, tooltip: &str);
    fn set_tooltip(&self, tooltip: &str);
    fn is_closed(&self) -> bool;
}

#[cfg(all(unix, not(target_os = "linux")))]
pub(super) struct TauriTraySink<R: tauri::Runtime> {
    pub(super) app: tauri::AppHandle<R>,
}

#[cfg(all(unix, not(target_os = "linux")))]
impl<R: tauri::Runtime> NativeTraySink for TauriTraySink<R> {
    fn update_rgba(&self, rgba: Vec<u8>, tooltip: &str) {
        // Queue instead of waiting: callers hold `TRAY_CONTROLLER`, which the main
        // thread also locks, so blocking on it here would deadlock.
        let app = self.app.clone();
        let tooltip = tooltip.to_owned();
        let _ = self.app.run_on_main_thread(move || {
            if let Some(tray) = app.tray_by_id(TRAY_ID) {
                let image = Image::new_owned(rgba, ICON_SIZE, ICON_SIZE);
                let _ = tray.set_icon(Some(image));
                let _ = tray.set_tooltip(Some(tooltip));
            }
        });
    }

    fn set_tooltip(&self, tooltip: &str) {
        let app = self.app.clone();
        let tooltip = tooltip.to_owned();
        let _ = self.app.run_on_main_thread(move || {
            if let Some(tray) = app.tray_by_id(TRAY_ID) {
                let _ = tray.set_tooltip(Some(tooltip));
            }
        });
    }

    fn is_closed(&self) -> bool {
        self.app.tray_by_id(TRAY_ID).is_none()
    }
}

#[cfg(all(unix, not(target_os = "linux")))]
#[derive(Clone)]
pub(super) struct PrimaryTrayTarget(pub(super) Arc<dyn NativeTraySink>);

#[cfg(all(unix, not(target_os = "linux")))]
impl PrimaryTrayTarget {
    pub(super) fn set_tooltip(&self, tooltip: String) {
        self.0.set_tooltip(&tooltip);
    }

    pub(super) fn update_frame(&self, frame: &TrayFrame, tooltip: &str) {
        self.0.update_rgba(frame.clone(), tooltip);
    }

    pub(super) fn is_closed(&self) -> bool {
        self.0.is_closed()
    }
}

#[cfg(all(unix, not(target_os = "linux")))]
pub(super) fn render_primary_frame(
    snapshot: &TrayUsageSnapshot,
    bottleneck: bool,
    palette: Option<&crate::tray_accounts::ProviderGaugePalette>,
    thresholds: QuotaThresholds,
) -> TrayFrame {
    render_tray_icon_rgba_with_palette(snapshot, bottleneck, palette, thresholds)
}

#[cfg(all(unix, not(target_os = "linux")))]
pub(super) fn render_switching_cached_frame(frame_index: usize) -> TrayFrame {
    render_switching_frame(frame_index)
}

#[cfg(all(unix, not(target_os = "linux")))]
pub(super) fn render_loading_cached_frame(frame_index: usize) -> TrayFrame {
    render_loading_frame(frame_index)
}
