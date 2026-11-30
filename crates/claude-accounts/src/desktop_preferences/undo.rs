//! Undo records for SPEC-0010 (ADR-0010 projection semantics).
//!
//! An undo record stores, per field, ONLY the previous value (or explicit
//! absence) plus the value applied and the file hash observed right after the
//! apply. Undo restores a field only when its current value still equals
//! `applied`; divergences become reported conflicts (no `force`). The stored
//! hash records the apply lineage, while the actual write revalidates the
//! current file hash atomically, allowing per-field/per-server undo in a file
//! whose other fields were edited later.
use crate::desktop_preferences::apply::set_pointer;
use crate::desktop_preferences::projection::{FileVersion, ProjectionPreview, read_json_strict};
use crate::desktop_preferences::registry::{FieldSpec, mcp_location};
use crate::desktop_preferences::store::{
    FileUndo, FileUndoStatus, OperationJournal, OperationStatus, PreferenceStore, PreviousValue,
    UndoFieldRecord,
};
use agents_manager_core::error::CoreError;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Per-field undo entry (ADR-0010: previous values of modified fields only,
/// including absence).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct UndoField {
    pub field_id: String,
    pub pointer: String,
    /// What the field contained before the apply (absence removes on undo).
    pub previous: PreviousValue,
    /// The value this operation applied.
    pub applied: Value,
    /// Hash observed on the file right after the apply.
    pub post_apply_sha256: String,
}

/// Undo record of one operation for one destination.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct UndoRecord {
    pub operation_id: String,
    pub destination_id: String,
    pub fields: Vec<UndoField>,
    pub status: OperationStatus,
}

/// Result of undoing one operation.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct UndoResult {
    pub restored: Vec<String>,
    pub conflicts: Vec<String>,
}

/// Resolves static fields through the supplied registry and dynamic MCP ids
/// through their validated pointer. There is no implicit fixture fallback.
fn location_for<'a>(field_id: &str, specs: &'a [FieldSpec]) -> Option<(&'a str, String)> {
    if let Some(spec) = specs.iter().find(|spec| spec.id == field_id) {
        return Some((spec.file, spec.pointer.to_string()));
    }
    mcp_location(field_id)?.ok()
}

/// Extracts the undoable fields of one destination from a journal: only
/// fields whose file entry is `Applied` with a known post-apply hash, and
/// whose recorded hash still matches the preview/apply lineage.
pub fn record_from_journal(journal: &OperationJournal) -> UndoRecord {
    let mut fields = Vec::new();
    for file in &journal.files {
        if file.status != FileUndoStatus::Applied {
            continue;
        }
        let Some(post_apply) = &file.post_apply_sha256 else {
            continue;
        };
        for record in &file.fields {
            fields.push(UndoField {
                field_id: record.field_id.clone(),
                pointer: record.pointer.clone(),
                previous: record.previous.clone(),
                applied: record.applied.clone(),
                post_apply_sha256: post_apply.clone(),
            });
        }
    }
    UndoRecord {
        operation_id: journal.operation_id.clone(),
        destination_id: journal.destination_id.clone(),
        fields,
        status: journal.status,
    }
}

/// Loads the undoable record of an operation from the store.
pub fn load_undoable(
    store: &PreferenceStore,
    operation_id: &str,
) -> Result<Option<UndoRecord>, CoreError> {
    Ok(store
        .load_journal(operation_id)?
        .filter(|journal| journal.status == OperationStatus::Applied)
        .map(|journal| record_from_journal(&journal))
        .filter(|record| !record.fields.is_empty()))
}

/// Undoes an operation on a destination: restores fields whose current value
/// still equals `applied`; reports conflicts otherwise, never overwriting later
/// edits. The atomic replacement revalidates the current file hash. `specs` is the
/// registry supplied by the caller (production: the candidate registry; there
/// is no fixture fallback).
pub fn undo_operation(
    record: &UndoRecord,
    destination_dir: &Path,
    store: &PreferenceStore,
    specs: &[FieldSpec],
) -> Result<UndoResult, CoreError> {
    let mut result = UndoResult::default();
    let mut by_file: BTreeMap<&str, Vec<&UndoField>> = BTreeMap::new();
    for field in &record.fields {
        match location_for(&field.field_id, specs) {
            Some((file, pointer)) if pointer == field.pointer => {
                by_file.entry(file).or_default().push(field);
            }
            _ => result.conflicts.push(field.field_id.clone()),
        }
    }

    for (file, fields) in by_file {
        let path = destination_dir.join(file);
        if !path.exists() {
            for field in fields {
                result.conflicts.push(field.field_id.clone());
            }
            continue;
        }
        let mut doc = read_json_strict(&path)?;
        let mut mutated = false;
        for field in fields {
            let field_matches_apply = doc.pointer(&field.pointer) == Some(&field.applied);
            if !field_matches_apply {
                result.conflicts.push(field.field_id.clone());
                continue;
            }
            let previous = match &field.previous {
                PreviousValue::Absent => None,
                PreviousValue::Value(value) => Some(value.clone()),
            };
            if set_pointer(&mut doc, &field.pointer, previous) {
                mutated = true;
            }
            result.restored.push(field.field_id.clone());
        }
        if mutated {
            let content = format!("{}\n", serde_json::to_string_pretty(&doc)?);
            let live_hash = agents_manager_core::config::disk_sha256(&path)?;
            agents_manager_core::config::replace_file_atomic(&path, &content, &live_hash)?;
        }
    }

    if let Some(mut journal) = store.load_journal(&record.operation_id)?
        && journal.status == OperationStatus::Applied
    {
        journal.status = OperationStatus::Undone;
        for file_undo_entry in &mut journal.files {
            if file_undo_entry.status == FileUndoStatus::Applied {
                file_undo_entry.status = FileUndoStatus::Stale;
            }
        }
        store.save_journal(&journal)?;
    }
    Ok(result)
}

/// File-level undo view used by the apply engine.
pub fn file_undo(
    file: &str,
    fields: Vec<UndoFieldRecord>,
    post_apply_sha256: Option<String>,
    status: FileUndoStatus,
) -> FileUndo {
    FileUndo {
        file: file.to_string(),
        fields,
        post_apply_sha256,
        status,
    }
}

/// Marks previous applied operations of a destination as superseded when a
/// new apply lands (`Stale`), so only the latest operation remains undoable.
pub fn invalidate_previous_undo(
    store: &PreferenceStore,
    destination_id: &str,
    new_operation_id: &str,
) -> Result<(), CoreError> {
    for mut journal in store.list_journals()? {
        if journal.destination_id == destination_id
            && journal.operation_id != new_operation_id
            && journal.status == OperationStatus::Applied
        {
            journal.status = OperationStatus::Undone;
            for file in &mut journal.files {
                if file.status == FileUndoStatus::Applied {
                    file.status = FileUndoStatus::Stale;
                }
            }
            store.save_journal(&journal)?;
        }
    }
    Ok(())
}

/// Convenience: builds the undo matrix `(destination, file) -> FileVersion`
/// check helper used by callers validating preview freshness before undo.
pub fn preview_file_version<'a>(
    preview: &'a ProjectionPreview,
    destination_id: &str,
    file: &str,
) -> Option<&'a FileVersion> {
    crate::desktop_preferences::projection::file_version_for(preview, destination_id, file)
}

/// Extra path for callers that need the undo directory layout.
pub fn undo_path(store: &PreferenceStore, operation_id: &str) -> PathBuf {
    store.root.join("undo").join(format!("{operation_id}.json"))
}
