//! Unit tests for the library module, kept out of library.rs to hold its size ceiling.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use tempfile::tempdir;

fn base_selection(
    category: ConfigCategory,
    name: &str,
    conflict_action: ImportConflictAction,
    confirm_literal_secrets: Option<bool>,
) -> LibraryImportSelection {
    LibraryImportSelection {
        candidate_id: format!("cand-{name}"),
        category,
        agent: None,
        name: name.into(),
        source_kind: ImportSourceKind::Global,
        source_path: "/tmp/source".into(),
        project_id: None,
        ssh_env_id: None,
        mcp_server_name: None,
        conflict_action,
        confirm_literal_secrets,
        source_sha256: None,
    }
}

#[test]
fn builds_one_candidate_per_mcp_server_from_json_and_codex_toml_without_duplicates() {
    let tmp = tempdir().unwrap();
    let lib = tmp.path().join("library");
    let sources = vec![
            ImportSourceEntry {
                agent: AgentKind::ClaudeCode,
                category: ConfigCategory::Mcps,
                format: ConfigFormat::Json,
                source_kind: ImportSourceKind::Global,
                source_label: "Global".into(),
                project_id: None,
                ssh_env_id: None,
                source_path: "/home/u/.claude.json".into(),
                label: ".claude.json".into(),
                content: r#"{"mcpServers":{"zeta":{"command":"npx"},"alpha":{"command":"uvx","env":{"API_KEY":"sk-live-secret"}}}}"#.into(),
                has_aux_secrets: false,
                source_fingerprint: None,
            },
            ImportSourceEntry {
                agent: AgentKind::Codex,
                category: ConfigCategory::Settings,
                format: ConfigFormat::Toml,
                source_kind: ImportSourceKind::Global,
                source_label: "Global".into(),
                project_id: None,
                ssh_env_id: None,
                source_path: "/home/u/.codex/config.toml".into(),
                label: "config.toml".into(),
                content: "model = \"gpt-5\"\n[mcp_servers.docs]\ncommand = \"npx\"\n[mcp_servers.git]\ncommand = \"uvx\"\n".into(),
                has_aux_secrets: false,
                source_fingerprint: None,
            },
            // Duplicate Codex MCP source entry for the same file (as CodexAdapter emits both)
            ImportSourceEntry {
                agent: AgentKind::Codex,
                category: ConfigCategory::Mcps,
                format: ConfigFormat::Toml,
                source_kind: ImportSourceKind::Global,
                source_label: "Global".into(),
                project_id: None,
                ssh_env_id: None,
                source_path: "/home/u/.codex/config.toml".into(),
                label: "config.toml".into(),
                content: "model = \"gpt-5\"\n[mcp_servers.docs]\ncommand = \"npx\"\n[mcp_servers.git]\ncommand = \"uvx\"\n".into(),
                has_aux_secrets: false,
                source_fingerprint: None,
            },
        ];

    let candidates = build_import_candidates(&lib, &sources).unwrap();
    let mcps: Vec<&LibraryImportCandidate> = candidates
        .iter()
        .filter(|c| c.category == ConfigCategory::Mcps)
        .collect();
    assert_eq!(mcps.len(), 4);
    assert_eq!(mcps[0].name, "alpha");
    assert!(mcps[0].has_literal_secrets);
    assert_eq!(mcps[0].mcp_server_name.as_deref(), Some("alpha"));
    assert!(mcps[0].preview_content.contains("\"mcpServers\""));
    assert!(mcps[0].preview_content.contains("\"alpha\""));
    assert!(!mcps[0].preview_content.contains("\"zeta\""));
    assert_eq!(mcps[1].name, "zeta");
    assert!(!mcps[1].has_literal_secrets);
    assert_eq!(mcps[2].name, "docs");
    assert_eq!(mcps[3].name, "git");

    let settings: Vec<&LibraryImportCandidate> = candidates
        .iter()
        .filter(|c| c.category == ConfigCategory::Settings)
        .collect();
    assert_eq!(settings.len(), 1);
    assert_eq!(settings[0].name, "config");
    assert!(settings[0].preview_content.contains("\"model\": \"gpt-5\""));
}

#[test]
fn promote_extracts_single_mcp_server_or_all_and_errors_when_missing() {
    let tmp = tempdir().unwrap();
    let lib = tmp.path().join("library");
    let mcp_file = tmp.path().join("mcp.json");
    fs::write(
        &mcp_file,
        r#"{"mcpServers":{"one":{"command":"npx"},"two":{"command":"uvx"}}}"#,
    )
    .unwrap();

    let entry = ConfigFileEntry {
        agent: AgentKind::ClaudeCode,
        category: ConfigCategory::Mcps,
        label: "mcp.json".into(),
        path: mcp_file.display().to_string(),
        format: ConfigFormat::Json,
        exists: true,
    };

    let single = promote(&lib, entry.clone(), "one", None, Some("one")).unwrap();
    let single_content = read_item(&lib, &single.id).unwrap().content;
    assert!(single_content.contains("\"one\""));
    assert!(!single_content.contains("\"two\""));

    let missing = promote(&lib, entry.clone(), "missing", None, Some("does-not-exist"));
    assert!(matches!(missing, Err(CoreError::NotFound { .. })));

    let all = promote(&lib, entry, "all-servers", None, None).unwrap();
    let all_content = read_item(&lib, &all.id).unwrap().content;
    assert!(all_content.contains("\"one\""));
    assert!(all_content.contains("\"two\""));
}

#[test]
fn import_handles_skip_overwrite_rename_and_never_touches_sync_state() {
    let tmp = tempdir().unwrap();
    let lib = tmp.path().join("library");

    let first = import_single_item(
        &lib,
        &base_selection(
            ConfigCategory::Rules,
            "global-rule",
            ImportConflictAction::Overwrite,
            None,
        ),
        "v1",
        None,
        None,
    );
    assert_eq!(first.status, LibraryImportItemStatus::Imported);
    assert!(!lib.join("sync-state.json").exists());

    // Candidate discovery now flags conflictStatus as Existing
    let candidates = build_import_candidates(
        &lib,
        &[ImportSourceEntry {
            agent: AgentKind::ClaudeCode,
            category: ConfigCategory::Rules,
            format: ConfigFormat::Markdown,
            source_kind: ImportSourceKind::Global,
            source_label: "Global".into(),
            project_id: None,
            ssh_env_id: None,
            source_path: "/home/u/.claude/global-rule.md".into(),
            label: "global-rule.md".into(),
            content: "v2".into(),
            has_aux_secrets: false,
            source_fingerprint: None,
        }],
    )
    .unwrap();
    assert_eq!(
        candidates[0].conflict_status,
        ImportConflictStatus::Existing
    );

    // Skip leaves v1 untouched
    let skipped = import_single_item(
        &lib,
        &base_selection(
            ConfigCategory::Rules,
            "global-rule",
            ImportConflictAction::Skip,
            None,
        ),
        "v2",
        None,
        None,
    );
    assert_eq!(skipped.status, LibraryImportItemStatus::Skipped);
    assert_eq!(read_item(&lib, "rules--global-rule").unwrap().content, "v1");

    // Rename with existing name fails
    let rename_conflict = import_single_item(
        &lib,
        &base_selection(
            ConfigCategory::Rules,
            "global-rule",
            ImportConflictAction::Rename,
            None,
        ),
        "v2",
        None,
        None,
    );
    assert_eq!(rename_conflict.status, LibraryImportItemStatus::Failed);

    // Rename with new name creates new item
    let renamed = import_single_item(
        &lib,
        &base_selection(
            ConfigCategory::Rules,
            "global-rule-copy",
            ImportConflictAction::Rename,
            None,
        ),
        "v2",
        None,
        None,
    );
    assert_eq!(renamed.status, LibraryImportItemStatus::Imported);
    assert_eq!(
        read_item(&lib, "rules--global-rule-copy").unwrap().content,
        "v2"
    );
    assert_eq!(read_item(&lib, "rules--global-rule").unwrap().content, "v1");

    // Overwrite replaces existing content
    let overwritten = import_single_item(
        &lib,
        &base_selection(
            ConfigCategory::Rules,
            "global-rule",
            ImportConflictAction::Overwrite,
            None,
        ),
        "v3",
        None,
        None,
    );
    assert_eq!(overwritten.status, LibraryImportItemStatus::Overwritten);
    assert_eq!(read_item(&lib, "rules--global-rule").unwrap().content, "v3");
    assert!(!lib.join("sync-state.json").exists());
}

#[test]
fn import_blocks_unconfirmed_secrets_and_allows_when_confirmed() {
    let tmp = tempdir().unwrap();
    let lib = tmp.path().join("library");
    let secret_mcp = r#"{"mcpServers":{"s":{"env":{"API_TOKEN":"literal-secret"}}}}"#;

    let blocked = import_single_item(
        &lib,
        &base_selection(
            ConfigCategory::Mcps,
            "s",
            ImportConflictAction::Overwrite,
            None,
        ),
        secret_mcp,
        None,
        None,
    );
    assert_eq!(blocked.status, LibraryImportItemStatus::Failed);
    assert!(matches!(
        blocked.error,
        Some(CoreError::SecretConfirmationRequired)
    ));
    assert!(list_items(&lib).unwrap().is_empty());

    let allowed = import_single_item(
        &lib,
        &base_selection(
            ConfigCategory::Mcps,
            "s",
            ImportConflictAction::Overwrite,
            Some(true),
        ),
        secret_mcp,
        None,
        None,
    );
    assert_eq!(allowed.status, LibraryImportItemStatus::Imported);
    assert!(allowed.item.unwrap().has_literal_secrets);
}

#[test]
fn import_skill_copies_aux_files_from_local_and_bytes_and_rejects_traversal_and_symlinks() {
    let tmp = tempdir().unwrap();
    let lib = tmp.path().join("library");

    // 1) Local skill directory with aux files
    let local_skill = tmp.path().join("local-skill");
    fs::create_dir_all(local_skill.join("scripts")).unwrap();
    fs::write(local_skill.join("SKILL.md"), "# Local Skill").unwrap();
    fs::write(local_skill.join("scripts/run.sh"), "echo ok").unwrap();

    let local_res = import_single_item(
        &lib,
        &base_selection(
            ConfigCategory::Skills,
            "local-skill",
            ImportConflictAction::Overwrite,
            None,
        ),
        "# Local Skill",
        None,
        Some(&local_skill),
    );
    assert_eq!(local_res.status, LibraryImportItemStatus::Imported);
    assert_eq!(
        fs::read_to_string(lib.join("skills/local-skill/scripts/run.sh")).unwrap(),
        "echo ok"
    );

    // 2) Remote skill bytes with aux files
    let aux = vec![ImportSkillFile {
        relative_path: "references/guide.md".into(),
        bytes: b"# Guide".to_vec(),
    }];
    let remote_res = import_single_item(
        &lib,
        &base_selection(
            ConfigCategory::Skills,
            "remote-skill",
            ImportConflictAction::Overwrite,
            None,
        ),
        "# Remote Skill",
        Some(&aux),
        None,
    );
    assert_eq!(remote_res.status, LibraryImportItemStatus::Imported);
    assert_eq!(
        fs::read_to_string(lib.join("skills/remote-skill/references/guide.md")).unwrap(),
        "# Guide"
    );

    // 3) Reject path traversal in aux bytes
    let bad_aux = vec![ImportSkillFile {
        relative_path: "../escape.txt".into(),
        bytes: b"nope".to_vec(),
    }];
    let bad_res = import_single_item(
        &lib,
        &base_selection(
            ConfigCategory::Skills,
            "bad-skill",
            ImportConflictAction::Overwrite,
            None,
        ),
        "# Bad",
        Some(&bad_aux),
        None,
    );
    assert_eq!(bad_res.status, LibraryImportItemStatus::Failed);
    assert!(matches!(
        bad_res.error,
        Some(CoreError::PathNotAllowed { .. })
    ));
    assert!(!lib.join("skills/bad-skill").exists());

    // 4) Reject symlink in local skill dir
    #[cfg(unix)]
    {
        let sym_skill = tmp.path().join("sym-skill");
        fs::create_dir_all(&sym_skill).unwrap();
        fs::write(sym_skill.join("SKILL.md"), "# Sym").unwrap();
        std::os::unix::fs::symlink("/etc/hosts", sym_skill.join("link.txt")).unwrap();
        let sym_res = import_single_item(
            &lib,
            &base_selection(
                ConfigCategory::Skills,
                "sym-skill",
                ImportConflictAction::Overwrite,
                None,
            ),
            "# Sym",
            None,
            Some(&sym_skill),
        );
        assert_eq!(sym_res.status, LibraryImportItemStatus::Failed);
        assert!(!lib.join("skills/sym-skill").exists());
    }
}

#[test]
fn import_preserves_agent_on_settings_candidates_and_items() {
    let tmp = tempdir().unwrap();
    let lib = tmp.path().join("library");
    let state = tmp.path().join("state");
    let sources = vec![
        ImportSourceEntry {
            agent: AgentKind::ClaudeCode,
            category: ConfigCategory::Settings,
            format: ConfigFormat::Json,
            source_kind: ImportSourceKind::Global,
            source_label: "Global".into(),
            project_id: None,
            ssh_env_id: None,
            source_path: "/home/u/.claude/settings.json".into(),
            label: "settings.json".into(),
            content: r#"{"theme":"dark"}"#.into(),
            has_aux_secrets: false,
            source_fingerprint: None,
        },
        ImportSourceEntry {
            agent: AgentKind::Codex,
            category: ConfigCategory::Settings,
            format: ConfigFormat::Toml,
            source_kind: ImportSourceKind::Global,
            source_label: "Global".into(),
            project_id: None,
            ssh_env_id: None,
            source_path: "/home/u/.codex/config.toml".into(),
            label: "config.toml".into(),
            content: "model = \"gpt-5\"\n".into(),
            has_aux_secrets: false,
            source_fingerprint: None,
        },
    ];

    let candidates = build_import_candidates_with_state(&lib, &state, &sources).unwrap();
    assert_eq!(candidates.len(), 2);
    assert_eq!(
        candidates[0].target_item_id,
        "settings--claude-code--settings"
    );
    assert_eq!(candidates[1].target_item_id, "settings--codex--config");

    let mut sel = base_selection(
        ConfigCategory::Settings,
        "settings",
        ImportConflictAction::Rename,
        None,
    );
    sel.agent = Some(AgentKind::ClaudeCode);
    let imported =
        import_single_item_with_state(&lib, &state, &sel, r#"{"theme":"dark"}"#, None, None);
    assert_eq!(imported.status, LibraryImportItemStatus::Imported);
    let item = imported.item.unwrap();
    assert_eq!(item.id, "settings--claude-code--settings");
    assert_eq!(item.agent, Some(AgentKind::ClaudeCode));
    assert!(lib.join("settings/claude-code/settings.json").is_file());

    let after = build_import_candidates_with_state(&lib, &state, &sources).unwrap();
    assert_eq!(after[0].conflict_status, ImportConflictStatus::Existing);
    assert_eq!(after[1].conflict_status, ImportConflictStatus::New);
}
