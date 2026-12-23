//! Resolving the sync targets of a request and previewing each one.
use super::*;

#[derive(Clone)]
pub(super) struct TargetPlan {
    pub(super) resolved: ResolvedSyncTarget,
    pub(super) ssh_env: Option<SshEnvironment>,
    /// The original selection that produced this (deduped) plan, kept aligned
    /// with `resolved` so the stored apply request is built from the plans,
    /// never zipped back against the raw (pre-dedupe) request targets.
    pub(super) selection: SyncSelection,
}

pub(super) fn resolve_targets_unlocked(
    item: &LibraryItem,
    selections: &[SyncSelection],
    source_is_ssh: bool,
) -> Result<Vec<TargetPlan>, CoreError> {
    if selections.is_empty() {
        return Err(CoreError::InvalidPath {
            path: "no sync targets".into(),
        });
    }
    let projects = agents_manager_core::projects::list_projects(&registry()?, &home()?)?;
    let ssh_envs = agents_manager_remote::ssh::list_environments(&ssh_registry()?)?;
    let mut plans: Vec<TargetPlan> = Vec::with_capacity(selections.len());
    for selection in selections {
        if item.category == ConfigCategory::Settings
            && item.agent.is_some_and(|agent| agent != selection.agent)
        {
            return Err(io_err("settings item cannot sync to a different agent"));
        }
        if let Some(env_id) = selection.ssh_env_id.as_deref() {
            if selection.scope != ConfigScope::Global || selection.project_id.is_some() {
                return Err(CoreError::InvalidPath {
                    path: "SSH sync targets only support global scope".into(),
                });
            }
            let env = ssh_envs
                .iter()
                .find(|candidate| candidate.id == env_id)
                .cloned()
                .ok_or_else(|| CoreError::NotFound {
                    target: env_id.to_owned(),
                })?;
            let entry = agents_manager_adapters::resolve_sync_target(
                selection.agent,
                ConfigScope::Global,
                Path::new("/"),
                item.category,
                &item.id,
            )
            .ok_or_else(|| CoreError::InvalidPath {
                path: item.id.clone(),
            })?;
            if plans.iter().any(|plan| {
                plan.resolved.ssh_env_id.as_deref() == Some(env_id)
                    && plan.resolved.entry.path == entry.path
            }) {
                // Duplicate resolved destination: keep the first, drop the rest.
                continue;
            }
            plans.push(TargetPlan {
                resolved: ResolvedSyncTarget {
                    entry,
                    scope: ConfigScope::Global,
                    project_id: None,
                    ssh_env_id: Some(env_id.to_owned()),
                    copy: true,
                },
                ssh_env: Some(env),
                selection: selection.clone(),
            });
            continue;
        }
        let root = match (selection.scope, &selection.project_id) {
            (ConfigScope::Global, None) => home()?,
            (ConfigScope::Project, Some(id)) => {
                let project = projects
                    .iter()
                    .find(|p| p.id == *id && p.available)
                    .ok_or_else(|| CoreError::NotFound { target: id.clone() })?;
                let root = PathBuf::from(&project.root_path);
                if !root.canonicalize().is_ok_and(|canonical| canonical == root) {
                    return Err(CoreError::PathNotAllowed {
                        path: project.root_path.clone(),
                    });
                }
                root
            }
            _ => {
                return Err(CoreError::InvalidPath {
                    path: "invalid sync scope".into(),
                });
            }
        };
        reject_account_path(&root)?;
        let claude_dir = claude_config_dir()?;
        let codex_dir = codex_home()?;
        let (entry, effective_root) = resolve_local_sync_target(
            selection.agent,
            selection.scope,
            &root,
            item.category,
            &item.id,
            claude_dir.as_deref(),
            Some(&codex_dir),
        )
        .ok_or_else(|| CoreError::InvalidPath {
            path: item.id.clone(),
        })?;
        reject_account_path(Path::new(&entry.path))?;
        if plans.iter().any(|plan| {
            plan.resolved.ssh_env_id.is_none() && plan.resolved.entry.path == entry.path
        }) {
            // Duplicate resolved destination (e.g. Global + a project rooted
            // at home): keep the first, drop the rest instead of failing.
            continue;
        }
        if !agents_manager_adapters::safe_sync_target(
            &effective_root,
            Path::new(&entry.path),
            item.category == ConfigCategory::Skills,
        ) {
            return Err(CoreError::PathNotAllowed { path: entry.path });
        }
        plans.push(TargetPlan {
            resolved: ResolvedSyncTarget {
                entry,
                scope: selection.scope,
                project_id: selection.project_id.clone(),
                ssh_env_id: None,
                copy: source_is_ssh || selection.copy.unwrap_or(true),
            },
            ssh_env: None,
            selection: selection.clone(),
        });
    }
    Ok(plans)
}

pub(super) fn preview_keys(plans: &[TargetPlan]) -> Vec<String> {
    plans
        .iter()
        .map(|plan| match plan.resolved.ssh_env_id.as_deref() {
            Some(env_id) => format!("ssh://{env_id}{}", plan.resolved.entry.path),
            None => plan.resolved.entry.path.clone(),
        })
        .collect()
}

/// Build the stored apply request from the (deduped) plans and their previews.
/// Plans already dropped duplicate resolved destinations, so zipping the raw
/// request targets with previews would misalign `expectedSha256` after a drop.
pub(super) fn build_apply_request(
    item_id: &str,
    plans: &[TargetPlan],
    previews: &[SyncPreviewItem],
) -> SyncApplyRequest {
    SyncApplyRequest {
        item_id: item_id.to_owned(),
        targets: plans
            .iter()
            .zip(previews)
            .map(|(plan, preview)| SyncApplyTarget {
                selection: plan.selection.clone(),
                expected_sha256: preview.expected_sha256.clone(),
            })
            .collect(),
    }
}

#[tauri::command]
#[specta::specta]
pub async fn preview_sync(
    state: tauri::State<'_, crate::sync_preview::PreviewState>,
    request: SyncPreviewRequest,
) -> Result<Vec<SyncPreviewItem>, CoreError> {
    let (apply, fingerprint, paths, previews, aux_snapshots) = run_blocking(move || {
        let source = resolve_active_source()?;
        let transport = SshTransport::default();
        let (staged, source_dir, state_dir, source_is_ssh) = match source {
            ActiveLibrarySource::Local {
                source_dir,
                state_dir,
            } => (None, source_dir, state_dir, false),
            ActiveLibrarySource::Ssh {
                env,
                remote_path,
                state_dir,
            } => {
                let temp = fetch_and_stage_remote(&transport, &env, &remote_path)?;
                ssh_write::require_complete(&temp.entries, &request.item_id)?;
                let dir = temp.dir.path().to_path_buf();
                (Some(temp), dir, state_dir, true)
            }
        };

        let (item, plans, fingerprint) = {
            let _guard = registry_lock()?;
            let item =
                agents_manager_core::library::list_items_with_state(&source_dir, &state_dir)?
                    .into_iter()
                    .find(|candidate| candidate.id == request.item_id)
                    .ok_or_else(|| CoreError::NotFound {
                        target: request.item_id.clone(),
                    })?;
            let plans = resolve_targets_unlocked(&item, &request.targets, source_is_ssh)?;
            let fingerprint = agents_manager_core::library::item_fingerprint_with_state(
                &source_dir,
                &state_dir,
                &request.item_id,
            )?;
            (item, plans, fingerprint)
        };

        let mut previews = Vec::with_capacity(plans.len());
        let mut aux_snapshots: Vec<Vec<ImportSkillFile>> = Vec::with_capacity(plans.len());
        for plan in &plans {
            let snapshot = if item.category == ConfigCategory::Skills {
                agents_manager_core::library::read_skill_payload(&source_dir, &item.id)?.1
            } else {
                Vec::new()
            };
            aux_snapshots.push(snapshot);
            if let Some(env) = &plan.ssh_env {
                let snap = read_remote_sync_target(
                    &transport,
                    &env_draft(env),
                    plan.resolved.entry.agent,
                    item.category,
                    &item.id,
                )?;
                let preview = agents_manager_core::library::preview_remote_sync(
                    &source_dir,
                    &state_dir,
                    &item.id,
                    plan.resolved.entry.agent,
                    ConfigScope::Global,
                    &env.id,
                    &snap.path,
                    plan.resolved.entry.format,
                    snap.content.as_deref(),
                    snap.sha256,
                    snap.fingerprint,
                    &snap.aux_files,
                )?;
                previews.push(preview);
            } else {
                let _guard = registry_lock()?;
                let mut local_previews = agents_manager_core::library::preview_sync_with_state(
                    &source_dir,
                    &state_dir,
                    &request.item_id,
                    std::slice::from_ref(&plan.resolved),
                )?;
                let preview = local_previews.pop().ok_or(CoreError::ExternalConflict)?;
                previews.push(preview);
            }
        }

        if previews.len() != plans.len()
            || agents_manager_core::library::item_fingerprint_with_state(
                &source_dir,
                &state_dir,
                &request.item_id,
            )? != fingerprint
        {
            return Err(CoreError::ExternalConflict);
        }
        drop(staged);
        let apply = build_apply_request(&request.item_id, &plans, &previews);
        let paths = preview_keys(&plans);
        Ok((apply, fingerprint, paths, previews, aux_snapshots))
    })
    .await?;

    crate::sync_preview::store_preview(
        &state,
        apply,
        fingerprint,
        paths,
        previews.clone(),
        aux_snapshots,
    )?;
    Ok(previews)
}
