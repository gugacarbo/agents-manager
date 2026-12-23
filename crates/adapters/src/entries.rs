use std::path::Path;

use agents_manager_core::domain::{AgentKind, ConfigCategory, ConfigFileEntry, ConfigFormat};

use crate::probe::{path_is_utf8, usable_file};

pub(crate) fn is_valid_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

pub(crate) fn build_config_entry(
    root: &Path,
    agent: AgentKind,
    category: ConfigCategory,
    format: ConfigFormat,
    relative: &str,
) -> ConfigFileEntry {
    let path = root.join(relative);
    entry_from_path(root, agent, category, format, &path)
}

/// Builds an entry from the original `PathBuf` (never round-tripped through a
/// lossy string) for the usable probe, but `exists` additionally requires
/// the path to be valid UTF-8: a non-round-trippable `path: String` must
/// never advertise `exists=true` for a file the transport cannot denote
/// (Configs honestly shows `exists=false`; detection surfaces the
/// present-but-unusable state as `Unavailable` via the probes).
pub(crate) fn entry_from_path(
    root: &Path,
    agent: AgentKind,
    category: ConfigCategory,
    format: ConfigFormat,
    path: &Path,
) -> ConfigFileEntry {
    ConfigFileEntry {
        agent,
        category,
        format,
        label: path.file_name().map_or_else(
            || path.to_string_lossy().into_owned(),
            |name| name.to_string_lossy().into_owned(),
        ),
        path: path.to_string_lossy().into_owned(),
        exists: usable_file(root, path) && path_is_utf8(path),
    }
}

pub(crate) fn build_skill_sync_entry(
    root: &Path,
    agent: AgentKind,
    skills_dir: &str,
    slug: &str,
) -> Option<ConfigFileEntry> {
    if !is_valid_slug(slug) {
        return None;
    }
    Some(build_config_entry(
        root,
        agent,
        ConfigCategory::Skills,
        ConfigFormat::Markdown,
        &format!("{skills_dir}/{slug}/SKILL.md"),
    ))
}

pub(crate) fn add(
    entries: &mut Vec<ConfigFileEntry>,
    home: &Path,
    agent: AgentKind,
    category: ConfigCategory,
    format: ConfigFormat,
    relative: &str,
) {
    entries.push(build_config_entry(home, agent, category, format, relative));
}

pub(crate) fn add_children(
    entries: &mut Vec<ConfigFileEntry>,
    home: &Path,
    agent: AgentKind,
    category: ConfigCategory,
    relative: &str,
    skills: bool,
) {
    let Ok(children) = std::fs::read_dir(home.join(relative)) else {
        return;
    };
    let mut paths: Vec<_> = children
        .filter_map(Result::ok)
        .map(|child| child.path())
        .collect();
    paths.sort();
    for child in paths {
        let path = if skills {
            child.join("SKILL.md")
        } else {
            child
        };
        // Coherent with `allowed_config`: symlinked skill dirs/files are
        // excluded instead of being advertised as existing.
        if !usable_file(home, &path) || (!skills && path.extension().is_none_or(|ext| ext != "md"))
        {
            continue;
        }
        entries.push(entry_from_path(
            home,
            agent,
            category,
            ConfigFormat::Markdown,
            &path,
        ));
    }
}
