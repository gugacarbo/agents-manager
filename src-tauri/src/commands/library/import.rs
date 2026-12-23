//! Command that imports the selected candidates.
use super::*;

pub(super) struct ResolvedImportSource {
    pub(super) content: String,
    pub(super) aux_files: Option<Vec<ImportSkillFile>>,
    pub(super) executables: Vec<String>,
    pub(super) local_skill_source_dir: Option<PathBuf>,
    pub(super) detected_agent: Option<AgentKind>,
    pub(super) fingerprint: String,
}

pub(super) fn resolve_import_source(
    selection: &LibraryImportSelection,
    ssh_envs: &HashMap<String, SshEnvironment>,
    transport: &SshTransport,
    ssh_cache: &mut HashMap<String, Result<Vec<RemoteLibrarySource>, CoreError>>,
) -> Result<ResolvedImportSource, CoreError> {
    match selection.source_kind {
        ImportSourceKind::Global | ImportSourceKind::Project => {
            let mut entry = {
                let _guard = registry_lock()?;
                authorized_entry(Path::new(&selection.source_path))?
            };
            if entry.category != selection.category {
                if entry.agent == AgentKind::Codex
                    && entry.category == ConfigCategory::Settings
                    && selection.category == ConfigCategory::Mcps
                {
                    entry.category = ConfigCategory::Mcps;
                } else {
                    return Err(CoreError::PathNotAllowed {
                        path: selection.source_path.clone(),
                    });
                }
            }
            if let Some(error) =
                import_settings_agent_error(selection.category, selection.agent, entry.agent)
            {
                return Err(error);
            }
            let project_root = match (selection.source_kind, selection.project_id.as_deref()) {
                (ImportSourceKind::Project, Some(project_id)) => {
                    let projects = {
                        let _guard = registry_lock()?;
                        agents_manager_core::projects::list_projects(&registry()?, &home()?)?
                    };
                    projects
                        .into_iter()
                        .find(|project| project.id == project_id)
                        .map(|project| PathBuf::from(project.root_path))
                }
                _ => None,
            };
            if let Some(error) = import_project_error(
                selection.source_kind,
                selection.project_id.as_deref(),
                project_root.as_deref(),
                Path::new(&entry.path),
            ) {
                return Err(error);
            }
            let raw = std::fs::read_to_string(&entry.path)?;
            let content = normalize_import_content(
                selection.category,
                &entry.path,
                entry.format,
                &raw,
                selection.mcp_server_name.as_deref(),
            )?;
            let local_skill_source_dir = if selection.category == ConfigCategory::Skills {
                Path::new(&entry.path).parent().map(Path::to_path_buf)
            } else {
                None
            };
            let fingerprint = if selection.category == ConfigCategory::Skills {
                local_skill_source_dir
                    .as_deref()
                    .and_then(|dir| agents_manager_core::library::skill_dir_fingerprint(dir).ok())
                    .unwrap_or_else(|| {
                        agents_manager_core::library::content_sha256(content.as_bytes())
                    })
            } else {
                agents_manager_core::library::content_sha256(content.as_bytes())
            };
            Ok(ResolvedImportSource {
                content,
                aux_files: None,
                executables: Vec::new(),
                local_skill_source_dir,
                detected_agent: Some(entry.agent),
                fingerprint,
            })
        }
        ImportSourceKind::Ssh => {
            let ssh_env_id =
                selection
                    .ssh_env_id
                    .as_deref()
                    .ok_or_else(|| CoreError::NotFound {
                        target: "ssh environment".into(),
                    })?;
            let env = ssh_envs
                .get(ssh_env_id)
                .ok_or_else(|| CoreError::NotFound {
                    target: ssh_env_id.to_owned(),
                })?;
            let draft = env_draft(env);
            if let Some(error) = import_project_error(
                selection.source_kind,
                selection.project_id.as_deref(),
                None,
                Path::new(&selection.source_path),
            ) {
                return Err(error);
            }
            if selection.category == ConfigCategory::Skills {
                let relative_path = if selection.source_path.starts_with('/') {
                    let sources = fetch_ssh_sources(ssh_cache, transport, env)?;
                    sources
                        .iter()
                        .find(|source| {
                            source.category == ConfigCategory::Skills
                                && source.path == selection.source_path
                        })
                        .map(|source| source.relative_path.clone())
                        .ok_or_else(|| CoreError::NotFound {
                            target: selection.source_path.clone(),
                        })?
                } else {
                    selection.source_path.clone()
                };
                let (content, aux_files, executables) =
                    agents_manager_remote::remote_config::read_remote_skill_files(
                        transport,
                        &draft,
                        &relative_path,
                    )?;
                let fingerprint =
                    agents_manager_core::library::skill_payload_fingerprint(&content, &aux_files);
                return Ok(ResolvedImportSource {
                    content,
                    aux_files: Some(aux_files),
                    executables,
                    local_skill_source_dir: None,
                    detected_agent: None,
                    fingerprint,
                });
            }
            let sources = fetch_ssh_sources(ssh_cache, transport, env)?;
            let source = sources
                .iter()
                .find(|source| {
                    (source.relative_path == selection.source_path
                        || source.path == selection.source_path)
                        && (source.category == selection.category
                            || (source.agent == AgentKind::Codex
                                && source.category == ConfigCategory::Settings
                                && selection.category == ConfigCategory::Mcps))
                })
                .ok_or_else(|| CoreError::NotFound {
                    target: selection.source_path.clone(),
                })?;
            if let Some(error) =
                import_settings_agent_error(selection.category, selection.agent, source.agent)
            {
                return Err(error);
            }
            let content = normalize_import_content(
                selection.category,
                &source.path,
                source.format,
                &source.content,
                selection.mcp_server_name.as_deref(),
            )?;
            Ok(ResolvedImportSource {
                content: content.clone(),
                aux_files: None,
                executables: Vec::new(),
                local_skill_source_dir: None,
                detected_agent: Some(source.agent),
                fingerprint: agents_manager_core::library::content_sha256(content.as_bytes()),
            })
        }
    }
}

#[tauri::command]
#[specta::specta]
pub async fn import_to_library(
    request: LibraryImportRequest,
) -> Result<LibraryImportResult, CoreError> {
    let ssh_envs: HashMap<String, SshEnvironment> = configured_ssh_environments(&ssh_registry()?)?
        .into_iter()
        .map(|env| (env.id.clone(), env))
        .collect();

    run_blocking(move || {
        let transport = SshTransport::default();
        let active_source = resolve_active_source()?;
        let staged_remote = match &active_source {
            ActiveLibrarySource::Local { .. } => None,
            ActiveLibrarySource::Ssh {
                env, remote_path, ..
            } => Some(fetch_and_stage_remote(&transport, env, remote_path)?),
        };
        let mut ssh_cache: HashMap<String, Result<Vec<RemoteLibrarySource>, CoreError>> =
            HashMap::new();
        let mut results = Vec::with_capacity(request.items.len());
        let mut imported_count: u32 = 0;
        let mut overwritten_count: u32 = 0;
        let mut skipped_count: u32 = 0;
        let mut failed_count: u32 = 0;

        for selection in request.items {
            if selection.conflict_action == ImportConflictAction::Skip {
                skipped_count = skipped_count.saturating_add(1);
                results.push(LibraryImportItemResult {
                    candidate_id: selection.candidate_id,
                    name: selection.name,
                    status: LibraryImportItemStatus::Skipped,
                    item: None,
                    error: None,
                });
                continue;
            }

            let resolved = resolve_import_source(&selection, &ssh_envs, &transport, &mut ssh_cache);
            let mut item_result = match resolved {
                Ok(source) => {
                    if let Some(error) =
                        import_fingerprint_error(selection.source_sha256.as_deref(), &source.fingerprint)
                    {
                        LibraryImportItemResult {
                            candidate_id: selection.candidate_id.clone(),
                            name: selection.name.clone(),
                            status: LibraryImportItemStatus::Failed,
                            item: None,
                            error: Some(error),
                        }
                    } else {
                        let mut effective_selection = selection.clone();
                        if effective_selection.category == ConfigCategory::Settings
                            && effective_selection.agent.is_none()
                        {
                            effective_selection.agent = source.detected_agent;
                        }
                        match &active_source {
                            ActiveLibrarySource::Local {
                                source_dir,
                                state_dir,
                            } => {
                                let _guard = registry_lock()?;
                                let mut res =
                                    agents_manager_core::library::import_single_item_with_state(
                                        source_dir,
                                        state_dir,
                                        &effective_selection,
                                        &source.content,
                                        source.aux_files.as_deref(),
                                        source.local_skill_source_dir.as_deref(),
                                    );
                                if let Some(item) = &res.item
                                    && let Err(err) = mark_item_executables(
                                        item,
                                        source_dir,
                                        &source.executables,
                                    )
                                {
                                    res.status = LibraryImportItemStatus::Failed;
                                    res.error = Some(err);
                                }
                                res
                            }
                            ActiveLibrarySource::Ssh {
                                env,
                                remote_path,
                                state_dir,
                            } => {
                                let staged = staged_remote
                                    .as_ref()
                                    .ok_or_else(|| io_err("missing staged remote library"))?;
                                let staged_dir = staged.dir.path();
                                let mut res =
                                    agents_manager_core::library::import_single_item_with_state(
                                        staged_dir,
                                        state_dir,
                                        &effective_selection,
                                        &source.content,
                                        source.aux_files.as_deref(),
                                        source.local_skill_source_dir.as_deref(),
                                    );
                                if let Some(mut item) = res.item.take() {
                                    let write_res = (|| -> Result<LibraryItem, CoreError> {
                                        mark_item_executables(
                                            &item,
                                            staged_dir,
                                            &source.executables,
                                        )?;
                                        let rel_path = write_staged_item(
                                            &transport, env, remote_path, staged, &item, true,
                                            None,
                                        )?;
                                        item.source_path = ssh_display_path(&env.name, &rel_path);
                                        let _guard = registry_lock()?;
                                        item.targets = agents_manager_core::library::list_state_targets_for_ssh(
                                            state_dir, &item.id, &env.id,
                                        )?;
                                        Ok(item)
                                    })();
                                    match write_res {
                                        Ok(updated) => res.item = Some(updated),
                                        Err(err) => {
                                            res.status = LibraryImportItemStatus::Failed;
                                            res.error = Some(err);
                                        }
                                    }
                                }
                                res
                            }
                        }
                    }
                }
                Err(error) => LibraryImportItemResult {
                    candidate_id: selection.candidate_id,
                    name: selection.name,
                    status: LibraryImportItemStatus::Failed,
                    item: None,
                    error: Some(error),
                },
            };

            match item_result.status {
                LibraryImportItemStatus::Imported => {
                    imported_count = imported_count.saturating_add(1);
                }
                LibraryImportItemStatus::Overwritten => {
                    overwritten_count = overwritten_count.saturating_add(1);
                }
                LibraryImportItemStatus::Skipped => {
                    skipped_count = skipped_count.saturating_add(1);
                }
                LibraryImportItemStatus::Failed => {
                    item_result.item = None;
                    failed_count = failed_count.saturating_add(1);
                }
            }
            results.push(item_result);
        }

        Ok(LibraryImportResult {
            results,
            imported_count,
            overwritten_count,
            skipped_count,
            failed_count,
        })
    })
    .await
}
