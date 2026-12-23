#![allow(clippy::unwrap_used)]

use agents_manager_core::{
    domain::{AgentKind, ConfigCategory, ConfigFileEntry, ConfigFormat, StructuredSaveRequest},
    structured::preview_structured,
};
use std::{fs, path::Path};

fn remove_env_b(path: &Path, format: ConfigFormat, content: &str) -> String {
    fs::write(path, content).unwrap();
    let entry = ConfigFileEntry {
        agent: AgentKind::ClaudeCode,
        category: ConfigCategory::Settings,
        label: "Settings".into(),
        path: path.to_string_lossy().into_owned(),
        format,
        exists: true,
    };
    let request = StructuredSaveRequest {
        path: entry.path.clone(),
        expected_sha256: agents_manager_core::config::disk_sha256(path).unwrap(),
        mcp_servers: None,
        settings_patch: None,
        settings_remove: Vec::new(),
        settings_remove_paths: vec![vec!["env".into(), "B".into()]],
        force_overwrite: None,
    };
    preview_structured(entry, &request, None).unwrap().content
}

#[test]
fn removing_a_nested_json_key_keeps_siblings_and_comments() {
    let dir = tempfile::tempdir().unwrap();
    let original = "{\n  // keep\n  \"env\": {\n    \"A\": \"1\", // also keep\n    \"B\": \"2\"\n  },\n  \"B\": 3\n}\n";
    let out = remove_env_b(
        &dir.path().join("settings.json"),
        ConfigFormat::Json,
        original,
    );
    assert!(out.contains("// keep"), "{out}");
    assert!(out.contains("// also keep"), "{out}");
    assert!(out.contains("\"A\": \"1\""), "{out}");
    assert!(out.contains("\"B\": 3"), "{out}");
    assert!(!out.contains("\"2\""), "{out}");
}

#[test]
fn removing_a_nested_toml_key_keeps_siblings_and_comments() {
    let dir = tempfile::tempdir().unwrap();
    let original = "[env]\nA = \"1\" # keep\nB = \"2\"\n\n[other]\nB = 3\n";
    let out = remove_env_b(
        &dir.path().join("config.toml"),
        ConfigFormat::Toml,
        original,
    );
    assert_eq!(out, original.replace("B = \"2\"\n", ""));
}
