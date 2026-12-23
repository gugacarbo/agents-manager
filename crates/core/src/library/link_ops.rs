//! Recording links to remote targets and removing links.
use super::*;

pub fn record_remote_sync_link(
    source_dir: &Path,
    state_dir: &Path,
    item_id: &str,
    ssh_env_id: &str,
    agent: AgentKind,
    target_path: &str,
    digest: &str,
) -> Result<(), CoreError> {
    record_remote_sync_link_from(
        LOCAL_SOURCE_ID,
        source_dir,
        state_dir,
        item_id,
        ssh_env_id,
        agent,
        target_path,
        digest,
    )
}

/// Records a link to an SSH target for an item of the library source `source_id`.
#[allow(clippy::too_many_arguments)]
pub fn record_remote_sync_link_from(
    source_id: &str,
    source_dir: &Path,
    state_dir: &Path,
    item_id: &str,
    ssh_env_id: &str,
    agent: AgentKind,
    target_path: &str,
    digest: &str,
) -> Result<(), CoreError> {
    let _locks = acquire_library_locks(Some(source_dir), state_dir)?;
    let (category, source_path) = match get(source_dir, item_id) {
        Ok(meta) => (meta.category, meta.source_path),
        Err(CoreError::NotFound { .. }) => (infer_category_from_id(item_id), String::new()),
        Err(err) => return Err(err),
    };
    let strategy = resolve_sync_strategy(category, true, true);
    let block_sha256 = (category == ConfigCategory::Rules)
        .then(|| rule_sync::source_block_hash(&source_path))
        .flatten();
    // A source that is not the local library is a temporary copy.
    let source_path = if source_id == LOCAL_SOURCE_ID {
        source_path
    } else {
        String::new()
    };
    let mut state = links(state_dir)?;
    state.retain(|l| {
        l.item_id != item_id
            || l.target_path != target_path
            || l.ssh_env_id.as_deref() != Some(ssh_env_id)
            || !l.belongs_to(source_id)
    });
    state.push(Link {
        block_sha256,
        item_id: item_id.to_owned(),
        target_path: target_path.to_owned(),
        agent,
        scope: ConfigScope::Global,
        project_id: None,
        source_id: source_id.to_owned(),
        ssh_env_id: Some(ssh_env_id.to_owned()),
        strategy,
        source_path,
        skill: category == ConfigCategory::Skills,
        last_synced_sha256: digest.to_owned(),
        source_sha256: None,
        synced_at: chrono::Utc::now().to_rfc3339(),
    });
    write_json(&state_dir.join("sync-state.json"), &state)
}
pub fn unlink_with_state(
    source_dir: &Path,
    state_dir: &Path,
    id: &str,
    path: &Path,
) -> Result<(), CoreError> {
    // Legacy entry point: key is item+path, preferring the local link when
    // the same path is linked both locally and over SSH.
    unlink_with_state_scoped(source_dir, state_dir, id, path, None)
}
pub fn unlink_with_state_scoped(
    source_dir: &Path,
    state_dir: &Path,
    id: &str,
    path: &Path,
    ssh_env_id: Option<&str>,
) -> Result<(), CoreError> {
    unlink_with_state_from(LOCAL_SOURCE_ID, source_dir, state_dir, id, path, ssh_env_id)
}

/// Removes the link of item `id` from library source `source_id` to `path`
/// on the target `ssh_env_id` (`None` = local target).
pub fn unlink_with_state_from(
    source_id: &str,
    source_dir: &Path,
    state_dir: &Path,
    id: &str,
    path: &Path,
    ssh_env_id: Option<&str>,
) -> Result<(), CoreError> {
    let _locks = acquire_library_locks(None, state_dir)?;
    let mut state = links(state_dir)?;
    let target = path.to_string_lossy();
    // Link identity is (source_id, item_id, target_path, ssh_env_id): a link
    // from another library source or an SSH link with the same path must
    // never satisfy this unlink.
    let entry = state
        .iter()
        .find(|l| {
            l.belongs_to(source_id)
                && l.item_id == id
                && l.target_path == target
                && l.ssh_env_id.as_deref() == ssh_env_id
        })
        .cloned();
    // Legacy (unscoped) unlink with no local link but SSH link(s) for the same
    // path: never silently remove another source's link. Fail explicitly so
    // the caller must specify `ssh_env_id`.
    if entry.is_none()
        && ssh_env_id.is_none()
        && state.iter().any(|l| {
            l.belongs_to(source_id)
                && l.item_id == id
                && l.target_path == target
                && l.ssh_env_id.is_some()
        })
    {
        return Err(io(
            "ambiguous unlink: target is linked over SSH; specify sshEnvId",
        ));
    }
    let Some(entry) = entry else {
        // Deleted items have their links cleared; still allow removing a
        // managed symlink whose destination derives from the item id.
        let category = infer_category_from_id(id);
        if let Some(item_slug) = slug_from_item_id(id, category) {
            let agent = if category == ConfigCategory::Settings {
                id.strip_prefix("settings--")
                    .and_then(|rest| rest.split_once("--"))
                    .and_then(|(agent_slug, _)| agent_from_slug(agent_slug))
            } else {
                None
            };
            let expected_source = path_for(source_dir, category, agent, &item_slug);
            let (actual, expected_link) = if category == ConfigCategory::Skills {
                (
                    path.parent().unwrap_or(path),
                    expected_source
                        .parent()
                        .map(Path::to_path_buf)
                        .unwrap_or(expected_source),
                )
            } else {
                (path, expected_source)
            };
            if is_symlink(actual) && fs::read_link(actual).is_ok_and(|dest| dest == expected_link) {
                fs::remove_file(actual)?;
                return Ok(());
            }
        }
        return Err(not_found(&target));
    };
    if entry.ssh_env_id.is_none() && rule_sync::is_rule(id) {
        if let Some(removal) = rule_sync::plan_removal(&state, &entry)? {
            rule_sync::apply_removal(&state_dir.join("backups"), &removal)?;
        }
    } else if entry.ssh_env_id.is_none() && points_at_own_source(&entry, path) {
        let actual = if entry.skill {
            path.parent().ok_or_else(|| io("missing skill target"))?
        } else {
            path
        };
        fs::remove_file(actual)?;
    }
    state.retain(|l| {
        l.item_id != id
            || l.target_path != target
            || l.ssh_env_id != entry.ssh_env_id
            || l.source_id != entry.source_id
    });
    write_json(&state_dir.join("sync-state.json"), &state)
}
/// Whether the symlink at `path` is the one this link made. Another item may
/// have been linked to the same destination since.
fn points_at_own_source(link: &Link, path: &Path) -> bool {
    let source = Path::new(&link.source_path);
    let (actual, expected) = if link.skill {
        (path.parent(), source.parent())
    } else {
        (Some(path), Some(source))
    };
    !link.source_path.is_empty()
        && actual
            .and_then(|actual| fs::read_link(actual).ok())
            .is_some_and(|found| Some(found.as_path()) == expected)
}
pub fn unlink(dir: &Path, id: &str, path: &Path) -> Result<(), CoreError> {
    unlink_with_state(dir, dir, id, path)
}
