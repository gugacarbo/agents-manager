//! Writing an item into its targets and recording the links.
use super::*;

pub(super) fn link_path(meta: &ItemMeta, target: &Path) -> Result<(PathBuf, PathBuf), CoreError> {
    let source = Path::new(&meta.source_path);
    if meta.category == ConfigCategory::Skills {
        Ok((
            target
                .parent()
                .ok_or_else(|| io("missing skill target"))?
                .to_path_buf(),
            source
                .parent()
                .ok_or_else(|| io("missing skill source"))?
                .to_path_buf(),
        ))
    } else {
        Ok((target.to_path_buf(), source.to_path_buf()))
    }
}
pub fn is_managed_target_with_state(
    _source_dir: &Path,
    state_dir: &Path,
    path: &Path,
) -> Result<bool, CoreError> {
    let target = path.to_string_lossy();
    let state = links(state_dir)?;
    // The recorded strategy is not consulted: a link pointing at the library
    // item is ours even if the state says copy.
    for link in state
        .iter()
        .filter(|l| l.ssh_env_id.is_none() && l.target_path == target)
    {
        let actual = if link.skill {
            path.parent().unwrap_or(path)
        } else {
            path
        };
        let source = Path::new(&link.source_path);
        let expected = if link.skill {
            source.parent().unwrap_or(source)
        } else {
            source
        };
        if !link.source_path.is_empty() && fs::read_link(actual).is_ok_and(|v| v == expected) {
            return Ok(true);
        }
    }
    Ok(false)
}
pub fn is_managed_target(dir: &Path, path: &Path) -> Result<bool, CoreError> {
    is_managed_target_with_state(dir, dir, path)
}
pub(super) fn checked_target(
    state_dir: &Path,
    meta: &ItemMeta,
    path: &Path,
) -> Result<(), CoreError> {
    let (actual, _) = link_path(meta, path)?;
    if (is_symlink(path) || is_symlink(&actual))
        && !is_managed_target_with_state(state_dir, state_dir, path)?
    {
        return Err(CoreError::PathNotAllowed {
            path: path.display().to_string(),
        });
    }
    Ok(())
}
pub(super) fn resolve_sync_strategy(
    category: ConfigCategory,
    copy: bool,
    is_ssh: bool,
) -> SyncStrategy {
    match category {
        ConfigCategory::Mcps | ConfigCategory::Settings | ConfigCategory::Rules => {
            SyncStrategy::Merge
        }
        ConfigCategory::Skills => {
            if is_ssh || copy {
                SyncStrategy::Copy
            } else {
                SyncStrategy::Symlink
            }
        }
    }
}
pub fn detect_item_secrets(
    category: ConfigCategory,
    content: &str,
    aux_files: Option<&[ImportSkillFile]>,
) -> bool {
    if !detect_secrets(content).is_empty() {
        return true;
    }
    if category == ConfigCategory::Skills
        && let Some(files) = aux_files
    {
        for file in files {
            if std::str::from_utf8(&file.bytes).is_ok_and(|text| !detect_secrets(text).is_empty()) {
                return true;
            }
        }
    }
    false
}
pub(super) fn proposed(
    state_dir: &Path,
    meta: &ItemMeta,
    target: &ResolvedSyncTarget,
    current: Option<&str>,
) -> Result<String, CoreError> {
    let source = read_item_source_content(meta)?;
    if meta.category == ConfigCategory::Rules {
        return rule_sync::proposed_rule_file(
            state_dir,
            &meta.id,
            &meta.source_path,
            &source,
            &target.entry.path,
            None,
            current,
        );
    }
    compute_proposed_content(
        meta.category,
        &source,
        target.entry.format,
        &target.entry.path,
        current,
    )
}
pub(super) fn aux_inventory(
    current: &[ImportSkillFile],
    proposed: &[ImportSkillFile],
) -> Vec<SyncPreviewAuxFile> {
    let mut by_path: BTreeMap<String, (Option<String>, Option<String>, bool)> = BTreeMap::new();
    for file in current {
        let secret =
            std::str::from_utf8(&file.bytes).is_ok_and(|text| !detect_secrets(text).is_empty());
        let entry = by_path.entry(file.relative_path.clone()).or_default();
        entry.0 = Some(hash(&file.bytes));
        entry.2 = entry.2 || secret;
    }
    for file in proposed {
        let secret =
            std::str::from_utf8(&file.bytes).is_ok_and(|text| !detect_secrets(text).is_empty());
        let entry = by_path.entry(file.relative_path.clone()).or_default();
        entry.1 = Some(hash(&file.bytes));
        entry.2 = entry.2 || secret;
    }
    by_path
        .into_iter()
        .map(
            |(relative_path, (current_sha256, proposed_sha256, has_literal_secrets))| {
                let changed = current_sha256 != proposed_sha256;
                SyncPreviewAuxFile {
                    relative_path,
                    current_sha256,
                    proposed_sha256,
                    changed,
                    has_literal_secrets,
                }
            },
        )
        .collect()
}
pub(super) fn recheck_target(
    path: &Path,
    skill: bool,
    expected: Option<&str>,
) -> Result<(), CoreError> {
    if target_hash(path, skill)?.as_deref() != expected {
        return Err(CoreError::ExternalConflict);
    }
    Ok(())
}
/// Whether the skill at `target` is already what a sync with `strategy` leaves there.
fn skill_already_synced(
    meta: &ItemMeta,
    target: &Path,
    strategy: SyncStrategy,
    current: Option<&str>,
) -> Result<bool, CoreError> {
    if meta.category != ConfigCategory::Skills {
        return Ok(false);
    }
    let (actual, source) = link_path(meta, target)?;
    if strategy == SyncStrategy::Symlink {
        return Ok(fs::read_link(&actual).is_ok_and(|link| link == source));
    }
    Ok(!is_symlink(&actual)
        && current.is_some()
        && current == target_hash(Path::new(&meta.source_path), true)?.as_deref())
}
pub(super) fn write_target(
    state_dir: &Path,
    backups: &Path,
    meta: &ItemMeta,
    target: &ResolvedSyncTarget,
    preview: &SyncPreviewItem,
) -> Result<Option<String>, CoreError> {
    let p = Path::new(&target.entry.path);
    checked_target(state_dir, meta, p)?;
    let current = target_hash(p, meta.category == ConfigCategory::Skills)?;
    if current != preview.expected_sha256 {
        // Agents can share a skill folder, so an earlier destination of this
        // same sync may already have written it.
        if skill_already_synced(meta, p, preview.strategy, current.as_deref())? {
            return Ok(None);
        }
        return Err(CoreError::ExternalConflict);
    }
    if !preview.changed {
        return Ok(None);
    }
    let (actual, source) = link_path(meta, p)?;
    let parent = actual.parent().ok_or_else(|| io("missing target parent"))?;
    fs::create_dir_all(parent)?;
    if preview.strategy == SyncStrategy::Symlink {
        if fs::symlink_metadata(&actual).is_ok() {
            if fs::read_link(&actual).is_ok_and(|v| v == source) {
                return Ok(None);
            }
            return Err(io("target exists; explicit copy is required"));
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(&source, &actual)?;
        #[cfg(not(unix))]
        return Err(io("symlink unsupported; explicit copy required"));
        Ok(None)
    } else {
        if meta.category == ConfigCategory::Skills {
            // Back up the whole previous tree (SKILL.md + auxiliaries) before
            // the staging swap discards it.
            let backup = backup_skill_tree(backups, &actual)?;
            fs::create_dir_all(parent)?;
            let staging = tempfile::Builder::new()
                .prefix(".skill-stage-")
                .tempdir_in(parent)?;
            let staging_path = staging.keep();
            let staged = (|| -> Result<(), CoreError> {
                copy_tree_into(&source, &staging_path)?;
                atomic(
                    &staging_path.join("SKILL.md"),
                    preview.proposed_content.as_bytes(),
                )
            })();
            if let Err(err) = staged {
                let _ = fs::remove_dir_all(&staging_path);
                return Err(err);
            }
            if let Err(err) = recheck_target(p, true, preview.expected_sha256.as_deref())
                .and_then(|()| replace_dir_with(&staging_path, &actual))
            {
                let _ = fs::remove_dir_all(&staging_path);
                return Err(err);
            }
            return Ok(backup);
        }
        let backup = backup_file(backups, p)?;
        // Re-check after the backup: the rename below must not replace a file
        // another writer changed since the preview.
        recheck_target(p, false, preview.expected_sha256.as_deref())?;
        atomic(p, preview.proposed_content.as_bytes())?;
        Ok(backup)
    }
}
pub fn apply_sync_with_state(
    source_dir: &Path,
    state_dir: &Path,
    backups: &Path,
    id: &str,
    targets: &[ResolvedSyncTarget],
    previews: &[SyncPreviewItem],
) -> Result<Vec<SyncApplyResult>, CoreError> {
    apply_sync_with_state_from(
        LOCAL_SOURCE_ID,
        source_dir,
        state_dir,
        backups,
        id,
        targets,
        previews,
    )
}

/// `apply_sync_with_state` for an item of the library source `source_id`.
#[allow(clippy::too_many_arguments)]
pub fn apply_sync_with_state_from(
    source_id: &str,
    source_dir: &Path,
    state_dir: &Path,
    backups: &Path,
    id: &str,
    targets: &[ResolvedSyncTarget],
    previews: &[SyncPreviewItem],
) -> Result<Vec<SyncApplyResult>, CoreError> {
    // Index first: reading the items may have to quarantine a corrupt index.
    let _locks = acquire_library_locks(Some(source_dir), state_dir)?;
    if targets.len() != previews.len() {
        return Err(io("preview required for every target"));
    }
    let meta = get(source_dir, id)?;
    let library_fingerprint = if meta.category == ConfigCategory::Skills {
        Some(item_fingerprint_with_state(source_dir, state_dir, id)?)
    } else {
        None
    };
    let mut out = Vec::new();
    for (target, preview) in targets.iter().zip(previews) {
        let strategy =
            resolve_sync_strategy(meta.category, target.copy, target.ssh_env_id.is_some());
        let result = if target.ssh_env_id.is_some() {
            Err(io(
                "remote SSH targets cannot be synced via local filesystem",
            ))
        } else if preview.target_path != target.entry.path
            || preview.agent != target.entry.agent
            || preview.scope != target.scope
            || preview.ssh_env_id != target.ssh_env_id
            || preview.strategy != strategy
        {
            Err(io("preview does not match target"))
        } else {
            write_target(state_dir, backups, &meta, target, preview)
        };
        match result {
            Ok(backup) => {
                let path = Path::new(&target.entry.path);
                let persist = (|| -> Result<(), CoreError> {
                    let digest = if meta.category == ConfigCategory::Skills {
                        let written =
                            target_hash(path, true)?.ok_or_else(|| io("missing synced target"))?;
                        let expected = library_fingerprint
                            .as_deref()
                            .ok_or_else(|| io("missing library fingerprint"))?;
                        if written != expected {
                            return Err(io(
                                "synced skill target does not match library fingerprint",
                            ));
                        }
                        written
                    } else {
                        let written =
                            target_hash(path, false)?.ok_or_else(|| io("missing synced target"))?;
                        if written != hash(preview.proposed_content.as_bytes()) {
                            return Err(io("synced target does not match preview"));
                        }
                        written
                    };
                    let mut state = links(state_dir)?;
                    state.retain(|l| {
                        l.item_id != id
                            || l.target_path != target.entry.path
                            || l.ssh_env_id != target.ssh_env_id
                            || !l.belongs_to(source_id)
                    });
                    // A source that is not the local library is a temporary
                    // copy: its path is gone as soon as this command returns.
                    let source_sha256 =
                        source_hash(&meta.source_path, meta.category == ConfigCategory::Skills);
                    let source_path = if source_id == LOCAL_SOURCE_ID {
                        meta.source_path.clone()
                    } else {
                        String::new()
                    };
                    let is_rule = meta.category == ConfigCategory::Rules;
                    if is_rule {
                        rule_sync::adopt_blocks(
                            &mut state,
                            &preview.proposed_content,
                            &target.entry.path,
                            None,
                        );
                    }
                    state.push(Link {
                        block_sha256: is_rule
                            .then(|| {
                                rule_sync::block_hash(
                                    &preview.proposed_content,
                                    id,
                                    &target.entry.path,
                                )
                            })
                            .flatten(),
                        item_id: id.into(),
                        target_path: target.entry.path.clone(),
                        agent: target.entry.agent,
                        scope: target.scope,
                        project_id: target.project_id.clone(),
                        source_id: source_id.to_owned(),
                        ssh_env_id: target.ssh_env_id.clone(),
                        strategy,
                        source_path,
                        skill: meta.category == ConfigCategory::Skills,
                        last_synced_sha256: digest,
                        source_sha256,
                        synced_at: chrono::Utc::now().to_rfc3339(),
                    });
                    write_json(&state_dir.join("sync-state.json"), &state)
                })();
                match persist {
                    Ok(()) => out.push(SyncApplyResult {
                        target_path: target.entry.path.clone(),
                        applied: true,
                        strategy_used: strategy,
                        backup_path: backup,
                        error: None,
                    }),
                    Err(error) => out.push(SyncApplyResult {
                        target_path: target.entry.path.clone(),
                        applied: false,
                        strategy_used: strategy,
                        backup_path: backup,
                        error: Some(error),
                    }),
                }
            }
            Err(error) => out.push(SyncApplyResult {
                target_path: target.entry.path.clone(),
                applied: false,
                strategy_used: strategy,
                backup_path: None,
                error: Some(error),
            }),
        }
    }
    Ok(out)
}
pub fn apply_sync(
    dir: &Path,
    backups: &Path,
    id: &str,
    targets: &[ResolvedSyncTarget],
    previews: &[SyncPreviewItem],
) -> Result<Vec<SyncApplyResult>, CoreError> {
    apply_sync_with_state(dir, dir, backups, id, targets, previews)
}
