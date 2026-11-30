//! Apply engine for SPEC-0010: journal-first, per-file surgical writes with
//! hash revalidation, isolated rollback per destination and injectable writer
//! for failure tests.
//!
//! Guarantees (ADR-0004/0010):
//! - the journal is written BEFORE the first mutation;
//! - each write revalidates the file hash captured at preview time; a
//!   divergence invalidates ONLY the items depending on that file (stale);
//! - writes are atomic (temp file in the same directory + rename, preserving
//!   permissions) and never keep a full-file backup;
//! - a failure in one destination reverts only the fields already applied in
//!   it; other destinations proceed and are reported individually;
//! - if the rollback fails or meets a later edit, the operation becomes
//!   `RecoveryPending` with whatever remained applied.
use crate::desktop_preferences::projection::{
    Availability, FieldValue, FileVersion, PreviewItem, ProjectionPreview, file_version_for,
    read_json_strict, validate_kind,
};
use crate::desktop_preferences::registry::{FieldSpec, McpEligibility, classify_mcp_server};
use crate::desktop_preferences::store::{
    FileUndo, FileUndoStatus, OperationJournal, OperationStatus, PreferenceStore, PreviousValue,
    UndoFieldRecord,
};
use crate::desktop_preferences::undo::{file_undo, invalidate_previous_undo};
use agents_manager_core::{config::replace_file_atomic, error::CoreError};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Status of one destination after an apply.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DestinationStatus {
    Applied,
    RolledBack,
    RecoveryPending,
    Rejected,
}

/// Result of one destination.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct DestinationApplyResult {
    pub destination_id: String,
    pub status: DestinationStatus,
    /// Fields written successfully.
    pub applied: Vec<String>,
    /// Fields invalidated because their file diverged from the preview.
    pub stale: Vec<String>,
    /// Fields that could not be applied (blocked at preview or rejected).
    pub conflicts: Vec<String>,
}

/// Global apply result.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct ApplyResult {
    pub operation_id: String,
    pub destinations: Vec<DestinationApplyResult>,
}

/// Injectable writer (production uses [`StdWriter`]); tests inject failures.
pub trait FileWriter {
    /// Atomically replaces `path` if its hash matches `expected_sha256`.
    fn write(&self, path: &Path, content: &str, expected_sha256: &str)
    -> Result<String, CoreError>;
}

/// Production writer delegating to the core atomic replacement helper.
pub struct StdWriter;

impl FileWriter for StdWriter {
    fn write(
        &self,
        path: &Path,
        content: &str,
        expected_sha256: &str,
    ) -> Result<String, CoreError> {
        replace_file_atomic(path, content, expected_sha256)
    }
}

/// Selected fields per destination id.
pub type Selection = BTreeMap<String, Vec<String>>;

/// Destination handles (id -> profile dir) used for writes.
pub type DestinationDirs = BTreeMap<String, PathBuf>;

/// All profile locations used by one apply. The reference is read-only; its
/// file hashes are revalidated before proposals from the preview are written.
#[derive(Clone, Debug)]
pub struct ApplyLocations {
    pub reference_dir: PathBuf,
    pub destinations: DestinationDirs,
}

/// Applies a preview selection.
///
/// `specs` resolves field ids to files/pointers (fixture registry in tests,
/// candidate registry in production); `locations` supplies the reference and
/// destination profile directories; `writer` is injected for failure tests.
/// Reference hashes are revalidated at the start of the operation. The journal
/// is written before the first mutation of each destination.
pub fn apply_selection(
    preview: &ProjectionPreview,
    selection: &Selection,
    locations: &ApplyLocations,
    specs: &[FieldSpec],
    store: &PreferenceStore,
    writer: &dyn FileWriter,
    operation_id: &str,
) -> Result<ApplyResult, CoreError> {
    let spec_by_id: BTreeMap<&str, &FieldSpec> = specs.iter().map(|spec| (spec.id, spec)).collect();
    let stale_reference_files = preview
        .reference_file_versions
        .iter()
        .filter(|anchor| reference_version_changed(&locations.reference_dir, anchor))
        .map(|anchor| anchor.file.clone())
        .collect::<std::collections::BTreeSet<_>>();

    let mut results = Vec::new();
    for (destination_id, selected) in selection {
        let Some(dir) = locations.destinations.get(destination_id) else {
            results.push(DestinationApplyResult {
                destination_id: destination_id.clone(),
                status: DestinationStatus::Rejected,
                applied: vec![],
                stale: vec![],
                conflicts: vec!["destination directory unknown".to_string()],
            });
            continue;
        };
        results.push(apply_destination(
            operation_id,
            destination_id,
            dir,
            preview,
            selected,
            &stale_reference_files,
            &spec_by_id,
            store,
            writer,
        )?);
    }
    Ok(ApplyResult {
        operation_id: operation_id.to_string(),
        destinations: results,
    })
}

fn reference_version_changed(
    reference_dir: &Path,
    anchor: &crate::desktop_preferences::projection::FileVersionAnchor,
) -> bool {
    match (
        &anchor.version,
        agents_manager_core::config::disk_sha256(&reference_dir.join(&anchor.file)),
    ) {
        (FileVersion::Present { sha256 }, Ok(current)) => sha256 != &current,
        (FileVersion::Missing, Err(CoreError::NotFound { .. })) => false,
        _ => true,
    }
}

fn mark_file_stale(result: &mut DestinationApplyResult, items: &[(String, PreviewItem)]) {
    for (field_id, _) in items {
        result.stale.push(field_id.clone());
    }
}

fn previous_of(current: &FieldValue) -> PreviousValue {
    match current {
        FieldValue::Absent => PreviousValue::Absent,
        FieldValue::Value(value) => PreviousValue::Value(value.clone()),
    }
}

/// Resolve and revalidate static registry entries or dynamic MCP pointers.
fn item_location(item: &PreviewItem, specs: &BTreeMap<&str, &FieldSpec>) -> Result<(), CoreError> {
    if let Some(spec) = specs.get(item.field_id.as_str()) {
        if item.file == spec.file && item.pointer == spec.pointer {
            return Ok(());
        }
    } else if let Some(Ok((file, pointer))) =
        crate::desktop_preferences::registry::mcp_location(&item.field_id)
        && item.file == file
        && item.pointer == pointer
    {
        return Ok(());
    }
    Err(CoreError::SyntaxError {
        message: format!("field {} has an invalid preview location", item.field_id),
    })
}

fn undo_field_records(
    items: &[(&String, &PreviewItem)],
) -> Result<Vec<UndoFieldRecord>, CoreError> {
    let mut records = Vec::new();
    for (field_id, item) in items {
        let Some(proposed) = item.proposed.raw() else {
            return Err(CoreError::SyntaxError {
                message: format!("field {field_id} has no proposed value"),
            });
        };
        if item.field_id.starts_with("mcp:")
            && matches!(
                classify_mcp_server(proposed),
                McpEligibility::Blocked { .. }
            )
        {
            return Err(CoreError::InvalidPath {
                path: "sensitive MCP server cannot be journaled".to_string(),
            });
        }
        records.push(UndoFieldRecord {
            field_id: (*field_id).clone(),
            pointer: item.pointer.clone(),
            previous: previous_of(&item.current),
            applied: proposed.clone(),
        });
    }
    Ok(records)
}

/// Applies one destination, journal-first, with isolated rollback.
#[allow(clippy::too_many_lines)]
#[allow(clippy::too_many_arguments)]
fn apply_destination(
    operation_id: &str,
    destination_id: &str,
    dir: &Path,
    preview: &ProjectionPreview,
    selected: &[String],
    stale_reference_files: &std::collections::BTreeSet<String>,
    spec_by_id: &BTreeMap<&str, &FieldSpec>,
    store: &PreferenceStore,
    writer: &dyn FileWriter,
) -> Result<DestinationApplyResult, CoreError> {
    let mut result = DestinationApplyResult {
        destination_id: destination_id.to_string(),
        status: DestinationStatus::Applied,
        applied: Vec::new(),
        stale: Vec::new(),
        conflicts: Vec::new(),
    };

    // Group the selected, available items per file.
    let mut per_file: BTreeMap<String, Vec<(String, PreviewItem)>> = BTreeMap::new();
    for file_preview in &preview.destinations {
        if file_preview.destination_id != destination_id {
            continue;
        }
        if file_preview.read_error.is_some() {
            for item in &file_preview.items {
                if selected.contains(&item.field_id) {
                    result.stale.push(item.field_id.clone());
                }
            }
            continue;
        }
        for item in &file_preview.items {
            if !selected.contains(&item.field_id) {
                continue;
            }
            if stale_reference_files.contains(&file_preview.file) {
                result.stale.push(item.field_id.clone());
                continue;
            }
            if item.availability != Availability::Available {
                result.conflicts.push(item.field_id.clone());
                continue;
            }
            per_file
                .entry(file_preview.file.clone())
                .or_default()
                .push((item.field_id.clone(), item.clone()));
        }
    }
    if per_file.is_empty() && result.stale.is_empty() {
        result.status = DestinationStatus::Rejected;
    }

    // Journal BEFORE the first mutation: previous values of the fields this
    // operation intends to modify (ADR-0010: per-field previous values,
    // including absence).
    let mut planned_files: Vec<FileUndo> = Vec::new();
    for (file, file_items) in &per_file {
        let records = undo_field_records(
            &file_items
                .iter()
                .filter(|(_, item)| item_location(item, spec_by_id).is_ok())
                .map(|(id, item)| (id, item))
                .collect::<Vec<_>>(),
        )?;
        // The pre-apply hash is not an undo anchor. Only a successful write
        // supplies `post_apply_sha256`; stale/failed files stay non-undoable.
        planned_files.push(file_undo(file, records, None, FileUndoStatus::Applied));
    }
    store.save_journal(&OperationJournal {
        operation_id: operation_id.to_string(),
        destination_id: destination_id.to_string(),
        status: OperationStatus::Applied,
        files: planned_files,
        created_at: 0,
    })?;

    // Execute per file: revalidate the preview hash right before each write,
    // applying a surgical patch that preserves unknown keys.
    for (file, file_items) in &per_file {
        let path = dir.join(file);
        let expected = match file_version_for(preview, destination_id, file) {
            Some(FileVersion::Present { sha256 }) => sha256.clone(),
            _ => {
                for (field_id, _) in file_items {
                    result.stale.push(field_id.clone());
                }
                continue;
            }
        };
        let mut doc = match read_json_strict(&path) {
            Ok(doc) => doc,
            Err(_) => {
                mark_file_stale(&mut result, file_items);
                continue;
            }
        };
        let live_hash = match agents_manager_core::config::disk_sha256(&path) {
            Ok(hash) => hash,
            Err(_) => {
                mark_file_stale(&mut result, file_items);
                continue;
            }
        };
        if live_hash != expected {
            // File changed after the preview: only this file's items stall.
            mark_file_stale(&mut result, file_items);
            continue;
        }
        let mut written_fields: Vec<UndoFieldRecord> = Vec::new();
        for (field_id, item) in file_items {
            if item_location(item, spec_by_id).is_err() {
                result.conflicts.push(field_id.clone());
                continue;
            }
            let Some(proposed) = item.proposed.raw() else {
                continue;
            };
            let valid = if let Some(spec) = spec_by_id.get(field_id.as_str()) {
                validate_kind(&spec.value_kind, proposed).is_ok()
            } else {
                matches!(classify_mcp_server(proposed), McpEligibility::Eligible)
            };
            if !valid {
                result.conflicts.push(field_id.clone());
                continue;
            }
            // A sensitive current value is blocked in preview and redacted as
            // absence. Never turn that redaction into a destructive write.
            if item.field_id.starts_with("mcp:")
                && matches!(item.current, FieldValue::Absent)
                && doc.pointer(&item.pointer).is_some()
            {
                result.conflicts.push(field_id.clone());
                continue;
            }
            if set_pointer(&mut doc, &item.pointer, Some(proposed.clone())) {
                written_fields.push(UndoFieldRecord {
                    field_id: field_id.clone(),
                    pointer: item.pointer.clone(),
                    previous: previous_of(&item.current),
                    applied: proposed.clone(),
                });
            }
        }
        if written_fields.is_empty() {
            continue;
        }
        let content = format!("{}\n", serde_json::to_string_pretty(&doc)?);
        match writer.write(&path, &content, &expected) {
            Ok(new_hash) => {
                // A no-op/stale apply must leave the previous undo intact.
                // Supersede it only once this operation has actually landed.
                if result.applied.is_empty() {
                    invalidate_previous_undo(store, destination_id, operation_id)?;
                }
                for record in &written_fields {
                    result.applied.push(record.field_id.clone());
                }
                update_journal_after_write(
                    store,
                    destination_id,
                    operation_id,
                    file,
                    &written_fields,
                    &new_hash,
                )?;
            }
            Err(_) => {
                // Roll back ONLY what this failed write would have changed
                // (nothing was persisted by it), then report.
                match rollback_file(&path, &written_fields, writer) {
                    Ok(()) => {
                        result.status = DestinationStatus::RolledBack;
                        for record in written_fields {
                            result.conflicts.push(record.field_id);
                        }
                    }
                    Err(_) => {
                        result.status = DestinationStatus::RecoveryPending;
                        for record in written_fields {
                            result.conflicts.push(record.field_id);
                        }
                    }
                }
            }
        }
    }

    // A cleanly rolled-back file does not sink a destination that applied
    // other fields: per-file isolation keeps the committed fields.
    if result.status == DestinationStatus::RolledBack && !result.applied.is_empty() {
        result.status = DestinationStatus::Applied;
    }
    if result.status == DestinationStatus::RecoveryPending
        && let Some(mut journal) = store.load_destination_journal(destination_id, operation_id)?
    {
        journal.status = OperationStatus::RecoveryPending;
        for file_entry in &mut journal.files {
            if file_entry.status == FileUndoStatus::Applied {
                file_entry.status = FileUndoStatus::RecoveryPending;
            }
        }
        store.save_journal(&journal)?;
        store.move_destination_journal(destination_id, operation_id, true)?;
    }
    Ok(result)
}

/// After a successful write, refreshes the journal file entry: applied fields
/// and the post-apply hash used by undo validation.
fn update_journal_after_write(
    store: &PreferenceStore,
    destination_id: &str,
    operation_id: &str,
    file: &str,
    written: &[UndoFieldRecord],
    new_hash: &str,
) -> Result<(), CoreError> {
    let Some(mut journal) = store.load_destination_journal(destination_id, operation_id)? else {
        return Ok(());
    };
    for entry in &mut journal.files {
        if entry.file == file {
            entry.fields = written.to_vec();
            entry.post_apply_sha256 = Some(new_hash.to_string());
            entry.status = FileUndoStatus::Applied;
        }
    }
    store.save_journal(&journal)?;
    Ok(())
}

/// Restores `fields` on `path` from their previous values, revalidating the
/// hash right before writing. Used for isolated per-file rollback.
fn rollback_file(
    path: &Path,
    fields: &[UndoFieldRecord],
    writer: &dyn FileWriter,
) -> Result<(), CoreError> {
    let mut doc = read_json_strict(path)?;
    for record in fields {
        let previous = match &record.previous {
            PreviousValue::Absent => None,
            PreviousValue::Value(value) => Some(value.clone()),
        };
        set_pointer(&mut doc, &record.pointer, previous);
    }
    let content = format!("{}\n", serde_json::to_string_pretty(&doc)?);
    let live_hash = agents_manager_core::config::disk_sha256(path)?;
    writer.write(path, &content, &live_hash)?;
    Ok(())
}

/// JSON pointer setter shared by apply/rollback (RFC 6901 subset for
/// object-only documents, with `~0`/`~1` unescaping).
pub(crate) fn set_pointer(doc: &mut Value, pointer: &str, value: Option<Value>) -> bool {
    let Some(map) = doc.as_object_mut() else {
        return false;
    };
    let Some(tokens) = pointer.strip_prefix('/') else {
        return false;
    };
    let mut parts = tokens.split('/').collect::<Vec<_>>();
    let Some(last) = parts.pop() else {
        return false;
    };
    let mut cursor: &mut Map<String, Value> = map;
    for token in parts {
        let token = token.replace("~1", "/").replace("~0", "~");
        let entry = cursor
            .entry(token)
            .or_insert_with(|| Value::Object(Map::new()));
        let Some(next) = entry.as_object_mut() else {
            return false;
        };
        cursor = next;
    }
    let last = last.replace("~1", "/").replace("~0", "~");
    match value {
        Some(value) => {
            cursor.insert(last, value);
            true
        }
        None => {
            cursor.remove(&last);
            true
        }
    }
}
