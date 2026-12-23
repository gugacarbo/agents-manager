//! Persistence of the popover position the user dragged it to.

use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

use super::position_save;

pub(super) const TRAY_POSITION_FILE: &str = "tray-position.json";
pub(super) const TRAY_POS_SAVE_DEBOUNCE: Duration = Duration::from_millis(500);
pub(super) static PINNED_TRAY_POS: Mutex<Option<(i32, i32)>> = Mutex::new(None);
pub(super) static PROGRAMMATIC_MOVE: AtomicBool = AtomicBool::new(false);

/// Late `Moved` events (compositor repositioning after our move) are
/// suppressed for this long instead of the old fixed 25ms flag window.
pub(super) const PROGRAMMATIC_MOVE_SUPPRESS: Duration = Duration::from_millis(500);
pub(super) static LAST_PROGRAMMATIC_MOVE: Mutex<Option<Instant>> = Mutex::new(None);

pub(super) fn record_programmatic_move() {
    PROGRAMMATIC_MOVE.store(true, Ordering::Relaxed);
    if let Ok(mut guard) = LAST_PROGRAMMATIC_MOVE.lock() {
        *guard = Some(Instant::now());
    }
}

pub(super) fn recently_programmatically_moved() -> bool {
    PROGRAMMATIC_MOVE.load(Ordering::Relaxed)
        && LAST_PROGRAMMATIC_MOVE
            .lock()
            .ok()
            .and_then(|guard| *guard)
            .is_some_and(|instant| instant.elapsed() < PROGRAMMATIC_MOVE_SUPPRESS)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) struct PersistedTrayPos {
    pub(super) x: i32,
    pub(super) y: i32,
}

pub(super) fn tray_position_path() -> Option<std::path::PathBuf> {
    crate::commands::data_dir()
        .ok()
        .map(|dir| dir.join(TRAY_POSITION_FILE))
}

pub(super) fn load_tray_pos_from(path: &std::path::Path) -> Option<(i32, i32)> {
    let bytes = std::fs::read(path).ok()?;
    let pos: PersistedTrayPos = serde_json::from_slice(&bytes).ok()?;
    Some((pos.x, pos.y))
}

pub(super) fn save_tray_pos_to(path: &std::path::Path, pos: (i32, i32)) -> std::io::Result<()> {
    use std::io::Write;

    let parent = path.parent().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("tray position path has no parent: {}", path.display()),
        )
    })?;
    std::fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    let payload = serde_json::to_vec_pretty(&PersistedTrayPos { x: pos.0, y: pos.1 })
        .map_err(std::io::Error::other)?;
    temp.write_all(&payload)?;
    temp.persist(path).map_err(|err| err.error)?;
    Ok(())
}

pub(super) fn load_pinned_tray_pos() -> Option<(i32, i32)> {
    if let Ok(guard) = PINNED_TRAY_POS.lock()
        && let Some(pos) = *guard
    {
        return Some(pos);
    }

    let disk_pos = tray_position_path().and_then(|path| load_tray_pos_from(&path));
    if let Some(pos) = disk_pos
        && let Ok(mut guard) = PINNED_TRAY_POS.lock()
        && guard.is_none()
    {
        *guard = Some(pos);
    }
    disk_pos
}

pub(super) fn save_pinned_tray_pos(pos: (i32, i32)) {
    let changed = if let Ok(mut guard) = PINNED_TRAY_POS.lock() {
        if *guard == Some(pos) {
            false
        } else {
            *guard = Some(pos);
            true
        }
    } else {
        false
    };

    if changed {
        TRAY_POS_SAVE.schedule(TRAY_POS_SAVE_DEBOUNCE, write_pinned_tray_pos);
    }
}

pub(super) static TRAY_POS_SAVE: position_save::Debounced = position_save::Debounced::new();

pub(super) fn write_pinned_tray_pos() {
    let latest = PINNED_TRAY_POS.lock().ok().and_then(|guard| *guard);
    if let (Some(pos), Some(path)) = (latest, tray_position_path()) {
        let _ = save_tray_pos_to(&path, pos);
    }
}

/// Writes a position still waiting for its debounce; call before the process exits.
pub fn flush_pinned_tray_pos() {
    TRAY_POS_SAVE.flush(write_pinned_tray_pos);
}
