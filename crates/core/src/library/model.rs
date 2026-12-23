//! Records of the library and the names, ids and digests built from them.
use super::*;

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ItemMeta {
    pub(super) id: String,
    pub(super) category: ConfigCategory,
    #[serde(default)]
    pub(super) agent: Option<AgentKind>,
    pub(super) name: String,
    pub(super) source_path: String,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Link {
    pub(super) item_id: String,
    pub(super) target_path: String,
    pub(super) agent: AgentKind,
    pub(super) scope: ConfigScope,
    pub(super) project_id: Option<String>,
    /// Library source the item belongs to: `LOCAL_SOURCE_ID` or an SSH env id.
    /// Independent of `ssh_env_id`, which is where the target lives.
    #[serde(default)]
    pub(super) source_id: String,
    #[serde(default)]
    pub(super) ssh_env_id: Option<String>,
    pub(super) strategy: SyncStrategy,
    #[serde(default)]
    pub(super) source_path: String,
    #[serde(default)]
    pub(super) skill: bool,
    pub(super) last_synced_sha256: String,
    /// Hash of the item source that was applied.
    #[serde(default)]
    pub(super) source_sha256: Option<String>,
    /// Rules only: digest of the block this link wrote. Absent in state from
    /// before blocks, when the sync replaced the whole file.
    #[serde(default)]
    pub(super) block_sha256: Option<String>,
    pub(super) synced_at: String,
}
/// Source id of the local library.
pub const LOCAL_SOURCE_ID: &str = "local";

impl Link {
    /// State written before `source_id` existed does not name the source, so
    /// such a link stays visible where it was: in the local library and, for
    /// an SSH target, in the library on that same host.
    pub(super) fn belongs_to(&self, source_id: &str) -> bool {
        self.source_id == source_id
            || (self.source_id.is_empty()
                && (source_id == LOCAL_SOURCE_ID || self.ssh_env_id.as_deref() == Some(source_id)))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalLibraryItem {
    /// Content the target statuses are computed against; `None` when it was
    /// not read whole.
    pub source: Option<super::SourceSnapshot>,
    pub id: String,
    pub category: ConfigCategory,
    pub agent: Option<AgentKind>,
    pub name: String,
    pub source_path: String,
    pub has_literal_secrets: bool,
}
pub(super) fn io(message: impl Into<String>) -> CoreError {
    CoreError::IoError {
        message: message.into(),
    }
}
pub(super) fn not_found(id: &str) -> CoreError {
    CoreError::NotFound { target: id.into() }
}
pub(super) fn category_name(c: ConfigCategory) -> &'static str {
    match c {
        ConfigCategory::Mcps => "mcps",
        ConfigCategory::Skills => "skills",
        ConfigCategory::Rules => "rules",
        ConfigCategory::Settings => "settings",
    }
}
pub(super) fn agent_from_slug(s: &str) -> Option<AgentKind> {
    match s {
        "claude-code" => Some(AgentKind::ClaudeCode),
        "codex" => Some(AgentKind::Codex),
        "antigravity" => Some(AgentKind::Antigravity),
        _ => None,
    }
}
pub(super) fn item_id_for(c: ConfigCategory, agent: Option<AgentKind>, s: &str) -> String {
    match (c, agent) {
        (ConfigCategory::Settings, Some(a)) => format!("settings--{}--{s}", agent_key(a)),
        _ => format!("{}--{s}", category_name(c)),
    }
}
pub(super) fn is_toml_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("toml"))
}
pub(super) fn is_ext(path: &Path, ext: &str) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
}
pub(super) fn slug(name: &str) -> Result<String, CoreError> {
    let s = name
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect::<String>();
    let s = s.trim_matches('-').to_string();
    if s.is_empty() {
        return Err(io("name must contain a letter or digit"));
    }
    Ok(s)
}
pub(super) fn slug_from_item_id(id: &str, category: ConfigCategory) -> Option<String> {
    let rest = id.strip_prefix(&format!("{}--", category_name(category)))?;
    let slug_part = if category == ConfigCategory::Settings {
        rest.split_once("--").map(|(_, slug)| slug).unwrap_or(rest)
    } else {
        rest
    };
    slug(slug_part).ok()
}
pub(super) fn hash(s: &[u8]) -> String {
    format!("{:x}", Sha256::digest(s))
}
pub fn content_sha256(bytes: &[u8]) -> String {
    hash(bytes)
}
pub(super) fn is_symlink(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}
pub(super) fn infer_category_from_id(item_id: &str) -> ConfigCategory {
    if item_id.starts_with("mcps--") {
        ConfigCategory::Mcps
    } else if item_id.starts_with("skills--") {
        ConfigCategory::Skills
    } else if item_id.starts_with("settings--") {
        ConfigCategory::Settings
    } else {
        ConfigCategory::Rules
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportSourceEntry {
    pub agent: AgentKind,
    pub category: ConfigCategory,
    pub format: ConfigFormat,
    pub source_kind: ImportSourceKind,
    pub source_label: String,
    pub project_id: Option<String>,
    pub ssh_env_id: Option<String>,
    pub source_path: String,
    pub label: String,
    pub content: String,
    pub has_aux_secrets: bool,
    pub source_fingerprint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportSkillFile {
    pub relative_path: String,
    pub bytes: Vec<u8>,
}

pub(super) fn agent_key(agent: AgentKind) -> &'static str {
    match agent {
        AgentKind::ClaudeCode => "claude-code",
        AgentKind::Codex => "codex",
        AgentKind::Antigravity => "antigravity",
    }
}
