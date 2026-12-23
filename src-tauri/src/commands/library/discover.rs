//! Command that looks for import candidates in every agent source.
use super::*;

pub(super) fn push_local_sources(
    sources: &mut Vec<ImportSourceEntry>,
    entries: Vec<ConfigFileEntry>,
    source_kind: ImportSourceKind,
    source_label: &str,
    project_id: Option<&str>,
    warnings: &mut Vec<LibraryImportWarning>,
) {
    for entry in entries {
        if !entry.exists {
            continue;
        }
        if reject_account_path(Path::new(&entry.path)).is_err() {
            warnings.push(LibraryImportWarning {
                source_label: source_label.to_owned(),
                source_path: entry.path.clone(),
                message: "Source skipped: account-private path.".to_owned(),
            });
            continue;
        }
        let content = match std::fs::read_to_string(&entry.path) {
            Ok(content) => content,
            Err(err) => {
                warnings.push(LibraryImportWarning {
                    source_label: source_label.to_owned(),
                    source_path: entry.path.clone(),
                    message: format!("Source skipped; could not be read: {err}"),
                });
                continue;
            }
        };
        let has_aux_secrets = if entry.category == ConfigCategory::Skills {
            Path::new(&entry.path)
                .parent()
                .and_then(|parent| agents_manager_core::library::skill_dir_has_secrets(parent).ok())
                .unwrap_or(false)
        } else {
            false
        };
        let source_fingerprint = if entry.category == ConfigCategory::Skills {
            Path::new(&entry.path)
                .parent()
                .and_then(|parent| agents_manager_core::library::skill_dir_fingerprint(parent).ok())
        } else {
            None
        };
        sources.push(ImportSourceEntry {
            agent: entry.agent,
            category: entry.category,
            format: entry.format,
            source_kind,
            source_label: source_label.to_owned(),
            project_id: project_id.map(str::to_owned),
            ssh_env_id: None,
            source_path: entry.path,
            label: entry.label,
            content,
            has_aux_secrets,
            source_fingerprint,
        });
    }
}

#[tauri::command]
#[specta::specta]
pub async fn discover_library_import_candidates() -> Result<LibraryImportDiscovery, CoreError> {
    let ssh_envs = configured_ssh_environments(&ssh_registry()?)?;
    run_blocking(move || {
        let mut sources = Vec::new();
        let mut warnings: Vec<LibraryImportWarning> = Vec::new();
        let home_dir = home()?;
        push_local_sources(
            &mut sources,
            global_sources::global_config_entries(&home_dir)?,
            ImportSourceKind::Global,
            "Global",
            None,
            &mut warnings,
        );

        let adapters = agents_manager_adapters::all_adapters();
        let projects = {
            let _guard = registry_lock()?;
            agents_manager_core::projects::list_projects(&registry()?, &home_dir)?
        };
        for project in projects.into_iter().filter(|project| project.available) {
            let root = PathBuf::from(&project.root_path);
            if !root.canonicalize().is_ok_and(|canonical| canonical == root) {
                warnings.push(LibraryImportWarning {
                    source_label: project.name.clone(),
                    source_path: project.root_path.clone(),
                    message: "Project skipped: root path is not canonical.".to_owned(),
                });
                continue;
            }
            if reject_account_path(&root).is_err() {
                warnings.push(LibraryImportWarning {
                    source_label: project.name.clone(),
                    source_path: project.root_path.clone(),
                    message: "Project skipped: account-private path.".to_owned(),
                });
                continue;
            }
            for adapter in &adapters {
                push_local_sources(
                    &mut sources,
                    adapter.list_project_configs(&root),
                    ImportSourceKind::Project,
                    &project.name,
                    Some(&project.id),
                    &mut warnings,
                );
            }
        }

        let transport = SshTransport::default();
        for env in ssh_envs {
            let draft = env_draft(&env);
            let remote_sources =
                match agents_manager_remote::remote_config::discover_library_sources(
                    &transport, &draft,
                ) {
                    Ok(remote_sources) => remote_sources,
                    Err(err) => {
                        warnings.push(LibraryImportWarning {
                            source_label: env.name.clone(),
                            source_path: String::new(),
                            message: format!("SSH host skipped; discovery failed: {err}"),
                        });
                        continue;
                    }
                };
            for remote in remote_sources {
                if remote.incomplete {
                    warnings.push(LibraryImportWarning {
                        source_label: env.name.clone(),
                        source_path: remote.relative_path.clone(),
                        message: "Skill was not fully transferred from the SSH host (symlinks or size/count limits); the import may be partial.".to_owned(),
                    });
                }
                let has_aux_secrets = remote.aux_files.iter().any(|aux| {
                    std::str::from_utf8(&aux.bytes).is_ok_and(|text| {
                        !agents_manager_core::config::detect_secrets(text).is_empty()
                    })
                });
                let source_fingerprint = if remote.category == ConfigCategory::Skills {
                    Some(agents_manager_core::library::skill_payload_fingerprint(
                        &remote.content,
                        &remote.aux_files,
                    ))
                } else {
                    None
                };
                sources.push(ImportSourceEntry {
                    agent: remote.agent,
                    category: remote.category,
                    format: remote.format,
                    source_kind: ImportSourceKind::Ssh,
                    source_label: env.name.clone(),
                    project_id: None,
                    ssh_env_id: Some(env.id.clone()),
                    source_path: remote.relative_path,
                    label: remote.label,
                    content: remote.content,
                    has_aux_secrets,
                    source_fingerprint,
                });
            }
        }

        let active_source = resolve_active_source()?;
        match active_source {
            ActiveLibrarySource::Local {
                source_dir,
                state_dir,
            } => {
                let _guard = registry_lock()?;
                agents_manager_core::library::build_import_candidates_with_warnings(
                    &source_dir,
                    &state_dir,
                    &sources,
                )
            }
            ActiveLibrarySource::Ssh {
                env,
                remote_path,
                state_dir,
            } => {
                let temp = fetch_and_stage_remote(&transport, &env, &remote_path)?;
                let _guard = registry_lock()?;
                agents_manager_core::library::build_import_candidates_with_warnings(
                    temp.dir.path(),
                    &state_dir,
                    &sources,
                )
            }
        }
        .map(|(candidates, core_warnings)| {
            warnings.extend(core_warnings);
            LibraryImportDiscovery {
                candidates,
                warnings,
            }
        })
    })
    .await
}

pub(super) fn fetch_ssh_sources<'a>(
    ssh_cache: &'a mut HashMap<String, Result<Vec<RemoteLibrarySource>, CoreError>>,
    transport: &SshTransport,
    env: &SshEnvironment,
) -> Result<&'a [RemoteLibrarySource], CoreError> {
    let draft = env_draft(env);
    let entry = ssh_cache.entry(env.id.clone()).or_insert_with(|| {
        agents_manager_remote::remote_config::discover_library_sources(transport, &draft)
    });
    match entry {
        Ok(sources) => Ok(sources.as_slice()),
        Err(err) => Err(err.clone()),
    }
}
