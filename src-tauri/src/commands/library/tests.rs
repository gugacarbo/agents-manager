#![allow(clippy::unwrap_used, clippy::expect_used)]
use super::ssh_write::{backup_remote_skill_tree, remote_backup_bucket_hash};
use super::*;

#[test]
fn remote_backup_rotates_independently_per_ssh_target() {
    let dir = tempfile::tempdir().unwrap();
    let backups_dir = dir.path().join("backups");

    for i in 0..(MAX_REMOTE_BACKUPS + 3) {
        backup_remote_content(
            &backups_dir,
            "env-1",
            "/home/u/.claude/CLAUDE.md",
            &format!("a-{i}"),
        )
        .unwrap();
    }
    backup_remote_content(&backups_dir, "env-1", "/home/u/.codex/AGENTS.md", "b-0").unwrap();
    backup_remote_content(&backups_dir, "env-2", "/home/u/.claude/CLAUDE.md", "c-0").unwrap();

    let prefix_a = format!(
        "ssh-sync-{}-",
        remote_backup_bucket_hash("env-1", "/home/u/.claude/CLAUDE.md")
    );
    let prefix_b = format!(
        "ssh-sync-{}-",
        remote_backup_bucket_hash("env-1", "/home/u/.codex/AGENTS.md")
    );
    let prefix_c = format!(
        "ssh-sync-{}-",
        remote_backup_bucket_hash("env-2", "/home/u/.claude/CLAUDE.md")
    );

    let names: Vec<String> = std::fs::read_dir(&backups_dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();

    assert_eq!(
        names.iter().filter(|n| n.starts_with(&prefix_a)).count(),
        MAX_REMOTE_BACKUPS
    );
    assert_eq!(names.iter().filter(|n| n.starts_with(&prefix_b)).count(), 1);
    assert_eq!(names.iter().filter(|n| n.starts_with(&prefix_c)).count(), 1);
}

#[test]
fn import_fingerprint_missing_fails_and_mismatch_conflicts() {
    assert!(
        import_fingerprint_error(None, "abc").is_some(),
        "absent fingerprint must fail, never skip"
    );
    assert!(import_fingerprint_error(Some(""), "abc").is_some());
    assert!(import_fingerprint_error(Some("  "), "abc").is_some());
    assert_eq!(
        import_fingerprint_error(Some("nope"), "abc"),
        Some(CoreError::ExternalConflict)
    );
    assert_eq!(import_fingerprint_error(Some("abc"), "abc"), None);
}

#[test]
fn import_resolve_fingerprint_matches_candidate_for_mcp_and_settings() {
    use agents_manager_core::domain::LibraryImportSelection;
    use agents_manager_core::library::ImportSourceEntry;
    let dir = tempfile::tempdir().unwrap();
    let lib = dir.path().join("library");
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
            content: r#"{"mcpServers":{"alpha":{"command":"uvx"}}}"#.into(),
            has_aux_secrets: false,
            source_fingerprint: None,
        },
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
            content: r#"{"theme":"dark","model":"opus"}"#.into(),
            has_aux_secrets: false,
            source_fingerprint: None,
        },
    ];
    let candidates = agents_manager_core::library::build_import_candidates(&lib, &sources).unwrap();
    assert_eq!(candidates.len(), 2);
    for candidate in &candidates {
        // Mirror resolve_import_source: normalize raw content, then hash.
        let source = sources
            .iter()
            .find(|s| s.category == candidate.category)
            .unwrap();
        let resolved_content = normalize_import_content(
            candidate.category,
            &source.source_path,
            source.format,
            &source.content,
            candidate.mcp_server_name.as_deref(),
        )
        .unwrap();
        let resolved_fingerprint =
            agents_manager_core::library::content_sha256(resolved_content.as_bytes());
        assert_eq!(
            resolved_fingerprint, candidate.source_sha256,
            "resolve fingerprint must equal candidate hash for {:?}",
            candidate.category
        );
        assert_eq!(
            import_fingerprint_error(Some(&candidate.source_sha256), &resolved_fingerprint),
            None
        );
        let _selection = LibraryImportSelection {
            candidate_id: candidate.candidate_id.clone(),
            category: candidate.category,
            agent: Some(candidate.agent),
            name: candidate.name.clone(),
            source_kind: candidate.source_kind,
            source_path: candidate.source_path.clone(),
            project_id: candidate.project_id.clone(),
            ssh_env_id: candidate.ssh_env_id.clone(),
            mcp_server_name: candidate.mcp_server_name.clone(),
            conflict_action: ImportConflictAction::Overwrite,
            confirm_literal_secrets: None,
            source_sha256: Some(candidate.source_sha256.clone()),
        };
    }
}

#[test]
fn remote_skill_aux_backup_writes_tree_and_rejects_traversal() {
    let dir = tempfile::tempdir().unwrap();
    let backups = dir.path().join("backups");
    let aux = vec![ImportSkillFile {
        relative_path: "refs/old.md".into(),
        bytes: b"secret aux".to_vec(),
    }];
    let bucket = backup_remote_skill_tree(
        &backups,
        "env-1",
        "/home/u/.claude/skills/demo/SKILL.md",
        Some("# Demo"),
        &aux,
        &[],
    )
    .unwrap();
    let bucket = Path::new(&bucket);
    assert_eq!(
        std::fs::read_to_string(bucket.join("SKILL.md")).unwrap(),
        "# Demo"
    );
    assert_eq!(
        std::fs::read_to_string(bucket.join("refs/old.md")).unwrap(),
        "secret aux"
    );
    let bad = vec![ImportSkillFile {
        relative_path: "../escape.md".into(),
        bytes: b"nope".to_vec(),
    }];
    assert!(
        backup_remote_skill_tree(
            &backups,
            "env-1",
            "/home/u/.claude/skills/demo/SKILL.md",
            Some("# Demo"),
            &bad,
            &[],
        )
        .is_err()
    );
    // The failed one leaves nothing behind to evict a complete backup.
    assert_eq!(std::fs::read_dir(&backups).unwrap().count(), 1);
}

#[test]
fn remote_skill_tree_backups_keep_only_the_ten_newest() {
    let dir = tempfile::tempdir().unwrap();
    let backups = dir.path().join("backups");
    let target = "/home/u/.claude/skills/demo/SKILL.md";
    let other = "/home/u/.claude/skills/other/SKILL.md";
    for n in 0..12 {
        backup_remote_skill_tree(&backups, "env-1", target, Some(&format!("v{n}")), &[], &[])
            .unwrap();
    }
    backup_remote_skill_tree(&backups, "env-1", other, Some("other"), &[], &[]).unwrap();
    let kept = |prefix: &str| {
        let mut names: Vec<String> = std::fs::read_dir(&backups)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with(prefix))
            .collect();
        names.sort();
        names
    };
    let target_prefix = format!("ssh-sync-{}-", remote_backup_bucket_hash("env-1", target));
    let kept_target = kept(&target_prefix);
    assert_eq!(kept_target.len(), 10);
    let newest = std::fs::read_to_string(
        Path::new(&backups)
            .join(kept_target.last().unwrap())
            .join("SKILL.md"),
    )
    .unwrap();
    assert_eq!(newest, "v11");
    let other_prefix = format!("ssh-sync-{}-", remote_backup_bucket_hash("env-1", other));
    assert_eq!(kept(&other_prefix).len(), 1);
}

#[test]
fn apply_request_is_built_from_deduped_plans_not_raw_request() {
    // Global + a project rooted at home resolve to the same path: the
    // second plan is deduped away, so the stored apply request must hold
    // exactly the surviving plan's selection paired with its preview.
    let entry = ConfigFileEntry {
        agent: AgentKind::ClaudeCode,
        category: ConfigCategory::Rules,
        label: "rule".into(),
        path: "/home/u/.claude/rules/demo.md".into(),
        format: ConfigFormat::Markdown,
        exists: false,
    };
    let global = SyncSelection {
        agent: AgentKind::ClaudeCode,
        scope: ConfigScope::Global,
        project_id: None,
        ssh_env_id: None,
        copy: None,
    };
    let plans = vec![TargetPlan {
        resolved: ResolvedSyncTarget {
            entry: entry.clone(),
            scope: ConfigScope::Global,
            project_id: None,
            ssh_env_id: None,
            copy: true,
        },
        ssh_env: None,
        selection: global.clone(),
    }];
    let previews = vec![SyncPreviewItem {
        target_path: entry.path.clone(),
        agent: AgentKind::ClaudeCode,
        scope: ConfigScope::Global,
        project_id: None,
        ssh_env_id: None,
        strategy: agents_manager_core::domain::SyncStrategy::Copy,
        current_content: None,
        proposed_content: "text".into(),
        expected_sha256: Some("hash-1".into()),
        changed: true,
        warnings: Vec::new(),
        current_secret_spans: Vec::new(),
        proposed_secret_spans: Vec::new(),
        skill_aux_files: Vec::new(),
    }];
    let apply = build_apply_request("rules--demo", &plans, &previews);
    assert_eq!(apply.targets.len(), 1);
    assert_eq!(apply.targets[0].selection, global);
    assert_eq!(apply.targets[0].expected_sha256.as_deref(), Some("hash-1"));
    assert_eq!(preview_keys(&plans), vec![entry.path]);
}

#[test]
fn local_sync_target_honors_custom_codex_home_and_defaults_to_home() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let custom = dir.path().join("custom-codex");
    std::fs::create_dir_all(&home).unwrap();
    // Custom CODEX_HOME: global Codex lands inside the custom dir and
    // the custom dir is the containment root (safe even outside home).
    let (entry, effective_root) = resolve_local_sync_target(
        AgentKind::Codex,
        ConfigScope::Global,
        &home,
        ConfigCategory::Settings,
        "example",
        None,
        Some(&custom),
    )
    .unwrap();
    assert_eq!(entry.path, custom.join("config.toml").display().to_string());
    assert_eq!(effective_root, custom);
    assert!(agents_manager_adapters::safe_sync_target(
        &effective_root,
        Path::new(&entry.path),
        false,
    ));
    // No override: plain home/.codex mapping with home as root.
    let (entry, effective_root) = resolve_local_sync_target(
        AgentKind::Codex,
        ConfigScope::Global,
        &home,
        ConfigCategory::Settings,
        "example",
        None,
        None,
    )
    .unwrap();
    assert_eq!(
        entry.path,
        home.join(".codex/config.toml").display().to_string()
    );
    assert_eq!(effective_root, home);
    // Project scope ignores the custom dir (root-relative mapping).
    let (entry, effective_root) = resolve_local_sync_target(
        AgentKind::Codex,
        ConfigScope::Project,
        &home,
        ConfigCategory::Settings,
        "example",
        None,
        Some(&custom),
    )
    .unwrap();
    assert_eq!(effective_root, home);
    assert!(Path::new(&entry.path).starts_with(&home));
}

#[test]
fn local_sync_target_claude_mcps_follow_explicit_claude_config_dir() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let custom_claude = dir.path().join("custom-claude");
    std::fs::create_dir_all(&home).unwrap();
    // Unset CLAUDE_CONFIG_DIR (None): Mcps land at home/.claude.json, outside
    // the claude dir, so home is the root.
    let (entry, effective_root) = resolve_local_sync_target(
        AgentKind::ClaudeCode,
        ConfigScope::Global,
        &home,
        ConfigCategory::Mcps,
        "example",
        None,
        None,
    )
    .unwrap();
    assert_eq!(entry.path, home.join(".claude.json").display().to_string());
    assert_eq!(effective_root, home);
    assert!(agents_manager_adapters::safe_sync_target(
        &effective_root,
        Path::new(&entry.path),
        false,
    ));
    // Explicit CLAUDE_CONFIG_DIR outside home: Claude Code reads Mcps from
    // <dir>/.claude.json, so the sync must land there and the custom dir is
    // the containment root.
    let (entry, effective_root) = resolve_local_sync_target(
        AgentKind::ClaudeCode,
        ConfigScope::Global,
        &home,
        ConfigCategory::Mcps,
        "example",
        Some(&custom_claude),
        None,
    )
    .unwrap();
    assert_eq!(
        entry.path,
        custom_claude.join(".claude.json").display().to_string()
    );
    assert_eq!(effective_root, custom_claude);
    assert!(agents_manager_adapters::safe_sync_target(
        &effective_root,
        Path::new(&entry.path),
        false,
    ));
    // Sanity: a category that does land under the custom dir (Settings)
    // still uses the custom dir as the containment root.
    let (entry, effective_root) = resolve_local_sync_target(
        AgentKind::ClaudeCode,
        ConfigScope::Global,
        &home,
        ConfigCategory::Settings,
        "example",
        Some(&custom_claude),
        None,
    )
    .unwrap();
    assert_eq!(
        entry.path,
        custom_claude.join("settings.json").display().to_string()
    );
    assert_eq!(effective_root, custom_claude);
    assert!(agents_manager_adapters::safe_sync_target(
        &effective_root,
        Path::new(&entry.path),
        false,
    ));
}

#[test]
fn import_settings_agent_mismatch_fails_only_for_settings() {
    use agents_manager_core::domain::AgentKind::*;
    // Settings + divergent explicit agent: fail.
    assert!(
        import_settings_agent_error(ConfigCategory::Settings, Some(Codex), ClaudeCode).is_some()
    );
    // Settings + matching / absent agent: ok (absent derives from source).
    assert!(
        import_settings_agent_error(ConfigCategory::Settings, Some(ClaudeCode), ClaudeCode)
            .is_none()
    );
    assert!(import_settings_agent_error(ConfigCategory::Settings, None, Codex).is_none());
    // Non-Settings categories are not agent-scoped.
    assert!(import_settings_agent_error(ConfigCategory::Mcps, Some(Codex), ClaudeCode).is_none());
    assert!(import_settings_agent_error(ConfigCategory::Skills, Some(Codex), ClaudeCode).is_none());
}

#[test]
fn import_project_id_must_agree_with_resolved_source() {
    let root = Path::new("/work/app");
    let inside = Path::new("/work/app/.codex/config.toml");
    let outside = Path::new("/elsewhere/config.toml");
    // Project + id whose root contains the source: ok.
    assert!(
        import_project_error(ImportSourceKind::Project, Some("p1"), Some(root), inside).is_none()
    );
    // Project + id resolving outside its root (or unknown project): fail.
    assert!(
        import_project_error(ImportSourceKind::Project, Some("p1"), Some(root), outside).is_some()
    );
    assert!(import_project_error(ImportSourceKind::Project, Some("p1"), None, inside).is_some());
    // Project without explicit id: path authorization only.
    assert!(import_project_error(ImportSourceKind::Project, None, None, inside).is_none());
    // Global/SSH candidates never carry a project id: explicit one fails.
    assert!(import_project_error(ImportSourceKind::Global, Some("p1"), None, inside).is_some());
    assert!(import_project_error(ImportSourceKind::Ssh, Some("p1"), None, inside).is_some());
    assert!(import_project_error(ImportSourceKind::Global, None, None, inside).is_none());
    assert!(import_project_error(ImportSourceKind::Ssh, None, None, inside).is_none());
}

#[test]
fn remote_skill_backup_never_degrades_silently() {
    let dir = tempfile::tempdir().unwrap();
    let backups = dir.path().join("backups");
    // No previous tree: nothing to back up, no error.
    assert_eq!(
        remote_skill_tree_backup(&backups, "env-1", "/x/SKILL.md", None, &[], &[]).unwrap(),
        None
    );
    // Traversal aux: error surfaces (caller fails that target) instead of
    // falling back to a SKILL.md-only backup.
    let bad = vec![ImportSkillFile {
        relative_path: "../escape.md".into(),
        bytes: b"nope".to_vec(),
    }];
    assert!(
        remote_skill_tree_backup(&backups, "env-1", "/x/SKILL.md", Some("# Demo"), &bad, &[])
            .is_err()
    );
    // Valid tree: backup_path is the tree bucket holding SKILL.md + aux.
    let aux = vec![ImportSkillFile {
        relative_path: "refs/a.md".into(),
        bytes: b"aux".to_vec(),
    }];
    let bucket =
        remote_skill_tree_backup(&backups, "env-1", "/x/SKILL.md", Some("# Demo"), &aux, &[])
            .unwrap()
            .unwrap();
    let bucket = Path::new(&bucket);
    assert_eq!(
        std::fs::read_to_string(bucket.join("SKILL.md")).unwrap(),
        "# Demo"
    );
    assert_eq!(
        std::fs::read_to_string(bucket.join("refs/a.md")).unwrap(),
        "aux"
    );
}

#[test]
fn import_lists_registered_ssh_environments_without_open_sessions() {
    let temp = tempfile::tempdir().unwrap();
    let registry = temp.path().join("ssh.json");
    std::fs::write(
        &registry,
        r#"[{"id":"a","name":"Work","connection":{"mode":"alias","alias":"work"}}]"#,
    )
    .unwrap();
    let envs = configured_ssh_environments(&registry).unwrap();
    assert_eq!(envs.len(), 1);
    assert_eq!(envs[0].id, "a");
}

#[test]
fn partially_listed_remote_skill_is_neither_synced_nor_deleted() {
    let temp = tempfile::tempdir().unwrap();
    let mut entry = agents_manager_remote::remote_config::RemoteSourceEntry {
        id_hint: "skills--big".into(),
        category: ConfigCategory::Skills,
        agent: None,
        name: "big".into(),
        rel_path: "skills/big/SKILL.md".into(),
        path: "/lib/skills/big/SKILL.md".into(),
        content: "body".into(),
        aux_files: Vec::new(),
        executables: Vec::new(),
        incomplete: true,
    };
    let entries = std::slice::from_ref(&entry);
    assert!(ssh_write::require_complete(entries, "skills--big").is_err());
    assert!(ssh_write::require_complete(entries, "skills--other").is_ok());
    assert!(ssh_write::backup_before_delete(temp.path(), "env", &entry).is_err());
    entry.incomplete = false;
    assert!(ssh_write::backup_before_delete(temp.path(), "env", &entry).is_ok());
}

#[test]
fn failed_remote_skill_backup_evicts_no_older_one() {
    let temp = tempfile::tempdir().unwrap();
    let backup = |relative_path: &str| {
        let aux = agents_manager_core::library::ImportSkillFile {
            relative_path: relative_path.into(),
            bytes: b"x".to_vec(),
        };
        backup_remote_skill_tree(
            temp.path(),
            "env",
            "skills/a/SKILL.md",
            Some("body"),
            &[aux],
            &[],
        )
    };
    let oldest = backup("ok").unwrap();
    for _ in 1..10 {
        backup("ok").unwrap();
    }
    assert!(backup("../escape").is_err());
    assert!(Path::new(&oldest).is_dir());
}
