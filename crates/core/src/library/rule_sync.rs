//! Rules against their recorded links: what a sync writes, how a destination
//! compares with the item, and removing its block again.
use super::{
    Link, acquire_library_locks, atomic::atomic, backup::backup_file, hash, io, links,
    recheck_target, rule_block,
};
use crate::{
    domain::{AgentKind, SyncStrategy, SyncTargetStatus},
    error::CoreError,
};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub(super) fn is_rule(item_id: &str) -> bool {
    item_id.starts_with("rules--")
}

/// The item that wrote the whole target before rules had blocks: the target
/// is a symlink to it, or still has the bytes recorded for it.
fn whole_file_owner<'a>(
    state: &'a [Link],
    id: &'a str,
    source_path: &str,
    target_path: &str,
    ssh_env_id: Option<&str>,
    current: &str,
) -> Option<&'a str> {
    if rule_block::has_marker(current) {
        return None;
    }
    let destination = match ssh_env_id {
        None => fs::read_link(target_path).ok(),
        Some(_) => None,
    };
    if destination.as_deref() == Some(Path::new(source_path)) {
        return Some(id);
    }
    let digest = hash(current.as_bytes());
    let owns = |link: &&Link| {
        is_rule(&link.item_id)
            && link.block_sha256.is_none()
            && link.target_path == target_path
            && link.ssh_env_id.as_deref() == ssh_env_id
            && match &destination {
                Some(found) => found.as_path() == Path::new(&link.source_path),
                None => link.last_synced_sha256 == digest,
            }
    };
    state
        .iter()
        .filter(owns)
        .find(|link| link.item_id == id)
        .or_else(|| state.iter().find(owns))
        .map(|link| link.item_id.as_str())
}

/// The whole target file as a sync of rule `id` would leave it.
pub(super) fn proposed_rule_file(
    state_dir: &Path,
    id: &str,
    source_path: &str,
    source: &str,
    target_path: &str,
    ssh_env_id: Option<&str>,
    current: Option<&str>,
) -> Result<String, CoreError> {
    let current = current.unwrap_or("");
    let state = links(state_dir)?;
    match whole_file_owner(&state, id, source_path, target_path, ssh_env_id, current) {
        Some(owner) if owner == id => rule_block::upsert("", id, source, target_path),
        // Another rule wrote this text: it becomes that rule's block.
        Some(owner) => {
            let kept = rule_block::upsert("", owner, current, target_path)?;
            rule_block::upsert(&kept, id, source, target_path)
        }
        None => rule_block::upsert(current, id, source, target_path),
    }
}

/// Digest of the block body that syncing the item source would write.
pub(super) fn source_block_hash(source_path: &str) -> Option<String> {
    let source = fs::read_to_string(source_path).ok()?;
    let body = rule_block::render_body(&source).ok()?;
    Some(hash(body.as_bytes()))
}

/// Digest of the block of `id` inside `content`.
pub(super) fn block_hash(content: &str, id: &str, path: &str) -> Option<String> {
    let body = rule_block::block_body(content, id, path).ok()??;
    Some(hash(body.as_bytes()))
}

/// Records the block digest of rules that a write just turned into blocks.
pub(super) fn adopt_blocks(state: &mut [Link], written: &str, path: &str, env: Option<&str>) {
    for link in state.iter_mut().filter(|link| {
        is_rule(&link.item_id)
            && link.block_sha256.is_none()
            && link.target_path == path
            && link.ssh_env_id.as_deref() == env
    }) {
        if let Some(digest) = block_hash(written, &link.item_id, path) {
            link.block_sha256 = Some(digest);
            link.strategy = SyncStrategy::Merge;
        }
    }
}

/// Compares only the block. `None` for a link from before blocks whose target
/// has none yet, which is still compared as a whole file.
pub(super) fn block_status(link: &Link, source: Option<&str>) -> Option<SyncTargetStatus> {
    let content = match fs::read_to_string(&link.target_path) {
        Ok(content) => content,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Some(SyncTargetStatus::NotLinked);
        }
        Err(_) => return Some(SyncTargetStatus::Drifted),
    };
    let body = match rule_block::block_body(&content, &link.item_id, &link.target_path) {
        Ok(Some(body)) => body,
        Ok(None) => {
            return link
                .block_sha256
                .is_some()
                .then_some(SyncTargetStatus::Drifted);
        }
        Err(_) => return Some(SyncTargetStatus::Drifted),
    };
    let untouched = link.block_sha256.as_deref() == Some(hash(body.as_bytes()).as_str());
    let desired = source
        .map(str::to_owned)
        .or_else(|| fs::read_to_string(&link.source_path).ok())
        .and_then(|source| rule_block::render_body(&source).ok());
    Some(match desired {
        Some(desired) if desired == body => SyncTargetStatus::InSync,
        Some(_) if untouched => SyncTargetStatus::Outdated,
        None if untouched => SyncTargetStatus::InSync,
        _ => SyncTargetStatus::Drifted,
    })
}

/// What removing one rule from one local target takes.
pub(super) enum Removal {
    /// A symlink to the library item: the link itself is all the app added.
    Symlink(PathBuf),
    Block {
        path: PathBuf,
        expected: String,
        content: String,
    },
}

/// `None` when there is nothing to remove from the file. Another library
/// source linking the same item id shares the block, which then stays.
pub(super) fn plan_removal(state: &[Link], link: &Link) -> Result<Option<Removal>, CoreError> {
    if state.iter().any(|other| {
        other.item_id == link.item_id
            && other.target_path == link.target_path
            && other.ssh_env_id == link.ssh_env_id
            && other.source_id != link.source_id
    }) {
        return Ok(None);
    }
    let path = PathBuf::from(&link.target_path);
    let destination = fs::read_link(&path).ok();
    if destination.as_deref() == Some(Path::new(&link.source_path)) {
        return Ok(Some(Removal::Symlink(path)));
    }
    let current = match fs::read_to_string(&path) {
        Ok(current) => current,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        // Name the file: deleting an item reads every one of its targets.
        Err(e) => return Err(io(format!("{}: {e}", link.target_path))),
    };
    let Some(content) = rule_block::remove_rule_block(&current, &link.item_id, &link.target_path)?
    else {
        return Ok(None);
    };
    // Never write through a symlink the user made.
    if destination.is_some() {
        return Err(CoreError::PathNotAllowed {
            path: link.target_path.clone(),
        });
    }
    Ok(Some(Removal::Block {
        expected: hash(current.as_bytes()),
        path,
        content,
    }))
}

pub(super) fn apply_removal(backups: &Path, removal: &Removal) -> Result<(), CoreError> {
    match removal {
        Removal::Symlink(path) => fs::remove_file(path)?,
        Removal::Block {
            path,
            expected,
            content,
        } => {
            backup_file(backups, path)?;
            recheck_target(path, false, Some(expected))?;
            atomic(path, content.as_bytes())?;
        }
    }
    Ok(())
}

/// Removals for every local target of rule `id`. All targets are read before
/// any is written, so one that cannot be edited leaves all of them untouched.
pub(super) fn plan_item_removals(
    state: &[Link],
    source_id: &str,
    id: &str,
) -> Result<Vec<Removal>, CoreError> {
    let mut planned = Vec::new();
    for link in state.iter().filter(|link| {
        link.item_id == id && link.ssh_env_id.is_none() && link.belongs_to(source_id)
    }) {
        planned.extend(plan_removal(state, link)?);
    }
    Ok(planned)
}

/// Fails if any local target of the rule cannot have its block removed.
pub fn check_rule_removal(state_dir: &Path, source_id: &str, id: &str) -> Result<(), CoreError> {
    plan_item_removals(&links(state_dir)?, source_id, id).map(|_| ())
}

/// Removes the blocks of rule `id` from its local targets.
pub fn remove_rule_blocks(state_dir: &Path, source_id: &str, id: &str) -> Result<(), CoreError> {
    let _locks = acquire_library_locks(None, state_dir)?;
    for removal in plan_item_removals(&links(state_dir)?, source_id, id)? {
        apply_removal(&state_dir.join("backups"), &removal)?;
    }
    Ok(())
}

/// A block of a rule on an SSH target, to be removed over SSH.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteRuleTarget {
    pub ssh_env_id: String,
    pub agent: AgentKind,
    pub target_path: String,
}

pub fn remote_rule_targets(
    state_dir: &Path,
    source_id: &str,
    id: &str,
) -> Result<Vec<RemoteRuleTarget>, CoreError> {
    let state = links(state_dir)?;
    Ok(state
        .iter()
        .filter(|link| link.item_id == id && link.belongs_to(source_id))
        .filter(|link| {
            !state.iter().any(|other| {
                other.item_id == id
                    && other.target_path == link.target_path
                    && other.ssh_env_id == link.ssh_env_id
                    && other.source_id != link.source_id
            })
        })
        .filter_map(|link| {
            Some(RemoteRuleTarget {
                ssh_env_id: link.ssh_env_id.clone()?,
                agent: link.agent,
                target_path: link.target_path.clone(),
            })
        })
        .collect())
}
