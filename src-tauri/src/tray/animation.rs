//! Spinner shown on the primary icon while accounts switch or load.

#[cfg(unix)]
use std::sync::{
    OnceLock,
    atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
};
#[cfg(unix)]
use std::time::Duration;

#[cfg(unix)]
use super::ledger::Slot;
#[cfg(unix)]
use super::publish::update_controller;
#[cfg(unix)]
use super::{
    TRAY_CONTROLLER, TrayFrame, render_loading_cached_frame, render_switching_cached_frame,
};
#[cfg(unix)]
use crate::native_text::{Text, text};
#[cfg(unix)]
use crate::tray_icon::SWITCH_ANIMATION_FRAMES;

#[cfg(unix)]
pub(super) static SWITCHING_COUNT: AtomicUsize = AtomicUsize::new(0);
#[cfg(unix)]
pub(super) static LOADING_COUNT: AtomicUsize = AtomicUsize::new(0);
#[cfg(unix)]
pub(super) static HAS_PRIMARY_USAGE_DATA: AtomicBool = AtomicBool::new(false);
#[cfg(unix)]
pub(super) static ANIM_GEN: AtomicU64 = AtomicU64::new(0);
#[cfg(unix)]
pub(super) static SWITCHING_FRAMES: OnceLock<Vec<TrayFrame>> = OnceLock::new();
#[cfg(unix)]
pub(super) static LOADING_FRAMES: OnceLock<Vec<TrayFrame>> = OnceLock::new();
#[cfg(unix)]
pub(super) const ANIMATION_FRAME_INTERVAL: Duration = Duration::from_millis(83);

#[cfg(unix)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TrayAnimKind {
    Loading,
    Switching,
}

#[cfg(unix)]
pub(super) fn resolve_anim_kind(
    switching_count: usize,
    loading_count: usize,
    has_primary_usage_data: bool,
) -> Option<TrayAnimKind> {
    if switching_count > 0 {
        Some(TrayAnimKind::Switching)
    } else if loading_count > 0 && !has_primary_usage_data {
        Some(TrayAnimKind::Loading)
    } else {
        None
    }
}

#[cfg(unix)]
pub(super) fn active_anim_kind() -> Option<TrayAnimKind> {
    resolve_anim_kind(
        SWITCHING_COUNT.load(Ordering::SeqCst),
        LOADING_COUNT.load(Ordering::SeqCst),
        HAS_PRIMARY_USAGE_DATA.load(Ordering::SeqCst),
    )
}

#[cfg(unix)]
pub(super) fn is_tray_animating() -> bool {
    active_anim_kind().is_some()
}

#[cfg(unix)]
pub(super) fn switching_animation_frames() -> &'static [TrayFrame] {
    SWITCHING_FRAMES.get_or_init(|| {
        (0..SWITCH_ANIMATION_FRAMES)
            .map(render_switching_cached_frame)
            .collect()
    })
}

#[cfg(unix)]
pub(super) fn loading_animation_frames() -> &'static [TrayFrame] {
    LOADING_FRAMES.get_or_init(|| {
        (0..SWITCH_ANIMATION_FRAMES)
            .map(render_loading_cached_frame)
            .collect()
    })
}

#[cfg(unix)]
pub(super) fn sync_tray_animation() {
    let token = ANIM_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let Some(kind) = active_anim_kind() else {
        update_controller(|_| ());
        return;
    };

    let primary = TRAY_CONTROLLER.lock().ok().and_then(|mut guard| {
        guard.as_mut().map(|controller| {
            // The frames overwrite the gauge, so it has to be drawn again afterwards.
            controller.ledger.forget(&Slot::Primary);
            controller.primary.clone()
        })
    });

    if let Some(handle) = primary {
        tauri::async_runtime::spawn(async move {
            let (frames, tooltip) = match kind {
                TrayAnimKind::Switching => (
                    tauri::async_runtime::spawn_blocking(switching_animation_frames)
                        .await
                        .unwrap_or(&[]),
                    Text::SwitchingTooltip,
                ),
                TrayAnimKind::Loading => (
                    tauri::async_runtime::spawn_blocking(loading_animation_frames)
                        .await
                        .unwrap_or(&[]),
                    Text::LoadingTooltip,
                ),
            };
            if frames.is_empty() {
                return;
            }
            let mut idx = 0usize;
            while !handle.is_closed() {
                // Checked and written under the lock so a late frame cannot land on top of
                // the gauge published when the animation ends.
                {
                    let _guard = TRAY_CONTROLLER.lock();
                    if ANIM_GEN.load(Ordering::SeqCst) != token {
                        break;
                    }
                    handle.update_frame(&frames[idx % frames.len()], text(tooltip));
                }
                idx = idx.wrapping_add(1);
                let _ = tauri::async_runtime::spawn_blocking(|| {
                    std::thread::sleep(ANIMATION_FRAME_INTERVAL);
                })
                .await;
            }
        });
    }
}

/// RAII guard animating the tray icon during switches/fetches.
#[cfg_attr(not(unix), allow(dead_code))]
pub struct TrayActivityGuard {
    #[cfg(unix)]
    pub(super) kind: Option<TrayAnimKind>,
}

#[cfg(unix)]
impl Drop for TrayActivityGuard {
    fn drop(&mut self) {
        let Some(kind) = self.kind else {
            return;
        };
        match kind {
            TrayAnimKind::Switching => {
                SWITCHING_COUNT.fetch_sub(1, Ordering::SeqCst);
            }
            TrayAnimKind::Loading => {
                LOADING_COUNT.fetch_sub(1, Ordering::SeqCst);
            }
        }
        sync_tray_animation();
    }
}

/// Starts the dual-arc tray animation for the guard's lifetime.
#[cfg(unix)]
pub fn begin_account_switch() -> TrayActivityGuard {
    SWITCHING_COUNT.fetch_add(1, Ordering::SeqCst);
    sync_tray_animation();
    TrayActivityGuard {
        kind: Some(TrayAnimKind::Switching),
    }
}

/// Starts the hexagonal loading spinner for the guard's lifetime only when
/// there is no prior usage data for the primary tray account.
#[cfg(unix)]
pub fn begin_loading() -> TrayActivityGuard {
    if HAS_PRIMARY_USAGE_DATA.load(Ordering::SeqCst) {
        return TrayActivityGuard { kind: None };
    }
    LOADING_COUNT.fetch_add(1, Ordering::SeqCst);
    sync_tray_animation();
    TrayActivityGuard {
        kind: Some(TrayAnimKind::Loading),
    }
}

/// No-op on non-Unix targets.
#[cfg(not(unix))]
#[allow(dead_code)]
pub fn begin_account_switch() -> TrayActivityGuard {
    TrayActivityGuard {}
}

/// No-op on non-Unix targets.
#[cfg(not(unix))]
#[allow(dead_code)]
pub fn begin_loading() -> TrayActivityGuard {
    TrayActivityGuard {}
}
