//! Renders one library MCP server in the dialect of the target agent.
//!
//! Library items keep whatever dialect they were promoted from, so every
//! connection field is read into a neutral form and written back out.
use crate::domain::AgentKind;
use serde_json::{Map, Value, json};

const CONNECTION_KEYS: [&str; 12] = [
    "command",
    "args",
    "env",
    "cwd",
    "env_vars",
    "url",
    "serverUrl",
    "type",
    "headers",
    "http_headers",
    "env_http_headers",
    "bearer_token_env_var",
];
const CODEX_KEYS: [&str; 11] = [
    "startup_timeout_sec",
    "startup_timeout_ms",
    "tool_timeout_sec",
    "enabled_tools",
    "disabled_tools",
    "required",
    "tools",
    "oauth_resource",
    "scopes",
    "supports_parallel_tool_calls",
    "default_tools_approval_mode",
];

fn strings(source: &Map<String, Value>, key: &str) -> Map<String, Value> {
    source
        .get(key)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

fn referenced(value: &str) -> Option<&str> {
    value.strip_prefix("${")?.strip_suffix('}').filter(|name| {
        !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// Adds `name` to a forwarded-variable list unless it is already there.
fn push_unique(list: &mut Vec<Value>, name: &str) {
    if !list.iter().any(|item| item.as_str() == Some(name)) {
        list.push(json!(name));
    }
}

fn set_map(out: &mut Map<String, Value>, key: &str, map: Map<String, Value>) {
    if !map.is_empty() {
        out.insert(key.into(), Value::Object(map));
    }
}

fn headers(source: &Map<String, Value>) -> Map<String, Value> {
    let mut all = strings(source, "headers");
    all.extend(strings(source, "http_headers"));
    for (header, variable) in strings(source, "env_http_headers") {
        if let Some(variable) = variable.as_str() {
            all.insert(header, json!(format!("${{{variable}}}")));
        }
    }
    if let Some(variable) = source.get("bearer_token_env_var").and_then(Value::as_str) {
        all.insert(
            "Authorization".into(),
            json!(format!("Bearer ${{{variable}}}")),
        );
    }
    all
}

fn codex_headers(out: &mut Map<String, Value>, all: Map<String, Value>) {
    let mut literal = Map::new();
    let mut from_env = Map::new();
    for (header, value) in all {
        let text = value.as_str().unwrap_or_default();
        let bearer = text.strip_prefix("Bearer ").and_then(referenced);
        if header.eq_ignore_ascii_case("authorization")
            && let Some(variable) = bearer
        {
            out.insert("bearer_token_env_var".into(), json!(variable));
        } else if let Some(variable) = referenced(text) {
            from_env.insert(header, json!(variable));
        } else {
            literal.insert(header, value);
        }
    }
    set_map(out, "http_headers", literal);
    set_map(out, "env_http_headers", from_env);
}

fn process(out: &mut Map<String, Value>, source: &Map<String, Value>, agent: AgentKind) {
    for key in ["command", "args"] {
        if let Some(value) = source.get(key)
            && value.as_array().is_none_or(|a| !a.is_empty())
        {
            out.insert(key.into(), value.clone());
        }
    }
    if agent != AgentKind::ClaudeCode
        && let Some(cwd) = source.get("cwd")
    {
        out.insert("cwd".into(), cwd.clone());
    }
    let mut env = strings(source, "env");
    let mut forwarded: Vec<Value> = Vec::new();
    for name in source
        .get("env_vars")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        push_unique(&mut forwarded, name);
    }
    if agent == AgentKind::Codex {
        // Codex does not expand `${VAR}`; forwarding is its equivalent.
        env.retain(|name, value| {
            let forward = value.as_str().and_then(referenced) == Some(name);
            if forward {
                push_unique(&mut forwarded, name);
            }
            !forward
        });
        if !forwarded.is_empty() {
            out.insert("env_vars".into(), Value::Array(forwarded));
        }
    } else {
        for name in forwarded.iter().filter_map(Value::as_str) {
            env.insert(name.into(), json!(format!("${{{name}}}")));
        }
    }
    set_map(out, "env", env);
}

/// Replaces the connection fields of `entry` with `source` rendered for
/// `agent`. Settings the user keeps only on the target (timeouts, approvals,
/// and the on/off state when the item does not state one) survive.
pub(super) fn apply(entry: &mut Map<String, Value>, source: &Map<String, Value>, agent: AgentKind) {
    let url = source.get("url").or_else(|| source.get("serverUrl"));
    let states_enabled = source.contains_key("enabled") || source.contains_key("disabled");
    let disabled = source.get("enabled") == Some(&Value::Bool(false))
        || source.get("disabled") == Some(&Value::Bool(true));
    let mut out = Map::new();
    if let Some(url) = url {
        // Antigravity documents `serverUrl` for remote servers (`url` also works).
        let url_key = if agent == AgentKind::Antigravity {
            "serverUrl"
        } else {
            "url"
        };
        out.insert(url_key.into(), url.clone());
        match agent {
            AgentKind::Codex => codex_headers(&mut out, headers(source)),
            AgentKind::ClaudeCode => {
                let sse = source.get("type").and_then(Value::as_str) == Some("sse");
                out.insert("type".into(), json!(if sse { "sse" } else { "http" }));
                set_map(&mut out, "headers", headers(source));
            }
            AgentKind::Antigravity => set_map(&mut out, "headers", headers(source)),
        }
    } else {
        process(&mut out, source, agent);
        if entry.get("type").and_then(Value::as_str) == Some("stdio") {
            out.insert("type".into(), json!("stdio"));
        }
    }
    for (key, value) in source {
        let managed =
            CONNECTION_KEYS.contains(&key.as_str()) || key == "enabled" || key == "disabled";
        if !managed && CODEX_KEYS.contains(&key.as_str()) == (agent == AgentKind::Codex) {
            out.insert(key.clone(), value.clone());
        }
    }
    if states_enabled {
        entry.remove("enabled");
        entry.remove("disabled");
        match agent {
            AgentKind::Codex if disabled => {
                out.insert("enabled".into(), Value::Bool(false));
            }
            AgentKind::Antigravity if disabled => {
                out.insert("disabled".into(), Value::Bool(true));
            }
            _ => {}
        }
    }
    entry.retain(|key, _| !CONNECTION_KEYS.contains(&key.as_str()) || out.contains_key(key));
    entry.extend(out);
}
