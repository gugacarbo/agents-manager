//! Commands that list, read, promote and save library items.
use super::*;

#[tauri::command]
#[specta::specta]
pub async fn get_library_source() -> Result<LibrarySourceConfig, CoreError> {
    run_blocking(|| {
        let _guard = registry_lock()?;
        agents_manager_core::library::load_source_config(
            &library_state_dir()?,
            &default_library_source_dir()?,
        )
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn set_library_source(
    config: LibrarySourceConfig,
) -> Result<LibrarySourceConfig, CoreError> {
    run_blocking(move || store_library_source(config)).await
}

fn store_library_source(mut config: LibrarySourceConfig) -> Result<LibrarySourceConfig, CoreError> {
    let _guard = registry_lock()?;
    match config.kind {
        LibrarySourceKind::Local => {
            if config
                .local_path
                .as_deref()
                .is_none_or(|path| path.trim().is_empty())
            {
                config.local_path =
                    Some(default_library_source_dir()?.to_string_lossy().into_owned());
            }
            config.ssh_env_id = None;
            config.remote_path = None;
            if let Some(path) = config.local_path.as_deref() {
                reject_account_path(Path::new(path))?;
            }
        }
        LibrarySourceKind::Ssh => {
            config.local_path = None;
            let env_id = config.ssh_env_id.as_deref().map(str::trim).unwrap_or("");
            if env_id.is_empty() {
                return Err(io_err("sshEnvId is required"));
            }
            let registered = agents_manager_remote::ssh::list_environments(&ssh_registry()?)?;
            if !registered.iter().any(|env| env.id == env_id) {
                return Err(CoreError::NotFound {
                    target: env_id.to_owned(),
                });
            }
        }
    }
    agents_manager_core::library::save_source_config(&library_state_dir()?, &config)
}

#[tauri::command]
#[specta::specta]
pub async fn list_library_items() -> Result<Vec<LibraryItem>, CoreError> {
    run_blocking(|| {
        let source = resolve_active_source()?;
        match source {
            ActiveLibrarySource::Local {
                source_dir,
                state_dir,
            } => agents_manager_core::library::list_items_with_state(&source_dir, &state_dir),
            ActiveLibrarySource::Ssh {
                env,
                remote_path,
                state_dir,
            } => {
                let transport = SshTransport::default();
                let remote_entries =
                    list_remote_library_source(&transport, &env_draft(&env), &remote_path)?;
                let external: Vec<ExternalLibraryItem> = remote_entries
                    .into_iter()
                    .map(|entry| {
                        let eval_content = normalize_remote_entry_content(
                            entry.category,
                            &entry.rel_path,
                            &entry.content,
                        )
                        .unwrap_or_else(|_| entry.content.clone());
                        let has_literal_secrets = agents_manager_core::library::detect_item_secrets(
                            entry.category,
                            &eval_content,
                            Some(&entry.aux_files),
                        );
                        let source = (!entry.incomplete).then(|| {
                            SourceSnapshot::new(
                                entry.category,
                                &entry.rel_path,
                                &entry.content,
                                &entry.aux_files,
                            )
                        });
                        ExternalLibraryItem {
                            source,
                            id: entry.id_hint,
                            category: entry.category,
                            agent: entry.agent,
                            name: entry.name,
                            source_path: ssh_display_path(&env.name, &entry.rel_path),
                            has_literal_secrets,
                        }
                    })
                    .collect();
                agents_manager_core::library::list_items_from_external_scoped(
                    &external, &state_dir, &env.id,
                )
            }
        }
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn read_library_item(item_id: String) -> Result<LibraryItemContent, CoreError> {
    run_blocking(move || {
        let source = resolve_active_source()?;
        match source {
            ActiveLibrarySource::Local {
                source_dir,
                state_dir,
            } => {
                let _guard = registry_lock()?;
                agents_manager_core::library::read_item_with_state(
                    &source_dir,
                    &state_dir,
                    &item_id,
                )
            }
            ActiveLibrarySource::Ssh {
                env, remote_path, ..
            } => {
                let transport = SshTransport::default();
                let entry = list_remote_library_source(&transport, &env_draft(&env), &remote_path)?
                    .into_iter()
                    .find(|entry| entry.id_hint == item_id)
                    .ok_or_else(|| CoreError::NotFound {
                        target: item_id.clone(),
                    })?;
                remember_seen(&env.id, &remote_path, &item_id, &entry.content);
                let content = normalize_remote_entry_content(
                    entry.category,
                    &entry.rel_path,
                    &entry.content,
                )?;
                let secret_spans = agents_manager_core::config::detect_secrets(&content);
                Ok(LibraryItemContent {
                    content,
                    secret_spans,
                })
            }
        }
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn promote_to_library(request: PromoteLibraryRequest) -> Result<LibraryItem, CoreError> {
    run_blocking(move || {
        let (source, mut entry) = {
            let _guard = registry_lock()?;
            let source = resolve_active_source_unlocked()?;
            let entry = authorized_entry(Path::new(&request.path))?;
            (source, entry)
        };
        if entry.category != request.category {
            if entry.agent == AgentKind::Codex
                && entry.category == ConfigCategory::Settings
                && request.category == ConfigCategory::Mcps
            {
                entry.category = ConfigCategory::Mcps;
            } else {
                return Err(CoreError::PathNotAllowed { path: request.path });
            }
        }
        if entry.category == ConfigCategory::Settings
            && let Some(agent) = request.agent
            && agent != entry.agent
        {
            return Err(CoreError::PathNotAllowed { path: request.path });
        }
        match source {
            ActiveLibrarySource::Local {
                source_dir,
                state_dir,
            } => {
                let _guard = registry_lock()?;
                agents_manager_core::library::promote_with_state(
                    &source_dir,
                    &state_dir,
                    entry,
                    &request.name,
                    request.confirm_literal_secrets,
                    request.mcp_server_name.as_deref(),
                )
            }
            ActiveLibrarySource::Ssh {
                env,
                remote_path,
                state_dir,
            } => {
                let transport = SshTransport::default();
                let staged = fetch_and_stage_remote(&transport, &env, &remote_path)?;
                let mut item = agents_manager_core::library::promote_with_state(
                    staged.dir.path(),
                    &state_dir,
                    entry,
                    &request.name,
                    request.confirm_literal_secrets,
                    request.mcp_server_name.as_deref(),
                )?;
                let rel_path =
                    write_staged_item(&transport, &env, &remote_path, &staged, &item, true, None)?;
                let snapshot = SourceSnapshot::read(item.category, &item.source_path);
                item.source_path = ssh_display_path(&env.name, &rel_path);
                let _guard = registry_lock()?;
                item.targets = agents_manager_core::library::list_state_targets_for_ssh(
                    &state_dir,
                    &item.id,
                    &env.id,
                    snapshot.as_ref(),
                )?;
                Ok(item)
            }
        }
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn save_library_item(request: SaveLibraryItemRequest) -> Result<LibraryItem, CoreError> {
    run_blocking(move || {
        let source = resolve_active_source()?;
        match source {
            ActiveLibrarySource::Local {
                source_dir,
                state_dir,
            } => {
                let _guard = registry_lock()?;
                agents_manager_core::library::save_item_with_state(
                    &source_dir,
                    &state_dir,
                    &request,
                )
            }
            ActiveLibrarySource::Ssh {
                env,
                remote_path,
                state_dir,
            } => {
                let transport = SshTransport::default();
                let staged = fetch_and_stage_remote(&transport, &env, &remote_path)?;
                let mut item = agents_manager_core::library::save_staged_item_with_state(
                    staged.dir.path(),
                    &state_dir,
                    &request,
                )?;
                let seen = seen_digest(&env.id, &remote_path, &item.id);
                // Only the main file is editable here: the remote auxiliaries stay.
                let rel_path = write_staged_item(
                    &transport,
                    &env,
                    &remote_path,
                    &staged,
                    &item,
                    false,
                    seen.as_deref(),
                )?;
                let snapshot = SourceSnapshot::read(item.category, &item.source_path);
                item.source_path = ssh_display_path(&env.name, &rel_path);
                let _guard = registry_lock()?;
                item.targets = agents_manager_core::library::list_state_targets_for_ssh(
                    &state_dir,
                    &item.id,
                    &env.id,
                    snapshot.as_ref(),
                )?;
                Ok(item)
            }
        }
    })
    .await
}
