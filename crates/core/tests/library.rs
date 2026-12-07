#![allow(clippy::unwrap_used)]
use agents_manager_core::{
    domain::{
        AgentKind, ConfigCategory, ConfigFileEntry, ConfigFormat, ConfigScope, LibrarySourceConfig,
        LibrarySourceKind, ResolvedSyncTarget, SaveLibraryItemRequest, SyncStrategy,
        SyncTargetStatus,
    },
    error::CoreError,
    library::{self, ExternalLibraryItem, ImportSkillFile},
};
use std::fs;
use tempfile::tempdir;

#[test]
fn literal_secrets_require_confirmation() {
    let tmp = tempdir().unwrap();
    let req = SaveLibraryItemRequest {
        item_id: None,
        category: ConfigCategory::Mcps,
        agent: None,
        name: "server".into(),
        content: r#"{"mcpServers":{"x":{"env":{"TOKEN":"literal"}}}}"#.into(),
        confirm_literal_secrets: Some(false),
    };
    assert!(library::save_item(tmp.path(), &req).is_err());
    assert!(library::list_items(tmp.path()).unwrap().is_empty());
}

#[test]
fn rule_always_copies_and_skill_symlink_sync_and_broken_status() {
    let tmp = tempdir().unwrap();
    let lib = tmp.path().join("library");
    let rule_dest = tmp.path().join("target.md");
    let rule_item = library::save_item(
        &lib,
        &SaveLibraryItemRequest {
            item_id: None,
            category: ConfigCategory::Rules,
            agent: None,
            name: "rule".into(),
            content: "hello".into(),
            confirm_literal_secrets: None,
        },
    )
    .unwrap();
    let rule_target = ResolvedSyncTarget {
        entry: ConfigFileEntry {
            agent: AgentKind::Codex,
            category: ConfigCategory::Rules,
            label: "rule".into(),
            path: rule_dest.display().to_string(),
            format: ConfigFormat::Markdown,
            exists: false,
        },
        scope: ConfigScope::Global,
        project_id: None,
        ssh_env_id: None,
        copy: false,
    };
    let rule_previews =
        library::preview_sync(&lib, &rule_item.id, std::slice::from_ref(&rule_target)).unwrap();
    assert_eq!(rule_previews[0].strategy, SyncStrategy::Copy);
    let rule_results = library::apply_sync(
        &lib,
        &tmp.path().join("backups"),
        &rule_item.id,
        std::slice::from_ref(&rule_target),
        &rule_previews,
    )
    .unwrap();
    assert!(rule_results[0].applied);
    assert_eq!(rule_results[0].strategy_used, SyncStrategy::Copy);
    assert!(
        !fs::symlink_metadata(&rule_dest)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read_to_string(&rule_dest).unwrap(), "hello");

    let skill_item = library::save_item(
        &lib,
        &SaveLibraryItemRequest {
            item_id: None,
            category: ConfigCategory::Skills,
            agent: None,
            name: "my-skill".into(),
            content: "# Skill".into(),
            confirm_literal_secrets: None,
        },
    )
    .unwrap();
    let skill_dest = tmp.path().join("skills-target/my-skill/SKILL.md");
    let skill_target = ResolvedSyncTarget {
        entry: ConfigFileEntry {
            agent: AgentKind::Codex,
            category: ConfigCategory::Skills,
            label: "my-skill".into(),
            path: skill_dest.display().to_string(),
            format: ConfigFormat::Markdown,
            exists: false,
        },
        scope: ConfigScope::Global,
        project_id: None,
        ssh_env_id: None,
        copy: false,
    };
    let skill_previews =
        library::preview_sync(&lib, &skill_item.id, std::slice::from_ref(&skill_target)).unwrap();
    assert_eq!(skill_previews[0].strategy, SyncStrategy::Symlink);
    let skill_results = library::apply_sync(
        &lib,
        &tmp.path().join("backups"),
        &skill_item.id,
        std::slice::from_ref(&skill_target),
        &skill_previews,
    )
    .unwrap();
    assert!(skill_results[0].applied);
    assert!(
        fs::symlink_metadata(skill_dest.parent().unwrap())
            .unwrap()
            .file_type()
            .is_symlink()
    );
    let items = library::list_items(&lib).unwrap();
    let listed_skill = items.iter().find(|i| i.id == skill_item.id).unwrap();
    assert_eq!(listed_skill.targets[0].status, SyncTargetStatus::InSync);
    library::delete_item(&lib, &skill_item.id).unwrap();
    assert!(
        fs::symlink_metadata(skill_dest.parent().unwrap())
            .unwrap()
            .file_type()
            .is_symlink()
    );
}

fn target(
    path: &std::path::Path,
    category: ConfigCategory,
    format: ConfigFormat,
    copy: bool,
) -> ResolvedSyncTarget {
    ResolvedSyncTarget {
        entry: ConfigFileEntry {
            agent: AgentKind::Codex,
            category,
            label: "target".into(),
            path: path.display().to_string(),
            format,
            exists: path.exists(),
        },
        scope: ConfigScope::Global,
        project_id: None,
        ssh_env_id: None,
        copy,
    }
}
fn create(
    dir: &std::path::Path,
    category: ConfigCategory,
    content: &str,
) -> agents_manager_core::domain::LibraryItem {
    library::save_item(
        dir,
        &SaveLibraryItemRequest {
            item_id: None,
            category,
            agent: None,
            name: "example".into(),
            content: content.into(),
            confirm_literal_secrets: Some(true),
        },
    )
    .unwrap()
}

#[test]
fn conflict_and_explicit_copy_fallback() {
    let tmp = tempdir().unwrap();
    let dir = tmp.path().join("library");
    let dest_dir = tmp.path().join("skill-dest");
    fs::create_dir_all(&dest_dir).unwrap();
    let dest = dest_dir.join("SKILL.md");
    fs::write(&dest, "old").unwrap();

    let item = create(&dir, ConfigCategory::Skills, "new");
    let t = target(&dest, ConfigCategory::Skills, ConfigFormat::Markdown, false);
    let p = library::preview_sync(&dir, &item.id, std::slice::from_ref(&t)).unwrap();
    assert_eq!(p[0].strategy, SyncStrategy::Symlink);
    let r = library::apply_sync(
        &dir,
        &tmp.path().join("backups"),
        &item.id,
        std::slice::from_ref(&t),
        &p,
    )
    .unwrap();
    assert!(!r[0].applied);
    assert_eq!(fs::read_to_string(&dest).unwrap(), "old");

    let t = target(&dest, ConfigCategory::Skills, ConfigFormat::Markdown, true);
    let p = library::preview_sync(&dir, &item.id, std::slice::from_ref(&t)).unwrap();
    assert_eq!(p[0].strategy, SyncStrategy::Copy);
    fs::write(&dest, "external").unwrap();
    let r = library::apply_sync(
        &dir,
        &tmp.path().join("backups"),
        &item.id,
        std::slice::from_ref(&t),
        &p,
    )
    .unwrap();
    assert!(matches!(r[0].error, Some(CoreError::ExternalConflict)));
    assert_eq!(fs::read_to_string(&dest).unwrap(), "external");

    let p = library::preview_sync(&dir, &item.id, std::slice::from_ref(&t)).unwrap();
    let r = library::apply_sync(
        &dir,
        &tmp.path().join("backups"),
        &item.id,
        std::slice::from_ref(&t),
        &p,
    )
    .unwrap();
    assert!(r[0].applied);
    assert_eq!(
        fs::read_to_string(r[0].backup_path.as_ref().unwrap()).unwrap(),
        "external"
    );

    let previews = library::preview_sync(&dir, &item.id, std::slice::from_ref(&t)).unwrap();
    assert!(!previews[0].changed);
    let unchanged = library::apply_sync(
        &dir,
        &tmp.path().join("backups"),
        &item.id,
        std::slice::from_ref(&t),
        &previews,
    )
    .unwrap();
    assert!(unchanged[0].backup_path.is_none());

    fs::write(&dest, "drift").unwrap();
    assert_eq!(
        library::list_items(&dir).unwrap()[0].targets[0].status,
        SyncTargetStatus::Drifted
    );
}
#[test]
fn mcp_json_merges_into_toml_without_losing_unknowns_or_comments() {
    let tmp = tempdir().unwrap();
    let dir = tmp.path().join("lib");
    let dest = tmp.path().join("config.toml");
    fs::write(
        &dest,
        "# keep\n[mcp_servers.demo]\ncustom = true\ncommand = 'old'\n",
    )
    .unwrap();
    let item = create(
        &dir,
        ConfigCategory::Mcps,
        r#"{"mcpServers":{"demo":{"command":"new"}}}"#,
    );
    let t = target(&dest, ConfigCategory::Mcps, ConfigFormat::Toml, false);
    let p = library::preview_sync(&dir, &item.id, std::slice::from_ref(&t)).unwrap();
    assert!(p[0].proposed_content.contains("# keep"));
    assert!(p[0].proposed_content.contains("custom = true"));
    assert!(p[0].proposed_content.contains("new"));
}
#[test]
fn broken_skill_link_is_reported_and_auxiliaries_remain_linked() {
    let tmp = tempdir().unwrap();
    let dir = tmp.path().join("lib");
    let source = tmp.path().join("source");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("SKILL.md"), "hello").unwrap();
    fs::write(source.join("extra.txt"), "extra").unwrap();
    let source_entry = target(
        &source.join("SKILL.md"),
        ConfigCategory::Skills,
        ConfigFormat::Markdown,
        false,
    )
    .entry;
    let item = library::promote(&dir, source_entry, "demo", None, None).unwrap();
    let dest = tmp.path().join("target/demo/SKILL.md");
    let t = target(&dest, ConfigCategory::Skills, ConfigFormat::Markdown, false);
    let p = library::preview_sync(&dir, &item.id, std::slice::from_ref(&t)).unwrap();
    let r = library::apply_sync(
        &dir,
        &tmp.path().join("backups"),
        &item.id,
        std::slice::from_ref(&t),
        &p,
    )
    .unwrap();
    assert!(r[0].applied);
    assert_eq!(
        fs::read_to_string(dest.parent().unwrap().join("extra.txt")).unwrap(),
        "extra"
    );
    fs::remove_dir_all(std::path::Path::new(&item.source_path).parent().unwrap()).unwrap();
    assert_eq!(
        library::list_items(&dir).unwrap()[0].targets[0].status,
        SyncTargetStatus::BrokenSymlink
    );
}
#[test]
fn skill_copy_fallback_updates_existing_files_with_backups() {
    let tmp = tempdir().unwrap();
    let dir = tmp.path().join("lib");
    let source = tmp.path().join("source");
    fs::create_dir(&source).unwrap();
    fs::write(source.join("SKILL.md"), "new").unwrap();
    fs::write(source.join("helper.txt"), "new helper").unwrap();
    let item = library::promote(
        &dir,
        target(
            &source.join("SKILL.md"),
            ConfigCategory::Skills,
            ConfigFormat::Markdown,
            false,
        )
        .entry,
        "demo",
        None,
        None,
    )
    .unwrap();
    let folder = tmp.path().join("target/demo");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("SKILL.md"), "old").unwrap();
    fs::write(folder.join("helper.txt"), "old helper").unwrap();
    let t = target(
        &folder.join("SKILL.md"),
        ConfigCategory::Skills,
        ConfigFormat::Markdown,
        true,
    );
    let p = library::preview_sync(&dir, &item.id, std::slice::from_ref(&t)).unwrap();
    let result = library::apply_sync(
        &dir,
        &tmp.path().join("backups"),
        &item.id,
        std::slice::from_ref(&t),
        &p,
    )
    .unwrap();
    assert!(result[0].applied);
    assert_eq!(
        fs::read_to_string(folder.join("helper.txt")).unwrap(),
        "new helper"
    );
    assert_eq!(
        fs::read_to_string(result[0].backup_path.as_ref().unwrap()).unwrap(),
        "old"
    );
}
#[test]
fn skill_auxiliary_external_edit_after_preview_is_conflict() {
    let tmp = tempdir().unwrap();
    let dir = tmp.path().join("lib");
    let src = tmp.path().join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("SKILL.md"), "new").unwrap();
    fs::write(src.join("aux"), "new").unwrap();
    let item = library::promote(
        &dir,
        target(
            &src.join("SKILL.md"),
            ConfigCategory::Skills,
            ConfigFormat::Markdown,
            false,
        )
        .entry,
        "demo",
        None,
        None,
    )
    .unwrap();
    let dest = tmp.path().join("dest");
    fs::create_dir(&dest).unwrap();
    fs::write(dest.join("SKILL.md"), "old").unwrap();
    fs::write(dest.join("aux"), "old").unwrap();
    let t = target(
        &dest.join("SKILL.md"),
        ConfigCategory::Skills,
        ConfigFormat::Markdown,
        true,
    );
    let p = library::preview_sync(&dir, &item.id, std::slice::from_ref(&t)).unwrap();
    fs::write(dest.join("aux"), "external").unwrap();
    let r = library::apply_sync(
        &dir,
        &tmp.path().join("backup"),
        &item.id,
        std::slice::from_ref(&t),
        &p,
    )
    .unwrap();
    assert!(matches!(
        r[0].error,
        Some(agents_manager_core::error::CoreError::ExternalConflict)
    ));
    assert_eq!(fs::read_to_string(dest.join("aux")).unwrap(), "external");
}
#[test]
fn deleted_item_can_unlink_only_its_managed_symlink() {
    let tmp = tempdir().unwrap();
    let dir = tmp.path().join("lib");
    let dest = tmp.path().join("skill-target/SKILL.md");
    let item = create(&dir, ConfigCategory::Skills, "content");
    let t = target(&dest, ConfigCategory::Skills, ConfigFormat::Markdown, false);
    let p = library::preview_sync(&dir, &item.id, std::slice::from_ref(&t)).unwrap();
    assert_eq!(p[0].strategy, SyncStrategy::Symlink);
    library::apply_sync(
        &dir,
        &tmp.path().join("backup"),
        &item.id,
        std::slice::from_ref(&t),
        &p,
    )
    .unwrap();
    library::delete_item(&dir, &item.id).unwrap();
    library::unlink(&dir, &item.id, &dest).unwrap();
    assert!(fs::symlink_metadata(dest.parent().unwrap()).is_err());
}
#[test]
fn promotion_rejects_literal_secrets_in_skill_auxiliary_files() {
    let tmp = tempdir().unwrap();
    let src = tmp.path().join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("SKILL.md"), "safe").unwrap();
    fs::write(src.join("config.json"), r#"{"env":{"TOKEN":"literal"}}"#).unwrap();
    let lib = tmp.path().join("lib");
    let res = library::promote(
        &lib,
        target(
            &src.join("SKILL.md"),
            ConfigCategory::Skills,
            ConfigFormat::Markdown,
            false,
        )
        .entry,
        "demo",
        None,
        None,
    );
    assert!(matches!(
        res,
        Err(agents_manager_core::error::CoreError::SecretConfirmationRequired)
    ));
    assert!(library::list_items(&lib).unwrap().is_empty());
}
#[test]
fn deleted_library_source_can_be_removed_from_index() {
    let tmp = tempdir().unwrap();
    let dir = tmp.path().join("lib");
    let item = create(&dir, ConfigCategory::Rules, "content");
    fs::remove_file(&item.source_path).unwrap();
    library::delete_item(&dir, &item.id).unwrap();
    assert!(library::list_items(&dir).unwrap().is_empty());
}

#[test]
fn source_config_load_default_and_save_validation() {
    let tmp = tempdir().unwrap();
    let state_dir = tmp.path().join("state");
    let default_local = tmp.path().join("default-library");

    let loaded_default = library::load_source_config(&state_dir, &default_local).unwrap();
    assert_eq!(loaded_default.kind, LibrarySourceKind::Local);
    assert_eq!(
        loaded_default.local_path.as_deref(),
        Some(default_local.to_string_lossy().as_ref())
    );
    assert!(loaded_default.ssh_env_id.is_none());
    assert!(loaded_default.remote_path.is_none());

    // Reject invalid local configs (empty, relative, parent traversal, null byte)
    for bad_path in ["", "   ", "relative/dir", "/tmp/../escape", "/tmp/bad\0dir"] {
        let res = library::save_source_config(
            &state_dir,
            &LibrarySourceConfig {
                kind: LibrarySourceKind::Local,
                local_path: Some(bad_path.into()),
                ssh_env_id: None,
                remote_path: None,
            },
        );
        assert!(res.is_err(), "expected error for local_path {bad_path:?}");
    }

    // Valid local config saves atomically and strips SSH fields
    let custom_local = tmp.path().join("git-library");
    let saved_local = library::save_source_config(
        &state_dir,
        &LibrarySourceConfig {
            kind: LibrarySourceKind::Local,
            local_path: Some(format!(" {} ", custom_local.display())),
            ssh_env_id: Some("ignored".into()),
            remote_path: Some("/ignored".into()),
        },
    )
    .unwrap();
    assert_eq!(saved_local.kind, LibrarySourceKind::Local);
    assert_eq!(
        saved_local.local_path.as_deref(),
        Some(custom_local.to_string_lossy().as_ref())
    );
    assert!(saved_local.ssh_env_id.is_none());
    assert!(saved_local.remote_path.is_none());
    assert_eq!(
        library::load_source_config(&state_dir, &default_local).unwrap(),
        saved_local
    );

    // Reject invalid SSH configs
    let ssh_missing_env = library::save_source_config(
        &state_dir,
        &LibrarySourceConfig {
            kind: LibrarySourceKind::Ssh,
            local_path: None,
            ssh_env_id: Some("   ".into()),
            remote_path: Some("/home/ubuntu/lib".into()),
        },
    );
    assert!(ssh_missing_env.is_err());

    for bad_remote in [
        "",
        "   ",
        ".",
        "./lib",
        "../lib",
        "/home/u/./lib",
        "/home/u/../lib",
        "~other/lib",
        "dir\\sub",
        "/home/u/bad\0lib",
    ] {
        let res = library::save_source_config(
            &state_dir,
            &LibrarySourceConfig {
                kind: LibrarySourceKind::Ssh,
                local_path: None,
                ssh_env_id: Some("env-1".into()),
                remote_path: Some(bad_remote.into()),
            },
        );
        assert!(
            res.is_err(),
            "expected error for remote_path {bad_remote:?}"
        );
    }

    // Valid SSH config saves and clears local_path
    let saved_ssh = library::save_source_config(
        &state_dir,
        &LibrarySourceConfig {
            kind: LibrarySourceKind::Ssh,
            local_path: Some("/ignored".into()),
            ssh_env_id: Some("env-prod".into()),
            remote_path: Some("~/agents-library".into()),
        },
    )
    .unwrap();
    assert_eq!(saved_ssh.kind, LibrarySourceKind::Ssh);
    assert!(saved_ssh.local_path.is_none());
    assert_eq!(saved_ssh.ssh_env_id.as_deref(), Some("env-prod"));
    assert_eq!(saved_ssh.remote_path.as_deref(), Some("~/agents-library"));
    assert_eq!(
        library::load_source_config(&state_dir, &default_local).unwrap(),
        saved_ssh
    );
}

#[test]
fn source_dir_and_state_dir_stay_isolated() {
    let tmp = tempdir().unwrap();
    let source_dir = tmp.path().join("source");
    let state_dir = tmp.path().join("state");
    let backups_dir = tmp.path().join("backups");
    let dest = tmp.path().join("targets/rule.md");

    let saved = library::save_item_with_state(
        &source_dir,
        &state_dir,
        &SaveLibraryItemRequest {
            item_id: None,
            category: ConfigCategory::Rules,
            agent: None,
            name: "team-rule".into(),
            content: "# Always test".into(),
            confirm_literal_secrets: None,
        },
    )
    .unwrap();
    assert!(!source_dir.join("sync-state.json").exists());
    assert!(!source_dir.join("library-source.json").exists());

    let t = target(&dest, ConfigCategory::Rules, ConfigFormat::Markdown, false);
    let previews = library::preview_sync_with_state(
        &source_dir,
        &state_dir,
        &saved.id,
        std::slice::from_ref(&t),
    )
    .unwrap();
    let results = library::apply_sync_with_state(
        &source_dir,
        &state_dir,
        &backups_dir,
        &saved.id,
        std::slice::from_ref(&t),
        &previews,
    )
    .unwrap();
    assert!(results[0].applied);
    assert!(!source_dir.join("sync-state.json").exists());
    assert!(!source_dir.join("library-source.json").exists());
    assert!(state_dir.join("sync-state.json").exists());

    let items = library::list_items_with_state(&source_dir, &state_dir).unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].targets.len(), 1);
    assert_eq!(items[0].targets[0].status, SyncTargetStatus::InSync);

    // Source dir alone has no state targets
    let items_no_state = library::list_items(&source_dir).unwrap();
    assert!(items_no_state[0].targets.is_empty());
}

#[test]
fn discovers_external_git_files_and_normalizes_toml_settings_without_duplicates() {
    let tmp = tempdir().unwrap();
    let source_dir = tmp.path().join("git-repo");
    let state_dir = tmp.path().join("state");

    // Create one item via save_item (in index.json) so we verify merge without duplicates
    let saved_rule = library::save_item_with_state(
        &source_dir,
        &state_dir,
        &SaveLibraryItemRequest {
            item_id: None,
            category: ConfigCategory::Rules,
            agent: None,
            name: "Shared Rule".into(),
            content: "v1".into(),
            confirm_literal_secrets: None,
        },
    )
    .unwrap();
    // Simulate external Git edit to the indexed file
    fs::write(&saved_rule.source_path, "v2 from git").unwrap();

    // Create external files directly on disk without index.json entries
    fs::create_dir_all(source_dir.join("mcps")).unwrap();
    fs::write(
        source_dir.join("mcps/postgres.json"),
        r#"{"mcpServers":{"postgres":{"command":"npx"}}}"#,
    )
    .unwrap();

    fs::create_dir_all(source_dir.join("rules")).unwrap();
    fs::write(source_dir.join("rules/git-only.md"), "# Git Only").unwrap();

    fs::create_dir_all(source_dir.join("skills/deploy-check/scripts")).unwrap();
    fs::write(source_dir.join("skills/deploy-check/SKILL.md"), "# Deploy").unwrap();
    fs::write(
        source_dir.join("skills/deploy-check/scripts/check.sh"),
        "echo ok",
    )
    .unwrap();

    fs::create_dir_all(source_dir.join("settings/codex")).unwrap();
    fs::write(
        source_dir.join("settings/codex/base.toml"),
        "model = \"gpt-5\"\napproval_policy = \"on-request\"\n",
    )
    .unwrap();

    let items = library::list_items_with_state(&source_dir, &state_dir).unwrap();
    assert_eq!(items.len(), 5);

    // Indexed item keeps friendly name from index.json and is not duplicated
    let rule_items: Vec<_> = items
        .iter()
        .filter(|i| i.id == "rules--shared-rule")
        .collect();
    assert_eq!(rule_items.len(), 1);
    assert_eq!(rule_items[0].name, "Shared Rule");
    assert_eq!(
        library::read_item_with_state(&source_dir, &state_dir, "rules--shared-rule")
            .unwrap()
            .content,
        "v2 from git"
    );

    // External MCP, Rule, Skill, and TOML Settings are discovered
    assert!(
        items
            .iter()
            .any(|i| i.id == "mcps--postgres" && i.agent.is_none())
    );
    assert!(
        items
            .iter()
            .any(|i| i.id == "rules--git-only" && i.agent.is_none())
    );
    assert!(
        items
            .iter()
            .any(|i| i.id == "skills--deploy-check" && i.agent.is_none())
    );

    let codex_settings = items
        .iter()
        .find(|i| i.id == "settings--codex--base")
        .unwrap();
    assert_eq!(codex_settings.agent, Some(AgentKind::Codex));

    // TOML settings is normalized to JSON on read and preview
    let read_toml =
        library::read_item_with_state(&source_dir, &state_dir, "settings--codex--base").unwrap();
    assert!(read_toml.content.contains("\"model\": \"gpt-5\""));
    assert!(
        read_toml
            .content
            .contains("\"approval_policy\": \"on-request\"")
    );

    let dest_toml = tmp.path().join("codex/config.toml");
    fs::create_dir_all(dest_toml.parent().unwrap()).unwrap();
    fs::write(&dest_toml, "# keep comment\nmodel = \"old\"\n").unwrap();
    let t = ResolvedSyncTarget {
        entry: ConfigFileEntry {
            agent: AgentKind::Codex,
            category: ConfigCategory::Settings,
            label: "config.toml".into(),
            path: dest_toml.display().to_string(),
            format: ConfigFormat::Toml,
            exists: true,
        },
        scope: ConfigScope::Global,
        project_id: None,
        ssh_env_id: None,
        copy: false,
    };
    let preview = library::preview_sync_with_state(
        &source_dir,
        &state_dir,
        "settings--codex--base",
        std::slice::from_ref(&t),
    )
    .unwrap();
    assert_eq!(preview[0].strategy, SyncStrategy::Merge);
    assert!(preview[0].proposed_content.contains("# keep comment"));
    assert!(preview[0].proposed_content.contains("gpt-5"));
}

#[test]
fn per_agent_settings_are_stored_and_listed_separately() {
    let tmp = tempdir().unwrap();
    let source_dir = tmp.path().join("source");
    let state_dir = tmp.path().join("state");

    let claude = library::save_item_with_state(
        &source_dir,
        &state_dir,
        &SaveLibraryItemRequest {
            item_id: None,
            category: ConfigCategory::Settings,
            agent: Some(AgentKind::ClaudeCode),
            name: "default".into(),
            content: r#"{"theme":"dark"}"#.into(),
            confirm_literal_secrets: None,
        },
    )
    .unwrap();
    let codex = library::save_item_with_state(
        &source_dir,
        &state_dir,
        &SaveLibraryItemRequest {
            item_id: None,
            category: ConfigCategory::Settings,
            agent: Some(AgentKind::Codex),
            name: "default".into(),
            content: r#"{"model":"gpt-5"}"#.into(),
            confirm_literal_secrets: None,
        },
    )
    .unwrap();

    assert_eq!(claude.id, "settings--claude-code--default");
    assert_eq!(claude.agent, Some(AgentKind::ClaudeCode));
    assert!(
        source_dir
            .join("settings/claude-code/default.json")
            .exists()
    );

    assert_eq!(codex.id, "settings--codex--default");
    assert_eq!(codex.agent, Some(AgentKind::Codex));
    assert!(source_dir.join("settings/codex/default.json").exists());

    let listed = library::list_items_with_state(&source_dir, &state_dir).unwrap();
    assert_eq!(listed.len(), 2);
}

#[test]
fn ssh_sync_helpers_preview_record_and_assemble_without_local_stat() {
    let tmp = tempdir().unwrap();
    let source_dir = tmp.path().join("source");
    let state_dir = tmp.path().join("state");

    // 1) Skill payload extraction + remote preview
    let skill_src = tmp.path().join("raw-skill");
    fs::create_dir_all(skill_src.join("scripts")).unwrap();
    fs::write(skill_src.join("SKILL.md"), "# Remote Skill").unwrap();
    fs::write(skill_src.join("scripts/run.sh"), "echo hi").unwrap();
    let skill_item = library::promote_with_state(
        &source_dir,
        &state_dir,
        ConfigFileEntry {
            agent: AgentKind::ClaudeCode,
            category: ConfigCategory::Skills,
            label: "SKILL.md".into(),
            path: skill_src.join("SKILL.md").display().to_string(),
            format: ConfigFormat::Markdown,
            exists: true,
        },
        "remote-skill",
        None,
        None,
    )
    .unwrap();

    let (skill_md, aux, fp) = library::read_skill_payload(&source_dir, &skill_item.id).unwrap();
    assert_eq!(skill_md, "# Remote Skill");
    assert_eq!(aux.len(), 1);
    assert_eq!(aux[0].relative_path, "scripts/run.sh");

    let remote_skill_preview = library::preview_remote_sync(
        &source_dir,
        &skill_item.id,
        AgentKind::ClaudeCode,
        ConfigScope::Global,
        "env-1",
        "/remote/nonexistent/path/SKILL.md",
        ConfigFormat::Markdown,
        None,
        None,
        None,
    )
    .unwrap();
    assert_eq!(remote_skill_preview.strategy, SyncStrategy::Copy);
    assert!(remote_skill_preview.changed);
    assert_eq!(remote_skill_preview.ssh_env_id.as_deref(), Some("env-1"));

    let remote_skill_unchanged = library::preview_remote_sync(
        &source_dir,
        &skill_item.id,
        AgentKind::ClaudeCode,
        ConfigScope::Global,
        "env-1",
        "/remote/nonexistent/path/SKILL.md",
        ConfigFormat::Markdown,
        Some("# Remote Skill"),
        None,
        Some(fp.clone()),
    )
    .unwrap();
    assert!(!remote_skill_unchanged.changed);

    // 2) Record remote link with a path that does NOT exist locally -> status must be InSync
    library::record_remote_sync_link(
        &source_dir,
        &state_dir,
        &skill_item.id,
        "env-1",
        AgentKind::ClaudeCode,
        "/this/path/only/exists/on/remote/SKILL.md",
        &fp,
    )
    .unwrap();
    let targets = library::list_state_targets(&state_dir, &skill_item.id).unwrap();
    assert_eq!(targets.len(), 1);
    assert_eq!(targets[0].ssh_env_id.as_deref(), Some("env-1"));
    assert_eq!(targets[0].status, SyncTargetStatus::InSync);

    // 3) External SSH library items assemble targets cleanly
    let assembled = library::list_items_from_external(
        &[ExternalLibraryItem {
            id: skill_item.id.clone(),
            category: ConfigCategory::Skills,
            agent: None,
            name: "remote-skill".into(),
            source_path: "/remote/library/skills/remote-skill/SKILL.md".into(),
            has_literal_secrets: false,
        }],
        &state_dir,
    )
    .unwrap();
    assert_eq!(assembled.len(), 1);
    assert_eq!(assembled[0].targets[0].status, SyncTargetStatus::InSync);

    // 4) compute_proposed_content & detect_item_secrets helpers
    let merged = library::compute_proposed_content(
        ConfigCategory::Mcps,
        r#"{"mcpServers":{"demo":{"command":"npx"}}}"#,
        ConfigFormat::Toml,
        "/remote/.codex/config.toml",
        Some("# header\nmodel = \"gpt-5\"\n"),
    )
    .unwrap();
    assert!(merged.contains("# header"));
    assert!(merged.contains("mcp_servers.demo"));
    assert!(library::detect_item_secrets(
        ConfigCategory::Skills,
        "safe",
        Some(&[ImportSkillFile {
            relative_path: "env.json".into(),
            bytes: br#"{"TOKEN":"literal-secret"}"#.to_vec(),
        }]),
    ));
}

#[test]
fn empty_and_whitespace_json_targets_merge_cleanly_and_invalid_json_reports_path() {
    let tmp = tempdir().unwrap();
    let source_dir = tmp.path().join("source");
    let state_dir = tmp.path().join("state");
    let backups_dir = tmp.path().join("backups");

    let item = library::save_item_with_state(
        &source_dir,
        &state_dir,
        &SaveLibraryItemRequest {
            item_id: None,
            category: ConfigCategory::Mcps,
            agent: None,
            name: "playwright".into(),
            content: r#"{"mcpServers":{"playwright":{"command":"npx"}}}"#.into(),
            confirm_literal_secrets: None,
        },
    )
    .unwrap();

    // 1) Local empty (0-byte) and whitespace-only JSON targets merge cleanly on preview and apply
    let empty_target = tmp.path().join("empty.json");
    let ws_target = tmp.path().join("whitespace.json");
    fs::write(&empty_target, "").unwrap();
    fs::write(&ws_target, " \n\t ").unwrap();

    let targets = vec![
        ResolvedSyncTarget {
            entry: ConfigFileEntry {
                agent: AgentKind::ClaudeCode,
                category: ConfigCategory::Mcps,
                label: "empty.json".into(),
                path: empty_target.display().to_string(),
                format: ConfigFormat::Json,
                exists: true,
            },
            scope: ConfigScope::Global,
            project_id: None,
            ssh_env_id: None,
            copy: true,
        },
        ResolvedSyncTarget {
            entry: ConfigFileEntry {
                agent: AgentKind::Antigravity,
                category: ConfigCategory::Mcps,
                label: "whitespace.json".into(),
                path: ws_target.display().to_string(),
                format: ConfigFormat::Json,
                exists: true,
            },
            scope: ConfigScope::Global,
            project_id: None,
            ssh_env_id: None,
            copy: true,
        },
    ];

    let previews =
        library::preview_sync_with_state(&source_dir, &state_dir, &item.id, &targets).unwrap();
    assert_eq!(previews.len(), 2);
    assert!(previews[0].changed);
    assert!(previews[0].proposed_content.contains("\"playwright\""));
    assert!(previews[1].changed);
    assert!(previews[1].proposed_content.contains("\"playwright\""));

    let applied = library::apply_sync_with_state(
        &source_dir,
        &state_dir,
        &backups_dir,
        &item.id,
        &targets,
        &previews,
    )
    .unwrap();
    assert!(applied.iter().all(|result| result.applied));
    assert!(
        fs::read_to_string(&empty_target)
            .unwrap()
            .contains("\"playwright\"")
    );
    assert!(
        fs::read_to_string(&ws_target)
            .unwrap()
            .contains("\"playwright\"")
    );

    // 2) Remote SSH empty JSON target previews cleanly
    let remote_preview = library::preview_remote_sync(
        &source_dir,
        &item.id,
        AgentKind::ClaudeCode,
        ConfigScope::Global,
        "dev-server",
        "/home/dev/.claude.json",
        ConfigFormat::Json,
        Some(""),
        None,
        None,
    )
    .unwrap();
    assert!(remote_preview.changed);
    assert!(remote_preview.proposed_content.contains("\"playwright\""));

    // 3) Malformed JSON target reports the target path in SyntaxError
    let broken_target = tmp.path().join("broken.json");
    fs::write(&broken_target, "{not valid json").unwrap();
    let broken = ResolvedSyncTarget {
        entry: ConfigFileEntry {
            agent: AgentKind::ClaudeCode,
            category: ConfigCategory::Mcps,
            label: "broken.json".into(),
            path: broken_target.display().to_string(),
            format: ConfigFormat::Json,
            exists: true,
        },
        scope: ConfigScope::Global,
        project_id: None,
        ssh_env_id: None,
        copy: true,
    };
    let err = library::preview_sync_with_state(
        &source_dir,
        &state_dir,
        &item.id,
        std::slice::from_ref(&broken),
    )
    .unwrap_err();
    match err {
        agents_manager_core::error::CoreError::SyntaxError { message } => {
            assert!(
                message.contains(&broken_target.display().to_string()),
                "expected target path in SyntaxError message, got: {message}"
            );
        }
        other => panic!("expected SyntaxError, got {other:?}"),
    }
}
