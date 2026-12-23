//! How one edited MCP server maps onto its existing on-disk entry.
use crate::domain::{AgentKind, McpServerConfig, McpTransport};
use serde_json::{Map, Value};

/// Whether `entry` already says what the edited `server` says, so saving must
/// leave it byte for byte alone. An entry the agent would reject or skip is
/// never "unchanged": it gets rewritten.
pub(crate) fn is_unchanged(
    entry: &Map<String, Value>,
    server: &McpServerConfig,
    agent: Option<AgentKind>,
    toml: bool,
) -> bool {
    let url = entry_url(entry);
    let http = matches!(server.transport, McpTransport::Http);
    if url.is_some() != http || url != server.url.as_deref() {
        return false;
    }
    if toml && http && entry.contains_key("env") {
        return false;
    }
    if agent == Some(AgentKind::ClaudeCode)
        && http
        && entry
            .get("type")
            .and_then(Value::as_str)
            .is_none_or(|kind| kind == "stdio")
    {
        return false;
    }
    let args: Vec<&str> = entry
        .get("args")
        .and_then(Value::as_array)
        .map(|args| args.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let wanted_args: Vec<&str> = server.args.iter().flatten().map(String::as_str).collect();
    let env = entry.get("env").and_then(Value::as_object);
    let same_env = env.map_or(0, Map::len) == server.env.len()
        && server.env.iter().all(|var| {
            env.and_then(|env| env.get(&var.key))
                .and_then(Value::as_str)
                == Some(var.value.as_str())
        });
    let enabled = if agent == Some(AgentKind::Antigravity) {
        entry.get("disabled") != Some(&Value::Bool(true))
    } else {
        entry.get("enabled") != Some(&Value::Bool(false))
    };
    entry.get("command").and_then(Value::as_str) == server.command.as_deref()
        && args == wanted_args
        && same_env
        && enabled == server.enabled
}

fn entry_url(entry: &Map<String, Value>) -> Option<&str> {
    entry
        .get("url")
        .or_else(|| entry.get("serverUrl"))
        .and_then(Value::as_str)
}

/// Antigravity spells the address `serverUrl`; an editor that does not read it
/// reports such a server as a command-less stdio one, which must stay HTTP.
pub(crate) fn adopt_server_urls(
    servers: &[McpServerConfig],
    existing: Option<&Value>,
) -> Vec<McpServerConfig> {
    let mut servers = servers.to_vec();
    for server in &mut servers {
        let blank = server.command.as_deref().is_none_or(str::is_empty) && server.url.is_none();
        let url = existing
            .and_then(|all| all.get(&server.name))
            .and_then(|entry| entry.get("serverUrl"))
            .and_then(Value::as_str);
        if blank && let Some(url) = url {
            server.transport = McpTransport::Http;
            server.url = Some(url.to_owned());
            server.command = None;
        }
    }
    servers
}

/// Keys that belong to the other transport and that the agent may refuse.
pub(crate) fn stale_keys(server: &McpServerConfig, toml: bool) -> Vec<&'static str> {
    match server.transport {
        McpTransport::Http => {
            let mut keys = vec!["command", "args", "cwd", "env_vars"];
            // Codex rejects any `env` table on an HTTP server, even empty.
            if toml || server.env.is_empty() {
                keys.push("env");
            }
            keys
        }
        McpTransport::Stdio => vec![
            "url",
            "serverUrl",
            "headers",
            "http_headers",
            "env_http_headers",
            "bearer_token_env_var",
        ],
    }
}

/// The keys to merge into the entry. Defaults are written only where the key
/// already exists, so untouched conventions of the file survive.
pub(crate) fn patch(
    server: &McpServerConfig,
    existing: &Map<String, Value>,
    toml: bool,
) -> Map<String, Value> {
    let mut map = Map::new();
    match server.transport {
        McpTransport::Stdio => {
            if let Some(command) = &server.command {
                map.insert("command".into(), Value::String(command.clone()));
            }
            if let Some(args) = &server.args
                && (!args.is_empty() || existing.contains_key("args"))
            {
                map.insert("args".into(), serde_json::json!(args));
            }
        }
        McpTransport::Http => {
            if let Some(url) = &server.url {
                let key = if existing.contains_key("serverUrl") && !existing.contains_key("url") {
                    "serverUrl"
                } else {
                    "url"
                };
                map.insert(key.into(), Value::String(url.clone()));
            }
        }
    }
    if !server.enabled || existing.contains_key("enabled") {
        map.insert("enabled".into(), Value::Bool(server.enabled));
    }
    let stdio = matches!(server.transport, McpTransport::Stdio);
    let env_allowed = stdio || !toml;
    if env_allowed && (!server.env.is_empty() || (stdio && existing.contains_key("env"))) {
        let env = server
            .env
            .iter()
            .map(|e| (e.key.clone(), Value::String(e.value.clone())))
            .collect();
        map.insert("env".into(), Value::Object(env));
    }
    map
}
