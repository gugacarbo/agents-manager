use crate::{
    config::{detect_secrets, disk_sha256, indicates_absent, read_config, save_config},
    domain::{
        AgentKind, ConfigCategory, ConfigFileEntry, ConfigFormat, McpServerConfig, McpTransport,
        SaveConfigRequest, SaveConfigResult, StructuredPreviewResult, StructuredSaveRequest,
    },
    error::CoreError,
    jsonc, server_entry,
};
mod rebase;

use serde_json::{Map, Value};
use std::{collections::HashSet, path::Path};
use toml_edit::{Array, DocumentMut, Item, Table, TableLike};

fn invalid(message: impl Into<String>) -> CoreError {
    CoreError::SyntaxError {
        message: message.into(),
    }
}
/// Removal is explicit (`StructuredSaveRequest::settings_remove`); a `null`
/// in a patch is a literal JSON value and is written as-is.
fn merge_json(target: &mut Value, patch: &Value) {
    if let (Some(target), Some(patch)) = (target.as_object_mut(), patch.as_object()) {
        for (key, value) in patch {
            if let Some(existing) = target.get_mut(key)
                && existing.is_object()
                && value.is_object()
            {
                merge_json(existing, value);
                continue;
            }
            target.insert(key.clone(), value.clone());
        }
    }
}
fn remove_json_path(value: &mut Value, path: &[String]) {
    let Some((key, rest)) = path.split_first() else {
        return;
    };
    let Some(object) = value.as_object_mut() else {
        return;
    };
    if rest.is_empty() {
        object.remove(key);
    } else if let Some(child) = object.get_mut(key) {
        remove_json_path(child, rest);
    }
}
fn remove_toml_path(table: &mut dyn TableLike, path: &[String]) {
    let Some((key, rest)) = path.split_first() else {
        return;
    };
    if rest.is_empty() {
        table.remove(key);
    } else if let Some(child) = table.get_mut(key).and_then(Item::as_table_like_mut) {
        remove_toml_path(child, rest);
    }
}
fn validate_servers(servers: &[McpServerConfig]) -> Result<(), CoreError> {
    let mut names = HashSet::new();
    for server in servers {
        if server.name.trim().is_empty() {
            return Err(invalid("server name must not be empty"));
        }
        if !names.insert(server.name.as_str()) {
            return Err(invalid(format!("duplicate server name: {}", server.name)));
        }
        match server.transport {
            McpTransport::Stdio => {
                if server
                    .command
                    .as_deref()
                    .is_none_or(|c| c.trim().is_empty())
                {
                    return Err(invalid(format!(
                        "server {}: command is required for stdio transport",
                        server.name
                    )));
                }
            }
            McpTransport::Http => {
                if server.url.as_deref().is_none_or(|u| u.trim().is_empty()) {
                    return Err(invalid(format!(
                        "server {}: url is required for http transport",
                        server.name
                    )));
                }
            }
        }
        if server
            .args
            .as_ref()
            .is_some_and(|args| args.iter().any(|a| a.is_empty()))
        {
            return Err(invalid(format!(
                "server {}: arguments must not contain empty entries",
                server.name
            )));
        }
        let mut env_keys = HashSet::new();
        for var in &server.env {
            if var.key.trim().is_empty() {
                return Err(invalid(format!(
                    "server {}: env key must not be empty",
                    server.name
                )));
            }
            if !env_keys.insert(var.key.as_str()) {
                return Err(invalid(format!(
                    "server {}: duplicate env key: {}",
                    server.name, var.key
                )));
            }
        }
    }
    Ok(())
}
/// Writes `doc` into `content`, changing only the values that differ.
pub(crate) fn serialize_json(content: &str, doc: &Value) -> Result<String, CoreError> {
    jsonc::rewrite(content, doc)
}
/// Claude Code skips `url` servers without a `type`, and `command` servers
/// that still carry a remote one. A remote type already there is kept.
fn set_claude_transport(object: &mut Map<String, Value>, transport: &McpTransport) {
    let remote = object
        .get("type")
        .and_then(Value::as_str)
        .is_some_and(|kind| kind != "stdio");
    match transport {
        McpTransport::Http if !remote => {
            object.insert("type".into(), Value::String("http".into()));
        }
        McpTransport::Stdio if remote => {
            object.remove("type");
        }
        _ => {}
    }
}
/// Antigravity ignores `enabled` and only honors `disabled: true`.
fn use_disabled_flag(server: &mut Value, enabled: bool) {
    if let Some(object) = server.as_object_mut() {
        object.remove("enabled");
        if enabled {
            object.remove("disabled");
        } else {
            object.insert("disabled".into(), Value::Bool(true));
        }
    }
}
pub(crate) fn json_content(
    content: &str,
    request: &StructuredSaveRequest,
    agent: Option<AgentKind>,
) -> Result<String, CoreError> {
    let mut doc: Value = jsonc::parse(content)?;
    if !doc.is_object() {
        return Err(invalid("JSON root must be an object"));
    }
    if let Some(patch) = &request.settings_patch {
        merge_json(&mut doc, &Value::Object(patch.clone()));
    }
    if !request.settings_remove.is_empty()
        && let Some(object) = doc.as_object_mut()
    {
        for key in &request.settings_remove {
            object.remove(key);
        }
    }
    for path in &request.settings_remove_paths {
        remove_json_path(&mut doc, path);
    }
    if let Some(servers) = &request.mcp_servers {
        let servers = server_entry::adopt_server_urls(servers, doc.get("mcpServers"));
        validate_servers(&servers)?;
        let root = doc
            .as_object_mut()
            .ok_or_else(|| invalid("JSON root must be an object"))?;
        let server_map = root
            .entry("mcpServers")
            .or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut()
            .ok_or_else(|| invalid("mcpServers must be an object"))?;
        // The provided list is the complete truth: absent servers are removed
        // (covers removal and rename, which is delete-old + add-new).
        let retain: HashSet<&str> = servers.iter().map(|s| s.name.as_str()).collect();
        server_map.retain(|name, _| retain.contains(name.as_str()));
        for server in &servers {
            let existing = server_map
                .entry(server.name.clone())
                .or_insert_with(|| Value::Object(Map::new()));
            if !existing.is_object() {
                return Err(invalid("server must be an object"));
            }
            let Some(object) = existing.as_object_mut() else {
                continue;
            };
            if server_entry::is_unchanged(object, server, agent, false) {
                continue;
            }
            let patch = server_entry::patch(server, object, false);
            for key in server_entry::stale_keys(server, false) {
                object.remove(key);
            }
            // Each patched key is replaced whole: `env` is a complete edited
            // list, allowing users to remove a variable.
            object.extend(patch);
            match agent {
                Some(AgentKind::Antigravity) => use_disabled_flag(existing, server.enabled),
                // Claude Code ignores the flag: on/off lives in
                // `deniedMcpServers` (settings.json), so do not write a lie.
                Some(AgentKind::ClaudeCode) => {
                    if let Some(object) = existing.as_object_mut() {
                        object.remove("enabled");
                        set_claude_transport(object, &server.transport);
                    }
                }
                _ => {}
            }
        }
    }
    serialize_json(content, &doc)
}
fn json_item(value: &Value) -> Result<Item, CoreError> {
    match value {
        Value::String(s) => Ok(toml_edit::value(s.as_str())),
        Value::Bool(b) => Ok(toml_edit::value(*b)),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Ok(toml_edit::value(i))
            } else if n.as_u64().is_some() {
                // TOML integers are i64; writing u64 > i64::MAX as f64 would
                // silently lose precision, so reject instead of corrupting.
                Err(invalid("integer out of range for TOML (exceeds i64::MAX)"))
            } else if let Some(f) = n.as_f64() {
                Ok(toml_edit::value(f))
            } else {
                Err(invalid("unsupported number"))
            }
        }
        Value::Array(values) => {
            let mut array = Array::new();
            for v in values {
                let item = json_item(v)?;
                let Some(v) = item.into_value().ok() else {
                    return Err(invalid("unsupported array value"));
                };
                array.push(v);
            }
            Ok(Item::Value(toml_edit::Value::Array(array)))
        }
        Value::Object(map) => {
            let mut table = Table::new();
            for (k, v) in map {
                table.insert(k, json_item(v)?);
            }
            Ok(Item::Table(table))
        }
        Value::Null => Err(invalid(
            "TOML does not support null values: remove the key via settingsRemove instead of setting it to null",
        )),
    }
}
pub(crate) fn merge_toml_like(
    table: &mut dyn TableLike,
    patch: &Map<String, Value>,
) -> Result<(), CoreError> {
    for (key, v) in patch {
        // `null` is written via `json_item`, which rejects it for TOML with
        // a clear error; deletion is explicit via `settings_remove`.
        if let Some(object) = v.as_object() {
            if !table.contains_key(key) {
                table.insert(key, Item::Table(Table::new()));
            }
            // `as_table_like_mut` reaches both `[table]` sections and inline
            // tables (`sample = { ... }`), preserving their other fields and
            // comments instead of erroring or replacing them wholesale.
            let merged = table
                .get_mut(key)
                .and_then(Item::as_table_like_mut)
                .map(|child| merge_toml_like(child, object))
                .transpose()?;
            if merged.is_some() {
                continue;
            }
            // Existing non-table value: fall through and replace it below.
        }
        let mut item = json_item(v)?;
        if let (Some(old), Some(new)) =
            (table.get(key).and_then(Item::as_value), item.as_value_mut())
        {
            *new.decor_mut() = old.decor().clone();
        }
        if let Some(existing) = table.get_mut(key) {
            *existing = item;
        } else {
            table.insert(key, item);
        }
    }
    Ok(())
}
fn merge_toml(table: &mut Table, patch: &Map<String, Value>) -> Result<(), CoreError> {
    merge_toml_like(table, patch)
}
pub(crate) fn toml_content(
    content: &str,
    request: &StructuredSaveRequest,
) -> Result<String, CoreError> {
    let mut doc: DocumentMut = content
        .parse::<DocumentMut>()
        .map_err(|e| invalid(e.to_string()))?;
    if let Some(patch) = &request.settings_patch {
        merge_toml(doc.as_table_mut(), patch)?;
    }
    if !request.settings_remove.is_empty() {
        let table = doc.as_table_mut();
        for key in &request.settings_remove {
            table.remove(key);
        }
    }
    for path in &request.settings_remove_paths {
        remove_toml_path(doc.as_table_mut(), path);
    }
    if let Some(servers) = &request.mcp_servers {
        validate_servers(servers)?;
        let original: toml::Value = toml::from_str(content).map_err(|e| invalid(e.to_string()))?;
        let original = serde_json::to_value(original)?;
        let root = doc.as_table_mut();
        if !root.contains_key("mcp_servers") {
            root.insert("mcp_servers", Item::Table(Table::new()));
        }
        let tables = root
            .get_mut("mcp_servers")
            .and_then(Item::as_table_like_mut)
            .ok_or_else(|| invalid("mcp_servers must be a table"))?;
        // Complete-list semantics (see `json_content`): remove absent servers.
        let retain: HashSet<&str> = servers.iter().map(|s| s.name.as_str()).collect();
        let stale: Vec<String> = tables
            .iter()
            .map(|(key, _)| key.to_owned())
            .filter(|name| !retain.contains(name.as_str()))
            .collect();
        for name in stale {
            tables.remove(&name);
        }
        for server in servers {
            let existing = original
                .get("mcp_servers")
                .and_then(|all| all.get(&server.name))
                .and_then(Value::as_object);
            if existing.is_some_and(|e| server_entry::is_unchanged(e, server, None, true)) {
                continue;
            }
            if !tables.contains_key(&server.name) {
                tables.insert(&server.name, Item::Table(Table::new()));
            }
            let table = tables
                .get_mut(&server.name)
                .and_then(Item::as_table_like_mut)
                .ok_or_else(|| invalid("server must be a table"))?;
            let empty = Map::new();
            let patch = server_entry::patch(server, existing.unwrap_or(&empty), true);
            for key in server_entry::stale_keys(server, true) {
                table.remove(key);
            }
            merge_toml_like(table, &patch)?;
            // env may be an inline table; reach it via TableLike as well.
            if let Some(retained) = patch.get("env").and_then(Value::as_object)
                && let Some(env) = table.get_mut("env").and_then(Item::as_table_like_mut)
            {
                let stale_env: Vec<String> = env
                    .iter()
                    .map(|(key, _)| key.to_owned())
                    .filter(|key| !retained.contains_key(key))
                    .collect();
                for key in stale_env {
                    env.remove(&key);
                }
            }
        }
    }
    Ok(doc.to_string())
}
pub fn preview_structured(
    entry: ConfigFileEntry,
    request: &StructuredSaveRequest,
    draft_content: Option<&str>,
) -> Result<StructuredPreviewResult, CoreError> {
    let (content, _) = prepare(entry, request, draft_content)?;
    let secret_spans = detect_secrets(&content);
    Ok(StructuredPreviewResult {
        content,
        secret_spans,
    })
}

/// The content to write and the hash the file on disk must still have.
fn prepare(
    entry: ConfigFileEntry,
    request: &StructuredSaveRequest,
    draft_content: Option<&str>,
) -> Result<(String, String), CoreError> {
    if entry.path != request.path {
        return Err(CoreError::PathNotAllowed {
            path: request.path.clone(),
        });
    }
    if !matches!(
        entry.category,
        ConfigCategory::Mcps | ConfigCategory::Settings
    ) {
        return Err(invalid("unsupported configuration category"));
    }
    // The preview must not diverge from the save: enforce `expected_sha256`
    // against the current disk content (unless forcing), and allow creating
    // a not-yet-existing file when the hash indicates absence.
    let path = Path::new(&entry.path);
    let mut expected = request.expected_sha256.clone();
    // Content read after a change elsewhere in the file, replacing the draft.
    let mut current = None;
    // `read_config` reports a missing file as empty content + absence hash.
    let disk_content: String = match read_config(entry.clone()) {
        Ok(doc) => {
            let missing = !path.exists();
            let matches = if missing {
                indicates_absent(&request.expected_sha256) || request.expected_sha256 == doc.sha256
            } else {
                disk_sha256(path)? == request.expected_sha256
            };
            if request.force_overwrite != Some(true) && !matches {
                let (content, sha256) = rebase::rebase(path, entry.format, request, draft_content)?
                    .ok_or(CoreError::ExternalConflict)?;
                expected = sha256;
                current = Some(content);
            }
            doc.content
        }
        Err(CoreError::NotFound { .. }) => {
            if request.force_overwrite != Some(true) && !indicates_absent(&request.expected_sha256)
            {
                return Err(CoreError::ExternalConflict);
            }
            String::new()
        }
        Err(e) => return Err(e),
    };
    let base = current
        .as_deref()
        .or(draft_content)
        .unwrap_or(&disk_content);
    let content = match entry.format {
        ConfigFormat::Json => json_content(
            if base.trim().is_empty() { "{}" } else { base },
            request,
            Some(entry.agent),
        )?,
        ConfigFormat::Toml => toml_content(base, request)?,
        ConfigFormat::Markdown => return Err(invalid("unsupported configuration format")),
    };
    Ok((content, expected))
}

pub fn save_structured(
    entry: ConfigFileEntry,
    request: &StructuredSaveRequest,
    backups_dir: &Path,
    draft_content: Option<&str>,
) -> Result<SaveConfigResult, CoreError> {
    let (content, expected_sha256) = prepare(entry, request, draft_content)?;
    save_config(
        &SaveConfigRequest {
            path: request.path.clone(),
            content,
            expected_sha256,
            force_overwrite: request.force_overwrite,
        },
        backups_dir,
    )
}
