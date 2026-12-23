//! The one table of native configuration paths. Local discovery, sync targets and the remote
//! script (which receives the global rows from [`global_manifest_json`]) all read it.
//!
//! Row order is listing order: keep a `FallbackFile` right after the file it stands in for.

use agents_manager_core::domain::{
    AgentKind, ConfigCategory as C, ConfigFormat as F, ConfigScope as S,
};
use agents_manager_core::domain::{ConfigCategory, ConfigFormat, ConfigScope};
use serde_json::json;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    File,
    /// Second location of the preceding file, used by sync when only it is valid. Another tool may
    /// own it, so alone it does not prove the agent is installed.
    FallbackFile,
    /// Directory of `*.md` rules.
    RuleDir,
    /// Directory of `<slug>/SKILL.md` skills.
    SkillDir,
}

impl RowKind {
    fn wire_name(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::FallbackFile => "fallback-file",
            Self::RuleDir => "rule-dir",
            Self::SkillDir => "skill-dir",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ConfigRow {
    pub agent: AgentKind,
    pub scope: ConfigScope,
    pub category: ConfigCategory,
    pub format: ConfigFormat,
    pub kind: RowKind,
    /// Relative to the home directory (global) or the project root.
    pub path: &'static str,
    /// The destination library sync writes for this agent, scope and category.
    pub sync: bool,
    /// Reported by remote discovery.
    pub remote_listed: bool,
    /// Read by several tools, so what is there does not prove the agent is installed.
    pub shared: bool,
}

impl ConfigRow {
    /// Whether sync may write this location.
    pub fn is_sync_candidate(&self) -> bool {
        self.sync || self.kind == RowKind::FallbackFile
    }

    const fn synced(mut self) -> Self {
        self.sync = true;
        self
    }

    const fn not_listed_remotely(mut self) -> Self {
        self.remote_listed = false;
        self
    }

    const fn shared(mut self) -> Self {
        self.shared = true;
        self
    }

    const fn fallback(mut self) -> Self {
        self.kind = RowKind::FallbackFile;
        self
    }
}

const fn file(
    agent: AgentKind,
    scope: ConfigScope,
    category: ConfigCategory,
    format: ConfigFormat,
    path: &'static str,
) -> ConfigRow {
    ConfigRow {
        agent,
        scope,
        category,
        format,
        kind: RowKind::File,
        path,
        sync: false,
        remote_listed: true,
        shared: false,
    }
}

const fn rules(agent: AgentKind, scope: ConfigScope, path: &'static str) -> ConfigRow {
    let mut row = file(agent, scope, C::Rules, F::Markdown, path);
    row.kind = RowKind::RuleDir;
    row
}

const fn skills(agent: AgentKind, scope: ConfigScope, path: &'static str) -> ConfigRow {
    let mut row = file(agent, scope, C::Skills, F::Markdown, path);
    row.kind = RowKind::SkillDir;
    row
}

const CLAUDE: AgentKind = AgentKind::ClaudeCode;
const CODEX: AgentKind = AgentKind::Codex;
const AGY: AgentKind = AgentKind::Antigravity;

#[rustfmt::skip]
pub const MANIFEST: &[ConfigRow] = &[
    file(CLAUDE, S::Global, C::Settings, F::Json, ".claude/settings.json").synced(),
    file(CLAUDE, S::Global, C::Mcps, F::Json, ".claude.json").synced(),
    file(CLAUDE, S::Global, C::Mcps, F::Json, ".claude/.claude.json"),
    file(CLAUDE, S::Global, C::Rules, F::Markdown, ".claude/CLAUDE.md").synced(),
    rules(CLAUDE, S::Global, ".claude/rules"),
    skills(CLAUDE, S::Global, ".claude/skills").synced(),
    file(CLAUDE, S::Project, C::Mcps, F::Json, ".mcp.json").synced(),
    file(CLAUDE, S::Project, C::Settings, F::Json, ".claude/settings.json").synced(),
    file(CLAUDE, S::Project, C::Settings, F::Json, ".claude/settings.local.json"),
    file(CLAUDE, S::Project, C::Rules, F::Markdown, "CLAUDE.md").synced(),
    file(CLAUDE, S::Project, C::Rules, F::Markdown, "CLAUDE.local.md"),
    rules(CLAUDE, S::Project, ".claude/rules"),
    skills(CLAUDE, S::Project, ".claude/skills").synced(),

    file(CODEX, S::Global, C::Settings, F::Toml, ".codex/config.toml").synced(),
    file(CODEX, S::Global, C::Mcps, F::Toml, ".codex/config.toml").synced().not_listed_remotely(),
    file(CODEX, S::Global, C::Rules, F::Markdown, ".codex/AGENTS.md").synced(),
    skills(CODEX, S::Global, ".codex/skills").synced(),
    skills(CODEX, S::Global, ".agents/skills").shared(),
    file(CODEX, S::Project, C::Settings, F::Toml, ".codex/config.toml").synced(),
    file(CODEX, S::Project, C::Mcps, F::Toml, ".codex/config.toml").synced(),
    file(CODEX, S::Project, C::Rules, F::Markdown, "AGENTS.md").synced(),
    file(CODEX, S::Project, C::Rules, F::Markdown, "AGENTS.override.md"),
    skills(CODEX, S::Project, ".agents/skills").synced(),
    skills(CODEX, S::Project, ".codex/skills"),

    file(AGY, S::Global, C::Settings, F::Json, ".gemini/config/config.json").synced(),
    file(AGY, S::Global, C::Settings, F::Json, ".gemini/settings.json").fallback(),
    file(AGY, S::Global, C::Mcps, F::Json, ".gemini/config/mcp_config.json").synced(),
    file(AGY, S::Global, C::Rules, F::Markdown, ".gemini/GEMINI.md").synced(),
    rules(AGY, S::Global, ".gemini/config/rules"),
    skills(AGY, S::Global, ".gemini/config/skills").synced(),
    skills(AGY, S::Global, ".agents/skills").shared(),
    skills(AGY, S::Global, ".gemini/skills"),
    // Antigravity has no project settings file.
    file(AGY, S::Project, C::Mcps, F::Json, ".agents/mcp_config.json").synced(),
    file(AGY, S::Project, C::Rules, F::Markdown, "AGENTS.md"),
    file(AGY, S::Project, C::Rules, F::Markdown, "GEMINI.md").synced(),
    rules(AGY, S::Project, ".agents/rules"),
    skills(AGY, S::Project, ".agents/skills").synced(),
];

/// Rows of one agent in one scope, in listing order.
pub fn rows(agent: AgentKind, scope: ConfigScope) -> impl Iterator<Item = &'static ConfigRow> {
    MANIFEST
        .iter()
        .filter(move |row| row.agent == agent && row.scope == scope)
}

/// The agents and global rows the remote script works from.
pub fn global_manifest_json() -> String {
    let agents: Vec<AgentKind> = crate::all_adapters()
        .iter()
        .map(|adapter| adapter.kind())
        .collect();
    let rows: Vec<_> = MANIFEST
        .iter()
        .filter(|row| row.scope == S::Global)
        .map(|row| {
            json!({
                "agent": row.agent,
                "category": row.category,
                "format": row.format,
                "path": row.path,
                "kind": row.kind.wire_name(),
                "sync": row.sync,
                "remote_listed": row.remote_listed,
            })
        })
        .collect();
    json!({ "agents": agents, "rows": rows }).to_string()
}
