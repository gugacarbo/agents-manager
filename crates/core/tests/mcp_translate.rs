#![allow(clippy::unwrap_used, clippy::expect_used)]
use agents_manager_core::domain::*;
use agents_manager_core::library::compute_proposed_content;
use serde_json::{Value, json};

fn render(source: Value, format: ConfigFormat, path: &str, current: &str) -> String {
    compute_proposed_content(
        ConfigCategory::Mcps,
        &json!({ "mcpServers": { "s": source } }).to_string(),
        format,
        path,
        Some(current),
    )
    .unwrap()
}

fn codex(source: Value, current: &str) -> Value {
    let out = render(source, ConfigFormat::Toml, "/h/.codex/config.toml", current);
    serde_json::to_value(toml::from_str::<toml::Value>(&out).unwrap()).unwrap()["mcp_servers"]["s"]
        .clone()
}

fn claude(source: Value, current: &str) -> Value {
    let out = render(source, ConfigFormat::Json, "/h/.claude.json", current);
    serde_json::from_str::<Value>(&out).unwrap()["mcpServers"]["s"].clone()
}

#[test]
fn codex_http_server_reaches_claude_with_type_and_headers() {
    let entry = claude(
        json!({ "url": "https://example.test", "enabled": false,
            "bearer_token_env_var": "T", "http_headers": { "X": "1" },
            "tool_timeout_sec": 9 }),
        "{}",
    );
    assert_eq!(
        entry,
        json!({ "url": "https://example.test", "type": "http",
            "headers": { "X": "1", "Authorization": "Bearer ${T}" } })
    );
}

#[test]
fn claude_http_server_reaches_codex_without_env_or_headers() {
    let entry = codex(
        json!({ "type": "http", "url": "https://example.test", "env": {},
            "headers": { "Authorization": "Bearer ${T}", "X": "1", "Y": "${Y}" } }),
        "",
    );
    assert_eq!(
        entry,
        json!({ "url": "https://example.test", "bearer_token_env_var": "T",
            "http_headers": { "X": "1" }, "env_http_headers": { "Y": "Y" } })
    );
}

#[test]
fn transport_change_replaces_connection_fields_and_keeps_target_settings() {
    let entry = codex(
        json!({ "url": "https://example.test" }),
        "[mcp_servers.s]\ncommand = \"old\"\nenabled = false\ntool_timeout_sec = 3\n[mcp_servers.s.env]\nA = \"1\"\n",
    );
    assert_eq!(
        entry,
        json!({ "url": "https://example.test", "enabled": false, "tool_timeout_sec": 3 })
    );
}

#[test]
fn variables_removed_from_the_item_leave_the_target() {
    let entry = claude(
        json!({ "command": "run", "env": { "A": "1" } }),
        r#"{"mcpServers":{"s":{"command":"run","env":{"A":"1","B":"2"}}}}"#,
    );
    assert_eq!(entry, json!({ "command": "run", "env": { "A": "1" } }));
}

#[test]
fn antigravity_server_url_stays_http_when_saved() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mcp_config.json");
    let content = r#"{"mcpServers":{"s":{"serverUrl":"https://example.test"}}}"#;
    std::fs::write(&path, content).unwrap();
    let entry = ConfigFileEntry {
        agent: AgentKind::Antigravity,
        category: ConfigCategory::Mcps,
        label: "mcp_config.json".into(),
        path: path.display().to_string(),
        format: ConfigFormat::Json,
        exists: true,
    };
    let request = StructuredSaveRequest {
        path: entry.path.clone(),
        expected_sha256: agents_manager_core::config::disk_sha256(&path).unwrap(),
        mcp_servers: Some(vec![McpServerConfig {
            name: "s".into(),
            transport: McpTransport::Stdio,
            command: None,
            args: None,
            url: None,
            env: vec![],
            enabled: true,
        }]),
        settings_patch: None,
        settings_remove: vec![],
        settings_remove_paths: Vec::new(),
        force_overwrite: None,
    };
    let out = agents_manager_core::structured::preview_structured(entry, &request, None).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&out.content).unwrap(),
        serde_json::from_str::<Value>(content).unwrap()
    );
}

#[test]
fn a_commented_json_target_is_edited_in_place() {
    let current = "{\n  // mine\n  \"theme\": \"dark\", /* kept */\n  \"mcpServers\": {\n    \
                   // other\n    \"o\": { \"command\": \"x\" }\n  }\n}\n";
    let out = render(
        json!({ "command": "run" }),
        ConfigFormat::Json,
        "/h/.claude.json",
        current,
    );
    for kept in [
        "// mine",
        "\"theme\": \"dark\", /* kept */",
        "// other\n    \"o\": { \"command\": \"x\" }",
        "\"command\": \"run\"",
    ] {
        assert!(out.contains(kept), "{kept} missing in {out}");
    }
    // Syncing again changes nothing.
    let again = render(
        json!({ "command": "run" }),
        ConfigFormat::Json,
        "/h/.claude.json",
        &out,
    );
    assert_eq!(again, out);
}

fn antigravity(source: Value, path: &str) -> Value {
    let out = render(source, ConfigFormat::Json, path, "{}");
    serde_json::from_str::<Value>(&out).unwrap()["mcpServers"]["s"].clone()
}

#[test]
fn new_antigravity_http_server_is_written_with_server_url() {
    let entry = antigravity(
        json!({ "url": "https://example.test" }),
        "/h/.gemini/config/mcp_config.json",
    );
    assert_eq!(entry, json!({ "serverUrl": "https://example.test" }));
}

#[test]
fn empty_reference_is_a_literal_header_not_an_env_header() {
    let entry = codex(
        json!({ "type": "http", "url": "https://example.test", "headers": { "X": "${}" } }),
        "",
    );
    assert_eq!(
        entry,
        json!({ "url": "https://example.test", "http_headers": { "X": "${}" } })
    );
}

#[test]
fn forwarded_variable_already_listed_is_not_duplicated() {
    let entry = codex(
        json!({ "command": "run", "env_vars": ["A"], "env": { "A": "${A}" } }),
        "",
    );
    assert_eq!(entry, json!({ "command": "run", "env_vars": ["A"] }));
}

#[test]
fn only_antigravity_files_are_rendered_in_its_dialect() {
    let source = json!({ "command": "run", "cwd": "/work" });
    let antigravity_file = antigravity(source.clone(), "/h/.gemini/antigravity/mcp.json");
    assert_eq!(antigravity_file["cwd"], json!("/work"));
    for path in [
        "/h/proj/.agents/mcp_config.json",
        "/h/proj/.gemini/mcp_config.json",
    ] {
        let project_file = antigravity(source.clone(), path);
        assert_eq!(project_file["cwd"], json!("/work"), "{path}");
    }
    let other_gemini_file = antigravity(source, "/h/proj/.gemini/commands/mcp.json");
    assert_eq!(other_gemini_file.get("cwd"), None);
}
