//! Importing existing agent configuration into the library.
use super::{AgentKind, ConfigCategory, LibraryItem};
use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum ImportSourceKind {
    Global,
    Project,
    Ssh,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum ImportConflictStatus {
    New,
    Existing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum ImportConflictAction {
    Skip,
    Overwrite,
    Rename,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LibraryImportCandidate {
    pub candidate_id: String,
    pub category: ConfigCategory,
    pub name: String,
    pub slug: String,
    pub target_item_id: String,
    pub agent: AgentKind,
    pub source_kind: ImportSourceKind,
    pub source_label: String,
    pub project_id: Option<String>,
    pub ssh_env_id: Option<String>,
    pub source_path: String,
    pub mcp_server_name: Option<String>,
    pub conflict_status: ImportConflictStatus,
    pub has_literal_secrets: bool,
    pub preview_content: String,
    #[serde(default)]
    pub source_sha256: String,
}

/// A non-blocking discovery warning: a source that was skipped (invalid
/// content, invalid slug, non-canonical project, failed host, remote
/// helper ceiling) while scanning for import candidates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LibraryImportWarning {
    pub source_label: String,
    pub source_path: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LibraryImportDiscovery {
    pub candidates: Vec<LibraryImportCandidate>,
    #[serde(default)]
    pub warnings: Vec<LibraryImportWarning>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LibraryImportSelection {
    pub candidate_id: String,
    pub category: ConfigCategory,
    #[serde(default)]
    pub agent: Option<AgentKind>,
    pub name: String,
    pub source_kind: ImportSourceKind,
    pub source_path: String,
    pub project_id: Option<String>,
    pub ssh_env_id: Option<String>,
    pub mcp_server_name: Option<String>,
    pub conflict_action: ImportConflictAction,
    pub confirm_literal_secrets: Option<bool>,
    #[serde(default)]
    pub source_sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LibraryImportRequest {
    pub items: Vec<LibraryImportSelection>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum LibraryImportItemStatus {
    Imported,
    Overwritten,
    Skipped,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LibraryImportItemResult {
    pub candidate_id: String,
    pub name: String,
    pub status: LibraryImportItemStatus,
    pub item: Option<LibraryItem>,
    pub error: Option<crate::error::CoreError>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LibraryImportResult {
    pub results: Vec<LibraryImportItemResult>,
    pub imported_count: u32,
    pub overwritten_count: u32,
    pub skipped_count: u32,
    pub failed_count: u32,
}
