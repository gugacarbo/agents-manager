//! What a sync would write into a target file.
use super::{io, mcp_translate};
use crate::{
    domain::{AgentKind, ConfigCategory, ConfigFormat, StructuredSaveRequest},
    error::CoreError,
    structured,
};
use serde_json::{Map, Value};
use toml_edit::{DocumentMut, Item, Table};

/// Antigravity keeps its global files under `~/.gemini/` in these places only;
/// other `.gemini` paths (Gemini CLI commands, extensions) are not Antigravity.
/// In a project it reads `.agents/mcp_config.json`. The `.gemini/` project files
/// written by earlier versions still resolve, for the links recorded to them.
fn is_antigravity_path(path: &str) -> bool {
    if path.ends_with("/.agents/mcp_config.json") {
        return true;
    }
    path.split_once("/.gemini/").is_some_and(|(_, inside)| {
        inside.starts_with("config/")
            || inside.starts_with("antigravity/")
            || matches!(inside, "settings.json" | "mcp_config.json")
    })
}

/// Sync targets carry only format and path, which identify the agent.
fn target_agent(format: ConfigFormat, path: &str) -> AgentKind {
    if format == ConfigFormat::Toml {
        AgentKind::Codex
    } else if is_antigravity_path(path) {
        AgentKind::Antigravity
    } else {
        AgentKind::ClaudeCode
    }
}

pub fn compute_proposed_content(
    category: ConfigCategory,
    source_content: &str,
    format: ConfigFormat,
    target_path: &str,
    current_content: Option<&str>,
) -> Result<String, CoreError> {
    if !matches!(category, ConfigCategory::Mcps | ConfigCategory::Settings) {
        return Ok(source_content.to_owned());
    }
    let mut patch: Map<String, Value> =
        serde_json::from_str(source_content).map_err(|e| CoreError::SyntaxError {
            message: format!("Library item: {e}"),
        })?;
    let mut servers = Map::new();
    if category == ConfigCategory::Mcps {
        for key in ["mcpServers", "mcp_servers"] {
            if let Some(Value::Object(found)) = patch.remove(key) {
                servers.extend(found);
            }
        }
    }
    let req = StructuredSaveRequest {
        path: target_path.to_owned(),
        expected_sha256: String::new(),
        mcp_servers: None,
        settings_patch: Some(patch),
        settings_remove: Vec::new(),
        settings_remove_paths: Vec::new(),
        force_overwrite: None,
    };
    let annotate_syntax = |err: CoreError| match err {
        CoreError::SyntaxError { message } => CoreError::SyntaxError {
            message: format!("{target_path}: {message}"),
        },
        other => other,
    };
    let agent = target_agent(format, target_path);
    match format {
        ConfigFormat::Json => {
            let base = current_content
                .filter(|content| !content.trim().is_empty())
                .unwrap_or("{}");
            let base = structured::json_content(base, &req, None).map_err(annotate_syntax)?;
            json_servers(&base, &servers, agent)
        }
        ConfigFormat::Toml => {
            let base = structured::toml_content(current_content.unwrap_or(""), &req)
                .map_err(annotate_syntax)?;
            toml_servers(&base, &servers, agent)
        }
        ConfigFormat::Markdown => Err(io("unsupported merge format")),
    }
}

fn object(value: &Value) -> Result<&Map<String, Value>, CoreError> {
    value
        .as_object()
        .ok_or_else(|| io("server must be an object"))
}

fn json_servers(
    base: &str,
    servers: &Map<String, Value>,
    agent: AgentKind,
) -> Result<String, CoreError> {
    if servers.is_empty() {
        return Ok(base.to_owned());
    }
    let mut doc = crate::jsonc::parse(base)?;
    let all = doc
        .as_object_mut()
        .ok_or_else(|| io("JSON root must be an object"))?
        .entry("mcpServers")
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or_else(|| io("mcpServers must be an object"))?;
    for (name, source) in servers {
        let entry = all
            .entry(name.clone())
            .or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut()
            .ok_or_else(|| io("server must be an object"))?;
        mcp_translate::apply(entry, object(source)?, agent);
    }
    structured::serialize_json(base, &doc)
}

fn toml_servers(
    base: &str,
    servers: &Map<String, Value>,
    agent: AgentKind,
) -> Result<String, CoreError> {
    if servers.is_empty() {
        return Ok(base.to_owned());
    }
    let original =
        serde_json::to_value(toml::from_str::<toml::Value>(base).map_err(|e| io(e.to_string()))?)?;
    let mut doc = base.parse::<DocumentMut>().map_err(|e| io(e.to_string()))?;
    let root = doc.as_table_mut();
    if !root.contains_key("mcp_servers") {
        let mut table = Table::new();
        table.set_implicit(true);
        root.insert("mcp_servers", Item::Table(table));
    }
    let tables = root
        .get_mut("mcp_servers")
        .and_then(Item::as_table_like_mut)
        .ok_or_else(|| io("mcp_servers must be a table"))?;
    for (name, source) in servers {
        let before = original
            .get("mcp_servers")
            .and_then(|all| all.get(name))
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let mut after = before.clone();
        mcp_translate::apply(&mut after, object(source)?, agent);
        if !tables.contains_key(name) {
            tables.insert(name, Item::Table(Table::new()));
        }
        let table = tables
            .get_mut(name)
            .and_then(Item::as_table_like_mut)
            .ok_or_else(|| io("server must be a table"))?;
        for key in before.keys().filter(|key| !after.contains_key(*key)) {
            table.remove(key);
        }
        for (key, value) in after {
            if before.get(&key) == Some(&value) {
                continue;
            }
            // Maps are replaced whole so removed entries do not linger.
            if value.is_object() {
                table.remove(&key);
            }
            let patch = Map::from_iter([(key, value)]);
            structured::merge_toml_like(table, &patch)?;
        }
    }
    Ok(doc.to_string())
}
