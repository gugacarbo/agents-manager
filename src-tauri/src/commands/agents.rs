use super::{claude_config_dir, codex_home, config_dirs, home, public_configs, run_blocking};
use agents_manager_core::domain::{AgentKind, AgentSummary, ConfigFileEntry};
use agents_manager_core::error::CoreError;

/// Lists all supported coding agents and their detection status under the user's home directory.
#[tauri::command]
#[specta::specta]
pub async fn list_agents() -> Result<Vec<AgentSummary>, CoreError> {
    run_blocking(|| {
        Ok(agents_manager_adapters::detect_all_with_config_dirs(
            &home()?,
            &config_dirs(claude_config_dir()?.as_deref(), Some(&codex_home()?)),
        ))
    })
    .await
}

#[tauri::command]
#[specta::specta]
pub async fn list_agent_configs(kind: AgentKind) -> Result<Vec<ConfigFileEntry>, CoreError> {
    run_blocking(move || {
        public_configs(
            agents_manager_adapters::list_agent_configs_with_config_dirs(
                kind,
                &home()?,
                &config_dirs(claude_config_dir()?.as_deref(), Some(&codex_home()?)),
            ),
        )
    })
    .await
}
