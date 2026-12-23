use agents_manager_core::domain::{AgentKind, ConfigCategory, ConfigScope};
use std::path::{Path, PathBuf};

/// Local sync destination honoring edge-resolved custom config dirs
/// (`CLAUDE_CONFIG_DIR` / `CODEX_HOME`): global Claude/Codex targets land
/// under the custom dir, and that dir becomes the containment root for
/// `safe_sync_target` (otherwise a destination outside `home` would be
/// rejected). Project scope and other agents keep the plain root mapping.
/// Returns the entry plus the effective containment root. SSH targets do
/// NOT use this — they stay on the plain resolver (resolved remotely).
pub(super) fn resolve_local_sync_target(
    agent: AgentKind,
    scope: ConfigScope,
    root: &Path,
    category: ConfigCategory,
    item_id: &str,
    claude_dir: Option<&Path>,
    codex_home: Option<&Path>,
) -> Option<(agents_manager_core::domain::ConfigFileEntry, PathBuf)> {
    let entry = agents_manager_adapters::resolve_sync_target_with_config_dirs(
        agent, scope, root, category, item_id, claude_dir, codex_home,
    )?;
    // The custom config dir is the containment root only when the target
    // actually lands under it (Claude Settings/Rules/Skills/Mcps under a
    // custom CLAUDE_CONFIG_DIR; Codex under a custom CODEX_HOME). Otherwise
    // (default dir, or a target outside it) the containment root is `root`.
    let custom_dir = if scope == ConfigScope::Global {
        match agent {
            AgentKind::ClaudeCode => claude_dir,
            AgentKind::Codex => codex_home,
            _ => None,
        }
    } else {
        None
    };
    let effective_root = custom_dir
        .filter(|dir| Path::new(&entry.path).starts_with(dir))
        .map(Path::to_path_buf)
        .unwrap_or_else(|| root.to_path_buf());
    Some((entry, effective_root))
}
