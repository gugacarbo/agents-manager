//! Global config files of every adapter, honouring `CLAUDE_CONFIG_DIR` and
//! `CODEX_HOME` the same way the rest of the app resolves them.
use crate::commands::{claude_config_dir, codex_home};
use agents_manager_core::{domain::ConfigFileEntry, error::CoreError};
use std::path::Path;

pub(super) fn global_config_entries(home_dir: &Path) -> Result<Vec<ConfigFileEntry>, CoreError> {
    let claude_dir = claude_config_dir()?;
    Ok(config_entries_in(
        home_dir,
        claude_dir.as_deref(),
        &codex_home()?,
    ))
}

fn config_entries_in(
    home_dir: &Path,
    claude_dir: Option<&Path>,
    codex: &Path,
) -> Vec<ConfigFileEntry> {
    agents_manager_adapters::all_adapters()
        .iter()
        .flat_map(|adapter| {
            agents_manager_adapters::list_agent_configs_with_config_dirs(
                adapter.kind(),
                home_dir,
                claude_dir,
                Some(codex),
            )
        })
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::config_entries_in;

    #[test]
    fn global_discovery_reads_custom_claude_and_codex_homes() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("home");
        let claude = temp.path().join("custom-claude");
        let codex = temp.path().join("custom-codex");
        for dir in [&home, &claude, &codex] {
            std::fs::create_dir_all(dir).unwrap();
        }
        std::fs::write(claude.join("CLAUDE.md"), "rule").unwrap();
        std::fs::write(codex.join("AGENTS.md"), "rule").unwrap();

        let entries = config_entries_in(&home, Some(&claude), &codex);
        let found = |path: std::path::PathBuf| {
            let path = path.to_string_lossy().into_owned();
            entries
                .iter()
                .any(|entry| entry.exists && entry.path == path)
        };
        assert!(found(claude.join("CLAUDE.md")));
        assert!(found(codex.join("AGENTS.md")));
    }
}
