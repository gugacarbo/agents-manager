//! Data-driven registry of Claude Desktop preference fields (SPEC-0010).
//!
//! Candidates observed in Desktop 6.28899.6 remain
//! [`Eligibility::Unverified`] until a compatibility proof marks them
//! [`Eligibility::Verified`]. MCP entries are discovered dynamically instead
//! of being registered here, and `window-state.json`
//! (geometry/state) is excluded: unknown or private fields never enter the
//! projection because they are simply absent from this registry.
//!
//! Production must always rely on [`candidate_registry`]; [`fixture_registry`]
//! exists exclusively for tests that exercise the engine end to end.
use agents_manager_core::config::detect_secrets;
use serde_json::Value;

/// Claude Desktop global config file (`<profile>/config.json`).
pub const FILE_CONFIG: &str = "config.json";
/// Claude Desktop MCP/user config file.
pub const FILE_CLAUDE_DESKTOP_CONFIG: &str = "claude_desktop_config.json";
/// Chromium-style Preferences file of the Desktop profile.
pub const FILE_PREFERENCES: &str = "Preferences";
/// Window geometry/state file — deliberately NOT supported by the projection.
pub const FILE_WINDOW_STATE: &str = "window-state.json";

/// Whether a field has been proven compatible with the running Desktop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Eligibility {
    /// Proven readable, writable and revertible on the target Desktop version.
    Verified,
    /// Observed candidate that still lacks compatibility evidence. Must stay
    /// out of production operation.
    Unverified,
}

/// Expected shape of a projected value, used as a typed validator.
#[derive(Clone, Debug)]
pub enum ValueKind {
    Text,
    Enum(&'static [&'static str]),
    Integer { min: i64, max: i64 },
    Flag,
    StringList,
}

impl ValueKind {
    /// Validates a JSON value against the expected shape.
    pub fn validate(&self, value: &Value) -> Result<(), String> {
        match self {
            Self::Text => value
                .is_string()
                .then_some(())
                .ok_or_else(|| "expected a string".to_string()),
            Self::Enum(values) => {
                let text = value
                    .as_str()
                    .ok_or_else(|| "expected a string".to_string())?;
                if values.contains(&text) {
                    Ok(())
                } else {
                    Err(format!("value {text:?} is not one of the known options"))
                }
            }
            Self::Integer { min, max } => {
                let number = value
                    .as_i64()
                    .ok_or_else(|| "expected an integer".to_string())?;
                if number >= *min && number <= *max {
                    Ok(())
                } else {
                    Err(format!("integer out of range [{min}, {max}]"))
                }
            }
            Self::Flag => value
                .is_boolean()
                .then_some(())
                .ok_or_else(|| "expected a boolean".to_string()),
            Self::StringList => value
                .as_array()
                .filter(|list| list.iter().all(Value::is_string))
                .map(|_| ())
                .ok_or_else(|| "expected a list of strings".to_string()),
        }
    }

    /// Stable name of the kind, useful for diagnostics.
    pub fn kind_name(&self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Enum(_) => "enum",
            Self::Integer { .. } => "integer",
            Self::Flag => "flag",
            Self::StringList => "string_list",
        }
    }
}

/// A single projected field: which file, which JSON pointer and which rules.
#[derive(Clone, Debug)]
pub struct FieldSpec {
    pub id: &'static str,
    pub file: &'static str,
    pub pointer: &'static str,
    pub value_kind: ValueKind,
    pub eligibility: Eligibility,
}

/// Candidates observed in Desktop 6.28899.6. Only theme has a compatibility
/// proof; all other static candidates remain unavailable in production.
static CANDIDATES: &[FieldSpec] = &[
    FieldSpec {
        id: "ui.theme",
        file: FILE_CONFIG,
        pointer: "/userThemeMode",
        // app.asar reads this key and accepts exactly system/light/dark before
        // assigning Electron's nativeTheme.themeSource. `auto` belongs to the
        // renderer's separate localStorage setting and is not accepted here.
        value_kind: ValueKind::Enum(&["light", "dark", "system"]),
        eligibility: Eligibility::Verified,
    },
    FieldSpec {
        id: "ui.locale",
        file: FILE_CONFIG,
        pointer: "/locale",
        value_kind: ValueKind::Enum(&["pt-BR", "en-US"]),
        eligibility: Eligibility::Unverified,
    },
    FieldSpec {
        id: "ui.sidebar_width",
        file: FILE_CONFIG,
        pointer: "/bootFrameLayout/sidebarWidth",
        value_kind: ValueKind::Integer { min: 200, max: 800 },
        eligibility: Eligibility::Unverified,
    },
    FieldSpec {
        id: "ui.sidebar_mode",
        file: FILE_CLAUDE_DESKTOP_CONFIG,
        pointer: "/preferences/sidebarMode",
        value_kind: ValueKind::Enum(&["side", "bottom"]),
        eligibility: Eligibility::Unverified,
    },
    FieldSpec {
        id: "ui.enable_spellchecking",
        file: FILE_PREFERENCES,
        pointer: "/browser/enable_spellchecking",
        value_kind: ValueKind::Flag,
        eligibility: Eligibility::Unverified,
    },
    FieldSpec {
        id: "ui.spellcheck_dictionaries",
        file: FILE_PREFERENCES,
        pointer: "/spellcheck/dictionaries",
        value_kind: ValueKind::StringList,
        eligibility: Eligibility::Unverified,
    },
];

/// Verified fixture registry for tests only. Never use in production paths:
/// the real eligibility of these fields is still under proof, and production
/// must rely on [`candidate_registry`].
#[doc(hidden)]
pub static FIXTURES: &[FieldSpec] = &[
    FieldSpec {
        id: "ui.locale",
        file: FILE_CONFIG,
        pointer: "/locale",
        value_kind: ValueKind::Enum(&["pt-BR", "en-US"]),
        eligibility: Eligibility::Verified,
    },
    FieldSpec {
        id: "ui.sidebar_width",
        file: FILE_CONFIG,
        pointer: "/bootFrameLayout/sidebarWidth",
        value_kind: ValueKind::Integer { min: 200, max: 800 },
        eligibility: Eligibility::Verified,
    },
    FieldSpec {
        id: "ui.sidebar_mode",
        file: FILE_CLAUDE_DESKTOP_CONFIG,
        pointer: "/preferences/sidebarMode",
        value_kind: ValueKind::Enum(&["side", "bottom"]),
        eligibility: Eligibility::Verified,
    },
    FieldSpec {
        id: "ui.enable_spellchecking",
        file: FILE_PREFERENCES,
        pointer: "/browser/enable_spellchecking",
        value_kind: ValueKind::Flag,
        eligibility: Eligibility::Verified,
    },
    FieldSpec {
        id: "ui.spellcheck_dictionaries",
        file: FILE_PREFERENCES,
        pointer: "/spellcheck/dictionaries",
        value_kind: ValueKind::StringList,
        eligibility: Eligibility::Verified,
    },
];

/// The production registry: verified fields plus unverified candidates.
pub fn candidate_registry() -> &'static [FieldSpec] {
    CANDIDATES
}

/// Looks up a candidate by id in the production registry.
pub fn find_candidate(field_id: &str) -> Option<&'static FieldSpec> {
    CANDIDATES.iter().find(|spec| spec.id == field_id)
}

/// File ids the projection is allowed to read. `window-state.json` is never
/// listed, so geometry/state is never touched. The MCP file is always included
/// because its server names are dynamic rather than registry entries.
pub fn supported_files() -> Vec<&'static str> {
    let mut files: Vec<&'static str> = CANDIDATES
        .iter()
        .map(|spec| spec.file)
        .chain([FILE_CLAUDE_DESKTOP_CONFIG])
        .collect();
    files.sort_unstable();
    files.dedup();
    files
}

/// Whether a file id may take part in the projection at all.
pub fn is_supported_file(file: &str) -> bool {
    file != FILE_WINDOW_STATE && supported_files().contains(&file)
}

/// Eligibility verdict for a dynamically discovered MCP server entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum McpEligibility {
    Eligible,
    Blocked { reason: String },
}

/// Escapes one JSON object key for use as an RFC 6901 pointer token.
pub fn escape_json_pointer_token(token: &str) -> String {
    token.replace('~', "~0").replace('/', "~1")
}

/// Resolves the dynamic id `mcp:<server name>` to its file and pointer.
/// `None` means the id is not an MCP id; malformed MCP pointers are rejected.
pub fn mcp_location(field_id: &str) -> Option<Result<(&'static str, String), String>> {
    let name = field_id.strip_prefix("mcp:")?;
    if name.is_empty() {
        return Some(Err("MCP server name must not be empty".to_string()));
    }
    Some(Ok((
        FILE_CLAUDE_DESKTOP_CONFIG,
        format!("/mcpServers/{}", escape_json_pointer_token(name)),
    )))
}

/// Classifies the complete MCP server object: a literal credential in any
/// field blocks it, including `env` and `headers`. `${VAR}` stays eligible as
/// a reference resolved by each destination, not copied secret material.
pub fn classify_mcp_server(server: &Value) -> McpEligibility {
    if !server.is_object() {
        return McpEligibility::Blocked {
            reason: "MCP server entry must be a JSON object".to_string(),
        };
    }
    if serde_json::to_string(server).is_ok_and(|text| !detect_secrets(&text).is_empty()) {
        return McpEligibility::Blocked {
            reason: "literal credential detected in MCP server".to_string(),
        };
    }
    McpEligibility::Eligible
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn candidates_verify_only_theme_and_exclude_window_state() {
        assert!(!CANDIDATES.is_empty());
        assert_eq!(
            CANDIDATES
                .iter()
                .filter(|spec| spec.eligibility == Eligibility::Verified)
                .map(|spec| spec.id)
                .collect::<Vec<_>>(),
            vec!["ui.theme"]
        );
        assert!(!is_supported_file(FILE_WINDOW_STATE));
        assert!(is_supported_file(FILE_PREFERENCES));
        let files = supported_files();
        assert!(files.contains(&FILE_CONFIG));
        assert!(files.contains(&FILE_CLAUDE_DESKTOP_CONFIG));
        assert!(files.contains(&FILE_PREFERENCES));
        assert_eq!(files.len(), 3);
    }

    #[test]
    fn validators_reject_mismatched_shapes() {
        let spec = find_candidate("ui.sidebar_width").unwrap();
        assert!(spec.value_kind.validate(&json!(320)).is_ok());
        assert!(spec.value_kind.validate(&json!(100)).is_err());
        assert!(spec.value_kind.validate(&json!("wide")).is_err());
        let list = find_candidate("ui.spellcheck_dictionaries").unwrap();
        assert!(list.value_kind.validate(&json!(["pt_BR"])).is_ok());
        assert!(list.value_kind.validate(&json!([1])).is_err());
    }

    #[test]
    fn mcp_ids_escape_names_and_classifier_covers_every_field() {
        assert_eq!(
            mcp_location("mcp:a/b~c"),
            Some(Ok((
                FILE_CLAUDE_DESKTOP_CONFIG,
                "/mcpServers/a~1b~0c".to_string()
            )))
        );
        assert!(mcp_location("ui.theme").is_none());
        assert!(mcp_location("mcp:").is_some_and(|location| location.is_err()));
        let top_level = json!({"command": "npx", "credential": "sk-literal"});
        assert!(matches!(
            classify_mcp_server(&top_level),
            McpEligibility::Blocked { .. }
        ));
    }

    #[test]
    fn mcp_classifier_blocks_literal_secrets_and_allows_references() {
        let literal = json!({"command": "npx", "env": {"API_KEY": "sk-literal-credential"}});
        assert!(matches!(
            classify_mcp_server(&literal),
            McpEligibility::Blocked { .. }
        ));
        let reference = json!({"command": "npx", "env": {"API_KEY": "${API_KEY}"}});
        assert_eq!(classify_mcp_server(&reference), McpEligibility::Eligible);
        let non_object = json!("oops");
        assert!(matches!(
            classify_mcp_server(&non_object),
            McpEligibility::Blocked { .. }
        ));
    }
}
