use super::{
    authorized_in, data_dir, home, library_dir, registry, registry_lock, reject_account_path,
    ssh::{ssh_registry, ssh_snapshot_unchanged},
};
use crate::remote_state::RemoteState;
use agents_manager_core::domain::{
    AgentKind, ConfigCategory, ConfigFileEntry, ConfigFormat, ConfigScope, ImportConflictAction,
    ImportSourceKind, LibraryImportCandidate, LibraryImportItemResult, LibraryImportItemStatus,
    LibraryImportRequest, LibraryImportResult, LibraryImportSelection, LibraryItem,
    LibraryItemContent, PromoteLibraryRequest, ResolvedSyncTarget, SaveLibraryItemRequest,
    SshEnvironment, SshEnvironmentDraft, SyncApplyRequest, SyncApplyResult, SyncApplyTarget,
    SyncPreviewItem, SyncPreviewRequest, SyncSelection,
};
use agents_manager_core::error::CoreError;
use agents_manager_core::library::{ImportSkillFile, ImportSourceEntry};
use agents_manager_remote::{remote_config::RemoteLibrarySource, ssh::SshTransport};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[tauri::command]
#[specta::specta]
pub fn list_library_items() -> Result<Vec<LibraryItem>, CoreError> {
    let _guard = registry_lock()?;
    agents_manager_core::library::list_items(&library_dir()?)
}

#[tauri::command]
#[specta::specta]
pub fn read_library_item(item_id: String) -> Result<LibraryItemContent, CoreError> {
    let _guard = registry_lock()?;
    agents_manager_core::library::read_item(&library_dir()?, &item_id)
}

#[tauri::command]
#[specta::specta]
pub fn promote_to_library(request: PromoteLibraryRequest) -> Result<LibraryItem, CoreError> {
    let _guard = registry_lock()?;
    let mut entry = authorized_in(&home()?, &registry()?, Path::new(&request.path))?;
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
    agents_manager_core::library::promote(
        &library_dir()?,
        entry,
        &request.name,
        request.confirm_literal_secrets,
        request.mcp_server_name.as_deref(),
    )
}

#[tauri::command]
#[specta::specta]
pub fn save_library_item(request: SaveLibraryItemRequest) -> Result<LibraryItem, CoreError> {
    let _guard = registry_lock()?;
    agents_manager_core::library::save_item(&library_dir()?, &request)
}

#[tauri::command]
#[specta::specta]
pub fn delete_library_item(item_id: String) -> Result<(), CoreError> {
    let _guard = registry_lock()?;
    agents_manager_core::library::delete_item(&library_dir()?, &item_id)
}

#[tauri::command]
#[specta::specta]
pub fn unlink_sync(item_id: String, target_path: String) -> Result<(), CoreError> {
    let _guard = registry_lock()?;
    let path = Path::new(&target_path);
    reject_account_path(path)?;
    agents_manager_core::library::unlink(&library_dir()?, &item_id, path)
}

fn resolve_targets(
    item: &LibraryItem,
    selections: &[SyncSelection],
) -> Result<Vec<ResolvedSyncTarget>, CoreError> {
    if selections.is_empty() {
        return Err(CoreError::InvalidPath {
            path: "no sync targets".into(),
        });
    }
    let projects = agents_manager_core::projects::list_projects(&registry()?)?;
    let mut targets = Vec::new();
    for selection in selections {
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
        let entry = agents_manager_adapters::resolve_sync_target(
            selection.agent,
            selection.scope,
            &root,
            item.category,
            &item.id,
        )
        .ok_or_else(|| CoreError::InvalidPath {
            path: item.id.clone(),
        })?;
        reject_account_path(Path::new(&entry.path))?;
        if !agents_manager_adapters::safe_sync_target(
            &root,
            Path::new(&entry.path),
            item.category == ConfigCategory::Skills,
        ) || targets
            .iter()
            .any(|target: &ResolvedSyncTarget| target.entry.path == entry.path)
        {
            return Err(CoreError::PathNotAllowed { path: entry.path });
        }
        targets.push(ResolvedSyncTarget {
            entry,
            scope: selection.scope,
            project_id: selection.project_id.clone(),
            copy: selection.copy.unwrap_or(false),
        });
    }
    Ok(targets)
}

#[tauri::command]
#[specta::specta]
pub fn preview_sync(
    state: tauri::State<'_, crate::sync_preview::PreviewState>,
    request: SyncPreviewRequest,
) -> Result<Vec<SyncPreviewItem>, CoreError> {
    let _guard = registry_lock()?;
    let dir = library_dir()?;
    let item = agents_manager_core::library::list_items(&dir)?
        .into_iter()
        .find(|item| item.id == request.item_id)
        .ok_or_else(|| CoreError::NotFound {
            target: request.item_id.clone(),
        })?;
    let targets = resolve_targets(&item, &request.targets)?;
    let fingerprint = agents_manager_core::library::item_fingerprint(&dir, &request.item_id)?;
    let previews = agents_manager_core::library::preview_sync(&dir, &request.item_id, &targets)?;
    if previews.len() != targets.len()
        || agents_manager_core::library::item_fingerprint(&dir, &request.item_id)? != fingerprint
    {
        return Err(CoreError::ExternalConflict);
    }
    let apply = SyncApplyRequest {
        item_id: request.item_id,
        targets: request
            .targets
            .into_iter()
            .zip(&previews)
            .map(|(selection, preview)| SyncApplyTarget {
                selection,
                expected_sha256: preview.expected_sha256.clone(),
            })
            .collect(),
    };
    let paths = targets.iter().map(|t| t.entry.path.clone()).collect();
    crate::sync_preview::store_preview(&state, apply, fingerprint, paths, previews.clone())?;
    Ok(previews)
}

#[tauri::command]
#[specta::specta]
pub fn apply_sync(
    state: tauri::State<'_, crate::sync_preview::PreviewState>,
    request: SyncApplyRequest,
) -> Result<Vec<SyncApplyResult>, CoreError> {
    let _guard = registry_lock()?;
    let dir = library_dir()?;
    let item = agents_manager_core::library::list_items(&dir)?
        .into_iter()
        .find(|item| item.id == request.item_id)
        .ok_or_else(|| CoreError::NotFound {
            target: request.item_id.clone(),
        })?;
    let selections = request
        .targets
        .iter()
        .map(|target| target.selection.clone())
        .collect::<Vec<_>>();
    let targets = resolve_targets(&item, &selections)?;
    let fingerprint = agents_manager_core::library::item_fingerprint(&dir, &request.item_id)?;
    let paths = targets
        .iter()
        .map(|t| t.entry.path.clone())
        .collect::<Vec<_>>();
    let previews = crate::sync_preview::take_preview(&state, &request, &fingerprint, &paths)
        .ok_or(CoreError::ExternalConflict)?;
    agents_manager_core::library::apply_sync(
        &dir,
        &data_dir()?.join("backups"),
        &request.item_id,
        &targets,
        &previews,
    )
}

fn connected_ssh_environments(
    remote_state: &RemoteState,
) -> Result<Vec<SshEnvironment>, CoreError> {
    let connected = remote_state.connected_environments()?;
    if connected.is_empty() {
        return Ok(Vec::new());
    }
    let _guard = registry_lock()?;
    let reg = ssh_registry()?;
    Ok(connected
        .into_iter()
        .filter(|env| ssh_snapshot_unchanged(&reg, env).unwrap_or(false))
        .collect())
}

fn push_local_sources(
    sources: &mut Vec<ImportSourceEntry>,
    entries: Vec<ConfigFileEntry>,
    source_kind: ImportSourceKind,
    source_label: &str,
    project_id: Option<&str>,
) {
    for entry in entries {
        if !entry.exists || reject_account_path(Path::new(&entry.path)).is_err() {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(&entry.path) else {
            continue;
        };
        let has_aux_secrets = if entry.category == ConfigCategory::Skills {
            Path::new(&entry.path)
                .parent()
                .and_then(|parent| agents_manager_core::library::skill_dir_has_secrets(parent).ok())
                .unwrap_or(false)
        } else {
            false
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
        });
    }
}

#[tauri::command]
#[specta::specta]
pub async fn discover_library_import_candidates(
    remote_state: tauri::State<'_, RemoteState>,
) -> Result<Vec<LibraryImportCandidate>, CoreError> {
    let connected_envs = connected_ssh_environments(&remote_state)?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut sources = Vec::new();
        let home_dir = home()?;
        let adapters = agents_manager_adapters::all_adapters();

        for adapter in &adapters {
            push_local_sources(
                &mut sources,
                adapter.list_global_configs(&home_dir),
                ImportSourceKind::Global,
                "Global",
                None,
            );
        }

        let projects = {
            let _guard = registry_lock()?;
            agents_manager_core::projects::list_projects(&registry()?)?
        };
        for project in projects.into_iter().filter(|project| project.available) {
            let root = PathBuf::from(&project.root_path);
            if !root.canonicalize().is_ok_and(|canonical| canonical == root)
                || reject_account_path(&root).is_err()
            {
                continue;
            }
            for adapter in &adapters {
                push_local_sources(
                    &mut sources,
                    adapter.list_project_configs(&root),
                    ImportSourceKind::Project,
                    &project.name,
                    Some(&project.id),
                );
            }
        }

        if !connected_envs.is_empty() {
            let transport = SshTransport::default();
            for env in connected_envs {
                let draft = SshEnvironmentDraft {
                    name: env.name.clone(),
                    connection: env.connection.clone(),
                };
                let Ok(remote_sources) =
                    agents_manager_remote::remote_config::discover_library_sources(
                        &transport, &draft,
                    )
                else {
                    continue;
                };
                for remote in remote_sources {
                    let has_aux_secrets = remote.aux_files.iter().any(|aux| {
                        std::str::from_utf8(&aux.bytes).is_ok_and(|text| {
                            !agents_manager_core::config::detect_secrets(text).is_empty()
                        })
                    });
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
                    });
                }
            }
        }

        let _guard = registry_lock()?;
        agents_manager_core::library::build_import_candidates(&library_dir()?, &sources)
    })
    .await
    .map_err(|err| CoreError::IoError {
        message: err.to_string(),
    })?
}

fn normalize_import_content(
    category: ConfigCategory,
    format: ConfigFormat,
    raw: &str,
    mcp_server_name: Option<&str>,
) -> Result<String, CoreError> {
    match category {
        ConfigCategory::Mcps => {
            agents_manager_core::library::normalize_mcp_content(raw, format, mcp_server_name)
        }
        ConfigCategory::Settings => {
            agents_manager_core::library::normalize_settings_content(raw, format)
        }
        ConfigCategory::Skills | ConfigCategory::Rules => Ok(raw.to_owned()),
    }
}

fn fetch_ssh_sources<'a>(
    ssh_cache: &'a mut HashMap<String, Result<Vec<RemoteLibrarySource>, CoreError>>,
    transport: &SshTransport,
    env: &SshEnvironment,
) -> Result<&'a [RemoteLibrarySource], CoreError> {
    let draft = SshEnvironmentDraft {
        name: env.name.clone(),
        connection: env.connection.clone(),
    };
    let entry = ssh_cache.entry(env.id.clone()).or_insert_with(|| {
        agents_manager_remote::remote_config::discover_library_sources(transport, &draft)
    });
    match entry {
        Ok(sources) => Ok(sources.as_slice()),
        Err(err) => Err(err.clone()),
    }
}

struct ResolvedImportSource {
    content: String,
    aux_files: Option<Vec<ImportSkillFile>>,
    local_skill_source_dir: Option<PathBuf>,
}

fn resolve_import_source(
    selection: &LibraryImportSelection,
    connected_envs: &HashMap<String, SshEnvironment>,
    transport: &SshTransport,
    ssh_cache: &mut HashMap<String, Result<Vec<RemoteLibrarySource>, CoreError>>,
) -> Result<ResolvedImportSource, CoreError> {
    match selection.source_kind {
        ImportSourceKind::Global | ImportSourceKind::Project => {
            let mut entry = {
                let _guard = registry_lock()?;
                authorized_in(&home()?, &registry()?, Path::new(&selection.source_path))?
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
            let raw = std::fs::read_to_string(&entry.path)?;
            let content = normalize_import_content(
                selection.category,
                entry.format,
                &raw,
                selection.mcp_server_name.as_deref(),
            )?;
            let local_skill_source_dir = if selection.category == ConfigCategory::Skills {
                Path::new(&entry.path).parent().map(Path::to_path_buf)
            } else {
                None
            };
            Ok(ResolvedImportSource {
                content,
                aux_files: None,
                local_skill_source_dir,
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
            let env = connected_envs
                .get(ssh_env_id)
                .ok_or_else(|| CoreError::NotFound {
                    target: ssh_env_id.to_owned(),
                })?;
            let draft = SshEnvironmentDraft {
                name: env.name.clone(),
                connection: env.connection.clone(),
            };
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
                let (content, aux_files) =
                    agents_manager_remote::remote_config::read_remote_skill_files(
                        transport,
                        &draft,
                        &relative_path,
                    )?;
                return Ok(ResolvedImportSource {
                    content,
                    aux_files: Some(aux_files),
                    local_skill_source_dir: None,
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
            let content = normalize_import_content(
                selection.category,
                source.format,
                &source.content,
                selection.mcp_server_name.as_deref(),
            )?;
            Ok(ResolvedImportSource {
                content,
                aux_files: None,
                local_skill_source_dir: None,
            })
        }
    }
}

#[tauri::command]
#[specta::specta]
pub async fn import_to_library(
    request: LibraryImportRequest,
    remote_state: tauri::State<'_, RemoteState>,
) -> Result<LibraryImportResult, CoreError> {
    let connected_envs: HashMap<String, SshEnvironment> =
        connected_ssh_environments(&remote_state)?
            .into_iter()
            .map(|env| (env.id.clone(), env))
            .collect();

    tauri::async_runtime::spawn_blocking(move || {
        let transport = SshTransport::default();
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

            let resolved =
                resolve_import_source(&selection, &connected_envs, &transport, &mut ssh_cache);
            let item_result = match resolved {
                Ok(source) => {
                    let _guard = registry_lock()?;
                    agents_manager_core::library::import_single_item(
                        &library_dir()?,
                        &selection,
                        &source.content,
                        source.aux_files.as_deref(),
                        source.local_skill_source_dir.as_deref(),
                    )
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
    .map_err(|err| CoreError::IoError {
        message: err.to_string(),
    })?
}
