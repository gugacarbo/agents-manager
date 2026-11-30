use agents_manager_claude_accounts::{
    desktop_preferences::{
        apply::{ApplyLocations, DestinationStatus, Selection, StdWriter, apply_selection},
        projection::{
            Availability, Destination, FieldValue, FileVersion, FileVersionAnchor, PreviewItem,
            build_preview, read_json_strict,
        },
        registry::{self, Eligibility, FieldSpec},
        store::{OperationStatus, PreferenceStore},
        undo::{record_from_journal, undo_operation},
    },
    desktop_quotas::{DesktopQuotaError, source::ensure_closed},
};
use agents_manager_core::{config::detect_secrets, error::CoreError};
use directories::BaseDirs;
use serde::Serialize;
use specta::Type;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
};
use tauri::State;

use super::{
    claude_desktop_conversations::closed_lock,
    claude_desktop_quotas::{private_store, service},
};
use crate::desktop_preferences_state::{DesktopPreferencesState, Review};

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DesktopPreferencePreview {
    review_id: String,
    destinations: Vec<PreferenceDestination>,
    versions: Vec<PreferenceVersion>,
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
struct PreferenceDestination {
    destination_id: String,
    items: Vec<PreferenceItem>,
    reason: Option<String>,
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
struct PreferenceItem {
    field_id: String,
    current: String,
    proposed: String,
    availability: PreferenceAvailability,
    exception: bool,
    reason: Option<String>,
}

#[derive(Serialize, Type)]
#[serde(rename_all = "snake_case")]
enum PreferenceAvailability {
    Available,
    Unchanged,
    Blocked,
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
struct PreferenceVersion {
    profile_id: String,
    file: String,
    sha256: Option<String>,
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DesktopPreferenceApply {
    operation_id: String,
    destinations: Vec<PreferenceApplyDestination>,
}

#[derive(Serialize, Type)]
#[serde(rename_all = "camelCase")]
struct PreferenceApplyDestination {
    destination_id: String,
    status: PreferenceApplyStatus,
    applied: Vec<String>,
    stale: Vec<String>,
    conflicts: Vec<String>,
    reason: Option<String>,
}

#[derive(Serialize, Type)]
#[serde(rename_all = "snake_case")]
enum PreferenceApplyStatus {
    Applied,
    RolledBack,
    RecoveryPending,
    Rejected,
}

#[derive(Serialize, Type)]
pub struct DesktopPreferenceUndo {
    restored: Vec<String>,
    conflicts: Vec<String>,
}

fn io(message: &str) -> CoreError {
    CoreError::IoError {
        message: message.into(),
    }
}
fn invalid(message: &str) -> CoreError {
    CoreError::SyntaxError {
        message: message.into(),
    }
}
fn denied(message: &str) -> CoreError {
    CoreError::PermissionDenied {
        message: message.into(),
    }
}

fn quota_error(error: DesktopQuotaError) -> CoreError {
    match error {
        DesktopQuotaError::DesktopRunning => {
            denied("Claude Desktop is open. Close it completely and try again.")
        }
        DesktopQuotaError::IdentityMismatch => {
            denied("The Desktop profile no longer matches its linked account.")
        }
        DesktopQuotaError::Unauthenticated | DesktopQuotaError::NotLinked => {
            denied("Link the Desktop profile before using it.")
        }
        DesktopQuotaError::SourceIncompatible => {
            invalid("The Desktop profile configuration has an incompatible format.")
        }
        DesktopQuotaError::ProfileNotFound => CoreError::NotFound {
            target: "registered Desktop profile".into(),
        },
        _ => io("Desktop profile storage is unavailable."),
    }
}

fn store() -> Result<PreferenceStore, CoreError> {
    // Under the existing private-store guard, but never inside profiles/.
    Ok(PreferenceStore::new(private_store()?.join("preferences")))
}

fn verified_specs() -> Vec<FieldSpec> {
    registry::candidate_registry()
        .iter()
        .filter(|spec| spec.eligibility == Eligibility::Verified)
        .cloned()
        .collect()
}

fn real_directory(path: &Path) -> Result<(), CoreError> {
    if fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_dir()) {
        Ok(())
    } else {
        Err(io("The Desktop configuration directory is unavailable."))
    }
}

fn profile(id: &str, reference: bool) -> Result<(PathBuf, Option<String>), CoreError> {
    if id == "default" {
        if !reference {
            return Err(denied("The default installation is a read-only reference."));
        }
        let dirs = BaseDirs::new()
            .ok_or_else(|| io("The Desktop configuration directory is unavailable."))?;
        let dir = dirs.config_dir().join("Claude");
        real_directory(&dir)?;
        return Ok((dir, None));
    }
    let service = service().map_err(quota_error)?;
    let root = service.profile_dir(id).map_err(quota_error)?;
    let profiles = private_store()?.join("profiles");
    let mut dir = root;
    real_directory(&profiles)?;
    for component in ["xdg", "config", "Claude"] {
        dir.push(component);
        real_directory(&dir)?;
    }
    let identity = service.linked_identity(id).map_err(quota_error)?.id;
    let config = read_json_strict(&dir.join(registry::FILE_CONFIG))
        .map_err(|_| quota_error(DesktopQuotaError::SourceIncompatible))?;
    if config
        .get("lastKnownAccountUuid")
        .and_then(serde_json::Value::as_str)
        != Some(identity.as_str())
    {
        return Err(quota_error(DesktopQuotaError::IdentityMismatch));
    }
    Ok((dir, Some(identity)))
}

type ResolvedProfile = (PathBuf, Option<String>);

trait MutationEnvironment {
    type Lock;

    fn lock(&self) -> Result<Self::Lock, CoreError>;
    fn check_closed(&self) -> Result<(), CoreError>;
    fn profile(&self, id: &str, reference: bool) -> Result<ResolvedProfile, CoreError>;
    fn store(&self) -> Result<PreferenceStore, CoreError>;
}

struct DesktopEnvironment;

impl MutationEnvironment for DesktopEnvironment {
    type Lock = fs::File;

    fn lock(&self) -> Result<Self::Lock, CoreError> {
        closed_lock().map_err(quota_error)
    }

    fn check_closed(&self) -> Result<(), CoreError> {
        ensure_closed().map_err(quota_error)
    }

    fn profile(&self, id: &str, reference: bool) -> Result<ResolvedProfile, CoreError> {
        profile(id, reference)
    }

    fn store(&self) -> Result<PreferenceStore, CoreError> {
        store()
    }
}

fn safe_reason(reason: &str) -> &str {
    match reason {
        "destination exception" => "Destination exception.",
        "absent in reference" => "Absent in reference; local value stays unchanged.",
        "reference value is sensitive" | "literal credential detected in MCP server" => {
            "Reference contains a literal credential."
        }
        "destination MCP contains a literal credential" => {
            "Destination MCP may contain a literal credential or have an incompatible format."
        }
        "MCP server entry must be a JSON object" => "MCP server entry has an incompatible format.",
        _ => "Unsupported configuration value.",
    }
}

fn public_id(value: &str) -> String {
    if value.starts_with("mcp:") && !detect_secrets(value).is_empty() {
        "mcp:[redacted]".into()
    } else {
        value.into()
    }
}

fn summary(field: &str, value: &FieldValue, blocked: bool) -> String {
    if blocked {
        return "Hidden".into();
    }
    match value {
        FieldValue::Absent => "Not set".into(),
        FieldValue::Value(value) if field == "ui.theme" => match value.as_str() {
            Some(theme @ ("light" | "dark" | "system")) => theme.into(),
            _ => "Hidden".into(),
        },
        FieldValue::Value(value) => value.as_object().map_or_else(
            || "Hidden".into(),
            |object| {
                let args = object
                    .get("args")
                    .and_then(serde_json::Value::as_array)
                    .map_or(0, Vec::len);
                let env = object
                    .get("env")
                    .and_then(serde_json::Value::as_object)
                    .map_or(0, serde_json::Map::len);
                format!("MCP configuration (hidden; {args} arguments, {env} environment entries)")
            },
        ),
    }
}

fn public_item(item: &PreviewItem) -> PreferenceItem {
    let field_id = public_id(&item.field_id);
    let name_redacted = field_id != item.field_id;
    let sensitive = name_redacted
        || item.masked_proposed.is_some()
        || item.exception
        || item
            .reason
            .as_deref()
            .is_some_and(|reason| reason.contains("credential"));
    PreferenceItem {
        field_id,
        current: summary(&item.field_id, &item.current, sensitive),
        proposed: summary(&item.field_id, &item.proposed, sensitive),
        availability: match (name_redacted, item.availability) {
            (false, Availability::Available) => PreferenceAvailability::Available,
            (false, Availability::Unchanged) => PreferenceAvailability::Unchanged,
            _ => PreferenceAvailability::Blocked,
        },
        exception: item.exception,
        reason: if name_redacted {
            Some("Server name hidden because it may contain a credential.".into())
        } else {
            item.reason.as_deref().map(safe_reason).map(str::to_owned)
        },
    }
}

fn version(anchor: &FileVersionAnchor) -> PreferenceVersion {
    PreferenceVersion {
        profile_id: anchor.destination_id.clone(),
        file: anchor.file.clone(),
        sha256: match &anchor.version {
            FileVersion::Missing => None,
            FileVersion::Present { sha256 } => Some(sha256.clone()),
        },
    }
}

fn new_id() -> Result<String, CoreError> {
    let mut bytes = [0u8; 16];
    fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut bytes))
        .map_err(|_| io("Could not generate a preference review identifier."))?;
    use std::fmt::Write as _;
    let mut id = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(&mut id, "{byte:02x}")
            .map_err(|_| io("Could not format an operation identifier."))?;
    }
    Ok(id)
}

fn destination_id_valid(id: &str) -> bool {
    id.strip_prefix("p-").is_some_and(|suffix| {
        suffix.len() == 16 && suffix.bytes().all(|byte| byte.is_ascii_alphanumeric())
    })
}

fn matched_item<'a>(
    review: &'a Review,
    destination_id: &str,
    field_id: &str,
) -> Option<&'a PreviewItem> {
    if public_id(field_id) != field_id {
        return None;
    }
    review
        .projection
        .destinations
        .iter()
        .filter(|file| file.destination_id == destination_id)
        .flat_map(|file| &file.items)
        .find(|item| item.field_id == field_id)
}

fn mcp_shape_valid(path: &Path) -> bool {
    match read_json_strict(&path.join(registry::FILE_CLAUDE_DESKTOP_CONFIG)) {
        Ok(doc) => doc
            .get("mcpServers")
            .is_none_or(serde_json::Value::is_object),
        Err(CoreError::NotFound { .. }) => true,
        Err(_) => false,
    }
}

fn preference_format_valid(dir: &Path, file: &str) -> bool {
    if file == registry::FILE_CLAUDE_DESKTOP_CONFIG {
        return mcp_shape_valid(dir);
    }
    match read_json_strict(&dir.join(file)) {
        Ok(doc) => doc
            .get("userThemeMode")
            .is_none_or(|value| matches!(value.as_str(), Some("light" | "dark" | "system"))),
        // A removed file is a version change for the motor to report.
        Err(CoreError::NotFound { .. }) => true,
        Err(_) => false,
    }
}

#[tauri::command]
#[specta::specta]
pub async fn preview_claude_desktop_preferences(
    state: State<'_, DesktopPreferencesState>,
    reference_id: String,
    destination_ids: Vec<String>,
) -> Result<DesktopPreferencePreview, CoreError> {
    let (response, review) = tauri::async_runtime::spawn_blocking(move || {
        let _lock = closed_lock().map_err(quota_error)?;
        let ids: BTreeSet<_> = destination_ids.into_iter().collect();
        if ids.is_empty()
            || ids.len() > 128
            || ids.contains(&reference_id)
            || ids.iter().any(|id| !destination_id_valid(id))
        {
            return Err(invalid(
                "Choose distinct registered profiles as destinations.",
            ));
        }
        let (reference_dir, reference_identity) = profile(&reference_id, true)?;
        let invalid_reference_theme =
            match read_json_strict(&reference_dir.join(registry::FILE_CONFIG)) {
                Ok(doc) => {
                    !doc.is_object()
                        || doc.get("userThemeMode").is_some_and(|value| {
                            !matches!(value.as_str(), Some("light" | "dark" | "system"))
                        })
                }
                Err(CoreError::NotFound { .. }) => false,
                Err(_) => true,
            };
        let mut identities = BTreeMap::from([(reference_id.clone(), reference_identity)]);
        let mut destinations = Vec::new();
        let mut blocked_destinations = BTreeMap::new();
        let mut invalid_mcp = BTreeSet::new();
        for id in &ids {
            match profile(id, false) {
                Ok((dir, identity)) => {
                    if !mcp_shape_valid(&dir) {
                        invalid_mcp.insert(id.clone());
                    }
                    identities.insert(id.clone(), identity);
                    destinations.push(Destination {
                        id: id.clone(),
                        dir,
                    });
                }
                Err(error) => {
                    blocked_destinations.insert(id.clone(), error.to_string());
                }
            }
        }
        let store = store()?;
        let exceptions = store
            .load_exceptions()
            .map_err(|_| io("Could not read destination exceptions."))?;
        let mut projection = build_preview(
            &Destination {
                id: reference_id,
                dir: reference_dir,
            },
            &destinations,
            &exceptions,
            &verified_specs(),
        )
        .map_err(|_| {
            invalid("The reference configuration is unreadable or has an incompatible format.")
        })?;
        for file in &mut projection.destinations {
            if file.file == registry::FILE_CLAUDE_DESKTOP_CONFIG
                && invalid_mcp.contains(&file.destination_id)
            {
                file.read_error = Some("incompatible format".into());
                for item in &mut file.items {
                    item.availability = Availability::Blocked;
                    item.reason = Some("MCP server entry must be a JSON object".into());
                }
            }
        }
        let response = DesktopPreferencePreview {
            review_id: new_id()?,
            destinations: ids
                .into_iter()
                .map(|id| {
                    let files = || {
                        projection
                            .destinations
                            .iter()
                            .filter(|file| file.destination_id == id)
                    };
                    let warnings = files()
                        .filter_map(|file| {
                            file.read_error.as_ref().map(|error| {
                                let reason = if error == "file missing" {
                                    "not found"
                                } else {
                                    "unreadable or incompatible"
                                };
                                format!("{}: {reason}.", file.file)
                            })
                        })
                        .collect::<Vec<_>>();
                    PreferenceDestination {
                        destination_id: id.clone(),
                        items: {
                            let mut items: Vec<_> = files()
                                .flat_map(|file| &file.items)
                                .map(public_item)
                                .collect();
                            if invalid_reference_theme
                                && !blocked_destinations.contains_key(&id)
                                && !items.iter().any(|item| item.field_id == "ui.theme")
                            {
                                items.push(PreferenceItem {
                                    field_id: "ui.theme".into(),
                                    current: "Not available".into(),
                                    proposed: "Hidden".into(),
                                    availability: PreferenceAvailability::Blocked,
                                    exception: false,
                                    reason: Some(
                                        "Reference theme has an incompatible format.".into(),
                                    ),
                                });
                            }
                            items
                        },
                        reason: blocked_destinations
                            .get(&id)
                            .cloned()
                            .or_else(|| (!warnings.is_empty()).then(|| warnings.join(" "))),
                    }
                })
                .collect(),
            versions: projection
                .reference_file_versions
                .iter()
                .chain(&projection.file_versions)
                .map(version)
                .collect(),
        };
        ensure_closed().map_err(quota_error)?;
        Ok((
            response,
            Review {
                projection,
                identities,
                blocked_destinations,
            },
        ))
    })
    .await
    .map_err(|_| io("Preference preview did not complete."))??;
    state.issue(response.review_id.clone(), review)?;
    Ok(response)
}

#[tauri::command]
#[specta::specta]
pub async fn set_claude_desktop_preference_exception(
    state: State<'_, DesktopPreferencesState>,
    review_id: String,
    destination_id: String,
    field_id: String,
    enabled: bool,
) -> Result<(), CoreError> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        set_exception(
            &state,
            &review_id,
            destination_id,
            field_id,
            enabled,
            &DesktopEnvironment,
        )
    })
    .await
    .map_err(|_| io("Saving the exception did not complete."))?
}

fn set_exception(
    state: &DesktopPreferencesState,
    review_id: &str,
    destination_id: String,
    field_id: String,
    enabled: bool,
    env: &impl MutationEnvironment,
) -> Result<(), CoreError> {
    let review = state.snapshot(review_id)?;
    let _lock = env.lock()?;
    let item = matched_item(&review, &destination_id, &field_id)
        .ok_or_else(|| invalid("Choose a preference from this destination's current preview."))?;
    let (dir, identity) = env.profile(&destination_id, false)?;
    if review.identities.get(&destination_id) != Some(&identity) {
        return Err(CoreError::ExternalConflict);
    }
    if !preference_format_valid(&dir, &item.file) {
        return Err(quota_error(DesktopQuotaError::SourceIncompatible));
    }
    let store = env.store()?;
    let mut exceptions = store
        .load_exceptions()
        .map_err(|_| io("Could not read destination exceptions."))?;
    let fields = exceptions.entry(destination_id).or_default();
    fields.retain(|field| field != &field_id);
    if enabled {
        fields.push(field_id);
    }
    env.check_closed()?;
    state.consume(&review)?;
    store
        .save_exceptions(&exceptions)
        .map_err(|_| io("Could not save the destination exception."))
}

// The motor's undo finalizer looks up by operation id alone. Give each destination
// its own journal key while keeping one batch id on the wire.
fn journal_id(batch_id: &str, destination_id: &str) -> String {
    format!("{batch_id}-{destination_id}")
}

fn rejected(
    destination_id: String,
    reason: String,
    stale: Vec<String>,
) -> PreferenceApplyDestination {
    PreferenceApplyDestination {
        destination_id,
        status: PreferenceApplyStatus::Rejected,
        applied: vec![],
        stale,
        conflicts: vec![],
        reason: Some(reason),
    }
}

#[tauri::command]
#[specta::specta]
pub async fn apply_claude_desktop_preferences(
    state: State<'_, DesktopPreferencesState>,
    review_id: String,
    selection: Selection,
) -> Result<DesktopPreferenceApply, CoreError> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        apply_preferences(&state, &review_id, selection, &DesktopEnvironment)
    })
    .await
    .map_err(|_| io("Preference application outcome could not be confirmed."))?
}

fn apply_preferences(
    state: &DesktopPreferencesState,
    review_id: &str,
    selection: Selection,
    env: &impl MutationEnvironment,
) -> Result<DesktopPreferenceApply, CoreError> {
    let review = state.snapshot(review_id)?;
    let _lock = env.lock()?;
    if selection.is_empty()
        || selection.iter().any(|(id, fields)| {
            fields.is_empty()
                || (!review.blocked_destinations.contains_key(id)
                    && fields.iter().any(|field| {
                        matched_item(&review, id, field)
                            .is_none_or(|item| item.availability != Availability::Available)
                    }))
        })
    {
        return Err(invalid(
            "Select only eligible items from the current preview.",
        ));
    }
    let (reference_dir, reference_identity) = env.profile(&review.projection.reference, true)?;
    if review.identities.get(&review.projection.reference) != Some(&reference_identity) {
        return Err(CoreError::ExternalConflict);
    }
    let store = env.store()?;
    let exceptions = store
        .load_exceptions()
        .map_err(|_| io("Could not read destination exceptions."))?;
    let journals = store
        .list_journals()
        .map_err(|_| io("Could not inspect preference recovery records."))?;
    let operation_id = new_id()?;
    let specs = verified_specs();
    let mut started = false;
    let mut destinations = Vec::new();
    for (id, mut fields) in selection {
        fields.sort_unstable();
        fields.dedup();
        if let Some(reason) = review.blocked_destinations.get(&id) {
            destinations.push(rejected(id, reason.clone(), vec![]));
            continue;
        }
        if journals.iter().any(|journal| {
            journal.destination_id == id && journal.status == OperationStatus::RecoveryPending
        }) {
            let mut pending = rejected(
                id,
                "Resolve the pending recovery before applying settings again.".into(),
                vec![],
            );
            pending.status = PreferenceApplyStatus::RecoveryPending;
            destinations.push(pending);
            continue;
        }
        let (dir, identity) = match env.profile(&id, false) {
            Ok(profile) => profile,
            Err(error) => {
                destinations.push(rejected(id, error.to_string(), fields));
                continue;
            }
        };
        if review.identities.get(&id) != Some(&identity)
            || exceptions
                .get(&id)
                .is_some_and(|blocked| fields.iter().any(|field| blocked.contains(field)))
        {
            destinations.push(rejected(
                id,
                "The destination account or exceptions changed. Create a new preview.".into(),
                fields,
            ));
            continue;
        }
        // Check each selected file once. Compatible edits still reach the
        // motor, which owns version checks and journal/rollback handling.
        let mut formats = BTreeMap::new();
        let (fields, malformed): (Vec<_>, Vec<_>) = fields.into_iter().partition(|field| {
            matched_item(&review, &id, field).is_some_and(|item| {
                *formats.entry(item.file.clone()).or_insert_with(|| {
                    preference_format_valid(&reference_dir, &item.file)
                        && preference_format_valid(&dir, &item.file)
                })
            })
        });
        let format_reason = "A selected preference file has an incompatible format.";
        if fields.is_empty() {
            destinations.push(rejected(id, format_reason.into(), malformed));
            continue;
        }
        let locations = ApplyLocations {
            reference_dir: reference_dir.clone(),
            destinations: BTreeMap::from([(id.clone(), dir)]),
        };
        let selection = BTreeMap::from([(id.clone(), fields)]);
        let journal = journal_id(&operation_id, &id);
        if let Err(error) = env.check_closed() {
            destinations.push(rejected(id, error.to_string(), malformed));
            continue;
        }
        if !started {
            state.consume(&review)?;
            started = true;
        }
        let result = apply_selection(
            &review.projection,
            &selection,
            &locations,
            &specs,
            &store,
            &StdWriter,
            &journal,
        );
        if let Ok(result) = result
            && let Some(mut outcome) = result.destinations.into_iter().next()
        {
            let reason = (!malformed.is_empty()).then(|| format_reason.to_owned());
            outcome.stale.extend(malformed);
            destinations.push(PreferenceApplyDestination {
                destination_id: outcome.destination_id,
                status: match outcome.status {
                    DestinationStatus::Applied => PreferenceApplyStatus::Applied,
                    DestinationStatus::RolledBack => PreferenceApplyStatus::RolledBack,
                    DestinationStatus::RecoveryPending => PreferenceApplyStatus::RecoveryPending,
                    DestinationStatus::Rejected => PreferenceApplyStatus::Rejected,
                },
                applied: outcome.applied,
                stale: outcome.stale,
                conflicts: outcome.conflicts,
                reason,
            });
        } else {
            let mut pending = rejected(id, "The write or journal outcome could not be confirmed. Inspect this destination before retrying.".into(), malformed);
            pending.status = PreferenceApplyStatus::RecoveryPending;
            destinations.push(pending);
        }
    }
    Ok(DesktopPreferenceApply {
        operation_id,
        destinations,
    })
}

#[tauri::command]
#[specta::specta]
pub async fn undo_claude_desktop_preferences(
    operation_id: String,
    destination_id: String,
) -> Result<DesktopPreferenceUndo, CoreError> {
    tauri::async_runtime::spawn_blocking(move || {
        let _lock = closed_lock().map_err(quota_error)?;
        if operation_id.len() != 32 || !operation_id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(invalid("Invalid preference operation identifier."));
        }
        let (dir, _) = profile(&destination_id, false)?;
        let store = store()?;
        let journal = store
            .list_journals()
            .map_err(|_| io("Could not read preference operations."))?
            .into_iter()
            .find(|journal| {
                journal.operation_id == journal_id(&operation_id, &destination_id)
                    && journal.destination_id == destination_id
                    && journal.status == OperationStatus::Applied
            })
            .ok_or_else(|| CoreError::NotFound {
                target: "undoable preference operation for this destination".into(),
            })?;
        let record = record_from_journal(&journal);
        let outcome = undo_operation(&record, &dir, &store, &verified_specs())
            .map_err(|_| io("Could not confirm the preference undo outcome."))?;
        Ok(DesktopPreferenceUndo {
            restored: outcome.restored.iter().map(|id| public_id(id)).collect(),
            conflicts: outcome.conflicts.iter().map(|id| public_id(id)).collect(),
        })
    })
    .await
    .map_err(|_| io("Preference undo outcome could not be confirmed."))?
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;
    use std::cell::Cell;

    const DESTINATION: &str = "p-0000000000000001";
    const REVIEW: &str = "current";

    struct Fixture {
        root: tempfile::TempDir,
        closed: Cell<bool>,
        state: DesktopPreferencesState,
    }

    impl MutationEnvironment for Fixture {
        type Lock = ();

        fn lock(&self) -> Result<(), CoreError> {
            self.check_closed()
        }

        fn check_closed(&self) -> Result<(), CoreError> {
            if self.closed.get() {
                Ok(())
            } else {
                Err(quota_error(DesktopQuotaError::DesktopRunning))
            }
        }

        fn profile(&self, id: &str, reference: bool) -> Result<ResolvedProfile, CoreError> {
            let dir = self.root.path().join(id);
            real_directory(&dir)?;
            Ok((dir, (!reference).then(|| "test-account".into())))
        }

        fn store(&self) -> Result<PreferenceStore, CoreError> {
            Ok(PreferenceStore::new(self.root.path().join("store")))
        }
    }

    impl Fixture {
        fn new() -> Self {
            let fixture = Self {
                root: tempfile::tempdir().expect("temporary profile root"),
                closed: Cell::new(true),
                state: DesktopPreferencesState::default(),
            };
            let profiles = [
                Destination {
                    id: "default".into(),
                    dir: fixture.root.path().join("default"),
                },
                Destination {
                    id: DESTINATION.into(),
                    dir: fixture.root.path().join(DESTINATION),
                },
            ];
            for (profile, theme) in profiles.iter().zip(["dark", "light"]) {
                fs::create_dir(&profile.dir).expect("temporary profile directory");
                fs::write(
                    profile.dir.join(registry::FILE_CONFIG),
                    format!(r#"{{"userThemeMode":"{theme}"}}"#),
                )
                .expect("temporary profile config");
            }
            let projection = build_preview(
                &profiles[0],
                &profiles[1..],
                &BTreeMap::new(),
                &verified_specs(),
            )
            .expect("review temporary profiles");
            fixture
                .state
                .issue(
                    REVIEW.into(),
                    Review {
                        projection,
                        identities: BTreeMap::from([
                            ("default".into(), None),
                            (DESTINATION.into(), Some("test-account".into())),
                        ]),
                        blocked_destinations: BTreeMap::new(),
                    },
                )
                .expect("issue review");
            fixture
        }

        fn target_config(&self) -> PathBuf {
            self.root
                .path()
                .join(DESTINATION)
                .join(registry::FILE_CONFIG)
        }

        fn apply(&self, id: &str) -> Result<DesktopPreferenceApply, CoreError> {
            apply_preferences(
                &self.state,
                id,
                BTreeMap::from([(DESTINATION.into(), vec!["ui.theme".into()])]),
                self,
            )
        }

        fn exception(&self, id: &str) -> Result<(), CoreError> {
            set_exception(
                &self.state,
                id,
                DESTINATION.into(),
                "ui.theme".into(),
                true,
                self,
            )
        }
    }

    #[test]
    fn apply_retries_after_preflight_without_reusing_a_consumed_review() {
        let fixture = Fixture::new();
        fixture.closed.set(false);
        assert!(matches!(
            fixture.apply("invalid"),
            Err(CoreError::NotFound { .. })
        ));
        assert!(matches!(
            fixture.apply(REVIEW),
            Err(CoreError::PermissionDenied { .. })
        ));
        fixture.closed.set(true);

        let file = fixture.target_config();
        fs::write(&file, "not json").expect("invalidate configuration format");
        let result = fixture
            .apply(REVIEW)
            .expect("malformed destination reported separately");
        assert!(matches!(
            result.destinations[0].status,
            PreferenceApplyStatus::Rejected
        ));
        fs::write(&file, r#"{"userThemeMode":"light"}"#).expect("restore reviewed config");
        let result = fixture.apply(REVIEW).expect("retry same review");
        assert_eq!(result.destinations[0].applied, ["ui.theme"]);
        assert_eq!(
            read_json_strict(&file).expect("read applied config")["userThemeMode"],
            "dark"
        );
        assert!(matches!(
            fixture.apply(REVIEW),
            Err(CoreError::NotFound { .. })
        ));
    }

    #[test]
    fn exception_retries_after_preflight_without_reusing_a_consumed_review() {
        let fixture = Fixture::new();
        fixture.closed.set(false);
        assert!(matches!(
            fixture.exception("invalid"),
            Err(CoreError::NotFound { .. })
        ));
        assert!(matches!(
            fixture.exception(REVIEW),
            Err(CoreError::PermissionDenied { .. })
        ));
        fixture.closed.set(true);

        let file = fixture.target_config();
        fs::write(&file, "not json").expect("invalidate configuration format");
        assert!(matches!(
            fixture.exception(REVIEW),
            Err(CoreError::SyntaxError { .. })
        ));
        fs::write(&file, r#"{"userThemeMode":"light"}"#).expect("restore reviewed config");
        fixture.exception(REVIEW).expect("retry same review");
        let exceptions = fixture
            .store()
            .expect("store")
            .load_exceptions()
            .expect("exceptions");
        assert_eq!(exceptions[DESTINATION], ["ui.theme"]);
        assert!(matches!(
            fixture.exception(REVIEW),
            Err(CoreError::NotFound { .. })
        ));
    }
}
