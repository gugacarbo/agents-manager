//! How a linked destination compares with the library item today.
use super::{
    Link, compute_proposed_content, infer_category_from_id, is_toml_path, rule_sync, target_hash,
};
use crate::domain::{ConfigCategory, ConfigFormat, SyncStrategy, SyncTargetStatus};
use serde_json::Value;
use std::{fs, path::Path};

/// Hash of the item's source; `None` when this machine cannot read it.
pub(super) fn source_hash(source_path: &str, skill: bool) -> Option<String> {
    target_hash(Path::new(source_path), skill).ok().flatten()
}

fn parse(content: &str, format: ConfigFormat) -> Option<Value> {
    match format {
        ConfigFormat::Toml => {
            serde_json::to_value(toml::from_str::<toml::Value>(content).ok()?).ok()
        }
        _ => serde_json::from_str(content).ok(),
    }
}

/// Whether syncing again would leave the destination's values as they are.
/// Other parts of a shared file do not count.
fn fragment_applied(link: &Link) -> bool {
    let category = infer_category_from_id(&link.item_id);
    let (Ok(mut source), Ok(current)) = (
        fs::read_to_string(&link.source_path),
        fs::read_to_string(&link.target_path),
    ) else {
        return false;
    };
    if category == ConfigCategory::Settings && is_toml_path(Path::new(&link.source_path)) {
        let Ok(json) = super::normalize_settings_content(&source, ConfigFormat::Toml) else {
            return false;
        };
        source = json;
    }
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

pub(super) fn status(link: &Link) -> SyncTargetStatus {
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
        && let Some(status) = rule_sync::block_status(link)
    {
        return status;
    }
    let current = match target_hash(p, link.skill) {
        Ok(Some(current)) => current,
        Ok(None) => return SyncTargetStatus::NotLinked,
        Err(_) => return SyncTargetStatus::Drifted,
    };
    let untouched = current == link.last_synced_sha256;
    let Some(source) = source_hash(&link.source_path, link.skill) else {
        return if untouched {
            SyncTargetStatus::InSync
        } else {
            SyncTargetStatus::Drifted
        };
    };
    let in_sync = if link.strategy == SyncStrategy::Merge {
        (untouched && link.source_sha256.as_ref() == Some(&source)) || fragment_applied(link)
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
