use std::path::Path;

use agents_manager_core::domain::ConfigFileEntry;

use crate::probe::is_symlinked_root;
use crate::{ConfigDirs, all_adapters};

/// Reject symlink traversal in destination ancestors, while leaving the final link
/// (or skill directory link) for the sync engine to validate.
pub fn safe_sync_target(root: &Path, target: &Path, skill: bool) -> bool {
    let Some(parent) = target.parent() else {
        return false;
    };
    let ancestor = if skill {
        parent.parent().unwrap_or(parent)
    } else {
        parent
    };
    ancestor == root || safe_relative(root, ancestor)
}

/// Resolves `path` canonically when it exists; for a missing file (a
/// discovered `exists=false` entry being created through the UI) resolves
/// the parent directory and re-appends the file name, so a symlink whose
/// canonical target stays under the root still resolves inside it.
fn has_parent_component(path: &Path) -> bool {
    path.components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
}

/// Fail-closed resolution: a missing file resolves through the nearest
/// ancestor that canonicalizes, with the remaining suffix re-appended —
/// so a discovered entry under an absent subdirectory (e.g. a project
/// without `.claude/` yet) still resolves inside its root. When an
/// *existing* suffix component is a symlink (checked with `lstat`, so a
/// dangling/pending symlink counts), return `None` instead of the
/// lexical spelling — a pending symlinked parent pointing outside must
/// never authorize by lexical fallback. Likewise, an existing ancestor
/// or suffix component that is not a directory (a regular file used as a
/// path component) returns `None`: downstream would fail visibly anyway,
/// but a file component must not authorize by lexical fallback either.
fn resolved_path(path: &Path) -> Option<std::path::PathBuf> {
    if let Ok(canonical) = path.canonicalize() {
        return Some(canonical);
    }
    for ancestor in path.ancestors().skip(1) {
        let Ok(canonical_ancestor) = ancestor.canonicalize() else {
            continue;
        };
        if !canonical_ancestor.is_dir() {
            continue;
        }
        let suffix = path.strip_prefix(ancestor).ok()?;
        let mut current = ancestor.to_path_buf();
        for component in suffix.components() {
            if !matches!(component, std::path::Component::Normal(name) if !name.is_empty()) {
                return None;
            }
            current.push(component.as_os_str());
            if let Ok(metadata) = std::fs::symlink_metadata(&current)
                && (metadata.file_type().is_symlink() || !metadata.is_dir())
            {
                return None;
            }
        }
        return Some(canonical_ancestor.join(suffix));
    }
    None
}

/// Resolve a path only when it belongs to a registered project and is discovered.
pub fn allowed_project_config(
    roots: &[std::path::PathBuf],
    path: &Path,
) -> Option<ConfigFileEntry> {
    // Platforms such as macOS report canonical roots (/private/var) while
    // callers may register either form. Resolve the root itself, reject a
    // symlinked root, then match the discovered entry by its resolved path.
    // Resolution (not `safe_relative`) is what admits a symlink whose
    // canonical target stays under the root — mirroring into the global
    // `allowed_config` below — while a symlinked root stays rejected.
    // Missing discovered files resolve via their parent so they can be
    // created through the UI (`exists=false` entries are openable).
    if has_parent_component(path) {
        return None;
    }
    let requested = resolved_path(path)?;
    roots
        .iter()
        .filter_map(|root| {
            if std::fs::symlink_metadata(root)
                .is_ok_and(|metadata| metadata.file_type().is_symlink())
            {
                return None;
            }
            let canonical_root = root.canonicalize().ok()?;
            if !requested.starts_with(&canonical_root) {
                return None;
            }
            Some(canonical_root)
        })
        .flat_map(|root| {
            all_adapters()
                .into_iter()
                .flat_map(move |adapter| adapter.list_project_configs(&root))
        })
        .find(|entry| {
            let entry_path = Path::new(&entry.path);
            entry_path == path || resolved_path(entry_path).is_some_and(|r| r == requested)
        })
}

pub(crate) fn safe_relative(root: &Path, path: &Path) -> bool {
    let Ok(relative) = path.strip_prefix(root) else {
        return false;
    };
    let mut current = root.to_path_buf();
    for component in relative.components() {
        if !matches!(component, std::path::Component::Normal(_)) {
            return false;
        }
        current.push(component);
        if std::fs::symlink_metadata(&current)
            .is_ok_and(|metadata| metadata.file_type().is_symlink())
        {
            return false;
        }
    }
    true
}

/// Resolve only an exact discovered path, rejecting symbolic-link traversal.
pub fn allowed_config(home: &Path, path: &Path) -> Option<ConfigFileEntry> {
    allowed_config_with_config_dirs(home, path, &ConfigDirs::default())
}

/// Like `allowed_config`, additionally accepting exact discovered entries
/// under the custom config directories, each scoped to its own resolved dir
/// (siblings of those dirs stay unauthorized).
///
/// Authorization aligns with the project rule (`allowed_project_config`):
/// a path is accepted when its *resolved* form (canonical target for an
/// existing symlink, canonical parent + name for a missing file) stays
/// under the canonical home and matches a discovered entry by resolved
/// path. The discovered `entry.exists` keeps the stricter round-1 rule
/// (usable = file with no symlink component), so a symlinked config is
/// readable/savable through the link — and `save_config` canonicalizes
/// before persisting, preserving the link — without being advertised or
/// detected as usable evidence. Symlinks escaping home stay rejected.
pub fn allowed_config_with_config_dirs(
    home: &Path,
    path: &Path,
    dirs: &ConfigDirs<'_>,
) -> Option<ConfigFileEntry> {
    // A symlinked custom root is never followed (parity with the default
    // symlink-is-unusable rule): dropping it here also keeps the branches
    // below from resurrecting its entries through home-relative matching.
    let dirs = dirs.clone().retain(|dir| !is_symlinked_root(dir));
    let discovered = || {
        all_adapters()
            .into_iter()
            .flat_map(|adapter| adapter.list_global_configs(dirs.roots(adapter.kind(), home)))
    };
    // Lexical `..` spellings stay rejected even when they resolve inside
    // home; confinement decisions use resolved paths, not traversal tricks.
    if has_parent_component(path) {
        return None;
    }
    if safe_relative(home, path)
        && let Some(entry) = discovered().find(|entry| Path::new(&entry.path) == path)
    {
        return Some(entry);
    }
    let requested = resolved_path(path)?;
    if let Ok(canonical_home) = home.canonicalize()
        && requested.starts_with(&canonical_home)
        && let Some(entry) = discovered().find(|entry| {
            let entry_path = Path::new(&entry.path);
            entry_path == path || resolved_path(entry_path).is_some_and(|r| r == requested)
        })
    {
        return Some(entry);
    }
    // Same fail-closed-but-absent-tolerant resolution as `requested` for
    // each custom dir: a dir that does not exist yet (pending creation)
    // resolves via its nearest existing ancestor, while a pending
    // symlinked dir is rejected by `resolved_path`'s existing-suffix rule.
    // Authorization is scoped to the resolved custom dir only — siblings
    // under the same parent are never opened by this branch.
    let in_custom_dir = |dir: &Path, entries: Vec<ConfigFileEntry>| {
        // Symlinked custom roots are rejected outright (see above), even
        // when their canonical target would stay in scope.
        if is_symlinked_root(dir) {
            return None;
        }
        let canonical_dir = resolved_path(dir)?;
        if !requested.starts_with(&canonical_dir) {
            return None;
        }
        entries.into_iter().find(|entry| {
            let entry_path = Path::new(&entry.path);
            entry_path == path || resolved_path(entry_path).is_some_and(|r| r == requested)
        })
    };
    // Only an agent that has a config directory to relocate opens one.
    for adapter in all_adapters() {
        if adapter.config_prefix().is_some()
            && let Some(dir) = dirs.get(adapter.kind())
            && let Some(entry) = in_custom_dir(
                dir,
                adapter.list_global_configs(dirs.roots(adapter.kind(), home)),
            )
        {
            return Some(entry);
        }
    }
    None
}
