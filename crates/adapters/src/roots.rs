//! Where each agent's configuration lives: home plus the optional overrides resolved at the edge
//! (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`).

use std::path::Path;

use agents_manager_core::domain::AgentKind;

/// The directories one adapter reads.
#[derive(Debug, Clone, Copy)]
pub struct AgentRoots<'a> {
    pub home: &'a Path,
    /// Custom config directory of this agent, when set.
    pub config_dir: Option<&'a Path>,
}

impl<'a> From<&'a Path> for AgentRoots<'a> {
    fn from(home: &'a Path) -> Self {
        Self {
            home,
            config_dir: None,
        }
    }
}

/// Custom config directories by agent; each one applies to its own agent only.
#[derive(Debug, Clone, Default)]
pub struct ConfigDirs<'a>(Vec<(AgentKind, &'a Path)>);

impl<'a> ConfigDirs<'a> {
    #[must_use]
    pub fn with(mut self, agent: AgentKind, dir: Option<&'a Path>) -> Self {
        self.0.retain(|(kind, _)| *kind != agent);
        self.0.extend(dir.map(|dir| (agent, dir)));
        self
    }

    pub fn get(&self, agent: AgentKind) -> Option<&'a Path> {
        self.0
            .iter()
            .find(|(kind, _)| *kind == agent)
            .map(|(_, dir)| *dir)
    }

    pub fn roots(&self, agent: AgentKind, home: &'a Path) -> AgentRoots<'a> {
        AgentRoots {
            home,
            config_dir: self.get(agent),
        }
    }

    pub(crate) fn retain(mut self, keep: impl Fn(&Path) -> bool) -> Self {
        self.0.retain(|(_, dir)| keep(dir));
        self
    }
}
