//! Library writes and deletions, guarded by the digest of what the caller saw.

use std::path::Path;

use agents_manager_core::{
    domain::{AgentKind, ConfigCategory, SshEnvironmentDraft},
    error::CoreError,
    library::ImportSkillFile,
};
use serde::Deserialize;

use super::{
    MAX_REMOTE_PAYLOAD_BYTES, Session, encode_aux_payload, hash, resolve_expected_root,
    validate_library_rel_path, validate_remote_root_path,
};
use crate::ssh::SshTransport;

/// Display name recorded in the remote `index.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteIndexName {
    pub id: String,
    pub category: ConfigCategory,
    pub agent: Option<AgentKind>,
    pub name: String,
}

#[derive(Debug, Clone)]
pub struct RemoteLibraryWrite<'a> {
    pub rel_path: &'a str,
    pub content: &'a str,
    /// `None` keeps the remote auxiliaries; `Some` replaces the whole set.
    pub aux_files: Option<&'a [ImportSkillFile]>,
    pub executables: &'a [String],
    /// Digest of what is being replaced: the skill fingerprint when the
    /// auxiliaries are replaced, the main file's sha256 otherwise, and `None`
    /// for an item that must not exist yet.
    pub expected_sha256: Option<&'a str>,
    pub index_name: Option<RemoteIndexName>,
}

#[derive(Deserialize)]
struct WriteResponse {
    path: String,
    sha256: String,
}

#[derive(Deserialize)]
struct DeleteResponse {
    deleted: bool,
}

pub fn write_remote_library_item(
    transport: &SshTransport,
    draft: &SshEnvironmentDraft,
    remote_path: &str,
    write: &RemoteLibraryWrite<'_>,
) -> Result<String, CoreError> {
    validate_remote_root_path(remote_path)?;
    let is_skill = validate_library_rel_path(write.rel_path)?;
    if write.content.len() > MAX_REMOTE_PAYLOAD_BYTES {
        return Err(CoreError::IoError {
            message: "Remote content exceeds size limit.".into(),
        });
    }
    let aux_payload = write
        .aux_files
        .map(|files| encode_aux_payload(Some(files), write.executables, is_skill))
        .transpose()?;
    let index_entry = write.index_name.as_ref().map(|entry| {
        serde_json::json!({
            "id": entry.id,
            "category": entry.category,
            "agent": entry.agent,
            "name": entry.name,
        })
    });
    let mut session = Session::start(transport, draft)?;
    let expected_root = resolve_expected_root(&session.hello.home, remote_path)?;
    let value = session.request(
        &serde_json::json!({
            "op": "library_source_write",
            "root_path": remote_path,
            "rel_path": write.rel_path,
            "content": write.content,
            "aux_files": aux_payload,
            "expected_sha256": write.expected_sha256,
            "index_entry": index_entry,
        }),
        true,
    )?;
    let parsed: WriteResponse =
        serde_json::from_value(value).map_err(|_| CoreError::RemoteUnconfirmed)?;
    if Path::new(&parsed.path) != expected_root.join(write.rel_path) {
        return Err(CoreError::RemoteDestinationChanged);
    }
    if parsed.sha256 != hash(write.content.as_bytes()) {
        return Err(CoreError::RemoteUnconfirmed);
    }
    Ok(parsed.sha256)
}

/// Deletes an item, refusing when its main file no longer matches
/// `expected_sha256` or, for a skill, when its tree no longer matches
/// `expected_tree_sha256` (the fingerprint of what the caller backed up).
pub fn delete_remote_library_item(
    transport: &SshTransport,
    draft: &SshEnvironmentDraft,
    remote_path: &str,
    rel_path: &str,
    expected_sha256: &str,
    expected_tree_sha256: Option<&str>,
) -> Result<(), CoreError> {
    validate_remote_root_path(remote_path)?;
    validate_library_rel_path(rel_path)?;
    let mut session = Session::start(transport, draft)?;
    let value = session.request(
        &serde_json::json!({
            "op": "library_source_delete",
            "root_path": remote_path,
            "rel_path": rel_path,
            "expected_sha256": expected_sha256,
            "expected_tree_sha256": expected_tree_sha256,
        }),
        true,
    )?;
    let parsed: DeleteResponse =
        serde_json::from_value(value).map_err(|_| CoreError::RemoteUnconfirmed)?;
    if !parsed.deleted {
        return Err(CoreError::NotFound {
            target: rel_path.to_owned(),
        });
    }
    Ok(())
}
