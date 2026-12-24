#![allow(clippy::unwrap_used, clippy::expect_used)]
use agents_manager_core::domain::*;
use agents_manager_core::error::CoreError;
use agents_manager_core::structured::preview_structured;
use std::path::Path;

fn server(name: &str, url: Option<&str>, command: Option<&str>) -> McpServerConfig {
    McpServerConfig {
        name: name.into(),
        transport: if url.is_some() {
            McpTransport::Http
        } else {
            McpTransport::Stdio
        },
        command: command.map(Into::into),
        args: None,
        url: url.map(Into::into),
        env: vec![],
        enabled: true,
    }
}

fn render(path: &Path, content: &str, servers: Vec<McpServerConfig>) -> String {
    std::fs::write(path, content).unwrap();
    let entry = ConfigFileEntry {
        agent: AgentKind::Codex,
        category: ConfigCategory::Settings,
        label: "config.toml".into(),
        path: path.display().to_string(),
        format: ConfigFormat::Toml,
        exists: true,
    };
    let request = StructuredSaveRequest {
        path: entry.path.clone(),
        expected_sha256: agents_manager_core::config::disk_sha256(path).unwrap(),
        mcp_servers: Some(servers),
        settings_patch: None,
        settings_remove: vec![],
        settings_remove_paths: Vec::new(),
        force_overwrite: None,
    };
    preview_structured(entry, &request, None).unwrap().content
}

#[test]
fn editing_one_server_leaves_http_servers_without_env_tables() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let original = "[mcp_servers.docs]\nurl = \"https://example.test/mcp\"\n\n[mcp_servers.local]\ncommand = \"old\"\n";
    let out = render(
        &path,
        original,
        vec![
            server("docs", Some("https://example.test/mcp"), None),
            server("local", None, Some("new")),
        ],
    );
    assert_eq!(out, original.replace("\"old\"", "\"new\""));
}

#[test]
fn previously_written_env_table_on_http_server_is_removed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let out = render(
        &path,
        "[mcp_servers.docs]\nurl = \"https://example.test/mcp\"\n\n[mcp_servers.docs.env]\n",
        vec![server("docs", Some("https://example.test/mcp"), None)],
    );
    assert!(!out.contains("env"), "{out}");
}

#[test]
fn switching_transport_drops_the_other_transport_fields() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let out = render(
        &path,
        "[mcp_servers.a]\nurl = \"https://example.test/mcp\"\nbearer_token_env_var = \"T\"\nstartup_timeout_sec = 5\n\n[mcp_servers.a.http_headers]\nX = \"1\"\n\n[mcp_servers.b]\ncommand = \"run\"\ncwd = \"/w\"\nenv_vars = [\"T\"]\n",
        vec![
            server("a", None, Some("run")),
            server("b", Some("https://example.test/b"), None),
        ],
    );
    let parsed: toml::Value = toml::from_str(&out).unwrap();
    let keys = |name: &str| {
        let table = parsed["mcp_servers"][name].as_table().unwrap();
        let mut keys: Vec<String> = table.keys().cloned().collect();
        keys.sort();
        keys
    };
    assert_eq!(keys("a"), ["command", "startup_timeout_sec"]);
    assert_eq!(keys("b"), ["url"]);
}

#[test]
fn http_server_with_env_vars_in_request_omits_env_in_codex_toml() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let mut http = server("docs", Some("https://example.test/mcp"), None);
    http.env.push(McpEnvVar {
        key: "DOCS_MCP_TOKEN".into(),
        value: "secret".into(),
        is_secret: true,
        is_env_ref: false,
    });
    let out = render(&path, "", vec![http]);
    assert!(!out.contains("env"), "{out}");
    assert!(out.contains("https://example.test/mcp"), "{out}");
}

#[test]
fn raw_save_rejects_codex_http_server_with_env_table() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let backups = dir.path().join("backups");
    let request = SaveConfigRequest {
        path: path.display().to_string(),
        content:
            "[mcp_servers.docs]\nurl = \"https://example.test/mcp\"\n\n[mcp_servers.docs.env]\n"
                .into(),
        expected_sha256: String::new(),
        force_overwrite: None,
    };
    let err = agents_manager_core::config::save_config(&request, &backups).unwrap_err();
    assert!(
        matches!(err, CoreError::SyntaxError { ref message } if message.contains("mcp_servers.docs") && message.contains("env")),
        "{err:?}"
    );
}

#[test]
fn raw_save_accepts_codex_http_server_with_bearer_token_env_var() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let backups = dir.path().join("backups");
    let request = SaveConfigRequest {
        path: path.display().to_string(),
        content: "[mcp_servers.docs]\nurl = \"https://example.test/mcp\"\nbearer_token_env_var = \"DOCS_MCP_TOKEN\"\nenabled = true\n".into(),
        expected_sha256: String::new(),
        force_overwrite: None,
    };
    agents_manager_core::config::save_config(&request, &backups).unwrap();
}
