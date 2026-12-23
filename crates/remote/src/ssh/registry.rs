//! SSH environment registry: load, validate, save and remove entries.
use std::{
    fs,
    io::Write,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

use agents_manager_core::{
    domain::{SshEnvironment, SshEnvironmentDraft, SshErrorKind},
    error::CoreError,
};
use sha2::{Digest, Sha256};

use super::{error, validate};

/// Lists the usable environments. An entry that fails validation (or repeats
/// an id) is logged and skipped, so one bad entry never hides the others.
pub fn list_environments(registry: &Path) -> Result<Vec<SshEnvironment>, CoreError> {
    match fs::read(registry) {
        Ok(bytes) => {
            let values: Vec<serde_json::Value> = serde_json::from_slice(&bytes)?;
            Ok(usable_entries(values))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(e.into()),
    }
}

/// Strict load used before any write: a corrupt registry is refused wholesale,
/// so saving can never silently drop an invalid sibling entry.
fn load_strict(registry: &Path) -> Result<Vec<SshEnvironment>, CoreError> {
    match fs::read(registry) {
        Ok(bytes) => {
            let items: Vec<SshEnvironment> = serde_json::from_slice(&bytes)?;
            validate_registry_entries(&items)?;
            Ok(items)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(e.into()),
    }
}

/// Keeps the well-formed, unique entries and logs each discarded one.
fn usable_entries(values: Vec<serde_json::Value>) -> Vec<SshEnvironment> {
    let mut seen = std::collections::HashSet::new();
    let mut kept = Vec::new();
    for (index, value) in values.into_iter().enumerate() {
        let described = registry_entry_id(&value)
            .map(|id| format!("id {id:?}"))
            .unwrap_or_else(|| format!("entry #{index}"));
        match serde_json::from_value::<SshEnvironment>(value) {
            Ok(entry) if entry_is_well_formed(&entry) && seen.insert(entry.id.clone()) => {
                kept.push(entry);
            }
            _ => eprintln!("Skipping invalid SSH environment registry {described}."),
        }
    }
    kept
}

fn entry_is_well_formed(entry: &SshEnvironment) -> bool {
    entry.id.trim() == entry.id
        && !entry.id.is_empty()
        && entry.id.len() <= 255
        && !entry.id.chars().any(char::is_control)
        && validate(&SshEnvironmentDraft {
            name: entry.name.clone(),
            connection: entry.connection.clone(),
        })
        .is_ok()
}

fn registry_error(message: &str) -> CoreError {
    error(SshErrorKind::InvalidInput, message)
}

/// Quarantines a hand-edited/corrupt registry by refusing it wholesale with a
/// visible error: invalid entries and duplicate ids would otherwise make
/// lookups silently pick the first match and removals delete several entries.
fn validate_registry_entries(items: &[SshEnvironment]) -> Result<(), CoreError> {
    let mut seen = std::collections::HashSet::new();
    for item in items {
        if item.id.trim() != item.id
            || item.id.is_empty()
            || item.id.len() > 255
            || item.id.chars().any(char::is_control)
            || !seen.insert(item.id.clone())
        {
            return Err(registry_error(
                "The SSH environment registry contains invalid or duplicate entries. \
                 Fix or remove the registry file and try again.",
            ));
        }
        validate(&SshEnvironmentDraft {
            name: item.name.clone(),
            connection: item.connection.clone(),
        })
        .map_err(|_| {
            registry_error(
                "The SSH environment registry contains an invalid entry. \
                 Fix or remove the registry file and try again.",
            )
        })?;
    }
    Ok(())
}

fn store<T: serde::Serialize>(registry: &Path, items: &[T]) -> Result<(), CoreError> {
    let parent = registry
        .parent()
        .ok_or_else(|| error(SshErrorKind::InvalidInput, "Invalid registry path."))?;
    fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(&serde_json::to_vec_pretty(items)?)?;
    temp.as_file().sync_all()?;
    temp.persist(registry)
        .map_err(|e| CoreError::from(e.error))?;
    Ok(())
}

pub fn save_environment(
    registry: &Path,
    id: Option<&str>,
    draft: &SshEnvironmentDraft,
) -> Result<SshEnvironment, CoreError> {
    validate(draft)?;
    let mut items = load_strict(registry)?;
    let id = if let Some(id) = id {
        if !items.iter().any(|e| e.id == id) {
            return Err(CoreError::NotFound { target: id.into() });
        }
        id.to_owned()
    } else {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| error(SshErrorKind::Protocol, "System clock unavailable."))?
            .as_nanos();
        format!(
            "{:x}",
            Sha256::digest(format!("{nanos}-{}", draft.name).as_bytes())
        )
    };
    let env = SshEnvironment {
        id,
        name: draft.name.clone(),
        connection: draft.connection.clone(),
    };
    // Refuse a second registration of the same destination (a different name
    // for the same target only multiplies ssh processes on list/open).
    if items
        .iter()
        .any(|item| item.id != env.id && item.connection == env.connection)
    {
        return Err(error(
            SshErrorKind::InvalidInput,
            "An environment with the same SSH destination already exists.",
        ));
    }
    // Replace in place on edit so registration order is stable.
    match items.iter().position(|item| item.id == env.id) {
        Some(index) => items[index] = env.clone(),
        None => items.push(env.clone()),
    }
    store(registry, &items)?;
    Ok(env)
}

/// Raw registry entries, one JSON value per entry. Removal works on this
/// per-entry view so a single corrupt entry never blocks deleting another.
fn read_registry_values(registry: &Path) -> Result<Vec<serde_json::Value>, CoreError> {
    match fs::read(registry) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| {
            registry_error(
                "The SSH environment registry file is not a JSON array; \
                 it cannot be edited per-entry. Fix the registry file and try again.",
            )
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(e.into()),
    }
}

fn registry_entry_id(value: &serde_json::Value) -> Option<&str> {
    value.get("id").and_then(serde_json::Value::as_str)
}

pub fn remove_environment(registry: &Path, id: &str) -> Result<(), CoreError> {
    // Removal tolerates invalid sibling entries: match by raw `id` and keep
    // every other entry verbatim, so a fixable entry is never discarded.
    // Listing/saving still refuse a corrupt registry wholesale.
    let values = read_registry_values(registry)?;
    let matches = values
        .iter()
        .filter(|value| registry_entry_id(value) == Some(id))
        .count();
    // Listing shows only the first well-formed entry with an id, so removing every match
    // would delete environments the user never saw. Refuse instead.
    if matches > 1 {
        return Err(registry_error(
            "More than one SSH environment shares this id; fix the registry file and try again.",
        ));
    }
    if matches == 0 {
        return Err(CoreError::NotFound { target: id.into() });
    }
    let remaining: Vec<serde_json::Value> = values
        .into_iter()
        .filter(|value| registry_entry_id(value) != Some(id))
        .collect();
    store(registry, &remaining)
}
