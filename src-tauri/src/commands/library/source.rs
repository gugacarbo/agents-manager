//! The active library source, local or SSH, and staging a remote one.
use super::*;

pub(super) enum ActiveLibrarySource {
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

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct StagedItemMeta {
    pub(super) id: String,
    pub(super) category: ConfigCategory,
    pub(super) agent: Option<AgentKind>,
    pub(super) name: String,
    pub(super) source_path: String,
}

pub(super) fn io_err(message: impl Into<String>) -> CoreError {
    CoreError::IoError {
        message: message.into(),
    }
}

pub(super) async fn run_blocking<T, F>(f: F) -> Result<T, CoreError>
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

pub(super) fn env_draft(env: &SshEnvironment) -> SshEnvironmentDraft {
    SshEnvironmentDraft {
        name: env.name.clone(),
        connection: env.connection.clone(),
    }
}

pub(super) fn find_registered_ssh_env(id: &str) -> Result<SshEnvironment, CoreError> {
    let reg = ssh_registry()?;
    agents_manager_remote::ssh::list_environments(&reg)?
        .into_iter()
        .find(|env| env.id == id)
        .ok_or_else(|| CoreError::NotFound {
            target: id.to_owned(),
        })
}

pub(super) fn resolve_active_source_unlocked() -> Result<ActiveLibrarySource, CoreError> {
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

pub(super) fn resolve_active_source() -> Result<ActiveLibrarySource, CoreError> {
    let _guard = registry_lock()?;
    resolve_active_source_unlocked()
}

pub(super) fn ssh_display_path(env_name: &str, rel_path: &str) -> String {
    format!("ssh://{env_name}/{rel_path}")
}

pub(super) fn rel_path_from_staged(
    staged_root: &Path,
    abs_path: &str,
) -> Result<String, CoreError> {
    let rel = Path::new(abs_path)
        .strip_prefix(staged_root)
        .map_err(|err| io_err(err.to_string()))?;
    Ok(rel
        .components()
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/"))
}

pub(super) fn stage_remote_entries(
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
            mark_executable(skill_dir, &entry.executables)?;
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

pub(super) fn normalize_remote_entry_content(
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

pub(super) fn fetch_and_stage_remote(
    transport: &SshTransport,
    env: &SshEnvironment,
    remote_path: &str,
) -> Result<Staged, CoreError> {
    let entries = list_remote_library_source(transport, &env_draft(env), remote_path)?;
    let dir = tempfile::tempdir()?;
    stage_remote_entries(&entries, dir.path())?;
    Ok(Staged { dir, entries })
}

/// Every registered SSH environment: the import can reach each one over SSH,
/// with or without an open remote-editor session.
pub(super) fn configured_ssh_environments(
    registry: &Path,
) -> Result<Vec<SshEnvironment>, CoreError> {
    let _guard = registry_lock()?;
    agents_manager_remote::ssh::list_environments(registry)
}
