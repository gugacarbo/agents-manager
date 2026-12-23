//! Library discovery and listing on the remote host.

use std::path::Path;

use agents_manager_core::{
    domain::{AgentKind, ConfigCategory, ConfigFormat, SshEnvironmentDraft},
    error::CoreError,
    library::ImportSkillFile,
};
use serde::Deserialize;

use super::aux::{RawRemoteAuxFile, decode_aux_files, decode_safe_aux_files, executables};
use super::validation::{
    is_safe_relative, resolve_expected_root, validate_library_rel_path, validate_remote_root_path,
};
use super::{Session, err};
use crate::ssh::SshTransport;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteLibrarySource {
    pub agent: AgentKind,
    pub category: ConfigCategory,
    pub format: ConfigFormat,
    pub label: String,
    pub path: String,
    pub relative_path: String,
    pub content: String,
    pub aux_files: Vec<ImportSkillFile>,
    /// The discovery left files of this skill out of `aux_files`.
    pub incomplete: bool,
}

#[derive(Deserialize)]
pub(super) struct RawRemoteLibraryItem {
    pub(super) agent: AgentKind,
    pub(super) category: ConfigCategory,
    pub(super) format: ConfigFormat,
    pub(super) label: String,
    pub(super) path: String,
    pub(super) relative_path: String,
    pub(super) content: String,
    #[serde(default)]
    pub(super) aux_files: Vec<RawRemoteAuxFile>,
    #[serde(default)]
    pub(super) incomplete: bool,
}

#[derive(Deserialize)]
pub(super) struct RawDiscoverLibraryResponse {
    pub(super) items: Vec<RawRemoteLibraryItem>,
}

#[derive(Deserialize)]
pub(super) struct RawRemoteSkillResponse {
    pub(super) path: String,
    pub(super) content: String,
    #[serde(default)]
    pub(super) aux_files: Vec<RawRemoteAuxFile>,
}

pub fn discover_library_sources(
    transport: &SshTransport,
    draft: &SshEnvironmentDraft,
) -> Result<Vec<RemoteLibrarySource>, CoreError> {
    let mut session = Session::start(transport, draft)?;
    let value = session.request(&serde_json::json!({ "op": "discover_library" }), false)?;
    let parsed: RawDiscoverLibraryResponse =
        serde_json::from_value(value).map_err(|_| err("Invalid remote library discovery data."))?;
    let home = Path::new(&session.hello.home);
    let mut out = Vec::with_capacity(parsed.items.len());
    for item in parsed.items {
        if !is_safe_relative(&item.relative_path) {
            return Err(CoreError::RemoteDestinationChanged);
        }
        let expected = home.join(&item.relative_path);
        if Path::new(&item.path) != expected {
            return Err(CoreError::RemoteDestinationChanged);
        }
        out.push(RemoteLibrarySource {
            agent: item.agent,
            category: item.category,
            format: item.format,
            label: item.label,
            path: item.path,
            relative_path: item.relative_path,
            content: item.content,
            aux_files: decode_aux_files(item.aux_files)?,
            incomplete: item.incomplete,
        });
    }
    Ok(out)
}

pub fn read_remote_skill_files(
    transport: &SshTransport,
    draft: &SshEnvironmentDraft,
    relative_path: &str,
) -> Result<(String, Vec<ImportSkillFile>, Vec<String>), CoreError> {
    if !is_safe_relative(relative_path) {
        return Err(CoreError::PathNotAllowed {
            path: relative_path.to_owned(),
        });
    }
    let mut session = Session::start(transport, draft)?;
    let value = session.request(
        &serde_json::json!({ "op": "read_library_skill", "relative_path": relative_path }),
        false,
    )?;
    let parsed: RawRemoteSkillResponse =
        serde_json::from_value(value).map_err(|_| err("Invalid remote skill response."))?;
    let expected = Path::new(&session.hello.home).join(relative_path);
    if Path::new(&parsed.path) != expected {
        return Err(CoreError::RemoteDestinationChanged);
    }
    let executables = executables(&parsed.aux_files);
    let aux_files = decode_aux_files(parsed.aux_files)?;
    Ok((parsed.content, aux_files, executables))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteSourceEntry {
    pub id_hint: String,
    pub category: ConfigCategory,
    pub agent: Option<AgentKind>,
    pub name: String,
    pub rel_path: String,
    pub path: String,
    pub content: String,
    pub aux_files: Vec<ImportSkillFile>,
    pub executables: Vec<String>,
    /// The listing left files of this skill out of `aux_files`.
    pub incomplete: bool,
}

#[derive(Deserialize)]
pub(super) struct RawRemoteSourceItem {
    pub(super) id_hint: String,
    pub(super) category: ConfigCategory,
    pub(super) agent: Option<AgentKind>,
    pub(super) name: String,
    pub(super) rel_path: String,
    pub(super) path: String,
    pub(super) content: String,
    #[serde(default)]
    pub(super) aux_files: Vec<RawRemoteAuxFile>,
    #[serde(default)]
    pub(super) incomplete: bool,
}

#[derive(Deserialize)]
pub(super) struct RawLibrarySourceListResponse {
    pub(super) root: String,
    pub(super) items: Vec<RawRemoteSourceItem>,
}

pub(super) fn parse_library_source_list_response(
    value: serde_json::Value,
    home: &str,
    remote_path: &str,
) -> Result<Vec<RemoteSourceEntry>, CoreError> {
    let expected_root = resolve_expected_root(home, remote_path)?;
    let parsed: RawLibrarySourceListResponse =
        serde_json::from_value(value).map_err(|_| err("Invalid remote library source list."))?;
    if Path::new(&parsed.root) != expected_root {
        return Err(CoreError::RemoteDestinationChanged);
    }
    let mut out = Vec::with_capacity(parsed.items.len());
    for item in parsed.items {
        if validate_library_rel_path(&item.rel_path).is_err() {
            return Err(CoreError::RemoteDestinationChanged);
        }
        if Path::new(&item.path) != expected_root.join(&item.rel_path) {
            return Err(CoreError::RemoteDestinationChanged);
        }
        out.push(RemoteSourceEntry {
            id_hint: item.id_hint,
            category: item.category,
            agent: item.agent,
            name: item.name,
            rel_path: item.rel_path,
            path: item.path,
            content: item.content,
            executables: executables(&item.aux_files),
            aux_files: decode_safe_aux_files(item.aux_files)?,
            incomplete: item.incomplete,
        });
    }
    Ok(out)
}

pub fn list_remote_library_source(
    transport: &SshTransport,
    draft: &SshEnvironmentDraft,
    remote_path: &str,
) -> Result<Vec<RemoteSourceEntry>, CoreError> {
    validate_remote_root_path(remote_path)?;
    let mut session = Session::start(transport, draft)?;
    let value = session.request(
        &serde_json::json!({ "op": "library_source_list", "root_path": remote_path }),
        false,
    )?;
    parse_library_source_list_response(value, &session.hello.home, remote_path)
}
