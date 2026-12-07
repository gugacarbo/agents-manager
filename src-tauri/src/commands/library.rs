use super::{
    authorized_in, data_dir, default_library_source_dir, home, library_state_dir, registry,
    registry_lock, reject_account_path,
    ssh::{ssh_registry, ssh_snapshot_unchanged},
};
use crate::remote_state::RemoteState;
use agents_manager_core::domain::{
    AgentKind, ConfigCategory, ConfigFileEntry, ConfigFormat, ConfigScope, ImportConflictAction,
    ImportSourceKind, LibraryImportCandidate, LibraryImportItemResult, LibraryImportItemStatus,
    LibraryImportRequest, LibraryImportResult, LibraryImportSelection, LibraryItem,
    LibraryItemContent, LibrarySourceConfig, LibrarySourceKind, PromoteLibraryRequest,
    ResolvedSyncTarget, SaveLibraryItemRequest, SshEnvironment, SshEnvironmentDraft,
    SyncApplyRequest, SyncApplyResult, SyncApplyTarget, SyncPreviewItem, SyncPreviewRequest,
    SyncSelection,
};
use agents_manager_core::error::CoreError;
use agents_manager_core::library::{ExternalLibraryItem, ImportSkillFile, ImportSourceEntry};
use agents_manager_remote::{
    remote_config::{
        RemoteLibrarySource, RemoteSourceEntry, delete_remote_library_item,
        list_remote_library_source, read_remote_sync_target, write_remote_library_item,
        write_remote_sync_target,
    },
    ssh::SshTransport,
};
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};

const MAX_REMOTE_BACKUPS: usize = 20;

enum ActiveLibrarySource {
    Local {
        source_dir: PathBuf,
        state_dir: PathBuf,
    },
    Ssh {
        env: SshEnvironment,
        remote_path: String,
        state_dir: PathBuf,
    },
}

#[derive(Clone)]
struct TargetPlan {
    resolved: ResolvedSyncTarget,
    ssh_env: Option<SshEnvironment>,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct StagedItemMeta {
    id: String,
    category: ConfigCategory,
    agent: Option<AgentKind>,
    name: String,
    source_path: String,
}

fn io_err(message: impl Into<String>) -> CoreError {
    CoreError::IoError {
        message: message.into(),
    }
}

async fn run_blocking<T, F>(f: F) -> Result<T, CoreError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, CoreError> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|err| CoreError::IoError {
            message: err.to_string(),
        })?
}

fn env_draft(env: &SshEnvironment) -> SshEnvironmentDraft {
    SshEnvironmentDraft {
        name: env.name.clone(),
        connection: env.connection.clone(),
    }
}

fn find_registered_ssh_env(id: &str) -> Result<SshEnvironment, CoreError> {
    let reg = ssh_registry()?;
    agents_manager_remote::ssh::list_environments(&reg)?
        .into_iter()
        .find(|env| env.id == id)
        .ok_or_else(|| CoreError::NotFound {
            target: id.to_owned(),
        })
}

fn resolve_active_source_unlocked() -> Result<ActiveLibrarySource, CoreError> {
    let state_dir = library_state_dir()?;
    let default_source = default_library_source_dir()?;
    let config = agents_manager_core::library::load_source_config(&state_dir, &default_source)?;
    match config.kind {
        LibrarySourceKind::Local => {
            let source_dir = config
                .local_path
                .map(PathBuf::from)
                .unwrap_or(default_source);
            reject_account_path(&source_dir)?;
            Ok(ActiveLibrarySource::Local {
                source_dir,
                state_dir,
            })
        }
        LibrarySourceKind::Ssh => {
            let env_id = config
                .ssh_env_id
                .as_deref()
                .ok_or_else(|| CoreError::NotFound {
                    target: "ssh environment".into(),
                })?;
            let remote_path = config.remote_path.ok_or_else(|| CoreError::InvalidPath {
                path: "remotePath".into(),
            })?;
            let env = find_registered_ssh_env(env_id)?;
            Ok(ActiveLibrarySource::Ssh {
                env,
                remote_path,
                state_dir,
            })
        }
    }
}

fn resolve_active_source() -> Result<ActiveLibrarySource, CoreError> {
    let _guard = registry_lock()?;
    resolve_active_source_unlocked()
}

fn ssh_display_path(env_name: &str, rel_path: &str) -> String {
    format!("ssh://{env_name}/{rel_path}")
}

fn rel_path_from_staged(staged_root: &Path, abs_path: &str) -> Result<String, CoreError> {
    let rel = Path::new(abs_path)
        .strip_prefix(staged_root)
        .map_err(|err| io_err(err.to_string()))?;
    Ok(rel
        .components()
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/"))
}

fn stage_remote_entries(
    entries: &[RemoteSourceEntry],
    staged_root: &Path,
) -> Result<(), CoreError> {
    let mut index = Vec::with_capacity(entries.len());
    for entry in entries {
        let dest = staged_root.join(&entry.rel_path);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&dest, entry.content.as_bytes())?;
        if entry.category == ConfigCategory::Skills
            && !entry.aux_files.is_empty()
            && let Some(skill_dir) = dest.parent()
        {
            for aux in &entry.aux_files {
                let aux_dest = skill_dir.join(&aux.relative_path);
                if let Some(aux_parent) = aux_dest.parent() {
                    std::fs::create_dir_all(aux_parent)?;
                }
                std::fs::write(&aux_dest, &aux.bytes)?;
            }
        }
        index.push(StagedItemMeta {
            id: entry.id_hint.clone(),
            category: entry.category,
            agent: entry.agent,
            name: entry.name.clone(),
            source_path: dest.to_string_lossy().into_owned(),
        });
    }
    let index_bytes = serde_json::to_vec_pretty(&index)?;
    std::fs::write(staged_root.join("index.json"), index_bytes)?;
    Ok(())
}

fn normalize_remote_entry_content(
    category: ConfigCategory,
    rel_path: &str,
    content: &str,
) -> Result<String, CoreError> {
    if category == ConfigCategory::Settings && rel_path.to_ascii_lowercase().ends_with(".toml") {
        agents_manager_core::library::normalize_settings_content(content, ConfigFormat::Toml)
    } else {
        Ok(content.to_owned())
    }
}

fn fetch_and_stage_remote(
    transport: &SshTransport,
    env: &SshEnvironment,
    remote_path: &str,
) -> Result<tempfile::TempDir, CoreError> {
    let entries = list_remote_library_source(transport, &env_draft(env), remote_path)?;
    let temp = tempfile::tempdir()?;
    stage_remote_entries(&entries, temp.path())?;
    Ok(temp)
}

#[tauri::command]
#[specta::specta]
pub fn get_library_source() -> Result<LibrarySourceConfig, CoreError> {
    let _guard = registry_lock()?;
    agents_manager_core::library::load_source_config(
        &library_state_dir()?,
        &default_library_source_dir()?,
    )
}

#[tauri::command]
#[specta::specta]
pub fn set_library_source(
    mut config: LibrarySourceConfig,
) -> Result<LibrarySourceConfig, CoreError> {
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
            } => {
                let _guard = registry_lock()?;
                agents_manager_core::library::list_items_with_state(&source_dir, &state_dir)
            }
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
                        ExternalLibraryItem {
                            id: entry.id_hint,
                            category: entry.category,
                            agent: entry.agent,
                            name: entry.name,
                            source_path: ssh_display_path(&env.name, &entry.rel_path),
                            has_literal_secrets,
                        }
                    })
                    .collect();
                let _guard = registry_lock()?;
                agents_manager_core::library::list_items_from_external(&external, &state_dir)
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
                    .ok_or(CoreError::NotFound { target: item_id })?;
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
            let entry = authorized_in(&home()?, &registry()?, Path::new(&request.path))?;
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
                let draft = env_draft(&env);
                let temp = fetch_and_stage_remote(&transport, &env, &remote_path)?;
                let mut item = agents_manager_core::library::promote_with_state(
                    temp.path(),
                    &state_dir,
                    entry,
                    &request.name,
                    request.confirm_literal_secrets,
                    request.mcp_server_name.as_deref(),
                )?;
                let rel_path = rel_path_from_staged(temp.path(), &item.source_path)?;
                let disk_content = std::fs::read_to_string(&item.source_path)?;
                let aux_files = if item.category == ConfigCategory::Skills {
                    Some(agents_manager_core::library::read_skill_payload(temp.path(), &item.id)?.1)
                } else {
                    None
                };
                write_remote_library_item(
                    &transport,
                    &draft,
                    &remote_path,
                    &rel_path,
                    &disk_content,
                    aux_files.as_deref(),
                )?;
                item.source_path = ssh_display_path(&env.name, &rel_path);
                let _guard = registry_lock()?;
                item.targets =
                    agents_manager_core::library::list_state_targets(&state_dir, &item.id)?;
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
                let draft = env_draft(&env);
                let temp = fetch_and_stage_remote(&transport, &env, &remote_path)?;
                let mut item = agents_manager_core::library::save_item_with_state(
                    temp.path(),
                    &state_dir,
                    &request,
                )?;
                let rel_path = rel_path_from_staged(temp.path(), &item.source_path)?;
                let disk_content = std::fs::read_to_string(&item.source_path)?;
                write_remote_library_item(
                    &transport,
                    &draft,
                    &remote_path,
                    &rel_path,
                    &disk_content,
                    None,
                )?;
                item.source_path = ssh_display_path(&env.name, &rel_path);
                let _guard = registry_lock()?;
                item.targets =
                    agents_manager_core::library::list_state_targets(&state_dir, &item.id)?;
                Ok(item)
            }
        }
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn delete_library_item(item_id: String) -> Result<(), CoreError> {
    run_blocking(move || {
        let source = resolve_active_source()?;
        match source {
            ActiveLibrarySource::Local {
                source_dir,
                state_dir,
            } => {
                let _guard = registry_lock()?;
                agents_manager_core::library::delete_item_with_state(
                    &source_dir,
                    &state_dir,
                    &item_id,
                )
            }
            ActiveLibrarySource::Ssh {
                env, remote_path, ..
            } => {
                let transport = SshTransport::default();
                let draft = env_draft(&env);
                let entry = list_remote_library_source(&transport, &draft, &remote_path)?
                    .into_iter()
                    .find(|entry| entry.id_hint == item_id)
                    .ok_or(CoreError::NotFound { target: item_id })?;
                delete_remote_library_item(&transport, &draft, &remote_path, &entry.rel_path)
            }
        }
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub fn unlink_sync(item_id: String, target_path: String) -> Result<(), CoreError> {
    let _guard = registry_lock()?;
    let path = Path::new(&target_path);
    reject_account_path(path)?;
    let state_dir = library_state_dir()?;
    let source_dir = match resolve_active_source_unlocked()? {
        ActiveLibrarySource::Local { source_dir, .. } => source_dir,
        ActiveLibrarySource::Ssh { .. } => default_library_source_dir()?,
    };
    agents_manager_core::library::unlink_with_state(&source_dir, &state_dir, &item_id, path)
}

fn resolve_targets_unlocked(
    item: &LibraryItem,
    selections: &[SyncSelection],
    source_is_ssh: bool,
) -> Result<Vec<TargetPlan>, CoreError> {
    if selections.is_empty() {
        return Err(CoreError::InvalidPath {
            path: "no sync targets".into(),
        });
    }
    let projects = agents_manager_core::projects::list_projects(&registry()?)?;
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
                return Err(CoreError::PathNotAllowed { path: entry.path });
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
        ) || plans.iter().any(|plan| {
            plan.resolved.ssh_env_id.is_none() && plan.resolved.entry.path == entry.path
        }) {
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
        });
    }
    Ok(plans)
}

fn preview_keys(plans: &[TargetPlan]) -> Vec<String> {
    plans
        .iter()
        .map(|plan| match plan.resolved.ssh_env_id.as_deref() {
            Some(env_id) => format!("ssh://{env_id}{}", plan.resolved.entry.path),
            None => plan.resolved.entry.path.clone(),
        })
        .collect()
}

fn remote_backup_bucket_hash(env_id: &str, target_path: &str) -> String {
    const FNV_OFFSET_BASIS: u64 = 0xcbf29ce484222325;
    const FNV_PRIME: u64 = 0x100000001b3;
    let mut hash = FNV_OFFSET_BASIS;
    for byte in env_id
        .as_bytes()
        .iter()
        .chain(std::iter::once(&0u8))
        .chain(target_path.as_bytes())
    {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    format!("{hash:016x}")
}

fn backup_remote_content(
    backups_dir: &Path,
    env_id: &str,
    target_path: &str,
    content: &str,
) -> Result<String, CoreError> {
    std::fs::create_dir_all(backups_dir)?;
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|err| io_err(err.to_string()))?
        .as_nanos();
    let target_hash = remote_backup_bucket_hash(env_id, target_path);
    let bucket_prefix = format!("ssh-sync-{target_hash}-");
    let mut file = tempfile::Builder::new()
        .prefix(&format!("{bucket_prefix}{nanos:039}-"))
        .tempfile_in(backups_dir)?;
    file.write_all(content.as_bytes())?;
    file.as_file().sync_all()?;
    let (_, path) = file.keep().map_err(|err| CoreError::from(err.error))?;
    let mut all = std::fs::read_dir(backups_dir)?
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(&bucket_prefix)
        })
        .map(|entry| entry.path())
        .collect::<Vec<_>>();
    all.sort();
    let excess = all.len().saturating_sub(MAX_REMOTE_BACKUPS);
    for old in all.into_iter().take(excess) {
        std::fs::remove_file(old)?;
    }
    Ok(path.to_string_lossy().into_owned())
}

#[tauri::command]
#[specta::specta]
pub async fn preview_sync(
    state: tauri::State<'_, crate::sync_preview::PreviewState>,
    request: SyncPreviewRequest,
) -> Result<Vec<SyncPreviewItem>, CoreError> {
    let (apply, fingerprint, paths, previews) = run_blocking(move || {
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
                let dir = temp.path().to_path_buf();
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
        for plan in &plans {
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
                    &item.id,
                    plan.resolved.entry.agent,
                    ConfigScope::Global,
                    &env.id,
                    &snap.path,
                    plan.resolved.entry.format,
                    snap.content.as_deref(),
                    snap.sha256,
                    snap.fingerprint,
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
        let paths = preview_keys(&plans);
        Ok((apply, fingerprint, paths, previews))
    })
    .await?;

    crate::sync_preview::store_preview(&state, apply, fingerprint, paths, previews.clone())?;
    Ok(previews)
}

#[tauri::command]
#[specta::specta]
pub async fn apply_sync(
    state: tauri::State<'_, crate::sync_preview::PreviewState>,
    request: SyncApplyRequest,
) -> Result<Vec<SyncApplyResult>, CoreError> {
    let request_for_prepare = request.clone();
    let (staged, source_dir, state_dir, backups_dir, item, plans, fingerprint, paths) =
        run_blocking(move || {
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
                    let dir = temp.path().to_path_buf();
                    (Some(temp), dir, state_dir, true)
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
            let plans = resolve_targets_unlocked(&item, &selections, source_is_ssh)?;
            let fingerprint = agents_manager_core::library::item_fingerprint_with_state(
                &source_dir,
                &state_dir,
                &request_for_prepare.item_id,
            )?;
            let paths = preview_keys(&plans);
            let backups_dir = data_dir()?.join("backups");
            Ok((
                staged,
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

    let previews = crate::sync_preview::take_preview(&state, &request, &fingerprint, &paths)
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

        for (plan, preview) in plans.iter().zip(&previews) {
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
                if !preview.changed {
                    if let Some(digest) = preview.expected_sha256.as_deref() {
                        let _guard = registry_lock()?;
                        agents_manager_core::library::record_remote_sync_link(
                            &source_dir,
                            &state_dir,
                            &item.id,
                            &env.id,
                            plan.resolved.entry.agent,
                            &preview.target_path,
                            digest,
                        )?;
                    }
                    results.push(SyncApplyResult {
                        target_path: preview.target_path.clone(),
                        applied: true,
                        strategy_used: preview.strategy,
                        backup_path: None,
                        error: None,
                    });
                    continue;
                }

                let aux_files = if item.category == ConfigCategory::Skills {
                    Some(agents_manager_core::library::read_skill_payload(&source_dir, &item.id)?.1)
                } else {
                    None
                };
                let backup_path = if let Some(prev) = preview.current_content.as_deref() {
                    Some(backup_remote_content(
                        &backups_dir,
                        &env.id,
                        &preview.target_path,
                        prev,
                    )?)
                } else {
                    None
                };
                match write_remote_sync_target(
                    &transport,
                    &env_draft(env),
                    plan.resolved.entry.agent,
                    item.category,
                    &item.id,
                    preview.expected_sha256.as_deref(),
                    &preview.proposed_content,
                    aux_files.as_deref(),
                ) {
                    Ok(new_sha) => {
                        let _guard = registry_lock()?;
                        agents_manager_core::library::record_remote_sync_link(
                            &source_dir,
                            &state_dir,
                            &item.id,
                            &env.id,
                            plan.resolved.entry.agent,
                            &preview.target_path,
                            &new_sha,
                        )?;
                        results.push(SyncApplyResult {
                            target_path: preview.target_path.clone(),
                            applied: true,
                            strategy_used: preview.strategy,
                            backup_path,
                            error: None,
                        });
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
                }
            } else {
                let _guard = registry_lock()?;
                let local_results = agents_manager_core::library::apply_sync_with_state(
                    &source_dir,
                    &state_dir,
                    &backups_dir,
                    &item.id,
                    std::slice::from_ref(&plan.resolved),
                    std::slice::from_ref(preview),
                )?;
                results.extend(local_results);
            }
        }
        Ok(results)
    })
    .await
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

fn all_ssh_environments(remote_state: &RemoteState) -> Result<Vec<SshEnvironment>, CoreError> {
    let connected = connected_ssh_environments(remote_state)?;
    let registered = {
        let _guard = registry_lock()?;
        agents_manager_remote::ssh::list_environments(&ssh_registry()?)?
    };
    let mut seen = HashSet::new();
    let mut merged = Vec::with_capacity(connected.len() + registered.len());
    for env in connected.into_iter().chain(registered) {
        if seen.insert(env.id.clone()) {
            merged.push(env);
        }
    }
    Ok(merged)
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
    let ssh_envs = all_ssh_environments(&remote_state)?;
    run_blocking(move || {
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

        let transport = SshTransport::default();
        for env in ssh_envs {
            let draft = env_draft(&env);
            let Ok(remote_sources) =
                agents_manager_remote::remote_config::discover_library_sources(&transport, &draft)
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

        let active_source = resolve_active_source()?;
        match active_source {
            ActiveLibrarySource::Local {
                source_dir,
                state_dir,
            } => {
                let _guard = registry_lock()?;
                agents_manager_core::library::build_import_candidates_with_state(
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
                agents_manager_core::library::build_import_candidates_with_state(
                    temp.path(),
                    &state_dir,
                    &sources,
                )
            }
        }
    })
    .await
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
    let draft = env_draft(env);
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
    detected_agent: Option<AgentKind>,
}

fn resolve_import_source(
    selection: &LibraryImportSelection,
    ssh_envs: &HashMap<String, SshEnvironment>,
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
                detected_agent: Some(entry.agent),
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
                    detected_agent: None,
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
                detected_agent: Some(source.agent),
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
    let ssh_envs: HashMap<String, SshEnvironment> = all_ssh_environments(&remote_state)?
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
                            agents_manager_core::library::import_single_item_with_state(
                                source_dir,
                                state_dir,
                                &effective_selection,
                                &source.content,
                                source.aux_files.as_deref(),
                                source.local_skill_source_dir.as_deref(),
                            )
                        }
                        ActiveLibrarySource::Ssh {
                            env,
                            remote_path,
                            state_dir,
                        } => {
                            let staged_dir = staged_remote
                                .as_ref()
                                .map(tempfile::TempDir::path)
                                .ok_or_else(|| io_err("missing staged remote library"))?;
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
                                    let rel_path =
                                        rel_path_from_staged(staged_dir, &item.source_path)?;
                                    let disk_content = std::fs::read_to_string(&item.source_path)?;
                                    let aux_files = if item.category == ConfigCategory::Skills {
                                        Some(
                                            agents_manager_core::library::read_skill_payload(
                                                staged_dir, &item.id,
                                            )?
                                            .1,
                                        )
                                    } else {
                                        None
                                    };
                                    write_remote_library_item(
                                        &transport,
                                        &env_draft(env),
                                        remote_path,
                                        &rel_path,
                                        &disk_content,
                                        aux_files.as_deref(),
                                    )?;
                                    item.source_path = ssh_display_path(&env.name, &rel_path);
                                    let _guard = registry_lock()?;
                                    item.targets =
                                        agents_manager_core::library::list_state_targets(
                                            state_dir, &item.id,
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

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn remote_backup_rotates_independently_per_ssh_target() {
        let dir = tempfile::tempdir().unwrap();
        let backups_dir = dir.path().join("backups");

        for i in 0..(MAX_REMOTE_BACKUPS + 3) {
            backup_remote_content(
                &backups_dir,
                "env-1",
                "/home/u/.claude/CLAUDE.md",
                &format!("a-{i}"),
            )
            .unwrap();
        }
        backup_remote_content(&backups_dir, "env-1", "/home/u/.codex/AGENTS.md", "b-0").unwrap();
        backup_remote_content(&backups_dir, "env-2", "/home/u/.claude/CLAUDE.md", "c-0").unwrap();

        let prefix_a = format!(
            "ssh-sync-{}-",
            remote_backup_bucket_hash("env-1", "/home/u/.claude/CLAUDE.md")
        );
        let prefix_b = format!(
            "ssh-sync-{}-",
            remote_backup_bucket_hash("env-1", "/home/u/.codex/AGENTS.md")
        );
        let prefix_c = format!(
            "ssh-sync-{}-",
            remote_backup_bucket_hash("env-2", "/home/u/.claude/CLAUDE.md")
        );

        let names: Vec<String> = std::fs::read_dir(&backups_dir)
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();

        assert_eq!(
            names.iter().filter(|n| n.starts_with(&prefix_a)).count(),
            MAX_REMOTE_BACKUPS
        );
        assert_eq!(names.iter().filter(|n| n.starts_with(&prefix_b)).count(), 1);
        assert_eq!(names.iter().filter(|n| n.starts_with(&prefix_c)).count(), 1);
    }
}
