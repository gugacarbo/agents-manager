//! Read and conditional write of one sync target on the remote host.

use std::path::Path;

use agents_manager_core::{
    domain::{AgentKind, ConfigCategory, SshEnvironmentDraft},
    error::CoreError,
    library::ImportSkillFile,
};
use serde::Deserialize;

use super::aux::{RawRemoteAuxFile, decode_safe_aux_files, encode_aux_payload, executables};
use super::codec::{agent_str, category_str, hash};
use super::validation::{allowed_sync_target_paths, validate_sync_target_args};
use super::{Session, err};
use crate::ssh::SshTransport;

pub(super) const MAX_REMOTE_PAYLOAD_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteSyncTargetSnapshot {
    pub exists: bool,
    pub path: String,
    pub content: Option<String>,
    pub sha256: Option<String>,
    pub fingerprint: Option<String>,
    pub aux_files: Vec<ImportSkillFile>,
    pub executables: Vec<String>,
}

#[derive(Deserialize)]
pub(super) struct RawSyncTargetSnapshotResponse {
    pub(super) exists: bool,
    pub(super) path: String,
    pub(super) content: Option<String>,
    pub(super) sha256: Option<String>,
    pub(super) fingerprint: Option<String>,
    #[serde(default)]
    pub(super) aux_files: Vec<RawRemoteAuxFile>,
}

#[derive(Deserialize)]
pub(super) struct RawSyncTargetWriteResponse {
    pub(super) path: String,
    pub(super) sha256: String,
}

pub(super) fn parse_sync_target_snapshot_response(
    value: serde_json::Value,
    home: &str,
    agent: AgentKind,
    category: ConfigCategory,
    slug: &str,
) -> Result<RemoteSyncTargetSnapshot, CoreError> {
    let allowed = allowed_sync_target_paths(home, agent, category, slug)?;
    let parsed: RawSyncTargetSnapshotResponse =
        serde_json::from_value(value).map_err(|_| err("Invalid remote sync target response."))?;
    if !allowed
        .iter()
        .any(|p| p.as_path() == Path::new(&parsed.path))
    {
        return Err(CoreError::RemoteDestinationChanged);
    }
    if parsed.exists {
        let content = parsed
            .content
            .ok_or_else(|| err("Invalid remote sync target response."))?;
        let sha = parsed
            .sha256
            .ok_or_else(|| err("Invalid remote sync target response."))?;
        if hash(content.as_bytes()) != sha {
            return Err(err("Remote content hash did not match."));
        }
        let executables = executables(&parsed.aux_files);
        let aux_files = decode_safe_aux_files(parsed.aux_files)?;
        Ok(RemoteSyncTargetSnapshot {
            executables,
            exists: true,
            path: parsed.path,
            content: Some(content),
            sha256: Some(sha),
            fingerprint: parsed.fingerprint,
            aux_files,
        })
    } else {
        Ok(RemoteSyncTargetSnapshot {
            exists: false,
            path: parsed.path,
            content: None,
            sha256: None,
            fingerprint: None,
            aux_files: Vec::new(),
            executables: Vec::new(),
        })
    }
}

pub fn read_remote_sync_target(
    transport: &SshTransport,
    draft: &SshEnvironmentDraft,
    agent: AgentKind,
    category: ConfigCategory,
    slug: &str,
) -> Result<RemoteSyncTargetSnapshot, CoreError> {
    validate_sync_target_args(category, slug)?;
    let mut session = Session::start(transport, draft)?;
    let value = session.request(
        &serde_json::json!({
            "op": "read_sync_target",
            "agent": agent_str(agent),
            "category": category_str(category),
            "slug": slug,
        }),
        false,
    )?;
    parse_sync_target_snapshot_response(value, &session.hello.home, agent, category, slug)
}

#[allow(clippy::too_many_arguments)]
pub fn write_remote_sync_target(
    transport: &SshTransport,
    draft: &SshEnvironmentDraft,
    agent: AgentKind,
    category: ConfigCategory,
    slug: &str,
    expected_sha256: Option<&str>,
    content: &str,
    aux_files: Option<&[ImportSkillFile]>,
    executables: &[String],
) -> Result<String, CoreError> {
    validate_sync_target_args(category, slug)?;
    if content.len() > MAX_REMOTE_PAYLOAD_BYTES {
        return Err(CoreError::IoError {
            message: "Remote content exceeds size limit.".into(),
        });
    }
    if expected_sha256.is_some_and(str::is_empty) {
        return Err(err("Expected sha256 cannot be empty."));
    }
    let aux_payload =
        encode_aux_payload(aux_files, executables, category == ConfigCategory::Skills)?;
    let mut session = Session::start(transport, draft)?;
    let allowed = allowed_sync_target_paths(&session.hello.home, agent, category, slug)?;
    let value = session.request(
        &serde_json::json!({
            "op": "write_sync_target",
            "agent": agent_str(agent),
            "category": category_str(category),
            "slug": slug,
            "expected_sha256": expected_sha256,
            "content": content,
            "aux_files": aux_payload,
        }),
        true,
    )?;
    let parsed: RawSyncTargetWriteResponse =
        serde_json::from_value(value).map_err(|_| CoreError::RemoteUnconfirmed)?;
    if !allowed
        .iter()
        .any(|p| p.as_path() == Path::new(&parsed.path))
    {
        return Err(CoreError::RemoteDestinationChanged);
    }
    if parsed.sha256 != hash(content.as_bytes()) {
        return Err(CoreError::RemoteUnconfirmed);
    }
    Ok(parsed.sha256)
}
