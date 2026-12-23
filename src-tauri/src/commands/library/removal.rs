//! Commands that delete an item or unlink one of its targets.
use super::*;

#[tauri::command]
#[specta::specta]
pub async fn delete_library_item(
    item_id: String,
    expected_sha256: Option<String>,
) -> Result<(), CoreError> {
    run_blocking(move || {
        let source = resolve_active_source()?;
        match source {
            ActiveLibrarySource::Local {
                source_dir,
                state_dir,
            } => {
                // Refused before the blocks on remote hosts are touched.
                agents_manager_core::library::ensure_item_unchanged(
                    &source_dir,
                    &item_id,
                    expected_sha256.as_deref(),
                )?;
                if item_id.starts_with("rules--") {
                    check_rule_removal(&state_dir, LOCAL_SOURCE_ID, &item_id)?;
                    remove_remote_rule_blocks(&state_dir, LOCAL_SOURCE_ID, &item_id, None)?;
                }
                let _guard = registry_lock()?;
                agents_manager_core::library::delete_item_with_state(
                    &source_dir,
                    &state_dir,
                    &item_id,
                    expected_sha256.as_deref(),
                )
            }
            ActiveLibrarySource::Ssh {
                env,
                remote_path,
                state_dir,
            } => {
                let transport = SshTransport::default();
                let draft = env_draft(&env);
                let entry = list_remote_library_source(&transport, &draft, &remote_path)?
                    .into_iter()
                    .find(|entry| entry.id_hint == item_id.clone())
                    .ok_or(CoreError::NotFound {
                        target: item_id.clone(),
                    })?;
                if let Some(read) = expected_sha256.as_deref() {
                    let current = normalize_remote_entry_content(
                        entry.category,
                        &entry.rel_path,
                        &entry.content,
                    )?;
                    if agents_manager_core::library::content_sha256(current.as_bytes()) != read {
                        return Err(CoreError::ExternalConflict);
                    }
                }
                let expected = seen_digest(&env.id, &remote_path, &item_id).unwrap_or_else(|| {
                    agents_manager_core::library::content_sha256(entry.content.as_bytes())
                });
                if item_id.starts_with("rules--") {
                    check_rule_removal(&state_dir, &env.id, &item_id)?;
                    remove_remote_rule_blocks(&state_dir, &env.id, &item_id, None)?;
                    let _guard = registry_lock()?;
                    remove_rule_blocks(&state_dir, &env.id, &item_id)?;
                }
                // A skill is deleted only while it is still the tree backed up here.
                let expected_tree = (entry.category == ConfigCategory::Skills).then(|| {
                    agents_manager_core::library::skill_payload_fingerprint(
                        &entry.content,
                        &entry.aux_files,
                    )
                });
                ssh_write::backup_before_delete(&data_dir()?.join("backups"), &env.id, &entry)?;
                let deleted = delete_remote_library_item(
                    &transport,
                    &draft,
                    &remote_path,
                    &entry.rel_path,
                    &expected,
                    expected_tree.as_deref(),
                );
                // Already gone on the host: the local links still have to go,
                // and the caller is told nothing was deleted.
                if !matches!(deleted, Ok(()) | Err(CoreError::NotFound { .. })) {
                    return deleted;
                }
                forget_seen(&env.id, &remote_path, &item_id);
                let _guard = registry_lock()?;
                agents_manager_core::library::clear_item_links_for_ssh(
                    &state_dir, &item_id, &env.id,
                )?;
                deleted
            }
        }
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn unlink_sync(
    item_id: String,
    target_path: String,
    ssh_env_id: Option<String>,
) -> Result<(), CoreError> {
    run_blocking(move || {
        let path = Path::new(&target_path);
        reject_account_path(path)?;
        if let Some(env_id) = ssh_env_id.as_deref()
            && item_id.starts_with("rules--")
        {
            let (source_id, state_dir) = match resolve_active_source()? {
                ActiveLibrarySource::Local { state_dir, .. } => {
                    (LOCAL_SOURCE_ID.to_owned(), state_dir)
                }
                ActiveLibrarySource::Ssh { env, state_dir, .. } => (env.id, state_dir),
            };
            let target = Some((env_id, target_path.as_str()));
            remove_remote_rule_blocks(&state_dir, &source_id, &item_id, target)?;
        }
        let _guard = registry_lock()?;
        let (source_id, source_dir, state_dir) = match resolve_active_source_unlocked()? {
            ActiveLibrarySource::Local {
                source_dir,
                state_dir,
            } => (LOCAL_SOURCE_ID.to_owned(), source_dir, state_dir),
            ActiveLibrarySource::Ssh { env, state_dir, .. } => {
                (env.id, default_library_source_dir()?, state_dir)
            }
        };
        agents_manager_core::library::unlink_with_state_from(
            &source_id,
            &source_dir,
            &state_dir,
            &item_id,
            path,
            ssh_env_id.as_deref(),
        )
    })
    .await
}
