//! Table-driven discovery and sync-target resolution behind the trait's default methods.

use std::path::Path;

use agents_manager_core::domain::{ConfigCategory, ConfigFileEntry, ConfigFormat, ConfigScope};

use crate::entries::{add_children, build_skill_sync_entry, entry_from_path};
use crate::manifest::{ConfigRow, RowKind, rows};
use crate::probe::{is_symlinked_root, reject_symlinked_root_entries, usable_file};
use crate::{AgentAdapter, AgentRoots};

/// The part of `path` below the agent's default config directory, if it is inside it.
fn below_prefix<'p>(prefix: &str, path: &'p str) -> Option<&'p str> {
    path.strip_prefix(prefix)?.strip_prefix('/')
}

/// Base directory and relative path of a global row. With a `custom` config directory (prefix and
/// replacement), rows under the prefix move there; the others stay at `home`.
pub(crate) fn locate<'a>(
    custom: Option<(&str, &'a Path)>,
    home: &'a Path,
    path: &'a str,
) -> (&'a Path, &'a str) {
    custom
        .and_then(|(prefix, dir)| Some((dir, below_prefix(prefix, path)?)))
        .unwrap_or((home, path))
}

/// Which of a file and its fallback discovery lists: both when both are usable, so neither hides
/// the other, otherwise the usable one, or the primary when there is none.
fn listed_files<'r>(home: &Path, row: &'r ConfigRow, fallback: &'r ConfigRow) -> Vec<&'r str> {
    let usable = |row: &ConfigRow| usable_file(home, &home.join(row.path));
    match (usable(row), usable(fallback)) {
        (true, true) => vec![row.path, fallback.path],
        (false, true) => vec![fallback.path],
        _ => vec![row.path],
    }
}

/// Whether sync may prefer this file over its fallback: an empty or malformed JSON file must not
/// shadow a valid fallback.
fn readable_file(home: &Path, row: &ConfigRow) -> bool {
    let path = home.join(row.path);
    usable_file(home, &path)
        && (row.format != ConfigFormat::Json
            || std::fs::read_to_string(&path)
                .is_ok_and(|content| serde_json::from_str::<serde_json::Value>(&content).is_ok()))
}

/// Which of a file and its fallback sync writes.
fn sync_file<'r>(home: &Path, row: &'r ConfigRow, fallback: &'r ConfigRow) -> &'r str {
    if !readable_file(home, row) && usable_file(home, &home.join(fallback.path)) {
        fallback.path
    } else {
        row.path
    }
}

/// Lists the rows of one scope, in table order.
fn list<A: AgentAdapter + ?Sized>(
    adapter: &A,
    scope: ConfigScope,
    home: &Path,
    config_dir: Option<&Path>,
) -> Vec<ConfigFileEntry> {
    let kind = adapter.kind();
    let custom = adapter.config_prefix().zip(config_dir);
    let table: Vec<&ConfigRow> = rows(kind, scope).collect();
    let mut entries = Vec::new();
    let mut index = 0;
    while let Some(row) = table.get(index) {
        index += 1;
        let paths = match table.get(index) {
            Some(next) if next.kind == RowKind::FallbackFile => {
                index += 1;
                listed_files(home, row, next)
            }
            _ => vec![row.path],
        };
        for path in paths {
            let (base, relative) = locate(custom, home, path);
            match row.kind {
                RowKind::File | RowKind::FallbackFile => entries.push(entry_from_path(
                    base,
                    kind,
                    row.category,
                    row.format,
                    &base.join(relative),
                )),
                RowKind::RuleDir | RowKind::SkillDir => add_children(
                    &mut entries,
                    base,
                    kind,
                    row.category,
                    relative,
                    row.kind == RowKind::SkillDir,
                ),
            }
        }
    }
    // A symlinked custom root is not followed: entries under it stay listed with
    // `exists=false`, entries left at `home` keep their own verdict.
    if let Some((_, dir)) = custom {
        reject_symlinked_root_entries(dir, &mut entries);
    }
    entries
}

pub(crate) fn list_global<A: AgentAdapter + ?Sized>(
    adapter: &A,
    roots: AgentRoots<'_>,
) -> Vec<ConfigFileEntry> {
    list(adapter, ConfigScope::Global, roots.home, roots.config_dir)
}

pub(crate) fn list_project<A: AgentAdapter + ?Sized>(
    adapter: &A,
    root: &Path,
) -> Vec<ConfigFileEntry> {
    list(adapter, ConfigScope::Project, root, None)
}

/// The sync destination. A custom config directory applies to the global scope only, and a
/// symlinked one is refused, as discovery and authorization refuse to follow it.
pub(crate) fn sync_target<A: AgentAdapter + ?Sized>(
    adapter: &A,
    scope: ConfigScope,
    roots: AgentRoots<'_>,
    category: ConfigCategory,
    slug: &str,
) -> Option<ConfigFileEntry> {
    let kind = adapter.kind();
    let mut candidates =
        rows(kind, scope).filter(|row| row.category == category && row.is_sync_candidate());
    let row = candidates.next()?;
    let custom = adapter
        .config_prefix()
        .zip(roots.config_dir)
        .filter(|_| scope == ConfigScope::Global);
    let (base, path) = match custom {
        Some((prefix, dir)) => {
            if is_symlinked_root(dir) {
                return None;
            }
            (dir, below_prefix(prefix, row.path).unwrap_or(row.path))
        }
        None => {
            let path = candidates
                .next()
                .map_or(row.path, |fallback| sync_file(roots.home, row, fallback));
            (roots.home, path)
        }
    };
    if row.kind == RowKind::SkillDir {
        return build_skill_sync_entry(base, kind, path, slug);
    }
    Some(entry_from_path(
        base,
        kind,
        category,
        row.format,
        &base.join(path),
    ))
}
