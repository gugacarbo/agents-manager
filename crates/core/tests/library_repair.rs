#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Regression tests for library repairs: per-item listing, import format,
//! and the link, rollback, and quarantine behaviour around them.
use agents_manager_core::{
    domain::{
        AgentKind, ConfigCategory, ConfigFileEntry, ConfigFormat, ConfigScope,
        ImportConflictAction, ImportSourceKind, LibraryImportSelection, ResolvedSyncTarget,
        SaveLibraryItemRequest, SyncStrategy,
    },
    library,
};
use std::{fs, os::unix::fs::PermissionsExt, path::Path};
use tempfile::tempdir;

fn selection(
    category: ConfigCategory,
    agent: Option<AgentKind>,
    name: &str,
    action: ImportConflictAction,
) -> LibraryImportSelection {
    LibraryImportSelection {
        candidate_id: format!("cand-{name}"),
        category,
        agent,
        name: name.into(),
        source_kind: ImportSourceKind::Global,
        source_path: "/tmp/source".into(),
        project_id: None,
        ssh_env_id: None,
        mcp_server_name: None,
        conflict_action: action,
        confirm_literal_secrets: None,
        source_sha256: None,
    }
}

#[test]
fn one_unreadable_skill_does_not_hide_the_rest_of_the_library() {
    let tmp = tempdir().unwrap();
    let lib = tmp.path().join("library");
    library::save_item(
        &lib,
        &SaveLibraryItemRequest {
            item_id: None,
            category: ConfigCategory::Rules,
            agent: None,
            name: "good-rule".into(),
            content: "hello".into(),
            confirm_literal_secrets: None,
            expected_sha256: None,
        },
    )
    .unwrap();
    // A skill whose auxiliary symlink is not supported used to fail the whole listing.
    let bad = lib.join("skills").join("bad");
    fs::create_dir_all(&bad).unwrap();
    fs::write(bad.join("SKILL.md"), "# bad").unwrap();
    let outside = tmp.path().join("outside.txt");
    fs::write(&outside, "x").unwrap();
    std::os::unix::fs::symlink(&outside, bad.join("aux.txt")).unwrap();

    let items = library::list_items(&lib).unwrap();
    let ids: Vec<&str> = items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(ids, vec!["rules--good-rule"]);
}

#[test]
fn one_non_utf8_rule_does_not_hide_the_rest_of_the_library() {
    let tmp = tempdir().unwrap();
    let lib = tmp.path().join("library");
    library::save_item(
        &lib,
        &SaveLibraryItemRequest {
            item_id: None,
            category: ConfigCategory::Rules,
            agent: None,
            name: "good-rule".into(),
            content: "hello".into(),
            confirm_literal_secrets: None,
            expected_sha256: None,
        },
    )
    .unwrap();
    let rules = lib.join("rules");
    fs::write(rules.join("binary.md"), [0xff_u8, 0xfe, 0x00]).unwrap();

    let items = library::list_items(&lib).unwrap();
    assert!(items.iter().any(|i| i.name == "good-rule"));
    assert!(!items.iter().any(|i| i.name == "binary"));
}

#[test]
fn import_overwrite_of_a_toml_settings_item_keeps_toml_on_disk() {
    let tmp = tempdir().unwrap();
    let lib = tmp.path().join("library");
    // An indexed Codex settings item stored as TOML (the form Codex reads).
    let toml_path = lib
        .join("settings")
        .join("codex")
        .join("codex-settings.toml");
    fs::create_dir_all(toml_path.parent().unwrap()).unwrap();
    fs::write(&toml_path, "model = \"first\"\n").unwrap();
    fs::write(
        lib.join("index.json"),
        format!(
            r#"[{{"id":"settings--codex--codex-settings","category":"settings","agent":"codex","name":"codex-settings","sourcePath":"{}"}}]"#,
            toml_path.display()
        ),
    )
    .unwrap();

    let overwritten = library::import_single_item(
        &lib,
        &selection(
            ConfigCategory::Settings,
            Some(AgentKind::Codex),
            "codex-settings",
            ImportConflictAction::Overwrite,
        ),
        "{\"model\":\"second\"}",
        None,
        None,
    );
    let item = overwritten.item.expect("overwrite must succeed");
    assert_eq!(item.source_path, toml_path.display().to_string());
    let on_disk = fs::read_to_string(&toml_path).unwrap();
    let parsed: toml::Table = toml::from_str(&on_disk)
        .unwrap_or_else(|e| panic!("overwritten settings must stay TOML: {e}\n{on_disk}"));
    assert_eq!(parsed.get("model").and_then(|v| v.as_str()), Some("second"));
    assert!(
        library::list_items(&lib)
            .unwrap()
            .iter()
            .any(|i| i.id == item.id)
    );
}

#[test]
fn copy_sync_keeps_the_mode_of_an_existing_target() {
    let tmp = tempdir().unwrap();
    let lib = tmp.path().join("library");
    let item = library::save_item(
        &lib,
        &SaveLibraryItemRequest {
            item_id: None,
            category: ConfigCategory::Rules,
            agent: None,
            name: "shared".into(),
            content: "new".into(),
            confirm_literal_secrets: None,
            expected_sha256: None,
        },
    )
    .unwrap();
    let dest = tmp.path().join("CLAUDE.md");
    fs::write(&dest, "old").unwrap();
    fs::set_permissions(&dest, fs::Permissions::from_mode(0o644)).unwrap();
    let target = copy_target(&dest);
    let preview = library::preview_sync(&lib, &item.id, std::slice::from_ref(&target)).unwrap();
    assert_eq!(preview[0].strategy, SyncStrategy::Merge);

    let results = library::apply_sync(
        &lib,
        &tmp.path().join("backups"),
        &item.id,
        std::slice::from_ref(&target),
        &preview,
    )
    .unwrap();

    assert!(results[0].applied, "{:?}", results[0].error);
    assert!(
        fs::read_to_string(&dest)
            .unwrap()
            .starts_with("old\n<!-- agents-manager:rule")
    );
    let mode = fs::metadata(&dest).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o644, "sync must not tighten the target's mode");
}

fn copy_target(path: &Path) -> ResolvedSyncTarget {
    ResolvedSyncTarget {
        entry: ConfigFileEntry {
            agent: AgentKind::Codex,
            category: ConfigCategory::Rules,
            label: "target".into(),
            path: path.display().to_string(),
            format: ConfigFormat::Markdown,
            exists: path.exists(),
        },
        scope: ConfigScope::Global,
        project_id: None,
        ssh_env_id: None,
        copy: true,
    }
}

fn external_rule(id: &str) -> [library::ExternalLibraryItem; 1] {
    [library::ExternalLibraryItem {
        source: None,
        id: id.into(),
        category: ConfigCategory::Rules,
        agent: None,
        name: "shared".into(),
        source_path: "/remote/lib/rules/shared.md".into(),
        has_literal_secrets: false,
    }]
}

fn save_rule(lib: &Path) -> String {
    library::save_item(
        lib,
        &SaveLibraryItemRequest {
            item_id: None,
            category: ConfigCategory::Rules,
            agent: None,
            name: "shared".into(),
            content: "new".into(),
            confirm_literal_secrets: None,
            expected_sha256: None,
        },
    )
    .unwrap()
    .id
}

#[test]
fn local_sync_of_an_ssh_library_item_belongs_to_that_library() {
    let tmp = tempdir().unwrap();
    let staged = tmp.path().join("staged");
    let state = tmp.path().join("state");
    let id = save_rule(&staged);
    let target = copy_target(&tmp.path().join("CLAUDE.md"));
    let preview =
        library::preview_sync_with_state(&staged, &state, &id, std::slice::from_ref(&target))
            .unwrap();

    library::apply_sync_with_state_from(
        "env-lib",
        &staged,
        &state,
        &tmp.path().join("backups"),
        &id,
        std::slice::from_ref(&target),
        &preview,
    )
    .unwrap();

    let external = external_rule(&id);
    let listed = library::list_items_from_external_scoped(&external, &state, "env-lib").unwrap();
    assert_eq!(listed[0].targets.len(), 1);
    let local = library::list_items_with_state(&staged, &state).unwrap();
    assert!(local[0].targets.is_empty());
}

#[test]
fn link_saved_without_a_source_id_stays_listed_and_removable_on_its_host() {
    let tmp = tempdir().unwrap();
    let lib = tmp.path().join("library");
    let state = tmp.path().join("state");
    let id = save_rule(&lib);
    fs::create_dir_all(&state).unwrap();
    // As written by a build that had no `sourceId`.
    fs::write(
        state.join("sync-state.json"),
        format!(
            r#"[{{"itemId":"{id}","targetPath":"/remote/CLAUDE.md","agent":"claude-code",
            "scope":"global","projectId":null,"sshEnvId":"env-1","strategy":"copy",
            "sourcePath":"/gone/rules/shared.md","skill":false,
            "lastSyncedSha256":"x","syncedAt":"2026-01-01T00:00:00Z"}}]"#
        ),
    )
    .unwrap();

    let external = external_rule(&id);
    let listed = library::list_items_from_external_scoped(&external, &state, "env-1").unwrap();
    assert_eq!(listed[0].targets.len(), 1);
    let other = library::list_items_from_external_scoped(&external, &state, "env-2").unwrap();
    assert!(other[0].targets.is_empty());

    library::unlink_with_state_from(
        "env-1",
        &lib,
        &state,
        &id,
        Path::new("/remote/CLAUDE.md"),
        Some("env-1"),
    )
    .unwrap();
    assert!(library::list_state_targets(&state, &id).unwrap().is_empty());
}
