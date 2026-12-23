//! How a linked destination compares with the library item today.
use super::{
    ImportSkillFile, Link, compute_proposed_content, content_sha256, infer_category_from_id,
    is_toml_path, normalize_settings_content, read_item_source_content_at, rule_sync,
    skill_payload_fingerprint, target_hash,
};
use crate::domain::{ConfigCategory, ConfigFormat, SyncStrategy, SyncTargetStatus};
use serde_json::Value;
use std::{cell::RefCell, collections::HashMap, fs, path::Path, rc::Rc};

/// The item of a library this machine cannot read from disk (an SSH one), as
/// last listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceSnapshot {
    /// The main file as the editor shows it (TOML settings as JSON).
    content: String,
    /// What `source_hash` would return for the files themselves.
    sha256: String,
}

impl SourceSnapshot {
    /// `raw` is the main file as stored at `path`.
    pub fn new(
        category: ConfigCategory,
        path: &str,
        raw: &str,
        aux_files: &[ImportSkillFile],
    ) -> Self {
        let sha256 = if category == ConfigCategory::Skills {
            skill_payload_fingerprint(raw, aux_files)
        } else {
            content_sha256(raw.as_bytes())
        };
        let content = (category == ConfigCategory::Settings && is_toml_path(Path::new(path)))
            .then(|| normalize_settings_content(raw, ConfigFormat::Toml).ok())
            .flatten()
            .unwrap_or_else(|| raw.to_owned());
        Self { content, sha256 }
    }

    /// The item whose main file is `path`, in a copy that is still on disk.
    pub fn read(category: ConfigCategory, path: &str) -> Option<Self> {
        Some(Self {
            content: read_item_source_content_at(category, path).ok()?,
            sha256: source_hash(path, category == ConfigCategory::Skills)?,
        })
    }
}

/// File contents read during one listing: items share destination files.
#[derive(Default)]
pub(super) struct FileCache(RefCell<HashMap<String, Option<Rc<str>>>>);

impl FileCache {
    fn read(&self, path: &str) -> Option<Rc<str>> {
        self.0
            .borrow_mut()
            .entry(path.to_owned())
            .or_insert_with(|| fs::read_to_string(path).ok().map(Rc::from))
            .clone()
    }
}

/// Hash of the item's source; `None` when this machine cannot read it.
pub(super) fn source_hash(source_path: &str, skill: bool) -> Option<String> {
    target_hash(Path::new(source_path), skill).ok().flatten()
}

fn parse(content: &str, format: ConfigFormat) -> Option<Value> {
    match format {
        ConfigFormat::Toml => {
            serde_json::to_value(toml::from_str::<toml::Value>(content).ok()?).ok()
        }
        _ => crate::jsonc::parse(content).ok(),
    }
}

/// Whether syncing again would leave the destination's values as they are.
/// Other parts of a shared file do not count.
fn fragment_applied(link: &Link, remote: Option<&SourceSnapshot>, files: &FileCache) -> bool {
    let category = infer_category_from_id(&link.item_id);
    let Some(current) = files.read(&link.target_path) else {
        return false;
    };
    let source = match remote {
        Some(remote) => remote.content.clone(),
        None => match read_item_source_content_at(category, &link.source_path) {
            Ok(source) => source,
            Err(_) => return false,
        },
    };
    let format = if is_toml_path(Path::new(&link.target_path)) {
        ConfigFormat::Toml
    } else {
        ConfigFormat::Json
    };
    compute_proposed_content(category, &source, format, &link.target_path, Some(&current))
        .ok()
        .and_then(|proposed| parse(&proposed, format))
        .is_some_and(|proposed| parse(&current, format) == Some(proposed))
}

fn points_at_source(link: &Link) -> bool {
    let target = Path::new(&link.target_path);
    let source = Path::new(&link.source_path);
    let (actual, expected) = if link.skill {
        (target.parent(), source.parent())
    } else {
        (Some(target), Some(source))
    };
    actual
        .and_then(|actual| fs::read_link(actual).ok())
        .is_some_and(|found| Some(found.as_path()) == expected)
}

pub(super) fn status(
    link: &Link,
    remote: Option<&SourceSnapshot>,
    files: &FileCache,
) -> SyncTargetStatus {
    if link.ssh_env_id.is_some() {
        return SyncTargetStatus::Unknown;
    }
    let p = Path::new(&link.target_path);
    if (fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink())
        || p.parent()
            .is_some_and(|p| fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink())))
        && !p.exists()
    {
        return SyncTargetStatus::BrokenSymlink;
    }
    if link.strategy == SyncStrategy::Symlink && points_at_source(link) {
        return SyncTargetStatus::InSync;
    }
    if rule_sync::is_rule(&link.item_id)
        && let Some(status) =
            rule_sync::block_status(link, remote.map(|remote| remote.content.as_str()))
    {
        return status;
    }
    let current = match target_hash(p, link.skill) {
        Ok(Some(current)) => current,
        Ok(None) => return SyncTargetStatus::NotLinked,
        Err(_) => return SyncTargetStatus::Drifted,
    };
    let untouched = current == link.last_synced_sha256;
    let source = match remote {
        Some(remote) => Some(remote.sha256.clone()),
        None => source_hash(&link.source_path, link.skill),
    };
    let Some(source) = source else {
        // An SSH item that was not read whole: nothing to compare with.
        return if untouched && link.source_path.is_empty() {
            SyncTargetStatus::Unknown
        } else if untouched {
            SyncTargetStatus::InSync
        } else {
            SyncTargetStatus::Drifted
        };
    };
    let in_sync = if link.strategy == SyncStrategy::Merge {
        (untouched && link.source_sha256.as_ref() == Some(&source))
            || fragment_applied(link, remote, files)
    } else {
        current == source
    };
    let source_changed = link.strategy == SyncStrategy::Merge
        && link
            .source_sha256
            .as_ref()
            .is_some_and(|old| *old != source);
    if in_sync {
        SyncTargetStatus::InSync
    } else if untouched || source_changed {
        SyncTargetStatus::Outdated
    } else {
        SyncTargetStatus::Drifted
    }
}
