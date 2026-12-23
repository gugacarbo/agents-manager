//! Table-driven discovery and sync-target resolution behind the trait's default methods.

use std::path::Path;

use agents_manager_core::domain::{ConfigCategory, ConfigFileEntry, ConfigScope};

use crate::entries::{add_children, build_skill_sync_entry, entry_from_path};
use crate::manifest::{ConfigRow, RowKind, rows};
use crate::probe::{is_symlinked_root, reject_symlinked_root_entries};
use crate::{AgentAdapter, AgentRoots};

/// The part of `path` below the agent's default config directory, if it is inside it.
fn below_prefix<'p>(prefix: &str, path: &'p str) -> Option<&'p str> {
    path.strip_prefix(prefix)?.strip_prefix('/')
}

/// Lists `selected` rows. With a custom config directory, rows under the agent's default one move
/// there; the others stay at `home`.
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
                adapter.listed_files(home, row.path, next.path)
            }
            _ => vec![row.path],
        };
        for path in paths {
            let (base, relative) = custom
                .and_then(|(prefix, dir)| Some((dir, below_prefix(prefix, path)?)))
                .unwrap_or((home, path));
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
            let path = candidates.next().map_or(row.path, |fallback| {
                adapter.sync_file(roots.home, row.path, fallback.path)
            });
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
