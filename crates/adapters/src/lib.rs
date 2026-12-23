pub mod antigravity;
mod authorize;
pub mod claude_code;
pub mod codex;
mod entries;
mod probe;

use std::path::Path;

use agents_manager_core::domain::{
    AgentKind, AgentSummary, ConfigCategory, ConfigFileEntry, ConfigScope,
};

pub use authorize::{
    allowed_config, allowed_config_with_claude_config_dir, allowed_config_with_codex_home,
    allowed_config_with_config_dirs, allowed_project_config, safe_sync_target,
};
pub(crate) use entries::{
    add, add_children, build_config_entry, build_skill_sync_entry, entry_from_path, is_valid_slug,
};
pub(crate) use probe::{
    detect_from_usable_global_entries, is_symlinked_root, non_utf8_usable_child_reason,
    reject_symlinked_root_entries, unavailable_reason, usable_file,
};

/// Adapter interface for detecting and inspecting a specific coding agent's configuration.
pub trait AgentAdapter: Send + Sync {
    /// Returns the enum identifier for this agent.
    fn kind(&self) -> AgentKind;

    /// Returns the human-readable display name for this agent.
    fn name(&self) -> &'static str;

    /// Detects the agent's configuration under the given `home` directory.
    fn detect(&self, home: &Path) -> AgentSummary;

    /// Detects with an optional Claude config dir override (resolved at the
    /// edge, e.g. from `CLAUDE_CONFIG_DIR`); defaults to `detect`.
    fn detect_with_claude_config_dir(
        &self,
        home: &Path,
        _claude_config_dir: Option<&Path>,
    ) -> AgentSummary {
        self.detect(home)
    }

    /// Discovers native global configuration files under the given home directory.
    fn list_global_configs(&self, home: &Path) -> Vec<ConfigFileEntry>;

    /// Global discovery with an optional Claude config dir override;
    /// defaults to `list_global_configs`.
    fn list_global_configs_with_claude_config_dir(
        &self,
        home: &Path,
        _claude_config_dir: Option<&Path>,
    ) -> Vec<ConfigFileEntry> {
        self.list_global_configs(home)
    }

    /// Detects with an optional Codex home override (resolved at the edge,
    /// e.g. from `CODEX_HOME`); defaults to `detect`. Only the Codex
    /// adapter overrides this.
    fn detect_with_codex_home(&self, home: &Path, _codex_home: Option<&Path>) -> AgentSummary {
        self.detect(home)
    }

    /// Global discovery with an optional Codex home override; defaults to
    /// `list_global_configs`. Only the Codex adapter overrides this.
    fn list_global_configs_with_codex_home(
        &self,
        home: &Path,
        _codex_home: Option<&Path>,
    ) -> Vec<ConfigFileEntry> {
        self.list_global_configs(home)
    }

    /// Discovers native configuration within a project.
    fn list_project_configs(&self, root: &Path) -> Vec<ConfigFileEntry>;

    /// Resolves a canonical sync destination for the given scope, root, category, and slug.
    fn resolve_sync_target(
        &self,
        scope: ConfigScope,
        root: &Path,
        category: ConfigCategory,
        slug: &str,
    ) -> Option<ConfigFileEntry>;

    /// Sync destination honoring an optional Claude config dir override for
    /// the global scope; defaults to `resolve_sync_target`. Only the Claude
    /// Code adapter overrides this.
    fn resolve_sync_target_with_claude_config_dir(
        &self,
        scope: ConfigScope,
        root: &Path,
        category: ConfigCategory,
        slug: &str,
        _claude_config_dir: Option<&Path>,
    ) -> Option<ConfigFileEntry> {
        self.resolve_sync_target(scope, root, category, slug)
    }

    /// Sync destination honoring an optional `CODEX_HOME` override for the
    /// global scope; defaults to `resolve_sync_target`. Only the Codex
    /// adapter overrides this.
    fn resolve_sync_target_with_codex_home(
        &self,
        scope: ConfigScope,
        root: &Path,
        category: ConfigCategory,
        slug: &str,
        _codex_home: Option<&Path>,
    ) -> Option<ConfigFileEntry> {
        self.resolve_sync_target(scope, root, category, slug)
    }

    /// Sync destination dispatching each override to its own adapter (Claude
    /// dir for Claude Code, Codex home for Codex); defaults to the plain
    /// `resolve_sync_target` for every other adapter.
    fn resolve_sync_target_with_config_dirs(
        &self,
        scope: ConfigScope,
        root: &Path,
        category: ConfigCategory,
        slug: &str,
        claude_config_dir: Option<&Path>,
        codex_home: Option<&Path>,
    ) -> Option<ConfigFileEntry> {
        match self.kind() {
            AgentKind::Codex => {
                self.resolve_sync_target_with_codex_home(scope, root, category, slug, codex_home)
            }
            AgentKind::ClaudeCode => self.resolve_sync_target_with_claude_config_dir(
                scope,
                root,
                category,
                slug,
                claude_config_dir,
            ),
            _ => self.resolve_sync_target(scope, root, category, slug),
        }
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

/// Runs detection for every registered adapter against the provided `home` directory.
pub fn detect_all(home: &Path) -> Vec<AgentSummary> {
    detect_all_with_claude_config_dir(home, None)
}

/// Runs detection honoring an optional Claude config dir override.
pub fn detect_all_with_claude_config_dir(
    home: &Path,
    claude_config_dir: Option<&Path>,
) -> Vec<AgentSummary> {
    detect_all_with_config_dirs(home, claude_config_dir, None)
}

/// Runs detection honoring an optional `CODEX_HOME` override.
pub fn detect_all_with_codex_home(home: &Path, codex_home: Option<&Path>) -> Vec<AgentSummary> {
    detect_all_with_config_dirs(home, None, codex_home)
}

/// Runs detection honoring both optional config-dir overrides: the Claude
/// dir applies to Claude Code, the Codex home only to Codex.
pub fn detect_all_with_config_dirs(
    home: &Path,
    claude_config_dir: Option<&Path>,
    codex_home: Option<&Path>,
) -> Vec<AgentSummary> {
    all_adapters()
        .into_iter()
        .map(|adapter| match adapter.kind() {
            AgentKind::Codex => adapter.detect_with_codex_home(home, codex_home),
            _ => adapter.detect_with_claude_config_dir(home, claude_config_dir),
        })
        .collect()
}

/// Discover the native global configuration files for one agent.
pub fn list_agent_configs(kind: AgentKind, home: &Path) -> Vec<ConfigFileEntry> {
    all_adapters()
        .into_iter()
        .find(|adapter| adapter.kind() == kind)
        .map_or_else(Vec::new, |adapter| adapter.list_global_configs(home))
}

/// Global discovery honoring an optional Claude config dir override.
pub fn list_agent_configs_with_claude_config_dir(
    kind: AgentKind,
    home: &Path,
    claude_config_dir: Option<&Path>,
) -> Vec<ConfigFileEntry> {
    list_agent_configs_with_config_dirs(kind, home, claude_config_dir, None)
}

/// Global discovery honoring an optional `CODEX_HOME` override.
pub fn list_agent_configs_with_codex_home(
    kind: AgentKind,
    home: &Path,
    codex_home: Option<&Path>,
) -> Vec<ConfigFileEntry> {
    list_agent_configs_with_config_dirs(kind, home, None, codex_home)
}

/// Global discovery honoring both optional config-dir overrides: the Claude
/// dir applies to Claude Code, the Codex home only to Codex.
pub fn list_agent_configs_with_config_dirs(
    kind: AgentKind,
    home: &Path,
    claude_config_dir: Option<&Path>,
    codex_home: Option<&Path>,
) -> Vec<ConfigFileEntry> {
    all_adapters()
        .into_iter()
        .find(|adapter| adapter.kind() == kind)
        .map_or_else(Vec::new, |adapter| match kind {
            AgentKind::Codex => adapter.list_global_configs_with_codex_home(home, codex_home),
            _ => adapter.list_global_configs_with_claude_config_dir(home, claude_config_dir),
        })
}

/// Discover native configuration files for an agent in a project.
pub fn list_project_configs(kind: AgentKind, root: &Path) -> Vec<ConfigFileEntry> {
    all_adapters()
        .into_iter()
        .find(|adapter| adapter.kind() == kind)
        .map_or_else(Vec::new, |adapter| adapter.list_project_configs(root))
}

/// Resolve a canonical sync destination without accepting caller-provided paths.
pub fn resolve_sync_target(
    agent: AgentKind,
    scope: ConfigScope,
    root: &Path,
    category: ConfigCategory,
    slug: &str,
) -> Option<ConfigFileEntry> {
    if !is_valid_slug(slug) {
        return None;
    }
    all_adapters()
        .into_iter()
        .find(|a| a.kind() == agent)
        .and_then(|a| a.resolve_sync_target(scope, root, category, slug))
}

/// Global sync destination honoring a resolved custom Claude config dir
/// and/or `CODEX_HOME`, each scoped to its own agent (project scope and
/// the other agents keep the plain `resolve_sync_target` mapping). The
/// Tauri local-sync caller in `commands/library.rs` passes the
/// edge-resolved dirs here; SSH targets keep the plain resolver and
/// resolve remotely regardless.
pub fn resolve_sync_target_with_config_dirs(
    agent: AgentKind,
    scope: ConfigScope,
    root: &Path,
    category: ConfigCategory,
    slug: &str,
    claude_config_dir: Option<&Path>,
    codex_home: Option<&Path>,
) -> Option<ConfigFileEntry> {
    if !is_valid_slug(slug) {
        return None;
    }
    all_adapters()
        .into_iter()
        .find(|a| a.kind() == agent)
        .and_then(|a| {
            a.resolve_sync_target_with_config_dirs(
                scope,
                root,
                category,
                slug,
                claude_config_dir,
                codex_home,
            )
        })
}

/// Global sync destination honoring a resolved `CODEX_HOME` override.
pub fn resolve_sync_target_with_codex_home(
    agent: AgentKind,
    scope: ConfigScope,
    root: &Path,
    category: ConfigCategory,
    slug: &str,
    codex_home: Option<&Path>,
) -> Option<ConfigFileEntry> {
    resolve_sync_target_with_config_dirs(agent, scope, root, category, slug, None, codex_home)
}

/// Global sync destination honoring a resolved `CLAUDE_CONFIG_DIR` override.
pub fn resolve_sync_target_with_claude_config_dir(
    agent: AgentKind,
    scope: ConfigScope,
    root: &Path,
    category: ConfigCategory,
    slug: &str,
    claude_config_dir: Option<&Path>,
) -> Option<ConfigFileEntry> {
    resolve_sync_target_with_config_dirs(
        agent,
        scope,
        root,
        category,
        slug,
        claude_config_dir,
        None,
    )
}

#[cfg(test)]
mod tests;
