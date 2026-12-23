//! Gates one import selection has to pass, and the text it imports.
use super::io_err;
use agents_manager_core::domain::{AgentKind, ConfigCategory, ConfigFormat, ImportSourceKind};
use agents_manager_core::error::CoreError;
use agents_manager_core::library::importable_rule_content;
use std::path::Path;

pub(super) fn normalize_import_content(
    category: ConfigCategory,
    path: &str,
    format: ConfigFormat,
    raw: &str,
    mcp_server_name: Option<&str>,
) -> Result<String, CoreError> {
    match category {
        ConfigCategory::Mcps => {
            agents_manager_core::library::normalize_mcp_content(raw, format, mcp_server_name)
        }
        ConfigCategory::Settings => {
            agents_manager_core::library::normalize_settings_content(raw, format)
        }
        ConfigCategory::Skills => Ok(raw.to_owned()),
        ConfigCategory::Rules => importable_rule_content(raw, path)?
            .map(std::borrow::Cow::into_owned)
            .ok_or_else(|| io_err("the file only holds synced rules; nothing to import")),
    }
}

/// Settings items are agent-scoped: an explicit selection agent that
/// diverges from the resolved source agent must fail the item (mirrors
/// `promote`, which derives the agent from the source entry). Authorization
/// itself stays path-based (`authorized_entry` / SSH discovery membership).
pub(super) fn import_settings_agent_error(
    category: ConfigCategory,
    selection_agent: Option<AgentKind>,
    detected_agent: AgentKind,
) -> Option<CoreError> {
    if category == ConfigCategory::Settings
        && selection_agent.is_some_and(|agent| agent != detected_agent)
    {
        Some(io_err(
            "selection agent does not match source agent for settings",
        ))
    } else {
        None
    }
}

/// Explicit `project_id` on a selection must agree with the resolved source:
/// a Project selection naming a project whose root does not contain the
/// source path fails, as does any `project_id` on a Global/SSH selection
/// (those candidates never carry one). Absent `project_id` keeps the
/// path-based authorization only.
pub(super) fn import_project_error(
    source_kind: ImportSourceKind,
    selection_project_id: Option<&str>,
    project_root: Option<&Path>,
    entry_path: &Path,
) -> Option<CoreError> {
    match source_kind {
        ImportSourceKind::Project => match selection_project_id {
            None => None,
            Some(_) => match project_root {
                Some(root) if entry_path.starts_with(root) => None,
                _ => Some(CoreError::PathNotAllowed {
                    path: entry_path.to_string_lossy().into_owned(),
                }),
            },
        },
        ImportSourceKind::Global | ImportSourceKind::Ssh => {
            if selection_project_id.is_some() {
                Some(CoreError::PathNotAllowed {
                    path: entry_path.to_string_lossy().into_owned(),
                })
            } else {
                None
            }
        }
    }
}

/// Fingerprint gate for import: a missing/empty candidate hash fails the
/// item (never silently skipped); a present-but-different hash is an
/// external conflict.
pub(super) fn import_fingerprint_error(
    expected: Option<&str>,
    resolved_fingerprint: &str,
) -> Option<CoreError> {
    match expected.map(str::trim).filter(|value| !value.is_empty()) {
        None => Some(io_err("missing source fingerprint for import")),
        Some(expected) if expected != resolved_fingerprint => Some(CoreError::ExternalConflict),
        Some(_) => None,
    }
}
