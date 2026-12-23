//! Command that writes a previewed sync into its targets.
use super::*;

#[tauri::command]
#[specta::specta]
pub async fn apply_sync(
    state: tauri::State<'_, crate::sync_preview::PreviewState>,
    request: SyncApplyRequest,
) -> Result<Vec<SyncApplyResult>, CoreError> {
    let request_for_prepare = request.clone();
    let (staged, source_id, source_dir, state_dir, backups_dir, item, plans, fingerprint, paths) =
        run_blocking(move || {
            let source = resolve_active_source()?;
            let transport = SshTransport::default();
            let (staged, source_id, source_dir, state_dir) = match source {
                ActiveLibrarySource::Local {
                    source_dir,
                    state_dir,
                } => (None, LOCAL_SOURCE_ID.to_owned(), source_dir, state_dir),
                ActiveLibrarySource::Ssh {
                    env,
                    remote_path,
                    state_dir,
                } => {
                    let temp = fetch_and_stage_remote(&transport, &env, &remote_path)?;
                    let dir = temp.dir.path().to_path_buf();
                    (Some(temp), env.id, dir, state_dir)
                }
            };
            let _guard = registry_lock()?;
            let item =
                agents_manager_core::library::list_items_with_state(&source_dir, &state_dir)?
                    .into_iter()
                    .find(|candidate| candidate.id == request_for_prepare.item_id)
                    .ok_or_else(|| CoreError::NotFound {
                        target: request_for_prepare.item_id.clone(),
                    })?;
            let selections: Vec<SyncSelection> = request_for_prepare
                .targets
                .iter()
                .map(|target| target.selection.clone())
                .collect();
            let plans = resolve_targets_unlocked(&item, &selections, source_id != LOCAL_SOURCE_ID)?;
            let fingerprint = agents_manager_core::library::item_fingerprint_with_state(
                &source_dir,
                &state_dir,
                &request_for_prepare.item_id,
            )?;
            let paths = preview_keys(&plans);
            let backups_dir = data_dir()?.join("backups");
            Ok((
                staged,
                source_id,
                source_dir,
                state_dir,
                backups_dir,
                item,
                plans,
                fingerprint,
                paths,
            ))
        })
        .await?;

    let (previews, aux_snapshots) =
        crate::sync_preview::take_preview(&state, &request, &fingerprint, &paths)
            .ok_or(CoreError::ExternalConflict)?;

    run_blocking(move || {
        let _keep_staged = staged;
        if agents_manager_core::library::item_fingerprint_with_state(
            &source_dir,
            &state_dir,
            &item.id,
        )? != fingerprint
        {
            return Err(CoreError::ExternalConflict);
        }
        let transport = SshTransport::default();
        let mut results = Vec::with_capacity(plans.len());

        for ((plan, preview), aux_snapshot) in plans.iter().zip(&previews).zip(&aux_snapshots) {
            if let Some(env) = &plan.ssh_env {
                if preview.agent != plan.resolved.entry.agent
                    || preview.scope != plan.resolved.scope
                    || preview.ssh_env_id.as_deref() != Some(env.id.as_str())
                {
                    results.push(SyncApplyResult {
                        target_path: preview.target_path.clone(),
                        applied: false,
                        strategy_used: preview.strategy,
                        backup_path: None,
                        error: Some(io_err("preview does not match target")),
                    });
                    continue;
                }
                let remote_snap = match read_remote_sync_target(
                    &transport,
                    &env_draft(env),
                    plan.resolved.entry.agent,
                    item.category,
                    &item.id,
                ) {
                    Ok(snap) => snap,
                    Err(error) => {
                        results.push(SyncApplyResult {
                            target_path: preview.target_path.clone(),
                            applied: false,
                            strategy_used: preview.strategy,
                            backup_path: None,
                            error: Some(error),
                        });
                        continue;
                    }
                };
                let current_digest = if item.category == ConfigCategory::Skills {
                    remote_snap
                        .fingerprint
                        .clone()
                        .or_else(|| remote_snap.sha256.clone())
                } else {
                    remote_snap.sha256.clone()
                };
                if current_digest != preview.expected_sha256 {
                    results.push(SyncApplyResult {
                        target_path: preview.target_path.clone(),
                        applied: false,
                        strategy_used: preview.strategy,
                        backup_path: None,
                        error: Some(CoreError::ExternalConflict),
                    });
                    continue;
                }
                if !preview.changed {
                    let record_res = if let Some(digest) = preview.expected_sha256.as_deref() {
                        match registry_lock() {
                            Ok(_guard) => {
                                agents_manager_core::library::record_remote_sync_link_from(
                                    &source_id,
                                    &source_dir,
                                    &state_dir,
                                    &item.id,
                                    &env.id,
                                    plan.resolved.entry.agent,
                                    &preview.target_path,
                                    digest,
                                )
                            }
                            Err(error) => Err(error),
                        }
                    } else {
                        Ok(())
                    };
                    match record_res {
                        Ok(()) => results.push(SyncApplyResult {
                            target_path: preview.target_path.clone(),
                            applied: true,
                            strategy_used: preview.strategy,
                            backup_path: None,
                            error: None,
                        }),
                        Err(error) => results.push(SyncApplyResult {
                            target_path: preview.target_path.clone(),
                            applied: false,
                            strategy_used: preview.strategy,
                            backup_path: None,
                            error: Some(error),
                        }),
                    }
                    continue;
                }

                let expected_digest = if item.category == ConfigCategory::Skills {
                    match agents_manager_core::library::item_fingerprint_with_state(
                        &source_dir,
                        &state_dir,
                        &item.id,
                    ) {
                        Ok(fp) => fp,
                        Err(error) => {
                            results.push(SyncApplyResult {
                                target_path: preview.target_path.clone(),
                                applied: false,
                                strategy_used: preview.strategy,
                                backup_path: None,
                                error: Some(error),
                            });
                            continue;
                        }
                    }
                } else {
                    agents_manager_core::library::content_sha256(
                        preview.proposed_content.as_bytes(),
                    )
                };
                let aux_files = if item.category == ConfigCategory::Skills {
                    Some(aux_snapshot.as_slice())
                } else {
                    None
                };
                let executables = match skill_executables(&item) {
                    Ok(executables) => executables,
                    Err(error) => {
                        results.push(SyncApplyResult {
                            target_path: preview.target_path.clone(),
                            applied: false,
                            strategy_used: preview.strategy,
                            backup_path: None,
                            error: Some(error),
                        });
                        continue;
                    }
                };
                // Per-target backup of the previous tree/content before the
                // remote overwrite. For skills with a previous tree, a failed
                // tree backup is a per-target error (never a silent degrade
                // to a SKILL.md-only backup); `backup_path` reflects exactly
                // what was saved.
                let backup_path = if item.category == ConfigCategory::Skills {
                    match remote_skill_tree_backup(
                        &backups_dir,
                        &env.id,
                        &preview.target_path,
                        remote_snap
                            .content
                            .as_deref()
                            .or(preview.current_content.as_deref()),
                        &remote_snap.aux_files,
                        &remote_snap.executables,
                    ) {
                        Ok(path) => path,
                        Err(error) => {
                            results.push(SyncApplyResult {
                                target_path: preview.target_path.clone(),
                                applied: false,
                                strategy_used: preview.strategy,
                                backup_path: None,
                                error: Some(error),
                            });
                            continue;
                        }
                    }
                } else {
                    match remote_snap
                        .content
                        .as_deref()
                        .or(preview.current_content.as_deref())
                    {
                        Some(prev) => match backup_remote_content(
                            &backups_dir,
                            &env.id,
                            &preview.target_path,
                            prev,
                        ) {
                            Ok(path) => Some(path),
                            Err(error) => {
                                results.push(SyncApplyResult {
                                    target_path: preview.target_path.clone(),
                                    applied: false,
                                    strategy_used: preview.strategy,
                                    backup_path: None,
                                    error: Some(error),
                                });
                                continue;
                            }
                        },
                        None => None,
                    }
                };
                let write_res = write_remote_sync_target(
                    &transport,
                    &env_draft(env),
                    plan.resolved.entry.agent,
                    item.category,
                    &item.id,
                    preview.expected_sha256.as_deref(),
                    &preview.proposed_content,
                    aux_files,
                    &executables,
                );
                let verified_write = match &write_res {
                    Ok(_) => true,
                    Err(CoreError::RemoteUnconfirmed) => {
                        match read_remote_sync_target(
                            &transport,
                            &env_draft(env),
                            plan.resolved.entry.agent,
                            item.category,
                            &item.id,
                        ) {
                            Ok(snap) => {
                                if item.category == ConfigCategory::Skills {
                                    snap.fingerprint.as_deref() == Some(expected_digest.as_str())
                                } else {
                                    snap.sha256.as_deref() == Some(expected_digest.as_str())
                                }
                            }
                            Err(_) => false,
                        }
                    }
                    Err(_) => false,
                };
                match write_res {
                    Ok(_) | Err(CoreError::RemoteUnconfirmed) if verified_write => {
                        let record_res = match registry_lock() {
                            Ok(_guard) => {
                                agents_manager_core::library::record_remote_sync_link_from(
                                    &source_id,
                                    &source_dir,
                                    &state_dir,
                                    &item.id,
                                    &env.id,
                                    plan.resolved.entry.agent,
                                    &preview.target_path,
                                    &expected_digest,
                                )
                            }
                            Err(error) => Err(error),
                        };
                        match record_res {
                            Ok(()) => results.push(SyncApplyResult {
                                target_path: preview.target_path.clone(),
                                applied: true,
                                strategy_used: preview.strategy,
                                backup_path,
                                error: None,
                            }),
                            Err(error) => results.push(SyncApplyResult {
                                target_path: preview.target_path.clone(),
                                applied: false,
                                strategy_used: preview.strategy,
                                backup_path,
                                error: Some(error),
                            }),
                        }
                    }
                    Err(error) => {
                        results.push(SyncApplyResult {
                            target_path: preview.target_path.clone(),
                            applied: false,
                            strategy_used: preview.strategy,
                            backup_path,
                            error: Some(error),
                        });
                    }
                    Ok(_) => {
                        results.push(SyncApplyResult {
                            target_path: preview.target_path.clone(),
                            applied: false,
                            strategy_used: preview.strategy,
                            backup_path,
                            error: Some(io_err("remote write was not verified")),
                        });
                    }
                }
            } else {
                // Lock failure after earlier targets were written must become
                // a per-target error, never abort the remaining targets.
                let _guard = match registry_lock() {
                    Ok(guard) => guard,
                    Err(error) => {
                        results.push(SyncApplyResult {
                            target_path: preview.target_path.clone(),
                            applied: false,
                            strategy_used: preview.strategy,
                            backup_path: None,
                            error: Some(error),
                        });
                        continue;
                    }
                };
                match agents_manager_core::library::apply_sync_with_state_from(
                    &source_id,
                    &source_dir,
                    &state_dir,
                    &backups_dir,
                    &item.id,
                    std::slice::from_ref(&plan.resolved),
                    std::slice::from_ref(preview),
                ) {
                    Ok(local_results) => results.extend(local_results),
                    Err(error) => results.push(SyncApplyResult {
                        target_path: preview.target_path.clone(),
                        applied: false,
                        strategy_used: preview.strategy,
                        backup_path: None,
                        error: Some(error),
                    }),
                }
            }
        }
        Ok(results)
    })
    .await
}
