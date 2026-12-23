#![allow(clippy::unwrap_used)]
use agents_manager_core::{
    domain::{
        AgentKind, ConfigCategory, ConfigFileEntry, ConfigFormat, ConfigScope, LibraryItem,
        LibrarySourceConfig, LibrarySourceKind, ResolvedSyncTarget, SaveLibraryItemRequest,
        SyncStrategy, SyncTargetStatus,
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
        expected_sha256: None,
    };
    assert!(library::save_item(tmp.path(), &req).is_err());
    assert!(library::list_items(tmp.path()).unwrap().is_empty());
}

#[test]
fn rule_block_ignores_symlink_and_skill_symlink_sync_and_broken_status() {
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
            expected_sha256: None,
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
    // Rules ignore the symlink opt-in: they are written as a managed block.
    assert_eq!(rule_previews[0].strategy, SyncStrategy::Merge);
    let rule_results = library::apply_sync(
        &lib,
        &tmp.path().join("backups"),
        &rule_item.id,
        std::slice::from_ref(&rule_target),
        &rule_previews,
    )
    .unwrap();
    assert!(rule_results[0].applied);
    assert!(
        fs::symlink_metadata(&rule_dest)
            .unwrap()
            .file_type()
            .is_file()
    );
    assert!(
        fs::read_to_string(&rule_dest)
            .unwrap()
            .contains("\nhello\n")
    );

    let skill_item = library::save_item(
        &lib,
        &SaveLibraryItemRequest {
            item_id: None,
            category: ConfigCategory::Skills,
            agent: None,
            name: "my-skill".into(),
            content: "# Skill".into(),
            confirm_literal_secrets: None,
            expected_sha256: None,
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
            expected_sha256: None,
        },
    )
    .unwrap()
}

fn save_named(dir: &std::path::Path, item_id: Option<String>, name: &str) -> LibraryItem {
    library::save_item(
        dir,
        &SaveLibraryItemRequest {
            item_id,
            category: ConfigCategory::Rules,
            agent: None,
            name: name.into(),
            content: "body".into(),
            confirm_literal_secrets: Some(true),
            expected_sha256: None,
        },
    )
    .unwrap()
}

#[test]
fn corrupt_index_is_quarantined_and_library_still_lists() {
    let tmp = tempdir().unwrap();
    let dir = tmp.path().join("library");
    save_named(&dir, None, "Foo");
    fs::write(dir.join("index.json"), b"{not json").unwrap();

    let listed = library::list_items(&dir).unwrap();
    assert_eq!(listed.len(), 1);
    assert!(!dir.join("index.json").exists());
    let quarantined = fs::read_dir(&dir)
        .unwrap()
        .filter_map(Result::ok)
        .any(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("index.json.quarantine-")
        });
    assert!(quarantined);
}

#[test]
fn import_stage_leftovers_are_not_listed_as_items() {
    let tmp = tempdir().unwrap();
    let dir = tmp.path().join("library");
    save_named(&dir, None, "Foo");
    let leftover = dir.join("skills").join(".import-stage-abc123");
    fs::create_dir_all(&leftover).unwrap();
    fs::write(leftover.join("SKILL.md"), "partial").unwrap();

    let listed = library::list_items(&dir).unwrap();
    assert_eq!(listed.len(), 1);
    assert!(
        listed
            .iter()
            .all(|item| !item.source_path.contains(".import-stage-"))
    );
}

#[test]
fn backup_manifest_maps_backup_files_back_to_their_origin() {
    let tmp = tempdir().unwrap();
    let dir = tmp.path().join("library");
    let item = save_named(&dir, None, "Foo");
    library::delete_item(&dir, &item.id).unwrap();

    let backups = dir.join("backups");
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(backups.join("manifest.json")).unwrap()).unwrap();
    let entries = manifest.as_array().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["originalPath"], item.source_path.as_str());
    let file = entries[0]["file"].as_str().unwrap();
    assert!(backups.join(file).is_file());
    assert!(entries[0]["createdAt"].as_str().is_some());
}

#[test]
fn name_freed_by_rename_can_be_reused() {
    let tmp = tempdir().unwrap();
    let dir = tmp.path().join("library");
    let first = save_named(&dir, None, "Foo");
    save_named(&dir, Some(first.id.clone()), "Bar");

    // "Foo" is free again: creating it must not collide with the renamed item's id/file.
    let reused = save_named(&dir, None, "Foo");
    assert_ne!(reused.id, first.id);
    assert_ne!(reused.source_path, first.source_path);
    let listed = library::list_items(&dir).unwrap();
    assert_eq!(listed.len(), 2);
    assert!(
        listed
            .iter()
            .any(|item| item.name == "Bar" && item.id == first.id)
    );
    assert!(
        listed
            .iter()
            .any(|item| item.name == "Foo" && item.id == reused.id)
    );
}

#[test]
fn duplicate_name_is_still_rejected() {
    let tmp = tempdir().unwrap();
    let dir = tmp.path().join("library");
    save_named(&dir, None, "Foo");
    let result = library::save_item(
        &dir,
        &SaveLibraryItemRequest {
            item_id: None,
            category: ConfigCategory::Rules,
            agent: None,
            name: "foo".into(),
            content: "body".into(),
            confirm_literal_secrets: Some(true),
            expected_sha256: None,
        },
    );
    assert!(result.is_err());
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
        fs::read_to_string(
            std::path::Path::new(r[0].backup_path.as_ref().unwrap()).join("SKILL.md")
        )
        .unwrap(),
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
        fs::read_to_string(
            std::path::Path::new(result[0].backup_path.as_ref().unwrap()).join("SKILL.md")
        )
        .unwrap(),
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
            expected_sha256: None,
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
            expected_sha256: None,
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
            expected_sha256: None,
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
            expected_sha256: None,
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
        &[],
    )
    .unwrap();
    assert_eq!(remote_skill_preview.strategy, SyncStrategy::Copy);
    assert!(remote_skill_preview.changed);
    assert_eq!(remote_skill_preview.ssh_env_id.as_deref(), Some("env-1"));

    let remote_skill_unchanged = library::preview_remote_sync(
        &source_dir,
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
        &[],
    )
    .unwrap();
    assert!(!remote_skill_unchanged.changed);

    // 2) Record remote link with a path that does NOT exist locally -> status is Unknown (unverified)
    library::record_remote_sync_link_from(
        "env-lib",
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
    assert_eq!(targets[0].status, SyncTargetStatus::Unknown);

    // 3) External SSH library items assemble targets cleanly
    let assembled = library::list_items_from_external(
        &[ExternalLibraryItem {
            source: None,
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
    assert_eq!(assembled[0].targets[0].status, SyncTargetStatus::Unknown);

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
            expected_sha256: None,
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
        &[],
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

#[test]
fn index_source_path_outside_library_is_repaired_and_phantom_is_flagged_missing() {
    let tmp = tempdir().unwrap();
    let lib = tmp.path().join("library");
    let outside_dir = tmp.path().join("outside");
    fs::create_dir_all(&lib).unwrap();
    fs::create_dir_all(&outside_dir).unwrap();
    let outside_file = outside_dir.join("evil.md");
    fs::write(&outside_file, "outside-secret").unwrap();
    fs::write(
        lib.join("index.json"),
        format!(
            r#"[{{"id":"rules--evil","category":"rules","name":"evil","sourcePath":"{}"}}]"#,
            outside_file.display()
        ),
    )
    .unwrap();

    // Phantom (derived inside path does not exist): listed as a ghost flagged
    // `source_missing` (removable in the UI), and the outside file is never
    // read as the item.
    let items = library::list_items(&lib).unwrap();
    assert_eq!(items.len(), 1, "phantom must stay listed: {items:?}");
    assert!(items[0].source_missing);
    assert!(library::read_item(&lib, "rules--evil").is_err());

    // Saving the item writes inside the library, never to the outside path.
    let saved = library::save_item(
        &lib,
        &SaveLibraryItemRequest {
            item_id: Some("rules--evil".into()),
            category: ConfigCategory::Rules,
            agent: None,
            name: "evil".into(),
            content: "inside-content".into(),
            confirm_literal_secrets: None,
            expected_sha256: None,
        },
    )
    .unwrap();
    assert!(
        saved
            .source_path
            .starts_with(lib.to_string_lossy().as_ref())
    );
    assert_eq!(fs::read_to_string(&outside_file).unwrap(), "outside-secret");
    assert_eq!(
        library::read_item(&lib, "rules--evil").unwrap().content,
        "inside-content"
    );

    // Re-tamper the index to point outside again; delete must remove the
    // inside file and leave the outside file untouched.
    fs::write(
        lib.join("index.json"),
        format!(
            r#"[{{"id":"rules--evil","category":"rules","name":"evil","sourcePath":"{}"}}]"#,
            outside_file.display()
        ),
    )
    .unwrap();
    // Disk scan finds the inside file, so re-pointing alone is repaired;
    // remove the inside file to force derivation to the inside path, then
    // recreate a sentinel there via save, then tamper again and delete.
    let _ = fs::remove_file(lib.join("rules/evil.md"));
    library::save_item(
        &lib,
        &SaveLibraryItemRequest {
            item_id: Some("rules--evil".into()),
            category: ConfigCategory::Rules,
            agent: None,
            name: "evil".into(),
            content: "inside-again".into(),
            confirm_literal_secrets: None,
            expected_sha256: None,
        },
    )
    .unwrap();
    let inside_file = lib.join("rules/evil.md");
    assert!(inside_file.exists());
    library::delete_item(&lib, "rules--evil").unwrap();
    assert!(!inside_file.exists());
    assert_eq!(fs::read_to_string(&outside_file).unwrap(), "outside-secret");
}

#[test]
fn missing_source_file_is_listed_as_ghost_but_item_can_be_deleted() {
    let tmp = tempdir().unwrap();
    let lib = tmp.path().join("library");
    let item = create(&lib, ConfigCategory::Rules, "content");
    fs::remove_file(&item.source_path).unwrap();
    let listed = library::list_items(&lib).unwrap();
    assert_eq!(listed.len(), 1);
    assert!(listed[0].source_missing);
    // Ghost remains omitted from sync/preview: source reads/preview fail.
    assert!(library::read_item(&lib, &item.id).is_err());
    library::delete_item(&lib, &item.id).unwrap();
    assert!(library::list_items(&lib).unwrap().is_empty());
}

#[test]
fn save_rejects_source_path_escaping_via_symlinked_parent() {
    let tmp = tempdir().unwrap();
    let lib = tmp.path().join("library");
    let outside = tmp.path().join("outside");
    fs::create_dir_all(lib.join("rules")).unwrap();
    fs::create_dir_all(&outside).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, lib.join("rules/escape")).unwrap();
    // Tampered index points at a not-yet-existing leaf under a symlinked
    // parent inside the library that resolves outside it.
    let evil = lib.join("rules/escape/evil.md");
    fs::write(
        lib.join("index.json"),
        format!(
            r#"[{{"id":"rules--evil","category":"rules","name":"evil","sourcePath":"{}"}}]"#,
            evil.display()
        ),
    )
    .unwrap();
    let saved = library::save_item(
        &lib,
        &SaveLibraryItemRequest {
            item_id: Some("rules--evil".into()),
            category: ConfigCategory::Rules,
            agent: None,
            name: "evil".into(),
            content: "inside-content".into(),
            confirm_literal_secrets: None,
            expected_sha256: None,
        },
    )
    .unwrap();
    assert!(
        !saved
            .source_path
            .starts_with(outside.to_string_lossy().as_ref())
    );
    assert!(!outside.join("evil.md").exists());
}

#[test]
fn delete_clears_local_links_and_unlink_still_removes_managed_symlink() {
    let tmp = tempdir().unwrap();
    let lib = tmp.path().join("library");
    let dest = tmp.path().join("skill-target/SKILL.md");
    let item = create(&lib, ConfigCategory::Skills, "content");
    let t = target(&dest, ConfigCategory::Skills, ConfigFormat::Markdown, false);
    let p = library::preview_sync(&lib, &item.id, std::slice::from_ref(&t)).unwrap();
    let r = library::apply_sync(
        &lib,
        &tmp.path().join("backup"),
        &item.id,
        std::slice::from_ref(&t),
        &p,
    )
    .unwrap();
    assert!(r[0].applied);
    assert_eq!(
        library::list_state_targets(&lib, &item.id).unwrap().len(),
        1
    );

    library::delete_item(&lib, &item.id).unwrap();
    assert!(
        library::list_state_targets(&lib, &item.id)
            .unwrap()
            .is_empty()
    );

    library::unlink(&lib, &item.id, &dest).unwrap();
    assert!(fs::symlink_metadata(dest.parent().unwrap()).is_err());
}

#[test]
fn links_are_scoped_to_their_source() {
    let tmp = tempdir().unwrap();
    let source_dir = tmp.path().join("source");
    let state_dir = tmp.path().join("state");
    let item = create(&source_dir, ConfigCategory::Rules, "content");
    // A link from the local library to an SSH target belongs to the local source.
    library::record_remote_sync_link(
        &source_dir,
        &state_dir,
        &item.id,
        "env-1",
        AgentKind::ClaudeCode,
        "/remote/CLAUDE.md",
        "deadbeef",
    )
    .unwrap();

    let local = library::list_items_with_state(&source_dir, &state_dir).unwrap();
    assert_eq!(local.len(), 1);
    assert_eq!(local[0].targets.len(), 1);
    assert_eq!(local[0].targets[0].ssh_env_id.as_deref(), Some("env-1"));

    let external = [ExternalLibraryItem {
        source: None,
        id: item.id.clone(),
        category: ConfigCategory::Rules,
        agent: None,
        name: "content".into(),
        source_path: "/remote/lib/rules/example.md".into(),
        has_literal_secrets: false,
    }];
    let other_source =
        library::list_items_from_external_scoped(&external, &state_dir, "env-1").unwrap();
    assert!(other_source[0].targets.is_empty());
}

#[test]
fn ssh_library_lists_and_unlinks_only_its_own_links() {
    let tmp = tempdir().unwrap();
    let source_dir = tmp.path().join("source");
    let state_dir = tmp.path().join("state");
    let item = create(&source_dir, ConfigCategory::Rules, "content");
    let shared_path = "/remote/CLAUDE.md";
    library::record_remote_sync_link_from(
        "env-lib",
        &source_dir,
        &state_dir,
        &item.id,
        "env-target",
        AgentKind::ClaudeCode,
        shared_path,
        "deadbeef",
    )
    .unwrap();

    let external = [ExternalLibraryItem {
        source: None,
        id: item.id.clone(),
        category: ConfigCategory::Rules,
        agent: None,
        name: "content".into(),
        source_path: "/remote/lib/rules/example.md".into(),
        has_literal_secrets: false,
    }];
    let owner = library::list_items_from_external_scoped(&external, &state_dir, "env-lib").unwrap();
    assert_eq!(owner[0].targets.len(), 1);
    let local = library::list_items_with_state(&source_dir, &state_dir).unwrap();
    assert!(local[0].targets.is_empty());

    // The local source cannot remove the SSH library's link.
    assert!(
        library::unlink_with_state_from(
            "local",
            &source_dir,
            &state_dir,
            &item.id,
            std::path::Path::new(shared_path),
            Some("env-target"),
        )
        .is_err()
    );
    assert_eq!(
        library::list_state_targets(&state_dir, &item.id)
            .unwrap()
            .len(),
        1
    );

    library::unlink_with_state_from(
        "env-lib",
        &source_dir,
        &state_dir,
        &item.id,
        std::path::Path::new(shared_path),
        Some("env-target"),
    )
    .unwrap();
    assert!(
        library::list_state_targets(&state_dir, &item.id)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn state_without_source_id_defaults_to_the_local_library() {
    let tmp = tempdir().unwrap();
    let source_dir = tmp.path().join("source");
    let state_dir = tmp.path().join("state");
    let item = create(&source_dir, ConfigCategory::Rules, "content");
    library::record_remote_sync_link(
        &source_dir,
        &state_dir,
        &item.id,
        "env-1",
        AgentKind::ClaudeCode,
        "/remote/CLAUDE.md",
        "deadbeef",
    )
    .unwrap();

    // Rewrite the file as an older build wrote it: no `sourceId` key.
    let path = state_dir.join("sync-state.json");
    let mut state: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    for link in state.as_array_mut().unwrap() {
        link.as_object_mut().unwrap().remove("sourceId");
    }
    fs::write(&path, serde_json::to_vec(&state).unwrap()).unwrap();

    let local = library::list_items_with_state(&source_dir, &state_dir).unwrap();
    assert_eq!(local[0].targets.len(), 1);
    assert_eq!(local[0].targets[0].ssh_env_id.as_deref(), Some("env-1"));
}

#[test]
fn unlink_is_scoped_by_ssh_env_id() {
    let tmp = tempdir().unwrap();
    let source_dir = tmp.path().join("source");
    let state_dir = tmp.path().join("state");
    let item = create(&source_dir, ConfigCategory::Rules, "content");
    let shared_path = "/shared/AGENTS.md";
    library::record_remote_sync_link(
        &source_dir,
        &state_dir,
        &item.id,
        "env-1",
        AgentKind::ClaudeCode,
        shared_path,
        "deadbeef",
    )
    .unwrap();
    // A local link with the same item+path coexists (written directly).
    fs::create_dir_all(&state_dir).unwrap();
    let mut state: Vec<serde_json::Value> =
        serde_json::from_str(&fs::read_to_string(state_dir.join("sync-state.json")).unwrap())
            .unwrap();
    state.push(serde_json::json!({
        "itemId": item.id, "targetPath": shared_path, "agent": "claude-code",
        "scope": "global", "strategy": "copy", "lastSyncedSha256": "cafe",
        "syncedAt": "2026-01-01T00:00:00Z"
    }));
    fs::write(
        state_dir.join("sync-state.json"),
        serde_json::to_string_pretty(&state).unwrap(),
    )
    .unwrap();

    // Scoped SSH unlink removes only the SSH link.
    library::unlink_with_state_scoped(
        &source_dir,
        &state_dir,
        &item.id,
        std::path::Path::new(shared_path),
        Some("env-1"),
    )
    .unwrap();
    let remaining = library::list_state_targets(&state_dir, &item.id).unwrap();
    assert_eq!(remaining.len(), 1);
    assert!(remaining[0].ssh_env_id.is_none());

    // Legacy unlink (no env) removes the remaining local link.
    library::unlink_with_state(
        &source_dir,
        &state_dir,
        &item.id,
        std::path::Path::new(shared_path),
    )
    .unwrap();
    assert!(
        library::list_state_targets(&state_dir, &item.id)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn skill_copy_removes_obsolete_aux_and_registers_library_fingerprint() {
    let tmp = tempdir().unwrap();
    let lib = tmp.path().join("lib");
    let src = tmp.path().join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("SKILL.md"), "skill-v1").unwrap();
    fs::write(src.join("old.txt"), "old aux").unwrap();
    fs::write(src.join("keep.txt"), "keep aux").unwrap();
    let item = library::promote(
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
    )
    .unwrap();
    let dest = tmp.path().join("dest/demo/SKILL.md");
    let t = target(&dest, ConfigCategory::Skills, ConfigFormat::Markdown, true);
    let p = library::preview_sync(&lib, &item.id, std::slice::from_ref(&t)).unwrap();
    let aux_paths: Vec<&str> = p[0]
        .skill_aux_files
        .iter()
        .map(|aux| aux.relative_path.as_str())
        .collect();
    assert!(
        aux_paths.contains(&"old.txt"),
        "aux inventory: {aux_paths:?}"
    );
    let r = library::apply_sync(
        &lib,
        &tmp.path().join("backup"),
        &item.id,
        std::slice::from_ref(&t),
        &p,
    )
    .unwrap();
    assert!(r[0].applied, "{:?}", r[0].error);
    assert_eq!(
        fs::read_to_string(dest.parent().unwrap().join("old.txt")).unwrap(),
        "old aux"
    );

    // Remove the auxiliary from the library source and resync with copy.
    let lib_skill_dir = std::path::Path::new(&item.source_path)
        .parent()
        .unwrap()
        .to_path_buf();
    fs::remove_file(lib_skill_dir.join("old.txt")).unwrap();
    let p2 = library::preview_sync(&lib, &item.id, std::slice::from_ref(&t)).unwrap();
    assert!(p2[0].changed);
    let removed = p2[0]
        .skill_aux_files
        .iter()
        .find(|aux| aux.relative_path == "old.txt")
        .unwrap();
    assert!(removed.changed);
    assert!(removed.proposed_sha256.is_none());
    let r2 = library::apply_sync(
        &lib,
        &tmp.path().join("backup"),
        &item.id,
        std::slice::from_ref(&t),
        &p2,
    )
    .unwrap();
    assert!(r2[0].applied, "{:?}", r2[0].error);
    // The previous tree (including the removed auxiliary) was backed up
    // before the staging swap.
    let backup_dir = r2[0].backup_path.as_ref().unwrap();
    assert_eq!(
        fs::read_to_string(std::path::Path::new(backup_dir).join("old.txt")).unwrap(),
        "old aux"
    );
    assert!(std::path::Path::new(backup_dir).join("SKILL.md").is_file());
    assert!(!dest.parent().unwrap().join("old.txt").exists());
    assert_eq!(
        library::list_items(&lib).unwrap()[0].targets[0].status,
        SyncTargetStatus::InSync
    );

    // A stale auxiliary reappearing at the target must surface as drift,
    // proving the recorded digest is the library fingerprint.
    fs::write(dest.parent().unwrap().join("old.txt"), "old aux").unwrap();
    assert_eq!(
        library::list_items(&lib).unwrap()[0].targets[0].status,
        SyncTargetStatus::Drifted
    );
}

#[test]
fn apply_continues_after_state_persist_failure_and_recovers_on_retry() {
    let tmp = tempdir().unwrap();
    let source_dir = tmp.path().join("source");
    let state_dir = tmp.path().join("state");
    let backups = tmp.path().join("backups");
    let item = create(&source_dir, ConfigCategory::Rules, "rule-body");
    let dest1 = tmp.path().join("t1/rule.md");
    let dest2 = tmp.path().join("t2/rule.md");
    let targets = vec![
        target(&dest1, ConfigCategory::Rules, ConfigFormat::Markdown, true),
        target(&dest2, ConfigCategory::Rules, ConfigFormat::Markdown, true),
    ];
    let previews =
        library::preview_sync_with_state(&source_dir, &state_dir, &item.id, &targets).unwrap();

    // Sabotage sync-state.json persistence: it is a directory.
    fs::create_dir_all(state_dir.join("sync-state.json")).unwrap();
    let results = library::apply_sync_with_state(
        &source_dir,
        &state_dir,
        &backups,
        &item.id,
        &targets,
        &previews,
    )
    .unwrap();
    assert_eq!(results.len(), 2, "every target must be attempted");
    assert!(results.iter().all(|result| !result.applied));
    assert!(results.iter().all(|result| result.error.is_some()));
    // Files were written; only state recording failed.
    assert!(
        fs::read_to_string(&dest1)
            .unwrap()
            .contains("\nrule-body\n")
    );
    assert!(
        fs::read_to_string(&dest2)
            .unwrap()
            .contains("\nrule-body\n")
    );

    // Retry after removing the sabotage records the links.
    fs::remove_dir(state_dir.join("sync-state.json")).unwrap();
    let previews2 =
        library::preview_sync_with_state(&source_dir, &state_dir, &item.id, &targets).unwrap();
    let results2 = library::apply_sync_with_state(
        &source_dir,
        &state_dir,
        &backups,
        &item.id,
        &targets,
        &previews2,
    )
    .unwrap();
    assert!(results2.iter().all(|result| result.applied));
    let listed = library::list_items_with_state(&source_dir, &state_dir).unwrap();
    assert_eq!(listed[0].targets.len(), 2);
}

#[test]
fn apply_reports_partial_failure_per_target() {
    let tmp = tempdir().unwrap();
    let lib = tmp.path().join("lib");
    let item = create(&lib, ConfigCategory::Rules, "body");
    let good = tmp.path().join("good/rule.md");
    let conflicted = tmp.path().join("conflicted/rule.md");
    let targets = vec![
        target(&good, ConfigCategory::Rules, ConfigFormat::Markdown, true),
        target(
            &conflicted,
            ConfigCategory::Rules,
            ConfigFormat::Markdown,
            true,
        ),
    ];
    let previews = library::preview_sync(&lib, &item.id, &targets).unwrap();
    // External edit on the second target between preview and apply.
    fs::create_dir_all(conflicted.parent().unwrap()).unwrap();
    fs::write(&conflicted, "external").unwrap();
    let results = library::apply_sync(
        &lib,
        &tmp.path().join("backups"),
        &item.id,
        &targets,
        &previews,
    )
    .unwrap();
    assert_eq!(results.len(), 2);
    assert!(results[0].applied, "{:?}", results[0].error);
    assert!(!results[1].applied);
    assert!(matches!(
        results[1].error,
        Some(CoreError::ExternalConflict)
    ));
    assert!(fs::read_to_string(&good).unwrap().contains("\nbody\n"));
    assert_eq!(fs::read_to_string(&conflicted).unwrap(), "external");
    let listed = library::list_items(&lib).unwrap();
    assert_eq!(listed[0].targets.len(), 1);
}

#[test]
fn import_candidate_carries_source_fingerprint() {
    use agents_manager_core::library::{ImportSourceEntry, build_import_candidates_with_state};
    let tmp = tempdir().unwrap();
    let lib = tmp.path().join("library");
    let sources = vec![ImportSourceEntry {
        agent: AgentKind::ClaudeCode,
        category: ConfigCategory::Rules,
        format: ConfigFormat::Markdown,
        source_kind: agents_manager_core::domain::ImportSourceKind::Global,
        source_label: "Global".into(),
        project_id: None,
        ssh_env_id: None,
        source_path: "/home/u/global-rule.md".into(),
        label: "global-rule.md".into(),
        content: "v1".into(),
        has_aux_secrets: false,
        source_fingerprint: None,
    }];
    let candidates = build_import_candidates_with_state(&lib, &lib, &sources).unwrap();
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].source_sha256.len(), 64);
    assert_eq!(
        candidates[0].source_sha256,
        agents_manager_core::library::content_sha256(b"v1")
    );
}

#[test]
fn legacy_unlink_with_only_ssh_link_is_explicit_error_and_retains_link() {
    let tmp = tempdir().unwrap();
    let source_dir = tmp.path().join("source");
    let state_dir = tmp.path().join("state");
    let item = library::save_item(
        &source_dir,
        &SaveLibraryItemRequest {
            item_id: None,
            category: ConfigCategory::Rules,
            agent: None,
            name: "scoped".into(),
            content: "body".into(),
            confirm_literal_secrets: None,
            expected_sha256: None,
        },
    )
    .unwrap();
    let shared_path = "/shared/AGENTS.md";
    library::record_remote_sync_link(
        &source_dir,
        &state_dir,
        &item.id,
        "env-1",
        AgentKind::ClaudeCode,
        shared_path,
        "deadbeef",
    )
    .unwrap();
    // Unscoped legacy unlink must not silently remove the SSH link.
    assert!(
        library::unlink_with_state(
            &source_dir,
            &state_dir,
            &item.id,
            std::path::Path::new(shared_path),
        )
        .is_err()
    );
    assert_eq!(
        library::list_state_targets(&state_dir, &item.id)
            .unwrap()
            .len(),
        1
    );
    // Scoped unlink removes exactly that link.
    library::unlink_with_state_scoped(
        &source_dir,
        &state_dir,
        &item.id,
        std::path::Path::new(shared_path),
        Some("env-1"),
    )
    .unwrap();
    assert!(
        library::list_state_targets(&state_dir, &item.id)
            .unwrap()
            .is_empty()
    );
}

#[cfg(unix)]
#[test]
fn symlinked_skill_md_is_discovered_and_not_missing() {
    let tmp = tempdir().unwrap();
    let lib = tmp.path().join("library");
    let real = tmp.path().join("real-skill.md");
    fs::write(&real, "# Linked skill").unwrap();
    let dir = lib.join("skills").join("linked");
    fs::create_dir_all(&dir).unwrap();
    std::os::unix::fs::symlink(&real, dir.join("SKILL.md")).unwrap();
    let items = library::list_items(&lib).unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].id, "skills--linked");
    assert!(!items[0].source_missing);
    assert_eq!(
        library::read_item(&lib, &items[0].id).unwrap().content,
        "# Linked skill"
    );
}

#[cfg(unix)]
#[test]
fn symlinked_root_skill_md_syncs_end_to_end_and_preview_carries_project_id() {
    let tmp = tempdir().unwrap();
    let lib = tmp.path().join("library");
    let item = library::save_item(
        &lib,
        &SaveLibraryItemRequest {
            item_id: None,
            category: ConfigCategory::Skills,
            agent: None,
            name: "linked-sync".into(),
            content: "# Original".into(),
            confirm_literal_secrets: Some(true),
            expected_sha256: None,
        },
    )
    .unwrap();
    let skill_dir = std::path::Path::new(&item.source_path)
        .parent()
        .unwrap()
        .to_path_buf();
    let real = tmp.path().join("real-skill.md");
    fs::write(&real, "# Linked skill").unwrap();
    fs::remove_file(skill_dir.join("SKILL.md")).unwrap();
    std::os::unix::fs::symlink(&real, skill_dir.join("SKILL.md")).unwrap();
    fs::create_dir_all(skill_dir.join("refs")).unwrap();
    fs::write(skill_dir.join("refs/guide.md"), "# Guide").unwrap();

    let dest = tmp.path().join("target/linked-sync/SKILL.md");
    let target = ResolvedSyncTarget {
        entry: ConfigFileEntry {
            agent: AgentKind::Codex,
            category: ConfigCategory::Skills,
            label: "linked-sync".into(),
            path: dest.display().to_string(),
            format: ConfigFormat::Markdown,
            exists: false,
        },
        scope: ConfigScope::Project,
        project_id: Some("proj-a".into()),
        ssh_env_id: None,
        copy: true,
    };
    let previews = library::preview_sync(&lib, &item.id, std::slice::from_ref(&target)).unwrap();
    assert_eq!(previews[0].project_id.as_deref(), Some("proj-a"));
    assert_eq!(previews[0].proposed_content, "# Linked skill");
    assert!(
        previews[0]
            .skill_aux_files
            .iter()
            .any(|f| f.relative_path == "refs/guide.md" && f.changed)
    );
    let results = library::apply_sync(
        &lib,
        &tmp.path().join("backups"),
        &item.id,
        std::slice::from_ref(&target),
        &previews,
    )
    .unwrap();
    assert!(results[0].applied, "{results:?}");
    assert_eq!(fs::read_to_string(&dest).unwrap(), "# Linked skill");
    assert_eq!(
        fs::read_to_string(dest.parent().unwrap().join("refs/guide.md")).unwrap(),
        "# Guide"
    );
    assert!(!fs::symlink_metadata(dest).unwrap().file_type().is_symlink());
    // Fingerprint from the symlinked leaf matches the applied regular tree.
    let previews2 = library::preview_sync(&lib, &item.id, std::slice::from_ref(&target)).unwrap();
    assert!(!previews2[0].changed);

    // Aux symlinks stay rejected under the same policy.
    fs::remove_file(skill_dir.join("refs/guide.md")).unwrap();
    std::os::unix::fs::symlink("/etc/hosts", skill_dir.join("refs/guide.md")).unwrap();
    assert!(library::preview_sync(&lib, &item.id, std::slice::from_ref(&target)).is_err());
}

#[test]
fn import_overwrite_skill_backs_up_previous_tree_before_replace() {
    use agents_manager_core::domain::{
        ImportConflictAction, ImportSourceKind, LibraryImportItemStatus, LibraryImportSelection,
    };
    let tmp = tempdir().unwrap();
    let lib = tmp.path().join("library");
    let state = tmp.path().join("state");
    let make_sel = |action| LibraryImportSelection {
        candidate_id: "c1".into(),
        category: ConfigCategory::Skills,
        agent: None,
        name: "demo".into(),
        source_kind: ImportSourceKind::Global,
        source_path: "/home/u/.claude/skills/demo/SKILL.md".into(),
        project_id: None,
        ssh_env_id: None,
        mcp_server_name: None,
        conflict_action: action,
        confirm_literal_secrets: None,
        source_sha256: None,
    };
    let aux_v1 = vec![ImportSkillFile {
        relative_path: "refs/old.md".into(),
        bytes: b"old aux".to_vec(),
    }];
    let first = library::import_single_item_with_state(
        &lib,
        &state,
        &make_sel(ImportConflictAction::Overwrite),
        "# v1",
        Some(&aux_v1),
        None,
    );
    assert_eq!(
        first.status,
        LibraryImportItemStatus::Imported,
        "{:?}",
        first.error
    );
    let second = library::import_single_item_with_state(
        &lib,
        &state,
        &make_sel(ImportConflictAction::Overwrite),
        "# v2",
        Some(&[]),
        None,
    );
    assert_eq!(
        second.status,
        LibraryImportItemStatus::Overwritten,
        "{:?}",
        second.error
    );
    let skill_dir = lib.join("skills").join("demo");
    assert_eq!(
        fs::read_to_string(skill_dir.join("SKILL.md")).unwrap(),
        "# v2"
    );
    assert!(!skill_dir.join("refs/old.md").exists());
    // Previous tree (SKILL.md + aux) was snapshotted under state backups.
    let backups = state.join("backups");
    let mut found = false;
    for entry in fs::read_dir(&backups).unwrap() {
        let path = entry.unwrap().path();
        if path.join("SKILL.md").exists()
            && fs::read_to_string(path.join("SKILL.md")).unwrap() == "# v1"
            && fs::read_to_string(path.join("refs/old.md")).unwrap() == "old aux"
        {
            found = true;
        }
    }
    assert!(
        found,
        "expected a backup bucket with the previous skill tree"
    );
}

#[test]
fn corrupt_sync_state_is_quarantined_and_listing_starts_empty() {
    let tmp = tempdir().unwrap();
    let lib = tmp.path().join("library");
    let state = tmp.path().join("state");
    fs::create_dir_all(&state).unwrap();
    fs::write(state.join("sync-state.json"), "{not valid json").unwrap();
    let item = library::save_item_with_state(
        &lib,
        &state,
        &SaveLibraryItemRequest {
            item_id: None,
            category: ConfigCategory::Rules,
            agent: None,
            name: "survivor".into(),
            content: "body".into(),
            confirm_literal_secrets: None,
            expected_sha256: None,
        },
    )
    .unwrap();
    // Listing works (does not fail the whole catalog) with an empty link set.
    let listed = library::list_items_with_state(&lib, &state).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, item.id);
    assert!(listed[0].targets.is_empty());
    // The corrupt file was renamed aside, dated, content preserved.
    let quarantined: Vec<_> = fs::read_dir(&state)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.file_name().is_some_and(|name| {
                name.to_string_lossy()
                    .starts_with("sync-state.json.quarantine-")
            })
        })
        .collect();
    assert_eq!(quarantined.len(), 1);
    assert_eq!(
        fs::read_to_string(&quarantined[0]).unwrap(),
        "{not valid json"
    );
}

#[test]
#[cfg(unix)]
fn corrupt_sync_state_rename_failure_propagates_instead_of_starting_empty() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempdir().unwrap();
    let lib = tmp.path().join("library");
    let state = tmp.path().join("state");
    fs::create_dir_all(&state).unwrap();
    fs::write(state.join("sync-state.json"), "{not valid json").unwrap();
    // Read-only state dir: the quarantine rename must fail, and links()
    // must surface that instead of silently returning an empty link set.
    fs::set_permissions(&state, fs::Permissions::from_mode(0o500)).unwrap();
    let result = library::list_items_with_state(&lib, &state);
    fs::set_permissions(&state, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(
        result.is_err(),
        "rename failure must propagate, got {result:?}"
    );
    // The corrupt file is still there (nothing was silently dropped).
    assert_eq!(
        fs::read_to_string(state.join("sync-state.json")).unwrap(),
        "{not valid json"
    );
}

#[test]
fn import_discovery_warnings_cover_invalid_parse_and_slug() {
    use agents_manager_core::library::{ImportSourceEntry, build_import_candidates_with_warnings};
    let tmp = tempdir().unwrap();
    let lib = tmp.path().join("library");
    let base = |category, content: &str, label: &str, path: &str| ImportSourceEntry {
        agent: AgentKind::ClaudeCode,
        category,
        format: ConfigFormat::Json,
        source_kind: agents_manager_core::domain::ImportSourceKind::Global,
        source_label: "Global".into(),
        project_id: None,
        ssh_env_id: None,
        source_path: path.into(),
        label: label.into(),
        content: content.into(),
        has_aux_secrets: false,
        source_fingerprint: None,
    };
    let sources = vec![
        base(
            ConfigCategory::Mcps,
            "{broken",
            "broken.json",
            "/x/broken.json",
        ),
        base(
            ConfigCategory::Mcps,
            r#"{"mcpServers":{"!!!":{"command":"x"}}}"#,
            "bad-slug.json",
            "/x/bad-slug.json",
        ),
        base(
            ConfigCategory::Mcps,
            r#"{"mcpServers":{"ok":{"command":"x"}}}"#,
            "ok.json",
            "/x/ok.json",
        ),
    ];
    let (candidates, warnings) =
        build_import_candidates_with_warnings(&lib, &lib, &sources).unwrap();
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].name, "ok");
    assert!(
        warnings.iter().any(|w| w.source_path == "/x/broken.json"),
        "{warnings:?}"
    );
    assert!(
        warnings.iter().any(|w| w.source_path == "/x/bad-slug.json"),
        "{warnings:?}"
    );
    assert!(warnings.iter().all(|w| w.source_label == "Global"));
    assert!(warnings.iter().all(|w| !w.message.is_empty()));
}

#[test]
fn save_update_rename_rejects_duplicate_name_in_same_scope() {
    let tmp = tempdir().unwrap();
    let lib = tmp.path().join("library");
    let mk = |name: &str| SaveLibraryItemRequest {
        item_id: None,
        category: ConfigCategory::Rules,
        agent: None,
        name: name.into(),
        content: "body".into(),
        confirm_literal_secrets: None,
        expected_sha256: None,
    };
    let alpha = library::save_item(&lib, &mk("alpha")).unwrap();
    let beta = library::save_item(&lib, &mk("beta")).unwrap();
    // Renaming beta onto alpha's slug in the same category+agent scope fails.
    let dup = SaveLibraryItemRequest {
        item_id: Some(beta.id.clone()),
        category: ConfigCategory::Rules,
        agent: None,
        name: "Alpha".into(),
        content: "body2".into(),
        confirm_literal_secrets: None,
        expected_sha256: None,
    };
    assert!(library::save_item(&lib, &dup).is_err());
    // Renaming to its own name (any case) still works.
    let own = SaveLibraryItemRequest {
        item_id: Some(alpha.id.clone()),
        category: ConfigCategory::Rules,
        agent: None,
        name: "ALPHA".into(),
        content: "body3".into(),
        confirm_literal_secrets: None,
        expected_sha256: None,
    };
    library::save_item(&lib, &own).unwrap();
}

/// Codex and Antigravity read the same `.agents/skills` folder of a project.
#[test]
fn one_sync_can_send_a_skill_to_two_agents_that_share_the_folder() {
    for copy in [true, false] {
        let tmp = tempdir().unwrap();
        let dir = tmp.path().join("lib");
        let item = create(&dir, ConfigCategory::Skills, "content");
        let dest = tmp.path().join(".agents/skills/item/SKILL.md");
        let codex = target(&dest, ConfigCategory::Skills, ConfigFormat::Markdown, copy);
        let mut antigravity = codex.clone();
        antigravity.entry.agent = AgentKind::Antigravity;
        let targets = [codex, antigravity];
        let previews = library::preview_sync(&dir, &item.id, &targets).unwrap();
        let results = library::apply_sync(
            &dir,
            &tmp.path().join("backup"),
            &item.id,
            &targets,
            &previews,
        )
        .unwrap();
        assert!(
            results.iter().all(|result| result.applied),
            "copy: {copy}, {results:?}"
        );
        assert_eq!(fs::read_to_string(&dest).unwrap(), "content");
    }
}
