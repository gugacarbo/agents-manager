#![allow(clippy::unwrap_used)]

use agents_manager_adapters::{
    AgentAdapter, all_adapters, allowed_config, list_agent_configs, resolve_sync_target,
};
use agents_manager_core::domain::{AgentDetection, AgentKind, ConfigCategory};
use std::fs;
use tempfile::tempdir;

#[test]
fn lists_fixed_and_discovered_files_and_fallback() {
    let home = tempdir().unwrap();
    fs::create_dir_all(home.path().join(".codex/skills/example")).unwrap();
    fs::write(home.path().join(".codex/skills/example/SKILL.md"), "skill").unwrap();
    let entries = list_agent_configs(AgentKind::Codex, home.path());
    assert_eq!(
        entries
            .iter()
            .filter(|e| e.category == ConfigCategory::Skills && e.exists)
            .count(),
        1
    );
    assert!(
        entries
            .iter()
            .any(|e| e.path.ends_with(".codex/config.toml") && !e.exists)
    );
    fs::create_dir_all(home.path().join(".gemini")).unwrap();
    fs::write(home.path().join(".gemini/settings.json"), "{}").unwrap();
    let entries = list_agent_configs(AgentKind::Antigravity, home.path());
    assert!(
        entries
            .iter()
            .any(|e| e.path.ends_with(".gemini/settings.json") && e.exists)
    );
}

#[test]
fn rejects_unlisted_and_symlinked_paths() {
    let home = tempdir().unwrap();
    fs::create_dir_all(home.path().join(".codex")).unwrap();
    let target = home.path().join("outside");
    fs::write(&target, "secret").unwrap();
    assert!(allowed_config(home.path(), &target).is_none());
    #[cfg(unix)]
    {
        // Symlink whose canonical target stays under home: authorized for
        // reading (mirrors the project rule), but the entry keeps
        // `exists=false` under the strict usable rule — not advertised.
        std::os::unix::fs::symlink(&target, home.path().join(".codex/config.toml")).unwrap();
        let entry = allowed_config(home.path(), &home.path().join(".codex/config.toml")).unwrap();
        assert!(!entry.exists, "symlinked entry must not count as usable");
        // Symlink escaping home stays rejected.
        let outside = tempdir().unwrap();
        let external = outside.path().join("external.toml");
        fs::write(&external, "secret").unwrap();
        let escaping = home.path().join(".codex/AGENTS.md");
        std::os::unix::fs::symlink(&external, &escaping).unwrap();
        assert!(allowed_config(home.path(), &escaping).is_none());
    }
}

#[test]
fn discovers_all_native_files_and_rejects_unlisted_siblings() {
    let home = tempdir().unwrap();
    let fixtures = [
        (AgentKind::ClaudeCode, ".claude/settings.json"),
        (AgentKind::ClaudeCode, ".claude.json"),
        (AgentKind::ClaudeCode, ".claude/.claude.json"),
        (AgentKind::ClaudeCode, ".claude/CLAUDE.md"),
        (AgentKind::ClaudeCode, ".claude/skills/example/SKILL.md"),
        (AgentKind::Codex, ".codex/config.toml"),
        (AgentKind::Codex, ".codex/AGENTS.md"),
        (AgentKind::Codex, ".codex/skills/example/SKILL.md"),
        (AgentKind::Codex, ".agents/skills/example/SKILL.md"),
        (AgentKind::Antigravity, ".gemini/config/config.json"),
        (AgentKind::Antigravity, ".gemini/config/mcp_config.json"),
        (AgentKind::Antigravity, ".gemini/GEMINI.md"),
        (AgentKind::Antigravity, ".gemini/config/rules/example.md"),
        (
            AgentKind::Antigravity,
            ".gemini/config/skills/example/SKILL.md",
        ),
        (AgentKind::Antigravity, ".agents/skills/example/SKILL.md"),
        (AgentKind::Antigravity, ".gemini/skills/example/SKILL.md"),
    ];
    for (_, relative) in fixtures {
        let path = home.path().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "content").unwrap();
    }
    for (kind, relative) in fixtures {
        let path = home.path().join(relative);
        assert!(
            list_agent_configs(kind, home.path())
                .iter()
                .any(|entry| entry.exists && entry.path == path.to_str().unwrap()),
            "missing {relative}"
        );
        assert!(
            allowed_config(home.path(), &path).is_some(),
            "denied {relative}"
        );
    }
    assert!(allowed_config(home.path(), &home.path().join(".codex/../.claude.json")).is_none());
    assert!(
        allowed_config(
            home.path(),
            &home.path().join(".gemini/config/rules/other.txt")
        )
        .is_none()
    );
}

#[test]
fn discovers_project_paths_and_only_allows_registered_roots() {
    use agents_manager_adapters::{allowed_project_config, list_project_configs};
    let root = tempdir().unwrap();
    let path = root.path().join(".claude/skills/example/SKILL.md");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "skill").unwrap();
    let configs = list_project_configs(AgentKind::ClaudeCode, root.path());
    assert!(
        configs
            .iter()
            .any(|e| e.path == path.to_str().unwrap() && e.exists)
    );
    assert!(
        configs
            .iter()
            .any(|e| e.path.ends_with(".mcp.json") && !e.exists)
    );
    assert!(allowed_project_config(&[], &path).is_none());
    assert!(allowed_project_config(&[root.path().to_path_buf()], &path).is_some());
    let canonical_root = root.path().canonicalize().unwrap();
    assert!(allowed_project_config(std::slice::from_ref(&canonical_root), &path).is_some());
    assert!(
        allowed_project_config(
            &[root.path().to_path_buf()],
            &canonical_root.join(".claude/skills/example/SKILL.md")
        )
        .is_some()
    );
    assert!(
        allowed_project_config(&[root.path().to_path_buf()], &root.path().join("secret")).is_none()
    );
}

#[test]
fn project_discovery_covers_every_native_path() {
    use agents_manager_adapters::list_project_configs;
    let root = tempdir().unwrap();
    let fixtures = [
        (AgentKind::ClaudeCode, ".mcp.json"),
        (AgentKind::ClaudeCode, ".claude/settings.json"),
        (AgentKind::ClaudeCode, ".claude/settings.local.json"),
        (AgentKind::ClaudeCode, "CLAUDE.md"),
        (AgentKind::ClaudeCode, "CLAUDE.local.md"),
        (AgentKind::ClaudeCode, ".claude/skills/a/SKILL.md"),
        (AgentKind::Codex, ".codex/config.toml"),
        (AgentKind::Codex, "AGENTS.md"),
        (AgentKind::Codex, "AGENTS.override.md"),
        (AgentKind::Codex, ".agents/skills/a/SKILL.md"),
        (AgentKind::Codex, ".codex/skills/a/SKILL.md"),
        (AgentKind::Antigravity, ".agents/mcp_config.json"),
        (AgentKind::Antigravity, "AGENTS.md"),
        (AgentKind::Antigravity, "GEMINI.md"),
        (AgentKind::Antigravity, ".agents/rules/a.md"),
        (AgentKind::Antigravity, ".agents/skills/a/SKILL.md"),
    ];
    for (_, relative) in fixtures {
        let path = root.path().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "content").unwrap();
    }
    for (kind, relative) in fixtures {
        let path = root.path().join(relative);
        assert!(
            list_project_configs(kind, root.path())
                .iter()
                .any(|entry| entry.exists && entry.path == path.to_str().unwrap()),
            "missing {relative}"
        );
    }
}

#[cfg(unix)]
#[test]
fn project_root_replaced_with_symlink_is_not_authorized() {
    use agents_manager_adapters::allowed_project_config;
    let temp = tempdir().unwrap();
    let root = temp.path().join("project");
    let external = temp.path().join("external");
    fs::create_dir(&root).unwrap();
    fs::create_dir(&external).unwrap();
    fs::write(external.join(".mcp.json"), "{}").unwrap();
    fs::remove_dir(&root).unwrap();
    std::os::unix::fs::symlink(&external, &root).unwrap();
    assert!(allowed_project_config(std::slice::from_ref(&root), &root.join(".mcp.json")).is_none());
}

fn adapter(kind: AgentKind) -> Box<dyn AgentAdapter> {
    all_adapters()
        .into_iter()
        .find(|adapter| adapter.kind() == kind)
        .unwrap()
}

#[test]
fn partial_install_with_only_claude_json_is_detected() {
    let home = tempdir().unwrap();
    fs::write(home.path().join(".claude.json"), "{}").unwrap();

    let summary = adapter(AgentKind::ClaudeCode).detect(home.path().into());
    assert!(summary.detection.is_detected());
    assert!(
        summary
            .detection
            .config_path()
            .unwrap()
            .ends_with(".claude.json")
    );
    let path = home.path().join(".claude.json");
    assert!(
        list_agent_configs(AgentKind::ClaudeCode, home.path())
            .iter()
            .any(|entry| entry.path == path.to_str().unwrap() && entry.exists)
    );
    assert!(allowed_config(home.path(), &path).is_some());
}

#[test]
fn partial_install_with_only_gemini_config_is_detected() {
    let home = tempdir().unwrap();
    let config = home.path().join(".gemini/config/config.json");
    fs::create_dir_all(config.parent().unwrap()).unwrap();
    fs::write(&config, "{}").unwrap();

    let summary = adapter(AgentKind::Antigravity).detect(home.path().into());
    assert!(summary.detection.is_detected());
    assert!(
        summary
            .detection
            .config_path()
            .unwrap()
            .ends_with(".gemini/config")
    );
    assert!(allowed_config(home.path(), &config).is_some());
}

#[test]
fn antigravity_lists_both_settings_files_when_both_exist() {
    let home = tempdir().unwrap();
    for relative in [".gemini/config/config.json", ".gemini/settings.json"] {
        let path = home.path().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "{}").unwrap();
    }

    let entries = list_agent_configs(AgentKind::Antigravity, home.path());
    for relative in [".gemini/config/config.json", ".gemini/settings.json"] {
        assert!(
            entries
                .iter()
                .any(|entry| entry.path.ends_with(relative) && entry.exists),
            "missing usable entry {relative}"
        );
    }
}

#[test]
fn antigravity_empty_config_does_not_shadow_valid_legacy_settings_for_sync() {
    let home = tempdir().unwrap();
    let config = home.path().join(".gemini/config/config.json");
    fs::create_dir_all(config.parent().unwrap()).unwrap();
    fs::write(&config, "").unwrap();
    fs::write(home.path().join(".gemini/settings.json"), "{}").unwrap();

    let target = resolve_sync_target(
        AgentKind::Antigravity,
        agents_manager_core::domain::ConfigScope::Global,
        home.path(),
        ConfigCategory::Settings,
        "example",
    )
    .unwrap();
    assert!(target.path.ends_with(".gemini/settings.json"));
    // Both files stay visible in discovery regardless of sync preference.
    let entries = list_agent_configs(AgentKind::Antigravity, home.path());
    assert!(
        entries
            .iter()
            .any(|entry| entry.path.ends_with(".gemini/config/config.json"))
    );
    assert!(
        entries
            .iter()
            .any(|entry| entry.path.ends_with(".gemini/settings.json") && entry.exists)
    );
}

#[cfg(unix)]
#[test]
fn symlinked_configs_are_not_advertised_as_usable() {
    // Claude: whole ~/.claude is a symlink.
    let home = tempdir().unwrap();
    let real_claude = home.path().join("real-claude");
    fs::create_dir_all(&real_claude).unwrap();
    fs::write(real_claude.join("settings.json"), "{}").unwrap();
    std::os::unix::fs::symlink(&real_claude, home.path().join(".claude")).unwrap();
    assert!(matches!(
        adapter(AgentKind::ClaudeCode)
            .detect(home.path().into())
            .detection,
        AgentDetection::Unavailable { .. }
    ));
    let entries = list_agent_configs(AgentKind::ClaudeCode, home.path());
    assert!(
        entries
            .iter()
            .filter(|entry| entry.path.contains("settings.json"))
            .all(|entry| !entry.exists)
    );
    // Not advertised/detected (exists=false above), yet readable through
    // the link because its canonical target stays under home.
    assert!(allowed_config(home.path(), &home.path().join(".claude/settings.json")).is_some());

    // Codex: symlinked skill dir and symlinked SKILL.md are excluded.
    let home = tempdir().unwrap();
    let outside_skill = home.path().join("outside-skill");
    fs::create_dir_all(&outside_skill).unwrap();
    fs::write(outside_skill.join("SKILL.md"), "skill").unwrap();
    fs::create_dir_all(home.path().join(".codex/skills")).unwrap();
    std::os::unix::fs::symlink(&outside_skill, home.path().join(".codex/skills/linked")).unwrap();
    let entries = list_agent_configs(AgentKind::Codex, home.path());
    assert!(
        entries
            .iter()
            .all(|entry| entry.category != ConfigCategory::Skills),
        "symlinked skill must be excluded: {entries:?}"
    );
    assert!(
        allowed_config(
            home.path(),
            &home.path().join(".codex/skills/linked/SKILL.md")
        )
        .is_none()
    );

    // Antigravity: symlinked .gemini/config/config.json is not usable evidence.
    let home = tempdir().unwrap();
    let target = home.path().join("target.json");
    fs::write(&target, "{}").unwrap();
    fs::create_dir_all(home.path().join(".gemini/config")).unwrap();
    std::os::unix::fs::symlink(&target, home.path().join(".gemini/config/config.json")).unwrap();
    let entries = list_agent_configs(AgentKind::Antigravity, home.path());
    assert!(
        entries
            .iter()
            .filter(|entry| entry.path.ends_with(".gemini/config/config.json"))
            .all(|entry| !entry.exists)
    );
    assert!(allowed_config(home.path(), &home.path().join(".gemini/config/config.json")).is_some());
}

#[cfg(unix)]
#[test]
fn saves_through_global_symlink_inside_home_preserve_link_and_missing_entries_open() {
    use agents_manager_core::config::{read_config, save_config};
    use agents_manager_core::domain::SaveConfigRequest;
    let home = tempdir().unwrap();
    fs::create_dir_all(home.path().join(".codex")).unwrap();
    let real = home.path().join("dotfiles/config.toml");
    fs::create_dir_all(real.parent().unwrap()).unwrap();
    fs::write(&real, "n = 1\n").unwrap();
    let link = home.path().join(".codex/config.toml");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let entry = allowed_config(home.path(), &link).unwrap();
    assert!(!entry.exists);
    let doc = read_config(entry.clone()).unwrap();
    assert_eq!(doc.content, "n = 1\n");
    save_config(
        &SaveConfigRequest {
            path: link.display().to_string(),
            content: "n = 2\n".into(),
            expected_sha256: doc.sha256,
            force_overwrite: None,
        },
        &home.path().join("backups"),
    )
    .unwrap();
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink(),
        "link must be preserved on save"
    );
    assert_eq!(fs::read_to_string(&real).unwrap(), "n = 2\n");

    // Missing discovered entry (exists=false) is authorized and opens as
    // an empty document with the absence hash, then creates via save.
    let missing = home.path().join(".codex/AGENTS.md");
    let entry = allowed_config(home.path(), &missing).unwrap();
    assert!(!entry.exists);
    let doc = read_config(entry).unwrap();
    assert_eq!(doc.content, "");
    assert_eq!(
        doc.sha256,
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    save_config(
        &SaveConfigRequest {
            path: missing.display().to_string(),
            content: "# agents\n".into(),
            expected_sha256: doc.sha256,
            force_overwrite: None,
        },
        &home.path().join("backups"),
    )
    .unwrap();
    assert_eq!(fs::read_to_string(&missing).unwrap(), "# agents\n");
}

#[cfg(unix)]
#[test]
fn missing_project_entry_is_authorized_and_opens_empty() {
    use agents_manager_adapters::allowed_project_config;
    use agents_manager_core::config::read_config;
    let root = tempdir().unwrap();
    let missing = root.path().join(".mcp.json");
    let entry = allowed_project_config(&[root.path().to_path_buf()], &missing).unwrap();
    assert!(!entry.exists);
    let doc = read_config(entry).unwrap();
    assert_eq!(doc.content, "");
}

#[cfg(unix)]
#[test]
fn claude_as_regular_file_denies_but_legit_absent_entry_still_authorizes() {
    use agents_manager_adapters::allowed_project_config;
    // `.claude` as a regular file: the `.claude/settings.json` path has a
    // non-directory component, so it must never authorize by lexical
    // fallback — while a legitimate absent entry in a clean project
    // (`.claude/` simply not created yet) keeps authorizing as
    // `exists=false` so the UI can create it.
    let root = tempdir().unwrap();
    fs::write(root.path().join(".claude"), "not a directory").unwrap();
    assert!(
        allowed_project_config(
            &[root.path().to_path_buf()],
            &root.path().join(".claude/settings.json")
        )
        .is_none()
    );
    let clean = tempdir().unwrap();
    let missing = clean.path().join(".claude/settings.json");
    let entry = allowed_project_config(&[clean.path().to_path_buf()], &missing).unwrap();
    assert!(!entry.exists);
    // Resolved paths are canonicalized (macOS tempdirs live under
    // /var -> /private/var), so compare against the canonical ancestor.
    let expected = fs::canonicalize(clean.path())
        .unwrap()
        .join(".claude/settings.json");
    assert_eq!(entry.path, expected.to_string_lossy());
}

#[cfg(unix)]
#[test]
fn missing_project_entry_with_absent_subdir_opens_empty() {
    use agents_manager_adapters::allowed_project_config;
    use agents_manager_core::config::read_config;
    // Regression: `.claude/` absent ⇒ the parent cannot canonicalize;
    // resolution must climb to the project root and re-append the suffix.
    let root = tempdir().unwrap();
    let missing = root.path().join(".claude/settings.json");
    assert!(!root.path().join(".claude").exists());
    let entry = allowed_project_config(&[root.path().to_path_buf()], &missing).unwrap();
    assert!(!entry.exists);
    let doc = read_config(entry).unwrap();
    assert_eq!(doc.content, "");
}

#[cfg(unix)]
#[test]
fn missing_custom_claude_config_dir_entry_opens_empty() {
    use agents_manager_adapters::{ConfigDirs, allowed_config_with_config_dirs};
    use agents_manager_core::config::read_config;
    // Same absent-subdir defect in the CLAUDE_CONFIG_DIR branch: the
    // custom dir itself does not exist yet.
    let temp = tempdir().unwrap();
    let home = temp.path().join("home");
    fs::create_dir_all(&home).unwrap();
    let custom = temp.path().join("custom-claude");
    let missing = custom.join("settings.json");
    let entry = allowed_config_with_config_dirs(
        &home,
        &missing,
        &ConfigDirs::default().with(AgentKind::ClaudeCode, Some(custom.as_path())),
    )
    .unwrap();
    assert!(!entry.exists);
    let doc = read_config(entry).unwrap();
    assert_eq!(doc.content, "");
    // A pending symlinked custom dir stays denied.
    let outside = temp.path().join("outside-missing");
    let link = temp.path().join("linked-claude");
    std::os::unix::fs::symlink(&outside, &link).unwrap();
    assert!(
        allowed_config_with_config_dirs(
            &home,
            &link.join("settings.json"),
            &ConfigDirs::default().with(AgentKind::ClaudeCode, Some(link.as_path()))
        )
        .is_none()
    );
}

#[cfg(unix)]
#[test]
fn dangling_parent_symlink_never_authorizes_global_or_project() {
    use agents_manager_adapters::allowed_project_config;
    use agents_manager_core::config::save_config;
    use agents_manager_core::domain::SaveConfigRequest;
    let temp = tempdir().unwrap();
    let outside = temp.path().join("outside-missing");
    // Global: ~/.claude is a pending symlink to a nonexistent outside dir.
    let home = temp.path().join("home");
    fs::create_dir_all(&home).unwrap();
    std::os::unix::fs::symlink(&outside, home.join(".claude")).unwrap();
    assert!(allowed_config(&home, &home.join(".claude/settings.json")).is_none());
    // Project: same pending parent inside a registered root.
    let root = temp.path().join("project");
    fs::create_dir_all(&root).unwrap();
    std::os::unix::fs::symlink(&outside, root.join(".claude")).unwrap();
    assert!(
        allowed_project_config(
            std::slice::from_ref(&root),
            &root.join(".claude/settings.json")
        )
        .is_none()
    );
    // Even bypassing authorization, save must not create through the link.
    let result = save_config(
        &SaveConfigRequest {
            path: home.join(".claude/settings.json").display().to_string(),
            content: "{}".into(),
            expected_sha256: String::new(),
            force_overwrite: None,
        },
        &temp.path().join("backups"),
    );
    assert!(result.is_err(), "{result:?}");
    assert!(!outside.exists(), "no directory may be created outside");
}

#[test]
fn empty_anchor_directories_are_not_detected() {
    let home = tempdir().unwrap();
    fs::create_dir(home.path().join(".claude")).unwrap();
    fs::create_dir(home.path().join(".codex")).unwrap();
    fs::create_dir_all(home.path().join(".gemini/config")).unwrap();
    fs::create_dir_all(home.path().join(".gemini/antigravity")).unwrap();

    for kind in [
        AgentKind::ClaudeCode,
        AgentKind::Codex,
        AgentKind::Antigravity,
    ] {
        let summary = adapter(kind).detect(home.path().into());
        assert_eq!(
            summary.detection,
            AgentDetection::Missing,
            "{kind:?} empty anchor must be missing"
        );
    }
}

#[test]
fn antigravity_malformed_config_does_not_shadow_valid_legacy_for_sync() {
    let home = tempdir().unwrap();
    let config = home.path().join(".gemini/config/config.json");
    fs::create_dir_all(config.parent().unwrap()).unwrap();
    fs::write(&config, "{not valid json").unwrap();
    fs::write(home.path().join(".gemini/settings.json"), "{}").unwrap();

    let target = resolve_sync_target(
        AgentKind::Antigravity,
        agents_manager_core::domain::ConfigScope::Global,
        home.path(),
        ConfigCategory::Settings,
        "example",
    )
    .unwrap();
    assert!(target.path.ends_with(".gemini/settings.json"));
}

#[test]
fn custom_claude_config_dir_detects_lists_and_authorizes() {
    use agents_manager_adapters::{
        ConfigDirs, allowed_config_with_config_dirs, detect_all_with_config_dirs,
        list_agent_configs_with_config_dirs,
    };
    let home = tempdir().unwrap();
    let custom = home.path().join("custom-claude");
    fs::create_dir_all(&custom).unwrap();
    fs::write(custom.join("settings.json"), "{}").unwrap();

    let summaries = detect_all_with_config_dirs(
        home.path(),
        &ConfigDirs::default().with(AgentKind::ClaudeCode, Some(custom.as_path())),
    );
    let claude = summaries
        .iter()
        .find(|s| s.kind == AgentKind::ClaudeCode)
        .unwrap();
    assert_eq!(
        claude.detection.config_path(),
        Some(custom.to_string_lossy().as_ref())
    );

    let entries = list_agent_configs_with_config_dirs(
        AgentKind::ClaudeCode,
        home.path(),
        &ConfigDirs::default().with(AgentKind::ClaudeCode, Some(custom.as_path())),
    );
    assert!(
        entries
            .iter()
            .any(|e| e.path == custom.join("settings.json").to_string_lossy() && e.exists)
    );
    assert!(
        allowed_config_with_config_dirs(
            home.path(),
            &custom.join("settings.json"),
            &ConfigDirs::default().with(AgentKind::ClaudeCode, Some(custom.as_path()))
        )
        .is_some()
    );
    // Without the override the custom file stays unauthorized.
    assert!(allowed_config(home.path(), &custom.join("settings.json")).is_none());
}

#[test]
fn custom_codex_home_detects_lists_and_authorizes_scoped() {
    use agents_manager_adapters::{
        ConfigDirs, allowed_config_with_config_dirs, detect_all_with_config_dirs,
        list_agent_configs_with_config_dirs,
    };
    let home = tempdir().unwrap();
    let custom = home.path().join("custom-codex");
    fs::create_dir_all(custom.join("skills/demo")).unwrap();
    fs::write(custom.join("config.toml"), "").unwrap();
    fs::write(custom.join("skills/demo/SKILL.md"), "skill").unwrap();
    let secret = custom.join("secret.toml");
    fs::write(&secret, "").unwrap();

    let summaries = detect_all_with_config_dirs(
        home.path(),
        &ConfigDirs::default().with(AgentKind::Codex, Some(custom.as_path())),
    );
    let codex = summaries
        .iter()
        .find(|s| s.kind == AgentKind::Codex)
        .unwrap();
    assert_eq!(
        codex.detection.config_path(),
        Some(custom.to_string_lossy().as_ref())
    );

    let entries = list_agent_configs_with_config_dirs(
        AgentKind::Codex,
        home.path(),
        &ConfigDirs::default().with(AgentKind::Codex, Some(custom.as_path())),
    );
    assert!(
        entries
            .iter()
            .any(|e| e.path == custom.join("config.toml").to_string_lossy() && e.exists)
    );
    assert!(
        entries.iter().any(|e| {
            e.path == custom.join("skills/demo/SKILL.md").to_string_lossy() && e.exists
        })
    );
    assert!(
        allowed_config_with_config_dirs(
            home.path(),
            &custom.join("config.toml"),
            &ConfigDirs::default().with(AgentKind::Codex, Some(custom.as_path()))
        )
        .is_some()
    );
    // Scoped to the resolved dir: siblings stay unauthorized, and without
    // the override the custom file stays unauthorized.
    assert!(
        allowed_config_with_config_dirs(
            home.path(),
            &secret,
            &ConfigDirs::default().with(AgentKind::Codex, Some(custom.as_path()))
        )
        .is_none()
    );
    assert!(allowed_config(home.path(), &custom.join("config.toml")).is_none());
    // Injected home preserved: default detection sees only ~/.codex.
    assert_eq!(
        adapter(AgentKind::Codex)
            .detect(home.path().into())
            .detection,
        AgentDetection::Missing
    );
}

#[cfg(all(unix, not(target_os = "macos")))]
#[test]
fn non_utf8_home_and_skill_names_do_not_degrade_detection() {
    use std::os::unix::ffi::OsStrExt;

    let temp = tempdir().unwrap();
    let mut home_bytes = temp.path().as_os_str().as_bytes().to_vec();
    home_bytes.push(0xff);
    let home = std::path::PathBuf::from(std::ffi::OsStr::from_bytes(&home_bytes));
    fs::create_dir_all(home.join(".claude/skills")).unwrap();
    fs::write(home.join(".claude/settings.json"), "{}").unwrap();
    let mut skill_bytes = b"skill".to_vec();
    skill_bytes.push(0xff);
    let skill_dir = home
        .join(".claude/skills")
        .join(std::ffi::OsStr::from_bytes(&skill_bytes));
    fs::create_dir(&skill_dir).unwrap();
    fs::write(skill_dir.join("SKILL.md"), "skill").unwrap();

    // The serializable path does not round-trip to the real PathBuf, so
    // detection is Unavailable (not Detected with a broken path, not Missing).
    let summary = adapter(AgentKind::ClaudeCode).detect(home.as_path().into());
    assert!(
        matches!(
            &summary.detection,
            AgentDetection::Unavailable { reason } if reason.contains("UTF-8")
        ),
        "{summary:?}"
    );
    assert!(!summary.detection.is_detected());
    assert!(summary.detection.config_path().is_none());
    // Round 2: a non-round-trippable path is born `exists=false` (honest
    // in Configs) — the entries stay listed, never advertised usable.
    let entries = list_agent_configs(AgentKind::ClaudeCode, &home);
    assert!(
        entries
            .iter()
            .any(|entry| entry.category == ConfigCategory::Settings && !entry.exists)
    );
    assert!(
        entries
            .iter()
            .any(|entry| entry.category == ConfigCategory::Skills && !entry.exists),
        "non-UTF-8 skill name must not produce a broken entry"
    );
}

#[cfg(unix)]
#[test]
fn unreadable_candidate_dir_is_unavailable_not_missing() {
    use std::os::unix::fs::PermissionsExt;
    let home = tempdir().unwrap();
    let codex = home.path().join(".codex");
    fs::create_dir(&codex).unwrap();
    fs::set_permissions(&codex, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read_dir(&codex).is_ok() {
        // Root bypasses permissions; nothing to prove.
        let _ = fs::set_permissions(&codex, fs::Permissions::from_mode(0o755));
        return;
    }
    let summary = adapter(AgentKind::Codex).detect(home.path().into());
    let _ = fs::set_permissions(&codex, fs::Permissions::from_mode(0o755));
    assert!(
        matches!(summary.detection, AgentDetection::Unavailable { .. }),
        "{summary:?}"
    );
}
