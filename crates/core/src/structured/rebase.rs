//! Files such as `~/.claude.json` are rewritten all the time by their agent.
//! A structured edit still applies when only keys it does not touch changed.
use crate::{
    config::disk_sha256,
    domain::{ConfigFormat, StructuredSaveRequest},
    error::CoreError,
    jsonc,
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{fs, path::Path};

/// The top-level keys the request writes, as found in `content`.
fn section(
    content: &str,
    format: ConfigFormat,
    request: &StructuredSaveRequest,
) -> Option<Vec<Option<Value>>> {
    let (doc, servers) = match format {
        ConfigFormat::Json if content.trim().is_empty() => (Value::Null, "mcpServers"),
        ConfigFormat::Json => (jsonc::parse(content).ok()?, "mcpServers"),
        ConfigFormat::Toml => (
            serde_json::to_value(toml::from_str::<toml::Value>(content).ok()?).ok()?,
            "mcp_servers",
        ),
        ConfigFormat::Markdown => return None,
    };
    let keys = request
        .mcp_servers
        .is_some()
        .then_some(servers)
        .into_iter()
        .chain(
            request
                .settings_patch
                .iter()
                .flat_map(|p| p.keys().map(String::as_str)),
        )
        .chain(request.settings_remove.iter().map(String::as_str))
        .chain(
            request
                .settings_remove_paths
                .iter()
                .filter_map(|path| path.first().map(String::as_str)),
        );
    Some(keys.map(|key| doc.get(key).cloned()).collect())
}

/// When the file changed since `seen` was read, but not where the request
/// writes, returns the current content and its hash to apply the edit to.
/// `seen` only counts when it is exactly what `expected_sha256` names.
pub(super) fn rebase(
    path: &Path,
    format: ConfigFormat,
    request: &StructuredSaveRequest,
    seen: Option<&str>,
) -> Result<Option<(String, String)>, CoreError> {
    let Some(seen) = seen else { return Ok(None) };
    if format!("{:x}", Sha256::digest(seen.as_bytes())) != request.expected_sha256 || !path.exists()
    {
        return Ok(None);
    }
    let sha256 = disk_sha256(path)?;
    let current = fs::read_to_string(path)?;
    let before = section(seen, format, request);
    let same = before.is_some() && before == section(&current, format, request);
    Ok(same.then_some((current, sha256)))
}
