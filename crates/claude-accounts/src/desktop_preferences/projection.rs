//! Strict reads and preview projection for SPEC-0010.
//!
//! Reads are strict (regular file, no symlink, at most [`MAX_FILE_BYTES`],
//! valid JSON). Only registered and eligible fields enter the projection;
//! unknown/private content is never reported. Absence of a field in the
//! reference never deletes the local field — the item is `Blocked` with the
//! reason "absent in reference" and the destination keeps its own value.
use crate::desktop_preferences::registry::{
    self, Eligibility, FieldSpec, McpEligibility, ValueKind, is_supported_file, supported_files,
};
use agents_manager_core::{config::detect_secrets, error::CoreError};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, fs, path::Path, path::PathBuf};

/// Strict read ceiling (4 MiB).
pub const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;

/// Identifies one destination profile plus the directory holding its files.
#[derive(Clone, Debug)]
pub struct Destination {
    pub id: String,
    pub dir: PathBuf,
}

/// A value that may be absent. Never carries masked content.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldValue {
    Absent,
    Value(Value),
}

impl FieldValue {
    /// Raw value when present.
    pub fn raw(&self) -> Option<&Value> {
        match self {
            Self::Absent => None,
            Self::Value(value) => Some(value),
        }
    }
}

/// Masked representation of a sensitive value — only shape + length, so no
/// secret material ever reaches previews, journals or undo records.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct MaskedValue {
    pub kind: String,
    pub length: usize,
}

/// Availability of a proposed field for a given destination.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Availability {
    /// Diverges from the reference and can be applied.
    Available,
    /// Already equals the reference; nothing to do.
    Unchanged,
    /// Cannot be applied (exception, sensitive value, unreadable file,
    /// invalid current value or absence in the reference).
    Blocked,
}

/// One projected item in the preview.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct PreviewItem {
    pub field_id: String,
    /// File and escaped JSON pointer captured with this preview. Dynamic MCP
    /// ids use these values; static entries repeat their registry location.
    pub file: String,
    pub pointer: String,
    pub current: FieldValue,
    pub proposed: FieldValue,
    pub masked_proposed: Option<MaskedValue>,
    pub exception: bool,
    pub availability: Availability,
    pub reason: Option<String>,
}

/// Preview of one destination file.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct DestinationPreview {
    /// Destination this preview belongs to.
    pub destination_id: String,
    pub file: String,
    pub sha256: Option<String>,
    pub items: Vec<PreviewItem>,
    /// Strict-read failure that blocks writes to this file.
    pub read_error: Option<String>,
}

/// Version anchor per `(destination, file)` used to detect changes after the
/// preview.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct FileVersionAnchor {
    pub destination_id: String,
    pub file: String,
    pub version: FileVersion,
}

/// Full preview over one reference profile and many destinations.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct ProjectionPreview {
    pub reference: String,
    /// Hash of each supported reference file at preview time. Applying only
    /// accepts a proposal whose current reference file still has this hash.
    pub reference_file_versions: Vec<FileVersionAnchor>,
    /// One entry per `(destination, file)` pair the projection touches.
    pub destinations: Vec<DestinationPreview>,
    /// Version anchor for every file read.
    pub file_versions: Vec<FileVersionAnchor>,
}

/// Version anchor per `(destination, file)` used to detect changes after the
/// preview.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileVersion {
    Missing,
    Present { sha256: String },
}

/// A reference field ready to be proposed to destinations.
#[derive(Clone, Debug)]
pub struct ProjectedItem {
    pub spec: FieldSpec,
    pub value: FieldValue,
    pub masked: Option<MaskedValue>,
}

/// Dynamic MCP projection: id/name, escaped pointer and eligibility of the
/// complete reference object. Blocked values are redacted from every output.
#[derive(Clone, Debug)]
pub struct ProjectedMcpServer {
    pub id: String,
    pub pointer: String,
    pub value: FieldValue,
    pub masked: Option<MaskedValue>,
    pub reason: Option<String>,
}

fn mcp_masked_shape() -> MaskedValue {
    MaskedValue {
        kind: "mcp_server".to_string(),
        length: 0,
    }
}

fn project_mcp_servers(reference_dir: &Path) -> Result<Vec<ProjectedMcpServer>, CoreError> {
    let path = reference_dir.join(registry::FILE_CLAUDE_DESKTOP_CONFIG);
    let doc = match read_json_strict(&path) {
        Ok(doc) => doc,
        Err(CoreError::NotFound { .. }) => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let Some(servers) = doc.get("mcpServers") else {
        return Ok(Vec::new());
    };
    let Some(servers) = servers.as_object() else {
        return Err(CoreError::SyntaxError {
            message: "mcpServers must be a JSON object".to_string(),
        });
    };
    let mut projected = Vec::with_capacity(servers.len());
    for (name, server) in servers {
        let id = format!("mcp:{name}");
        let Some(Ok((_, pointer))) = registry::mcp_location(&id) else {
            return Err(CoreError::SyntaxError {
                message: "MCP server name must not be empty".to_string(),
            });
        };
        let (value, masked, reason) = match registry::classify_mcp_server(server) {
            McpEligibility::Eligible => (FieldValue::Value(server.clone()), None, None),
            McpEligibility::Blocked { reason } => (
                // Retain only the name, shape and mask in the preview; never
                // carry a blocked literal value into serialized state.
                FieldValue::Absent,
                Some(mcp_masked_shape()),
                Some(reason),
            ),
        };
        projected.push(ProjectedMcpServer {
            id,
            pointer,
            value,
            masked,
            reason,
        });
    }
    Ok(projected)
}

fn is_regular_file(path: &Path) -> Result<bool, CoreError> {
    // `symlink_metadata` does not follow links: a symlink is never a regular
    // file for the strict read, even if it points to one.
    let meta = fs::symlink_metadata(path)?;
    if meta.is_symlink() {
        return Ok(false);
    }
    Ok(meta.is_file())
}

/// Strict read: existing regular file (no symlink), ≤ 4 MiB, JSON object.
pub fn read_json_strict(path: &Path) -> Result<Value, CoreError> {
    if !path.exists() {
        return Err(CoreError::NotFound {
            target: path.display().to_string(),
        });
    }
    if !is_regular_file(path)? {
        return Err(CoreError::InvalidPath {
            path: path.display().to_string(),
        });
    }
    let meta = fs::metadata(path)?;
    if meta.len() > MAX_FILE_BYTES {
        return Err(CoreError::InvalidPath {
            path: format!("{} exceeds the 4 MiB limit", path.display()),
        });
    }
    let content = fs::read_to_string(path)?;
    let value: Value = serde_json::from_str(&content).map_err(|e| CoreError::SyntaxError {
        message: e.to_string(),
    })?;
    if !value.is_object() {
        return Err(CoreError::SyntaxError {
            message: "JSON root must be an object".to_string(),
        });
    }
    Ok(value)
}

fn classify_value(spec: &FieldSpec, value: Option<&Value>) -> Result<FieldValue, String> {
    match value {
        None => Ok(FieldValue::Absent),
        Some(raw) => {
            spec.value_kind.validate(raw)?;
            Ok(FieldValue::Value(raw.clone()))
        }
    }
}

/// Masks a value when the containing content or the value itself trips
/// `detect_secrets`. The mask never carries the sensitive material.
fn mask_if_sensitive(containing_content: &str, value: &Value) -> Option<MaskedValue> {
    let text = value.to_string();
    let covered = detect_secrets(containing_content).iter().any(|span| {
        content_span(containing_content, span.start_byte, span.end_byte)
            .is_some_and(|fragment| !fragment.is_empty() && text.contains(fragment))
    });
    (covered || !detect_secrets(&text).is_empty()).then_some(MaskedValue {
        kind: "sensitive".to_string(),
        length: text.chars().count(),
    })
}

fn content_span(content: &str, start: u32, end: u32) -> Option<&str> {
    let start = usize::try_from(start).ok()?;
    let end = usize::try_from(end).ok()?;
    if start <= end && end <= content.len() {
        content.get(start..end)
    } else {
        None
    }
}

/// Projects the eligible reference fields.
///
/// Only `Verified` specs with a valid reference value enter the projection;
/// invalid or absent-in-registry content never becomes a proposal.
pub fn project_reference(
    specs: &[FieldSpec],
    reference_dir: &Path,
) -> Result<Vec<ProjectedItem>, CoreError> {
    let mut projected: Vec<ProjectedItem> = Vec::new();
    for spec in specs {
        if !is_supported_file(spec.file) || spec.eligibility != Eligibility::Verified {
            continue;
        }
        let path = reference_dir.join(spec.file);
        let Ok(doc) = read_json_strict(&path) else {
            continue;
        };
        let raw = doc.pointer(spec.pointer);
        let Ok(value) = classify_value(spec, raw) else {
            continue;
        };
        let masked = match value.raw() {
            Some(raw_value) => {
                let content = fs::read_to_string(&path)?;
                mask_if_sensitive(&content, raw_value)
            }
            None => None,
        };
        projected.push(ProjectedItem {
            spec: spec.clone(),
            value,
            masked,
        });
    }
    Ok(projected)
}

/// Preview output for one destination: per-file previews plus version anchors.
pub struct DestinationPreviewBundle {
    pub previews: Vec<(String, DestinationPreview)>,
    pub versions: Vec<(String, FileVersion)>,
}

/// Builds the preview for one destination over all supported files.
pub fn preview_destination(
    destination: &Destination,
    projected: &[ProjectedItem],
    exception_ids: &[String],
) -> Result<DestinationPreviewBundle, CoreError> {
    let mut previews = Vec::new();
    let mut versions = Vec::new();
    for file in supported_files() {
        let path = destination.dir.join(file);
        let mut file_preview = DestinationPreview {
            destination_id: destination.id.clone(),
            file: file.to_string(),
            sha256: None,
            items: Vec::new(),
            read_error: None,
        };
        let version = match read_json_strict(&path) {
            Ok(doc) => {
                let hash = agents_manager_core::config::disk_sha256(&path)?;
                file_preview.sha256 = Some(hash.clone());
                for item in projected {
                    if item.spec.file != file {
                        continue;
                    }
                    // A malformed current value stays visible and blocked;
                    // it must never be silently treated as absence.
                    let (current, current_error) =
                        match classify_value(&item.spec, doc.pointer(item.spec.pointer)) {
                            Ok(current) => (current, None),
                            Err(message) => (
                                FieldValue::Absent,
                                Some(format!("invalid current value: {message}")),
                            ),
                        };
                    let exception = exception_ids.iter().any(|id| id == item.spec.id);
                    let (availability, reason, masked_proposed) = if exception {
                        (
                            Availability::Blocked,
                            Some("destination exception".to_string()),
                            None,
                        )
                    } else if let Some(masked) = &item.masked {
                        (
                            Availability::Blocked,
                            Some("reference value is sensitive".to_string()),
                            Some(masked.clone()),
                        )
                    } else if item.value == FieldValue::Absent {
                        // Absence in the reference is never a removal
                        // proposal: the local value stays untouched.
                        (
                            Availability::Blocked,
                            Some("absent in reference".to_string()),
                            None,
                        )
                    } else if let Some(reason) = current_error {
                        (Availability::Blocked, Some(reason), None)
                    } else if current == item.value {
                        (Availability::Unchanged, None, None)
                    } else {
                        (Availability::Available, None, None)
                    };
                    file_preview.items.push(PreviewItem {
                        field_id: item.spec.id.to_string(),
                        file: file.to_string(),
                        pointer: item.spec.pointer.to_string(),
                        current,
                        proposed: item.value.clone(),
                        masked_proposed,
                        exception,
                        availability,
                        reason,
                    });
                }
                FileVersion::Present { sha256: hash }
            }
            Err(CoreError::NotFound { .. }) => {
                file_preview.read_error = Some("file missing".to_string());
                FileVersion::Missing
            }
            Err(error) => {
                file_preview.read_error = Some(error.to_string());
                FileVersion::Missing
            }
        };
        previews.push((file.to_string(), file_preview));
        versions.push((file.to_string(), version));
    }
    Ok(DestinationPreviewBundle { previews, versions })
}

/// Builds the full preview matrix over reference + destinations.
///
/// `exceptions` maps `destination_id -> field_id` for user-maintained
/// exceptions. `specs` selects the registry driving the projection
/// (candidate registry in production, fixture registry in tests).
pub fn build_preview(
    reference: &Destination,
    destinations: &[Destination],
    exceptions: &BTreeMap<String, Vec<String>>,
    specs: &[FieldSpec],
) -> Result<ProjectionPreview, CoreError> {
    let projected = project_reference(specs, &reference.dir)?;
    let projected_mcps = project_mcp_servers(&reference.dir)?;
    let mut preview = ProjectionPreview {
        reference: reference.id.clone(),
        reference_file_versions: Vec::new(),
        destinations: Vec::new(),
        file_versions: Vec::new(),
    };
    for file in supported_files() {
        let path = reference.dir.join(file);
        let version = match read_json_strict(&path) {
            Ok(_) => FileVersion::Present {
                sha256: agents_manager_core::config::disk_sha256(&path)?,
            },
            Err(CoreError::NotFound { .. }) => FileVersion::Missing,
            Err(_) => continue,
        };
        preview.reference_file_versions.push(FileVersionAnchor {
            destination_id: reference.id.clone(),
            file: file.to_string(),
            version,
        });
    }
    for destination in destinations {
        let exception_ids = exceptions.get(&destination.id).cloned().unwrap_or_default();
        let bundle = preview_destination(destination, &projected, &exception_ids)?;
        for (file, version) in bundle.versions {
            preview.file_versions.push(FileVersionAnchor {
                destination_id: destination.id.clone(),
                file,
                version,
            });
        }
        for (_, mut file_preview) in bundle.previews {
            file_preview.destination_id = destination.id.clone();
            if file_preview.file == registry::FILE_CLAUDE_DESKTOP_CONFIG
                && file_preview.read_error.is_none()
            {
                let doc = read_json_strict(&destination.dir.join(&file_preview.file))?;
                preview_mcp_servers(
                    &mut file_preview,
                    doc.get("mcpServers").and_then(Value::as_object),
                    &projected_mcps,
                    &exception_ids,
                );
            }
            preview.destinations.push(file_preview);
        }
    }
    Ok(preview)
}

fn preview_mcp_servers(
    file_preview: &mut DestinationPreview,
    destination_servers: Option<&serde_json::Map<String, Value>>,
    projected: &[ProjectedMcpServer],
    exception_ids: &[String],
) {
    let mut ids = projected
        .iter()
        .map(|item| item.id.clone())
        .collect::<Vec<_>>();
    if let Some(servers) = destination_servers {
        ids.extend(servers.keys().map(|name| format!("mcp:{name}")));
    }
    ids.sort();
    ids.dedup();
    for id in ids {
        let reference_item = projected.iter().find(|item| item.id == id);
        let Some(pointer) = reference_item.map(|item| item.pointer.clone()).or_else(|| {
            registry::mcp_location(&id)
                .and_then(Result::ok)
                .map(|(_, p)| p)
        }) else {
            continue;
        };
        let current = destination_servers
            .and_then(|servers| servers.get(id.strip_prefix("mcp:").unwrap_or_default()))
            .cloned()
            .map_or(FieldValue::Absent, FieldValue::Value);
        let exception = exception_ids.contains(&id);
        let (current, availability, reason, proposed, masked_proposed) = if let Some(item) =
            reference_item
        {
            let proposed = item.value.clone();
            if exception {
                (
                    current,
                    Availability::Blocked,
                    Some("destination exception".to_string()),
                    proposed,
                    None,
                )
            } else if let Some(reason) = &item.reason {
                (
                    FieldValue::Absent,
                    Availability::Blocked,
                    Some(reason.clone()),
                    FieldValue::Absent,
                    item.masked.clone(),
                )
            } else {
                let destination_sensitive = matches!(
                    &current,
                    FieldValue::Value(server)
                        if matches!(registry::classify_mcp_server(server), McpEligibility::Blocked { .. })
                );
                if destination_sensitive {
                    (
                        FieldValue::Absent,
                        Availability::Blocked,
                        Some("destination MCP contains a literal credential".to_string()),
                        proposed,
                        None,
                    )
                } else if current == proposed {
                    (current, Availability::Unchanged, None, proposed, None)
                } else {
                    (current, Availability::Available, None, proposed, None)
                }
            }
        } else {
            // A server present only in the destination remains visible as
            // a non-removal proposal and is never included in the journal.
            let masked = current.raw().and_then(|value| {
                matches!(
                    registry::classify_mcp_server(value),
                    McpEligibility::Blocked { .. }
                )
                .then(mcp_masked_shape)
            });
            (
                if masked.is_some() {
                    FieldValue::Absent
                } else {
                    current
                },
                Availability::Blocked,
                Some("absent in reference".to_string()),
                FieldValue::Absent,
                masked,
            )
        };
        file_preview.items.push(PreviewItem {
            field_id: id,
            file: registry::FILE_CLAUDE_DESKTOP_CONFIG.to_string(),
            pointer,
            current,
            proposed,
            masked_proposed,
            exception,
            availability,
            reason,
        });
    }
}

/// Looks up the version anchor of a `(destination, file)` pair.
pub fn file_version_for<'a>(
    preview: &'a ProjectionPreview,
    destination_id: &str,
    file: &str,
) -> Option<&'a FileVersion> {
    preview
        .file_versions
        .iter()
        .find(|anchor| anchor.destination_id == destination_id && anchor.file == file)
        .map(|anchor| &anchor.version)
}

/// Validates a value against a [`ValueKind`] (re-exported for apply/undo).
pub fn validate_kind(kind: &ValueKind, value: &Value) -> Result<(), String> {
    kind.validate(value)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;

    fn write(path: &Path, value: &Value) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(
            path,
            format!("{}\n", serde_json::to_string_pretty(value).unwrap()),
        )
        .unwrap();
    }

    #[test]
    fn strict_read_rejects_symlink_and_non_object() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("real.json");
        write(&target, &json!({"a": 1}));
        #[cfg(unix)]
        {
            let link = dir.path().join("link.json");
            std::os::unix::fs::symlink(&target, &link).unwrap();
            assert!(matches!(
                read_json_strict(&link),
                Err(CoreError::InvalidPath { .. })
            ));
        }
        let array_file = dir.path().join("array.json");
        fs::write(&array_file, "[]").unwrap();
        assert!(matches!(
            read_json_strict(&array_file),
            Err(CoreError::SyntaxError { .. })
        ));
    }

    #[test]
    fn strict_read_enforces_size_limit() {
        let dir = tempfile::tempdir().unwrap();
        let big = dir.path().join("big.json");
        let payload = format!("{{\"x\": \"{}\"}}", "a".repeat(1024));
        let mut content = String::new();
        while content.len() <= MAX_FILE_BYTES as usize {
            content.push_str(&payload);
        }
        fs::write(&big, &content).unwrap();
        assert!(matches!(
            read_json_strict(&big),
            Err(CoreError::InvalidPath { .. })
        ));
    }

    #[test]
    fn preview_blocks_exceptions_and_sensitive_values() {
        let dir = tempfile::tempdir().unwrap();
        write(
            &dir.path().join("config.json"),
            &json!({"locale": "pt-BR", "mcp_env": {"api_key": "sk-literal-secret"}}),
        );
        write(
            &dir.path().join("Preferences"),
            &json!({"browser": {"enable_spellchecking": true}}),
        );
        write(
            &dir.path().join("claude_desktop_config.json"),
            &json!({"preferences": {"sidebarMode": "side"}}),
        );
        let specs = crate::desktop_preferences::registry::FIXTURES;
        let projected = project_reference(specs, dir.path()).unwrap();
        assert_eq!(projected.len(), 5);
        let destination = Destination {
            id: "dest".into(),
            dir: dir.path().to_owned(),
        };
        let previews =
            preview_destination(&destination, &projected, &["ui.locale".to_string()]).unwrap();
        let config = previews
            .previews
            .iter()
            .find(|(file, _)| file == "config.json")
            .map(|(_, preview)| preview)
            .unwrap();
        let locale = config
            .items
            .iter()
            .find(|item| item.field_id == "ui.locale")
            .unwrap();
        assert_eq!(locale.availability, Availability::Blocked);
        assert!(locale.exception);
        let preferences = previews
            .previews
            .iter()
            .find(|(file, _)| file == "Preferences")
            .map(|(_, preview)| preview)
            .unwrap();
        let spell = &preferences.items[0];
        assert_eq!(spell.availability, Availability::Unchanged);
    }
}
