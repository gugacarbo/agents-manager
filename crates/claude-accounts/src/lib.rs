use std::path::Path;

pub mod desktop;
pub mod problem;
#[cfg(unix)]
pub mod process;
pub mod quota_icon;
pub mod sessions;
#[cfg(unix)]
mod singleton;
pub mod snapshots;
pub mod source;
pub mod spaces;
pub mod ssh_import;
pub mod switcher;

pub const STORE_NAME: &str = "claude-desktop-switcher";

/// Protect both normal store paths and symlink aliases from editors and sync.
pub fn is_private_path(store: &Path, path: &Path) -> bool {
    if path.starts_with(store) {
        return true;
    }
    let store_canon = store.canonicalize().ok();
    let matches_store = |candidate: &Path| -> bool {
        candidate.starts_with(store)
            || store_canon
                .as_ref()
                .is_some_and(|root| candidate.starts_with(root))
    };
    if let Ok(canon) = path.canonicalize() {
        return matches_store(&canon);
    }
    let mut cur = path.parent();
    while let Some(parent) = cur {
        if let Ok(canon) = parent.canonicalize() {
            return matches_store(&canon);
        }
        cur = parent.parent();
    }
    false
}
