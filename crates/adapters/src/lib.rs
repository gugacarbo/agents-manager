pub mod antigravity;
mod authorize;
pub mod claude_code;
pub mod codex;
mod detect;
mod discovery;
mod entries;
pub mod manifest;
mod probe;
mod roots;

use std::path::Path;

use agents_manager_core::domain::{
    AgentKind, AgentSummary, ConfigCategory, ConfigFileEntry, ConfigScope,
};

pub use authorize::{
    allowed_config, allowed_config_with_config_dirs, allowed_project_config, safe_sync_target,
};
pub(crate) use entries::is_valid_slug;
pub use roots::{AgentRoots, ConfigDirs};

/// Adapter interface for detecting and inspecting a specific coding agent's configuration.
/// The paths come from [`manifest`]; an adapter only declares its identity and its directories, and
/// the provided methods work from the table.
pub trait AgentAdapter: Send + Sync {
    /// Returns the enum identifier for this agent.
    fn kind(&self) -> AgentKind;

    /// Returns the human-readable display name for this agent.
    fn name(&self) -> &'static str;

    /// Directories under home that belong to this agent alone. Detection reports the one holding
    /// the evidence.
    fn config_dirs(&self) -> &'static [&'static str];

    /// Directory under home that a custom config directory replaces, if the agent has one.
    fn config_prefix(&self) -> Option<&'static str> {
        None
    }

    /// Detects the agent's configuration under `roots`.
    fn detect(&self, roots: AgentRoots<'_>) -> AgentSummary {
        detect::detect(self, roots)
    }

    /// Discovers native global configuration files.
    fn list_global_configs(&self, roots: AgentRoots<'_>) -> Vec<ConfigFileEntry> {
        discovery::list_global(self, roots)
    }

    /// Discovers native configuration within a project.
    fn list_project_configs(&self, root: &Path) -> Vec<ConfigFileEntry> {
        discovery::list_project(self, root)
    }

    /// Resolves a canonical sync destination; `roots.home` is the project root in project scope.
    fn resolve_sync_target(
        &self,
        scope: ConfigScope,
        roots: AgentRoots<'_>,
        category: ConfigCategory,
        slug: &str,
    ) -> Option<ConfigFileEntry> {
        discovery::sync_target(self, scope, roots, category, slug)
    }
}

/// Returns instances of all supported agent adapters.
pub fn all_adapters() -> Vec<Box<dyn AgentAdapter>> {
    vec![
        Box::new(claude_code::ClaudeCodeAdapter),
        Box::new(codex::CodexAdapter),
        Box::new(antigravity::AntigravityAdapter),
    ]
}

fn adapter_for(agent: AgentKind) -> Option<Box<dyn AgentAdapter>> {
    all_adapters()
        .into_iter()
        .find(|adapter| adapter.kind() == agent)
}

/// Runs detection for every registered adapter against the provided `home` directory.
pub fn detect_all(home: &Path) -> Vec<AgentSummary> {
    detect_all_with_config_dirs(home, &ConfigDirs::default())
}

/// Runs detection honoring the custom config directories.
pub fn detect_all_with_config_dirs(home: &Path, dirs: &ConfigDirs<'_>) -> Vec<AgentSummary> {
    all_adapters()
        .iter()
        .map(|adapter| adapter.detect(dirs.roots(adapter.kind(), home)))
        .collect()
}

/// Discover the native global configuration files for one agent.
pub fn list_agent_configs(agent: AgentKind, home: &Path) -> Vec<ConfigFileEntry> {
    list_agent_configs_with_config_dirs(agent, home, &ConfigDirs::default())
}

/// Global discovery honoring the custom config directories.
pub fn list_agent_configs_with_config_dirs(
    agent: AgentKind,
    home: &Path,
    dirs: &ConfigDirs<'_>,
) -> Vec<ConfigFileEntry> {
    adapter_for(agent).map_or_else(Vec::new, |adapter| {
        adapter.list_global_configs(dirs.roots(agent, home))
    })
}

/// Discover native configuration files for an agent in a project.
pub fn list_project_configs(agent: AgentKind, root: &Path) -> Vec<ConfigFileEntry> {
    adapter_for(agent).map_or_else(Vec::new, |adapter| adapter.list_project_configs(root))
}

/// Resolve a canonical sync destination without accepting caller-provided paths.
pub fn resolve_sync_target(
    agent: AgentKind,
    scope: ConfigScope,
    root: &Path,
    category: ConfigCategory,
    slug: &str,
) -> Option<ConfigFileEntry> {
    let dirs = ConfigDirs::default();
    resolve_sync_target_with_config_dirs(agent, scope, root, category, slug, &dirs)
}

/// Like [`resolve_sync_target`], with global destinations following the custom config
/// directories. SSH targets use the plain resolver and resolve remotely.
pub fn resolve_sync_target_with_config_dirs(
    agent: AgentKind,
    scope: ConfigScope,
    root: &Path,
    category: ConfigCategory,
    slug: &str,
    dirs: &ConfigDirs<'_>,
) -> Option<ConfigFileEntry> {
    if !is_valid_slug(slug) {
        return None;
    }
    adapter_for(agent)?.resolve_sync_target(scope, dirs.roots(agent, root), category, slug)
}

#[cfg(test)]
mod tests;
