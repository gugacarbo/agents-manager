//! Table-driven detection behind [`AgentAdapter::detect`]: the evidence is the agent's own global
//! rows in the manifest, so a new path is probed without touching the adapter.

use std::path::{Path, PathBuf};

use agents_manager_core::domain::{AgentSummary, ConfigScope};

use crate::discovery::locate;
use crate::manifest::{ConfigRow, RowKind, rows};
use crate::probe::{
    detect_from_usable_global_entries, non_utf8_usable_child_reason, unavailable_reason,
};
use crate::{AgentAdapter, AgentRoots};

/// Detected only when at least one managed file is usable: an empty config directory is not
/// evidence, and neither is a [`RowKind::FallbackFile`], which another tool may own, nor a
/// [`ConfigRow::shared`] location. Shared locations are not probed for problems either.
pub(crate) fn detect<A: AgentAdapter + ?Sized>(adapter: &A, roots: AgentRoots<'_>) -> AgentSummary {
    let home = roots.home;
    let custom = adapter.config_prefix().zip(roots.config_dir);
    let (shared, table): (Vec<&ConfigRow>, Vec<&ConfigRow>) =
        rows(adapter.kind(), ConfigScope::Global).partition(|row| row.shared);
    let of_kind = |kind: RowKind| table.iter().copied().filter(move |row| row.kind == kind);
    let absolute = |path: &str| {
        let (base, relative) = locate(custom, home, path);
        base.join(relative)
    };

    let mut config_dirs = Vec::new();
    // Parents come first, so the reason names the outermost broken directory.
    let mut probed_dirs: Vec<PathBuf> = Vec::new();
    for dir in adapter.config_dirs() {
        match custom {
            Some((prefix, custom_dir)) if *dir == prefix => {
                config_dirs.push(custom_dir.to_path_buf());
                probed_dirs.push(custom_dir.to_path_buf());
            }
            _ => {
                config_dirs.push(home.join(dir));
                let parents = dir
                    .match_indices('/')
                    .map(|(end, _)| home.join(&dir[..end]));
                probed_dirs.extend(parents.chain([home.join(dir)]));
            }
        }
    }
    let child_dirs = || of_kind(RowKind::SkillDir).chain(of_kind(RowKind::RuleDir));
    probed_dirs.extend(child_dirs().map(|row| absolute(row.path)));
    let files: Vec<PathBuf> = of_kind(RowKind::File)
        .map(|row| absolute(row.path))
        .collect();
    let unavailable = unavailable_reason(&probed_dirs, &files).or_else(|| {
        child_dirs().find_map(|row| {
            let (base, relative) = locate(custom, home, row.path);
            non_utf8_usable_child_reason(base, relative, row.kind == RowKind::SkillDir)
        })
    });

    let not_evidence: Vec<PathBuf> = of_kind(RowKind::FallbackFile)
        .chain(shared)
        .map(|row| absolute(row.path))
        .collect();
    detect_from_usable_global_entries(
        adapter.kind(),
        adapter.name(),
        &adapter.list_global_configs(roots),
        |entry| {
            !not_evidence
                .iter()
                .any(|path| Path::new(&entry.path).starts_with(path))
        },
        |entry| {
            config_dirs
                .iter()
                .find(|dir| Path::new(&entry.path).starts_with(dir))
                .map_or_else(
                    || entry.path.clone(),
                    |dir| dir.to_string_lossy().into_owned(),
                )
        },
        unavailable,
    )
}
