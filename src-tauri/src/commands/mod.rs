mod agents;
mod ai_models;
pub use ai_models::*;
#[cfg(unix)]
pub mod account_notices;
#[cfg(unix)]
pub mod claude_switcher;
#[cfg(unix)]
pub mod codex_accounts;
mod configs;
mod library;
#[cfg(unix)]
pub mod meta_accounts;
#[cfg(unix)]
pub mod openrouter_accounts;
#[cfg(unix)]
pub mod platon_accounts;
mod preferences;
mod projects;
mod smoke_ready;
mod ssh;
pub mod system_monitor;
mod tray;

pub use agents::*;
#[cfg(unix)]
pub use codex_accounts::*;
pub(crate) use configs::ConfigFileChanged;
pub use configs::*;
pub use library::*;
#[cfg(unix)]
pub use meta_accounts::*;
#[cfg(unix)]
pub use openrouter_accounts::*;
#[cfg(unix)]
pub use platon_accounts::*;
pub(crate) use preferences::load_initial_preferences;
pub use preferences::*;
pub use projects::*;
pub use smoke_ready::*;
pub use ssh::*;
pub use system_monitor::*;
pub use tray::*;

use agents_manager_adapters::ConfigDirs;
use agents_manager_core::domain::{
    AgentKind, ConfigCategory, ConfigFileEntry, LibrarySourceConfig, LibrarySourceKind,
};
use agents_manager_core::error::CoreError;
use directories::BaseDirs;
use std::{
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
};

static REGISTRY_LOCK: Mutex<()> = Mutex::new(());

pub(crate) fn registry_lock() -> Result<MutexGuard<'static, ()>, CoreError> {
    REGISTRY_LOCK.lock().map_err(|err| CoreError::IoError {
        message: err.to_string(),
    })
}

/// Runs blocking filesystem or lock work off the main thread.
pub(crate) async fn run_blocking<T, F>(f: F) -> Result<T, CoreError>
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

pub(crate) fn data_dir() -> Result<PathBuf, CoreError> {
    directories::ProjectDirs::from("", "", "agents-manager")
        .map(|dirs| dirs.data_dir().to_owned())
        .ok_or_else(|| CoreError::NotFound {
            target: "application data directory".into(),
        })
}

pub(crate) fn registry() -> Result<PathBuf, CoreError> {
    Ok(data_dir()?.join("projects.json"))
}

pub(crate) fn library_state_dir() -> Result<PathBuf, CoreError> {
    Ok(data_dir()?.join("library-state"))
}

pub(crate) fn default_library_source_dir() -> Result<PathBuf, CoreError> {
    Ok(data_dir()?.join("library"))
}

pub(crate) fn home() -> Result<PathBuf, CoreError> {
    BaseDirs::new()
        .map(|dirs| dirs.home_dir().to_owned())
        .ok_or_else(|| CoreError::NotFound {
            target: "user home directory".into(),
        })
}

/// Resolves an explicitly configured Claude config dir at the edge: only an
/// absolute `CLAUDE_CONFIG_DIR` counts. `None` means "not set" (default
/// `home/.claude`), which the adapters must treat differently: an explicit dir
/// also moves the global Mcps file to `<dir>/.claude.json`.
fn resolve_claude_config_dir(value: Option<std::ffi::OsString>) -> Option<PathBuf> {
    value.map(PathBuf::from).filter(|path| path.is_absolute())
}

pub(crate) fn claude_config_dir() -> Result<Option<PathBuf>, CoreError> {
    Ok(resolve_claude_config_dir(std::env::var_os(
        "CLAUDE_CONFIG_DIR",
    )))
}

/// Resolves the Codex home once at the edge: an absolute `CODEX_HOME`
/// wins; missing/empty/relative values fall back to `home/.codex`.
fn resolve_codex_home(value: Option<std::ffi::OsString>, home: &Path) -> PathBuf {
    value
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home.join(".codex"))
}

pub(crate) fn codex_home() -> Result<PathBuf, CoreError> {
    Ok(resolve_codex_home(std::env::var_os("CODEX_HOME"), &home()?))
}

/// The roots that decide whether a config path may be read or saved: the
/// home, the registry, and the Claude/Codex config dirs that discovery lists.
/// Every config command authorizes through `ConfigRoots::authorize`, so a
/// file listed from `CLAUDE_CONFIG_DIR` or `CODEX_HOME` also opens and saves.
pub(crate) struct ConfigRoots {
    pub(crate) home: PathBuf,
    pub(crate) registry: PathBuf,
    pub(crate) claude_config_dir: Option<PathBuf>,
    pub(crate) codex_home: PathBuf,
}

impl ConfigRoots {
    pub(crate) fn current() -> Result<Self, CoreError> {
        Ok(Self {
            home: home()?,
            registry: registry()?,
            claude_config_dir: claude_config_dir()?,
            codex_home: codex_home()?,
        })
    }

    pub(crate) fn authorize(&self, path: &Path) -> Result<ConfigFileEntry, CoreError> {
        authorized_in_with_config_dirs(
            &self.home,
            &self.registry,
            path,
            self.claude_config_dir.as_deref(),
            Some(&self.codex_home),
        )
    }
}

/// Authorizes `path` with the current roots. The caller holds `registry_lock`.
pub(crate) fn authorized_entry(path: &Path) -> Result<ConfigFileEntry, CoreError> {
    ConfigRoots::current()?.authorize(path)
}

pub(crate) fn authorized(path: &str) -> Result<ConfigFileEntry, CoreError> {
    let _guard = registry_lock()?;
    authorized_entry(Path::new(path))
}

fn account_private_path(path: &Path) -> Result<bool, CoreError> {
    #[cfg(unix)]
    {
        let stores = private_stores(&data_dir()?, claude_switcher::private_store()?);
        Ok(matches_private_store(path, &stores))
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        Ok(false)
    }
}

/// Account stores under the app data dir, plus the Claude switcher store.
#[cfg(unix)]
fn private_stores(data: &Path, claude_switcher_store: PathBuf) -> Vec<PathBuf> {
    vec![
        claude_switcher_store,
        data.join("claude-accounts"),
        data.join("claude-desktop-quotas"),
        data.join(crate::codex_accounts::PRIVATE_STORE_NAME),
        data.join("meta-accounts"),
        data.join("platon-accounts"),
        data.join("openrouter-accounts"),
    ]
}

#[cfg(unix)]
fn matches_private_store(path: &Path, stores: &[PathBuf]) -> bool {
    stores
        .iter()
        .any(|store| agents_manager_claude_accounts::is_private_path(store, path))
}

pub(crate) fn reject_account_path(path: &Path) -> Result<(), CoreError> {
    if account_private_path(path)? {
        return Err(CoreError::PathNotAllowed {
            path: "private account storage".into(),
        });
    }
    Ok(())
}

/// The two edge-resolved config directories, each bound to its own agent.
pub(crate) fn config_dirs<'a>(claude: Option<&'a Path>, codex: Option<&'a Path>) -> ConfigDirs<'a> {
    ConfigDirs::default()
        .with(AgentKind::ClaudeCode, claude)
        .with(AgentKind::Codex, codex)
}

pub(crate) fn public_configs(
    entries: Vec<ConfigFileEntry>,
) -> Result<Vec<ConfigFileEntry>, CoreError> {
    let mut public = Vec::with_capacity(entries.len());
    for entry in entries {
        if !account_private_path(Path::new(&entry.path))? {
            public.push(entry);
        }
    }
    Ok(public)
}

#[cfg(test)]
pub(crate) fn authorized_in(
    home: &Path,
    registry: &Path,
    path: &Path,
) -> Result<ConfigFileEntry, CoreError> {
    authorized_in_with_claude_config_dir(home, registry, path, None)
}

#[cfg(test)]
pub(crate) fn authorized_in_with_claude_config_dir(
    home: &Path,
    registry: &Path,
    path: &Path,
    claude_config_dir: Option<&Path>,
) -> Result<ConfigFileEntry, CoreError> {
    authorized_in_with_config_dirs(home, registry, path, claude_config_dir, None)
}

pub(crate) fn authorized_in_with_config_dirs(
    home: &Path,
    registry: &Path,
    path: &Path,
    claude_config_dir: Option<&Path>,
    codex_home: Option<&Path>,
) -> Result<ConfigFileEntry, CoreError> {
    reject_account_path(path)?;
    let dirs = config_dirs(claude_config_dir, codex_home);
    if let Some(entry) = agents_manager_adapters::allowed_config_with_config_dirs(home, path, &dirs)
    {
        return Ok(entry);
    }
    let roots = agents_manager_core::projects::list_projects(registry, home)?
        .into_iter()
        .filter(|project| project.available)
        .map(|project| PathBuf::from(project.root_path))
        .collect::<Vec<_>>();
    if let Some(entry) = agents_manager_adapters::allowed_project_config(&roots, path) {
        return Ok(entry);
    }
    let state_dir = library_state_dir()?;
    let source_cfg = agents_manager_core::library::load_source_config(
        &state_dir,
        &default_library_source_dir()?,
    )?;
    let is_managed = match source_cfg {
        LibrarySourceConfig {
            kind: LibrarySourceKind::Local,
            local_path: Some(source_path),
            ..
        } => agents_manager_core::library::is_managed_target_with_state(
            Path::new(&source_path),
            &state_dir,
            path,
        )?,
        _ => false,
    };
    if is_managed {
        for root in std::iter::once(home.to_path_buf()).chain(roots) {
            if root != home && !root.canonicalize().is_ok_and(|canonical| canonical == root) {
                continue;
            }
            for adapter in agents_manager_adapters::all_adapters() {
                let entries = if root == home {
                    adapter.list_global_configs(dirs.roots(adapter.kind(), &root))
                } else {
                    adapter.list_project_configs(&root)
                };
                if let Some(entry) = entries.into_iter().find(|entry| {
                    Path::new(&entry.path) == path
                        && agents_manager_adapters::safe_sync_target(
                            &root,
                            path,
                            entry.category == ConfigCategory::Skills,
                        )
                }) {
                    return Ok(entry);
                }
            }
        }
    }
    Err(CoreError::PathNotAllowed {
        path: path.to_string_lossy().into_owned(),
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn codex_account_storage_is_private_through_symlink_aliases() {
        let temp = tempfile::tempdir().unwrap();
        let store = temp.path().join(crate::codex_accounts::PRIVATE_STORE_NAME);
        let profile = store.join("profile");
        std::fs::create_dir_all(&profile).unwrap();
        let alias = temp.path().join("alias");
        std::os::unix::fs::symlink(&profile, &alias).unwrap();
        let stores = [store];

        assert!(matches_private_store(&profile.join("auth.json"), &stores));
        assert!(matches_private_store(&alias.join("auth.json"), &stores));
        assert!(!matches_private_store(
            &temp.path().join("config.toml"),
            &stores
        ));
    }

    #[cfg(unix)]
    #[test]
    fn every_account_store_is_private() {
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path().join("data");
        let stores = private_stores(&data, temp.path().join("switcher"));
        for store in ["openrouter-accounts", "codex-accounts", "platon-accounts"] {
            let file = data.join(store).join("account.json");
            assert!(
                matches_private_store(&file, &stores),
                "{store} must be private"
            );
        }
    }

    #[test]
    fn claude_config_dir_resolves_absolute_and_ignores_unset_or_relative() {
        assert_eq!(
            resolve_claude_config_dir(Some(std::ffi::OsString::from("/opt/claude-config"))),
            Some(PathBuf::from("/opt/claude-config"))
        );
        // Unset, relative or empty means "default": no explicit dir, so the
        // adapters keep `home/.claude` and `home/.claude.json`.
        for value in [None, Some("relative/dir"), Some("")].map(|v| v.map(std::ffi::OsString::from))
        {
            assert_eq!(resolve_claude_config_dir(value), None);
        }
    }

    #[test]
    fn custom_claude_config_dir_is_authorized_without_opening_siblings() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("home");
        let custom = temp.path().join("custom-claude");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&custom).unwrap();
        let registry = temp.path().join("data/projects.json");
        let file = custom.join("settings.json");
        std::fs::write(&file, "{}").unwrap();
        let secret = custom.join("secret.json");
        std::fs::write(&secret, "{}").unwrap();

        assert!(
            authorized_in_with_claude_config_dir(&home, &registry, &file, Some(custom.as_path()))
                .is_ok()
        );
        assert!(
            authorized_in(&home, &registry, &file).is_err(),
            "custom file must stay unauthorized without the dir override"
        );
        assert!(
            authorized_in_with_claude_config_dir(&home, &registry, &secret, Some(custom.as_path()))
                .is_err()
        );
    }

    #[test]
    fn codex_home_resolves_absolute_and_falls_back_when_relative() {
        let home = Path::new("/home/user");
        assert_eq!(
            resolve_codex_home(Some(std::ffi::OsString::from("/opt/codex-home")), home),
            PathBuf::from("/opt/codex-home")
        );
        for value in [None, Some("relative/dir"), Some("")].map(|v| v.map(std::ffi::OsString::from))
        {
            assert_eq!(resolve_codex_home(value, home), home.join(".codex"));
        }
    }

    #[test]
    fn custom_codex_home_is_authorized_without_opening_siblings() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("home");
        let custom = temp.path().join("custom-codex");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&custom).unwrap();
        let registry = temp.path().join("data/projects.json");
        let file = custom.join("config.toml");
        std::fs::write(&file, "").unwrap();
        let secret = custom.join("secret.toml");
        std::fs::write(&secret, "").unwrap();

        assert!(
            authorized_in_with_config_dirs(&home, &registry, &file, None, Some(custom.as_path()))
                .is_ok()
        );
        assert!(
            authorized_in(&home, &registry, &file).is_err(),
            "custom file must stay unauthorized without the dir override"
        );
        assert!(
            authorized_in_with_config_dirs(&home, &registry, &secret, None, Some(custom.as_path()))
                .is_err()
        );
    }

    #[test]
    fn project_removal_revokes_authorization_immediately() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("home");
        let project = temp.path().join("project");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&project).unwrap();
        let registry = temp.path().join("data/projects.json");
        let file = std::fs::canonicalize(&project).unwrap().join(".mcp.json");
        std::fs::write(&file, "{}").unwrap();
        let item = agents_manager_core::projects::register_project(&registry, &project).unwrap();
        assert!(authorized_in(&home, &registry, &file).is_ok());
        agents_manager_core::projects::remove_project(&registry, &item.id).unwrap();
        assert!(matches!(
            authorized_in(&home, &registry, &file),
            Err(CoreError::PathNotAllowed { .. })
        ));
    }
}
