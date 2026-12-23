#![allow(clippy::unwrap_used)]
use agents_manager_core::config::disk_sha256;
use agents_manager_core::{
    domain::{
        AgentKind, ConfigCategory, ConfigFileEntry, ConfigFormat, McpEnvVar, McpServerConfig,
        McpTransport, StructuredSaveRequest,
    },
    error::CoreError,
    projects, structured,
};
use std::fs;
use tempfile::tempdir;

#[test]
fn registry_canonicalizes_deduplicates_and_removes_without_touching_project() {
    let dir = tempdir().unwrap();
    let registry = dir.path().join("data/projects.json");
    let root = dir.path().join("project");
    fs::create_dir(&root).unwrap();
    assert!(projects::register_project(&registry, &root.join("missing")).is_err());
    assert!(!registry.exists());
    let project = projects::register_project(&registry, &root).unwrap();
    assert!(matches!(
        projects::register_project(&registry, &root.join(".")),
        Err(CoreError::DuplicateProject { .. })
    ));
    assert_eq!(
        projects::list_projects(&registry, dir.path())
            .unwrap()
            .len(),
        1
    );
    projects::remove_project(&registry, &project.id).unwrap();
    assert!(
        projects::list_projects(&registry, dir.path())
            .unwrap()
            .is_empty()
    );
    assert_eq!(fs::read_dir(root).unwrap().count(), 0);
}

fn entry(path: &std::path::Path, format: ConfigFormat) -> ConfigFileEntry {
    ConfigFileEntry {
        agent: AgentKind::Codex,
        category: ConfigCategory::Mcps,
        label: "mcp".into(),
        path: path.display().to_string(),
        format,
        exists: true,
    }
}
fn request(path: &std::path::Path, hash: String) -> StructuredSaveRequest {
    StructuredSaveRequest {
        path: path.display().to_string(),
        expected_sha256: hash,
        force_overwrite: None,
        settings_patch: None,
        settings_remove: Vec::new(),
        settings_remove_paths: Vec::new(),
        mcp_servers: Some(vec![McpServerConfig {
            name: "sample".into(),
            transport: McpTransport::Stdio,
            command: Some("new".into()),
            args: Some(vec!["run".into()]),
            url: None,
            env: vec![McpEnvVar {
                key: "TOKEN".into(),
                value: "literal".into(),
                is_secret: true,
                is_env_ref: false,
            }],
            enabled: true,
        }]),
    }
}
#[test]
fn toml_preview_preserves_comments_and_unknown_fields_and_conflicts() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.toml");
    fs::write(
        &path,
        "# top\n[mcp_servers.sample]\n# comment\ncommand = 'old'\ncustom = 42\n",
    )
    .unwrap();
    let hash = agents_manager_core::config::disk_sha256(&path).unwrap();
    let req = request(&path, hash);
    let preview =
        structured::preview_structured(entry(&path, ConfigFormat::Toml), &req, None).unwrap();
    assert!(preview.content.contains("# comment"));
    assert!(preview.content.contains("custom = 42"));
    assert!(preview.content.contains("new"));
    fs::write(&path, "# externally changed\n").unwrap();
    assert!(matches!(
        structured::save_structured(
            entry(&path, ConfigFormat::Toml),
            &req,
            &dir.path().join("backups"),
            None
        ),
        Err(CoreError::ExternalConflict)
    ));
}
#[test]
fn json_preview_preserves_unknown_fields() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.json");
    fs::write(
        &path,
        r#"{"unknown":1,"mcpServers":{"sample":{"custom":42,"command":"old"}}}"#,
    )
    .unwrap();
    let req = request(
        &path,
        agents_manager_core::config::disk_sha256(&path).unwrap(),
    );
    let preview =
        structured::preview_structured(entry(&path, ConfigFormat::Json), &req, None).unwrap();
    let json: serde_json::Value = serde_json::from_str(&preview.content).unwrap();
    assert_eq!(json["unknown"], 1);
    assert_eq!(json["mcpServers"]["sample"]["custom"], 42);
    assert_eq!(json["mcpServers"]["sample"]["command"], "new");
}

#[test]
fn structured_draft_preserves_raw_edits_and_backs_up_disk() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.json");
    fs::write(&path, r#"{"unknown":1,"mcpServers":{}}"#).unwrap();
    let req = request(
        &path,
        agents_manager_core::config::disk_sha256(&path).unwrap(),
    );
    let draft = r#"{"unknown":2,"rawField":true,"mcpServers":{}}"#;
    let saved = structured::save_structured(
        entry(&path, ConfigFormat::Json),
        &req,
        &dir.path().join("backups"),
        Some(draft),
    )
    .unwrap();
    let json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(json["unknown"], 2);
    assert_eq!(json["rawField"], true);
    assert_eq!(
        fs::read_to_string(saved.backup_path).unwrap(),
        r#"{"unknown":1,"mcpServers":{}}"#
    );
}

#[test]
fn settings_merge_preserves_unknown_nested_fields_in_both_formats() {
    let dir = tempdir().unwrap();
    for (file, format, data) in [
        (
            "config.json",
            ConfigFormat::Json,
            "{\"nested\":{\"known\":1,\"unknown\":2}}",
        ),
        (
            "config.toml",
            ConfigFormat::Toml,
            "[nested]\nknown = 1\nunknown = 2\n",
        ),
    ] {
        let path = dir.path().join(file);
        fs::write(&path, data).unwrap();
        let mut req = request(
            &path,
            agents_manager_core::config::disk_sha256(&path).unwrap(),
        );
        req.mcp_servers = None;
        req.settings_patch = Some(
            serde_json::json!({"nested":{"known":3}})
                .as_object()
                .unwrap()
                .clone(),
        );
        let result = structured::preview_structured(entry(&path, format), &req, None).unwrap();
        if format == ConfigFormat::Json {
            let value: serde_json::Value = serde_json::from_str(&result.content).unwrap();
            assert_eq!(value["nested"]["unknown"], 2);
            assert_eq!(value["nested"]["known"], 3);
        } else {
            let value: toml::Value = result.content.parse().unwrap();
            assert_eq!(value["nested"]["unknown"].as_integer(), Some(2));
            assert_eq!(value["nested"]["known"].as_integer(), Some(3));
        }
    }
}

#[test]
fn toml_retains_comments_inside_env_when_editing_another_field() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.toml");
    fs::write(&path,"[mcp_servers.sample]\ncommand = 'old'\n[mcp_servers.sample.env]\n# keep secret comment\nTOKEN = 'literal'\n").unwrap();
    let req = request(
        &path,
        agents_manager_core::config::disk_sha256(&path).unwrap(),
    );
    let result =
        structured::preview_structured(entry(&path, ConfigFormat::Toml), &req, None).unwrap();
    assert!(result.content.contains("# keep secret comment"));
}

#[test]
fn toml_inline_server_table_is_patched_surgically() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.toml");
    fs::write(
        &path,
        "sample = { command = 'old', unknown = 7 } # keep me\n",
    )
    .unwrap();
    let req = request(
        &path,
        agents_manager_core::config::disk_sha256(&path).unwrap(),
    );
    // Patch via settings merge into the inline table, preserving siblings.
    let mut req2 = req.clone();
    req2.mcp_servers = None;
    req2.settings_patch = Some(
        serde_json::json!({"sample": {"command": "new"}})
            .as_object()
            .unwrap()
            .clone(),
    );
    let preview =
        structured::preview_structured(entry(&path, ConfigFormat::Toml), &req2, None).unwrap();
    assert!(
        preview.content.contains("unknown = 7") || preview.content.contains("unknown=7"),
        "{}",
        preview.content
    );
    assert!(preview.content.contains("new"), "{}", preview.content);

    // Inline mcp_servers server patched through the MCP path.
    let path2 = dir.path().join("config2.toml");
    fs::write(
        &path2,
        "mcp_servers = { sample = { command = 'old', custom = 1, env = { TOKEN = 'x', OLD = 'y' } } }\n",
    )
    .unwrap();
    let req3 = request(
        &path2,
        agents_manager_core::config::disk_sha256(&path2).unwrap(),
    );
    let preview2 =
        structured::preview_structured(entry(&path2, ConfigFormat::Toml), &req3, None).unwrap();
    let value: toml::Value = preview2.content.parse().unwrap();
    let sample = &value["mcp_servers"]["sample"];
    assert_eq!(sample["command"].as_str(), Some("new"));
    assert_eq!(sample["custom"].as_integer(), Some(1));
    assert_eq!(sample["env"]["TOKEN"].as_str(), Some("literal"));
    assert!(
        sample["env"].get("OLD").is_none(),
        "stale env removed: {}",
        preview2.content
    );
}

#[test]
fn structured_list_is_complete_truth_removing_and_renaming_servers() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.json");
    fs::write(
        &path,
        r#"{"mcpServers":{"gone":{"command":"x"},"sample":{"command":"old"}}}"#,
    )
    .unwrap();
    let mut req = request(
        &path,
        agents_manager_core::config::disk_sha256(&path).unwrap(),
    );
    req.mcp_servers.as_mut().unwrap()[0].name = "renamed".into();
    let preview =
        structured::preview_structured(entry(&path, ConfigFormat::Json), &req, None).unwrap();
    let value: serde_json::Value = serde_json::from_str(&preview.content).unwrap();
    assert!(value["mcpServers"].get("gone").is_none());
    assert!(value["mcpServers"].get("sample").is_none());
    assert_eq!(value["mcpServers"]["renamed"]["command"], "new");
}

#[test]
fn settings_remove_deletes_key_in_both_formats() {
    let dir = tempdir().unwrap();
    for (file, format, data) in [
        ("config.json", ConfigFormat::Json, "{\"keep\":1,\"drop\":2}"),
        ("config.toml", ConfigFormat::Toml, "keep = 1\ndrop = 2\n"),
    ] {
        let path = dir.path().join(file);
        fs::write(&path, data).unwrap();
        let mut req = request(
            &path,
            agents_manager_core::config::disk_sha256(&path).unwrap(),
        );
        req.mcp_servers = None;
        req.settings_remove = vec!["drop".into()];
        let preview = structured::preview_structured(entry(&path, format), &req, None).unwrap();
        assert!(!preview.content.contains("drop"), "{}", preview.content);
        assert!(preview.content.contains("keep"), "{}", preview.content);
    }
}

#[test]
fn settings_null_is_literal_json_and_toml_error_not_deletion() {
    let dir = tempdir().unwrap();
    // JSON: null typed by the user is saved as a value.
    let path = dir.path().join("config.json");
    fs::write(&path, "{\"keep\":1,\"drop\":2}").unwrap();
    let mut req = request(
        &path,
        agents_manager_core::config::disk_sha256(&path).unwrap(),
    );
    req.mcp_servers = None;
    req.settings_patch = Some(
        serde_json::json!({"nullable": null})
            .as_object()
            .unwrap()
            .clone(),
    );
    let preview =
        structured::preview_structured(entry(&path, ConfigFormat::Json), &req, None).unwrap();
    let value: serde_json::Value = serde_json::from_str(&preview.content).unwrap();
    assert!(value["nullable"].is_null(), "{}", preview.content);
    assert_eq!(value["drop"], 2);
    // TOML: null fails with a clear error instead of silently deleting.
    let path = dir.path().join("config.toml");
    fs::write(&path, "keep = 1\ndrop = 2\n").unwrap();
    let mut req = request(
        &path,
        agents_manager_core::config::disk_sha256(&path).unwrap(),
    );
    req.mcp_servers = None;
    req.settings_patch = Some(
        serde_json::json!({"nullable": null})
            .as_object()
            .unwrap()
            .clone(),
    );
    match structured::preview_structured(entry(&path, ConfigFormat::Toml), &req, None) {
        Err(CoreError::SyntaxError { message }) => {
            assert!(message.contains("settingsRemove"), "{message}");
        }
        other => panic!("expected TOML null SyntaxError, got {other:?}"),
    }
    assert_eq!(fs::read_to_string(&path).unwrap(), "keep = 1\ndrop = 2\n");
}

#[test]
fn toml_u64_beyond_i64_is_rejected_not_corrupted() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.toml");
    fs::write(&path, "n = 1\n").unwrap();
    let mut req = request(
        &path,
        agents_manager_core::config::disk_sha256(&path).unwrap(),
    );
    req.mcp_servers = None;
    req.settings_patch = Some(
        serde_json::json!({"big": 18446744073709551615u64})
            .as_object()
            .unwrap()
            .clone(),
    );
    assert!(matches!(
        structured::preview_structured(entry(&path, ConfigFormat::Toml), &req, None),
        Err(CoreError::SyntaxError { .. })
    ));
}

#[test]
fn json_preview_preserves_detected_indentation() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.json");
    fs::write(&path, "{\n    \"a\": 1\n}").unwrap();
    let mut req = request(
        &path,
        agents_manager_core::config::disk_sha256(&path).unwrap(),
    );
    req.mcp_servers = None;
    req.settings_patch = Some(serde_json::json!({"a": 2}).as_object().unwrap().clone());
    let preview =
        structured::preview_structured(entry(&path, ConfigFormat::Json), &req, None).unwrap();
    assert!(
        preview.content.contains("\n    \"a\""),
        "{}",
        preview.content
    );
}

#[test]
fn preview_rejects_stale_expected_sha256() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.json");
    fs::write(&path, "{}").unwrap();
    let mut req = request(&path, "stale".into());
    req.mcp_servers = None;
    req.settings_patch = Some(serde_json::Map::new());
    assert!(matches!(
        structured::preview_structured(entry(&path, ConfigFormat::Json), &req, None),
        Err(CoreError::ExternalConflict)
    ));
}

#[test]
fn mcp_validation_rejects_empty_command_and_duplicate_env() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.json");
    fs::write(&path, "{}").unwrap();
    let mut req = request(
        &path,
        agents_manager_core::config::disk_sha256(&path).unwrap(),
    );
    req.mcp_servers.as_mut().unwrap()[0].command = Some(String::new());
    assert!(structured::preview_structured(entry(&path, ConfigFormat::Json), &req, None).is_err());
    let mut req2 = request(
        &path,
        agents_manager_core::config::disk_sha256(&path).unwrap(),
    );
    req2.mcp_servers.as_mut().unwrap()[0].env.push(McpEnvVar {
        key: "TOKEN".into(),
        value: "again".into(),
        is_secret: true,
        is_env_ref: false,
    });
    assert!(structured::preview_structured(entry(&path, ConfigFormat::Json), &req2, None).is_err());
}

#[test]
fn legacy_registry_entries_are_unavailable_home_ancestor_and_overlaps() {
    let dir = tempdir().unwrap();
    let registry = dir.path().join("projects.json");
    let outer = dir.path().join("outer");
    let inner = outer.join("inner");
    let normal = dir.path().join("normal");
    fs::create_dir_all(&inner).unwrap();
    fs::create_dir_all(&normal).unwrap();
    let canon = |p: &std::path::Path| p.canonicalize().unwrap();
    let home = canon(std::path::Path::new(&std::env::var("HOME").unwrap()));
    // Pre-seeded legacy registry: home itself and an ancestor of home
    // (the filesystem root would overlap every entry, so it gets its own
    // registry below), plus one legitimate project outside home.
    let home_parent = canon(home.parent().unwrap());
    let entries = serde_json::json!([
        {"id": "home", "name": "home", "rootPath": home, "addedAt": "2024-01-01T00:00:00Z"},
        {"id": "ancestor", "name": "ancestor", "rootPath": home_parent, "addedAt": "2024-01-01T00:00:00Z"},
        {"id": "normal", "name": "normal", "rootPath": canon(&normal), "addedAt": "2024-01-01T00:00:00Z"},
    ]);
    fs::write(&registry, entries.to_string()).unwrap();
    let listed = projects::list_projects(&registry, &home).unwrap();
    let by_id = |id: &str| listed.iter().find(|p| p.id == id).unwrap().available;
    assert!(
        !by_id("home"),
        "home registered as project must be unavailable"
    );
    assert!(!by_id("ancestor"), "ancestor of home must be unavailable");
    assert!(by_id("normal"), "legitimate project stays available");
    // Overlapping pair (and the filesystem root, ancestor of everything)
    // in a separate legacy registry.
    let registry2 = dir.path().join("projects2.json");
    let entries2 = serde_json::json!([
        {"id": "outer", "name": "outer", "rootPath": canon(&outer), "addedAt": "2024-01-01T00:00:00Z"},
        {"id": "inner", "name": "inner", "rootPath": canon(&inner), "addedAt": "2024-01-01T00:00:00Z"},
        {"id": "root", "name": "root", "rootPath": "/", "addedAt": "2024-01-01T00:00:00Z"},
    ]);
    fs::write(&registry2, entries2.to_string()).unwrap();
    let listed2 = projects::list_projects(&registry2, &home).unwrap();
    let by_id2 = |id: &str| listed2.iter().find(|p| p.id == id).unwrap().available;
    assert!(!by_id2("outer"), "overlapping outer must be unavailable");
    assert!(
        by_id2("inner"),
        "innermost overlapping project must stay available"
    );
    assert!(!by_id2("root"), "filesystem root must be unavailable");
    // Removal of the unavailable outer entry still works, and the inner
    // project remains available afterwards.
    projects::remove_project(&registry2, "outer").unwrap();
    let listed3 = projects::list_projects(&registry2, &home).unwrap();
    assert!(
        listed3.iter().find(|p| p.id == "inner").unwrap().available,
        "inner project must stay available after outer removal"
    );
    assert!(
        listed3.iter().find(|p| p.id == "outer").is_none(),
        "outer entry must be removed"
    );
}

#[test]
fn removing_inner_legacy_project_reenables_outer() {
    let dir = tempdir().unwrap();
    let registry = dir.path().join("projects.json");
    let outer = dir.path().join("outer");
    let inner = outer.join("inner");
    fs::create_dir_all(&inner).unwrap();
    let canon = |p: &std::path::Path| p.canonicalize().unwrap();
    let home = canon(std::path::Path::new(&std::env::var("HOME").unwrap()));
    fs::write(
        &registry,
        serde_json::json!([
            {"id": "outer", "name": "outer", "rootPath": canon(&outer), "addedAt": "2024-01-01T00:00:00Z"},
            {"id": "inner", "name": "inner", "rootPath": canon(&inner), "addedAt": "2024-01-01T00:00:00Z"},
        ])
        .to_string(),
    )
    .unwrap();
    let available = |listed: &[agents_manager_core::domain::ProjectSummary], id: &str| {
        listed.iter().find(|p| p.id == id).unwrap().available
    };
    let listed = projects::list_projects(&registry, &home).unwrap();
    assert!(
        !available(&listed, "outer"),
        "outer loses to the inner root"
    );
    assert!(available(&listed, "inner"));
    // Removing the inner entry re-enables the external (outer) one.
    projects::remove_project(&registry, "inner").unwrap();
    let listed = projects::list_projects(&registry, &home).unwrap();
    assert!(
        available(&listed, "outer"),
        "outer must be available again once the inner entry is gone"
    );
}

#[test]
fn exact_duplicate_legacy_roots_unavailable_until_one_removed() {
    let dir = tempdir().unwrap();
    let registry = dir.path().join("projects.json");
    let normal = dir.path().join("normal");
    fs::create_dir_all(&normal).unwrap();
    let canon = |p: &std::path::Path| p.canonicalize().unwrap();
    let home = canon(std::path::Path::new(&std::env::var("HOME").unwrap()));
    let root = canon(&normal);
    fs::write(
        &registry,
        serde_json::json!([
            {"id": "dup-a", "name": "normal", "rootPath": root, "addedAt": "2024-01-01T00:00:00Z"},
            {"id": "dup-b", "name": "normal", "rootPath": root, "addedAt": "2024-01-02T00:00:00Z"},
        ])
        .to_string(),
    )
    .unwrap();
    let listed = projects::list_projects(&registry, &home).unwrap();
    assert!(
        listed.iter().all(|p| !p.available),
        "both exact-duplicate entries must be unavailable: {listed:?}"
    );
    // Removing one duplicate makes the remaining entry available again.
    projects::remove_project(&registry, "dup-a").unwrap();
    let listed = projects::list_projects(&registry, &home).unwrap();
    assert_eq!(listed.len(), 1);
    assert!(
        listed[0].available,
        "remaining duplicate must return to available"
    );
    assert_eq!(listed[0].id, "dup-b");
}

#[test]
fn malformed_registry_entry_does_not_lock_list_register_or_remove() {
    let dir = tempdir().unwrap();
    let registry = dir.path().join("projects.json");
    let root = dir.path().join("good");
    let other = dir.path().join("other");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&other).unwrap();
    let canon = |p: &std::path::Path| p.canonicalize().unwrap();
    let home = canon(std::path::Path::new(&std::env::var("HOME").unwrap()));
    // One valid entry, one malformed (root_path wrong type), one with an
    // empty id, and a duplicate of the valid id.
    fs::write(
        &registry,
        serde_json::json!([
            {"id": "good", "name": "good", "rootPath": canon(&root), "addedAt": "2024-01-01T00:00:00Z"},
            {"id": "bad", "name": "bad", "rootPath": 42, "addedAt": "2024-01-01T00:00:00Z"},
            {"id": "", "name": "empty", "rootPath": canon(&other), "addedAt": "2024-01-01T00:00:00Z"},
            {"id": "good", "name": "good-dup", "rootPath": canon(&other), "addedAt": "2024-01-01T00:00:00Z"},
        ])
        .to_string(),
    )
    .unwrap();
    let listed = projects::list_projects(&registry, &home).unwrap();
    assert_eq!(
        listed.len(),
        1,
        "only the first valid entry survives: {listed:?}"
    );
    assert_eq!(listed[0].id, "good");
    assert_eq!(listed[0].root_path, canon(&root).to_string_lossy());
    // Quarantine backup of the original bytes exists exactly once.
    let backups: Vec<_> = fs::read_dir(dir.path())
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().contains(".quarantine-"))
        .collect();
    assert_eq!(backups.len(), 1, "quarantine backup expected");
    assert!(
        fs::read_to_string(backups[0].path())
            .unwrap()
            .contains("\"bad\"")
    );
    // Re-reading the same malformed content neither duplicates the
    // quarantine backup nor re-logs the discards (once per content).
    assert_eq!(projects::list_projects(&registry, &home).unwrap().len(), 1);
    let backups_after: Vec<_> = fs::read_dir(dir.path())
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().contains(".quarantine-"))
        .collect();
    assert_eq!(backups_after.len(), 1, "same content quarantined once");
    // Register still works (and rewrites the registry with valid entries).
    let registered = projects::register_project(&registry, &canon(&other)).unwrap();
    assert_eq!(registered.root_path, canon(&other).to_string_lossy());
    // Remove works even though the file originally held a malformed entry.
    projects::remove_project(&registry, "good").unwrap();
    let listed = projects::list_projects(&registry, &home).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, registered.id);
}

#[test]
fn non_array_and_invalid_json_registries_are_quarantined_as_empty() {
    let dir = tempdir().unwrap();
    let home = dir.path().canonicalize().unwrap();
    for (name, content) in [("badjson.json", "{not json"), ("obj.json", r#"{"id":"x"}"#)] {
        let registry = dir.path().join(name);
        fs::write(&registry, content).unwrap();
        assert!(
            projects::list_projects(&registry, &home)
                .unwrap()
                .is_empty()
        );
        let backups: usize = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().contains(".quarantine-"))
            .count();
        assert!(backups >= 1, "quarantine backup for {name}");
    }
}

#[test]
fn json_preview_preserves_key_order() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.json");
    fs::write(&path, "{\"zeta\":1,\"alpha\":2,\"mid\":3}").unwrap();
    let mut req = request(
        &path,
        agents_manager_core::config::disk_sha256(&path).unwrap(),
    );
    req.mcp_servers = None;
    req.settings_patch = Some(
        serde_json::json!({"alpha": 20})
            .as_object()
            .unwrap()
            .clone(),
    );
    let preview =
        structured::preview_structured(entry(&path, ConfigFormat::Json), &req, None).unwrap();
    let positions: Vec<usize> = ["zeta", "alpha", "mid"]
        .iter()
        .map(|k| preview.content.find(k).unwrap())
        .collect();
    assert!(
        positions.windows(2).all(|w| w[0] < w[1]),
        "key order changed: {}",
        preview.content
    );
    assert!(preview.content.contains("20"), "{}", preview.content);
}

#[test]
fn registry_rejects_home_relative_and_overlapping_roots() {
    let dir = tempdir().unwrap();
    let registry = dir.path().join("projects.json");
    if let Ok(home) = std::env::var("HOME") {
        assert!(projects::register_project(&registry, std::path::Path::new(&home)).is_err());
    }
    assert!(projects::register_project(&registry, std::path::Path::new("relative/path")).is_err());
    let outer = dir.path().join("outer");
    let inner = outer.join("inner");
    fs::create_dir_all(&inner).unwrap();
    let canon_outer = outer.canonicalize().unwrap();
    projects::register_project(&registry, &canon_outer).unwrap();
    assert!(projects::register_project(&registry, &inner.canonicalize().unwrap()).is_err());
    // `~/` expansion resolves and is rejected only if it is home/overlap;
    // a non-existent expanded path is InvalidPath, never CWD-relative.
    assert!(
        projects::register_project(&registry, std::path::Path::new("~/definitely-missing-xyz"))
            .is_err()
    );
}

#[test]
fn switching_transport_removes_incompatible_connection_fields() {
    let dir = tempdir().unwrap();
    for (filename, format, content) in [
        (
            "config.json",
            ConfigFormat::Json,
            r#"{"mcpServers":{"sample":{"command":"old","args":["a"],"custom":1}}}"#,
        ),
        (
            "config.toml",
            ConfigFormat::Toml,
            "[mcp_servers.sample]\ncommand='old'\nargs=['a']\ncustom=1\n",
        ),
    ] {
        let path = dir.path().join(filename);
        fs::write(&path, content).unwrap();
        let mut req = request(
            &path,
            agents_manager_core::config::disk_sha256(&path).unwrap(),
        );
        let server = &mut req.mcp_servers.as_mut().unwrap()[0];
        server.transport = McpTransport::Http;
        server.url = Some("https://example.test".into());
        server.command = None;
        server.args = None;
        let result = structured::preview_structured(entry(&path, format), &req, None).unwrap();
        if format == ConfigFormat::Json {
            let v: serde_json::Value = serde_json::from_str(&result.content).unwrap();
            assert!(v["mcpServers"]["sample"].get("command").is_none());
        } else {
            let v: toml::Value = result.content.parse().unwrap();
            assert!(v["mcp_servers"]["sample"].get("command").is_none());
        }
    }
}

#[test]
fn antigravity_servers_use_the_disabled_flag() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("mcp_config.json");
    fs::write(
        &path,
        r#"{"mcpServers":{"sample":{"command":"old","enabled":true}}}"#,
    )
    .unwrap();
    let hash = agents_manager_core::config::disk_sha256(&path).unwrap();
    let mut target = entry(&path, ConfigFormat::Json);
    target.agent = AgentKind::Antigravity;
    let mut req = request(&path, hash);
    for (enabled, expected) in [(false, Some(true)), (true, None)] {
        if let Some(servers) = req.mcp_servers.as_mut() {
            servers[0].enabled = enabled;
        }
        let preview = structured::preview_structured(target.clone(), &req, None).unwrap();
        let json: serde_json::Value = serde_json::from_str(&preview.content).unwrap();
        let server = &json["mcpServers"]["sample"];
        assert!(server.get("enabled").is_none());
        assert_eq!(
            server.get("disabled").and_then(serde_json::Value::as_bool),
            expected
        );
    }
}

#[test]
fn claude_code_servers_drop_the_ignored_enabled_flag() {
    let dir = tempdir().unwrap();
    let path = dir.path().join(".claude.json");
    fs::write(
        &path,
        r#"{"mcpServers":{"sample":{"command":"old","enabled":false,"custom":1}}}"#,
    )
    .unwrap();
    let hash = agents_manager_core::config::disk_sha256(&path).unwrap();
    let mut target = entry(&path, ConfigFormat::Json);
    target.agent = AgentKind::ClaudeCode;
    let preview = structured::preview_structured(target, &request(&path, hash), None).unwrap();
    let json: serde_json::Value = serde_json::from_str(&preview.content).unwrap();
    let server = &json["mcpServers"]["sample"];
    assert!(server.get("enabled").is_none());
    assert_eq!(server["custom"], 1);
}

#[test]
fn claude_code_remote_servers_carry_a_type() {
    let dir = tempdir().unwrap();
    let path = dir.path().join(".claude.json");
    for (existing, transport, expected) in [
        (r#"{}"#, McpTransport::Http, Some("http")),
        (
            r#"{"type":"sse","url":"x"}"#,
            McpTransport::Http,
            Some("sse"),
        ),
        (r#"{"type":"stdio"}"#, McpTransport::Http, Some("http")),
        (r#"{"type":"http","url":"x"}"#, McpTransport::Stdio, None),
        (r#"{"type":"stdio"}"#, McpTransport::Stdio, Some("stdio")),
    ] {
        fs::write(
            &path,
            format!(r#"{{"mcpServers":{{"sample":{existing}}}}}"#),
        )
        .unwrap();
        let mut req = request(
            &path,
            agents_manager_core::config::disk_sha256(&path).unwrap(),
        );
        if let Some(server) = req.mcp_servers.as_mut().and_then(|s| s.first_mut()) {
            if matches!(transport, McpTransport::Http) {
                server.command = None;
                server.args = None;
                server.url = Some("https://example.com/mcp".into());
            }
            server.transport = transport;
        }
        let mut target = entry(&path, ConfigFormat::Json);
        target.agent = AgentKind::ClaudeCode;
        let preview = structured::preview_structured(target, &req, None).unwrap();
        let json: serde_json::Value = serde_json::from_str(&preview.content).unwrap();
        assert_eq!(json["mcpServers"]["sample"]["type"].as_str(), expected);
    }
}

#[test]
fn unrelated_changes_on_disk_do_not_conflict_a_structured_mcp_edit() {
    let dir = tempfile::tempdir().unwrap();
    let backups = dir.path().join("backups");
    for (name, format, seen, unrelated, related) in [
        (
            ".claude.json",
            ConfigFormat::Json,
            "{\n  \"tokens\": 1,\n  \"mcpServers\": {\"a\": {\"command\": \"x\"}}\n}\n",
            ("\"tokens\": 1", "\"tokens\": 2"),
            ("\"x\"", "\"changed\""),
        ),
        (
            "config.toml",
            ConfigFormat::Toml,
            "tokens = 1\n[mcp_servers.a]\ncommand = \"x\"\n",
            ("tokens = 1", "tokens = 2"),
            ("\"x\"", "\"changed\""),
        ),
    ] {
        let path = dir.path().join(name);
        std::fs::write(&path, seen).unwrap();
        let mut req = request(&path, disk_sha256(&path).unwrap());
        req.mcp_servers = Some(vec![McpServerConfig {
            name: "b".into(),
            transport: McpTransport::Stdio,
            command: Some("y".into()),
            args: None,
            url: None,
            env: Vec::new(),
            enabled: true,
        }]);

        std::fs::write(&path, seen.replace(related.0, related.1)).unwrap();
        assert!(matches!(
            structured::save_structured(entry(&path, format), &req, &backups, Some(seen)),
            Err(CoreError::ExternalConflict)
        ));
        std::fs::write(&path, seen.replace(unrelated.0, unrelated.1)).unwrap();
        // A draft that is not what was read cannot be rebased.
        assert!(matches!(
            structured::save_structured(entry(&path, format), &req, &backups, Some("{}")),
            Err(CoreError::ExternalConflict)
        ));
        structured::save_structured(entry(&path, format), &req, &backups, Some(seen)).unwrap();
        let out = std::fs::read_to_string(&path).unwrap();
        assert!(out.contains(unrelated.1), "{out}");
        assert!(out.contains("\"y\""), "{out}");
    }
}
