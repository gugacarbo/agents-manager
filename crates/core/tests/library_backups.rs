#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Backups and sync state: what is snapshotted, repaired, removed and reported.
use agents_manager_core::{
    domain::{
        AgentKind, ConfigCategory, ConfigFileEntry, ConfigFormat, ConfigScope,
        ImportConflictAction, ImportSourceKind, LibraryImportSelection, ResolvedSyncTarget,
        SaveLibraryItemRequest, SyncTargetStatus,
    },
    error::CoreError,
    library::{self, ImportOptions, ImportSkillFile, SourceSnapshot},
};
use std::{fs, os::unix::fs::symlink, path::Path};
use tempfile::tempdir;

fn request(category: ConfigCategory, name: &str, content: &str) -> SaveLibraryItemRequest {
    SaveLibraryItemRequest {
        item_id: None,
        category,
        agent: None,
        name: name.into(),
        content: content.into(),
        confirm_literal_secrets: None,
        expected_sha256: None,
    }
}

fn target(
    category: ConfigCategory,
    format: ConfigFormat,
    path: &Path,
    copy: bool,
) -> ResolvedSyncTarget {
    ResolvedSyncTarget {
        entry: ConfigFileEntry {
            agent: AgentKind::ClaudeCode,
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

fn apply(source_id: &str, lib: &Path, state: &Path, id: &str, target: &ResolvedSyncTarget) {
    let previews =
        library::preview_sync_with_state(lib, state, id, std::slice::from_ref(target)).unwrap();
    let results = library::apply_sync_with_state_from(
        source_id,
        lib,
        state,
        &state.join("backups"),
        id,
        std::slice::from_ref(target),
        &previews,
    )
    .unwrap();
    assert!(results[0].applied, "{:?}", results[0].error);
}

fn skill(lib: &Path, name: &str) -> (String, std::path::PathBuf) {
    let item = library::save_item(lib, &request(ConfigCategory::Skills, name, "# skill")).unwrap();
    let dir = Path::new(&item.source_path).parent().unwrap().to_path_buf();
    (item.id, dir)
}

fn backup_names(state: &Path) -> Vec<String> {
    let Ok(found) = fs::read_dir(state.join("backups")) else {
        return Vec::new();
    };
    found
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name != "manifest.json")
        .collect()
}

#[test]
fn a_skill_backup_that_fails_leaves_nothing_in_the_rotation() {
    let tmp = tempdir().unwrap();
    let (lib, state) = (tmp.path().join("lib"), tmp.path().join("state"));
    let (id, dir) = skill(&lib, "piped");
    let status = std::process::Command::new("mkfifo")
        .arg(dir.join("pipe"))
        .status()
        .unwrap();
    assert!(status.success());

    assert!(library::delete_item_with_state(&lib, &state, &id, None).is_err());
    assert!(dir.join("SKILL.md").exists());
    assert!(
        backup_names(&state).is_empty(),
        "{:?}",
        backup_names(&state)
    );
}

#[test]
fn a_skill_with_a_broken_main_link_can_be_deleted() {
    let tmp = tempdir().unwrap();
    let (lib, state) = (tmp.path().join("lib"), tmp.path().join("state"));
    let (id, dir) = skill(&lib, "broken");
    fs::remove_file(dir.join("SKILL.md")).unwrap();
    symlink(tmp.path().join("gone"), dir.join("SKILL.md")).unwrap();

    library::delete_item_with_state(&lib, &state, &id, None).unwrap();
    assert!(!dir.exists());
}

#[test]
fn a_broken_skill_link_can_be_replaced_by_a_copy() {
    let tmp = tempdir().unwrap();
    let (lib, state) = (tmp.path().join("lib"), tmp.path().join("state"));
    let (id, dir) = skill(&lib, "relinked");
    let dest = tmp.path().join("agent/skills/relinked");
    let linked = target(
        ConfigCategory::Skills,
        ConfigFormat::Markdown,
        &dest.join("SKILL.md"),
        false,
    );
    apply(library::LOCAL_SOURCE_ID, &lib, &state, &id, &linked);
    // The link now points at a folder that is gone.
    fs::remove_file(&dest).unwrap();
    symlink(tmp.path().join("gone"), &dest).unwrap();
    fs::write(
        state.join("sync-state.json"),
        fs::read_to_string(state.join("sync-state.json"))
            .unwrap()
            .replace(
                &dir.display().to_string(),
                &tmp.path().join("gone").display().to_string(),
            ),
    )
    .unwrap();

    let copy = ResolvedSyncTarget {
        copy: true,
        ..linked
    };
    apply(library::LOCAL_SOURCE_ID, &lib, &state, &id, &copy);
    assert!(!fs::symlink_metadata(&dest).unwrap().is_symlink());
}

#[test]
fn saving_into_a_staged_library_takes_no_backup() {
    let tmp = tempdir().unwrap();
    let (staged, state) = (tmp.path().join("staged"), tmp.path().join("state"));
    let mut update = request(ConfigCategory::Rules, "r", "one");
    update.item_id = Some(library::save_item(&staged, &update).unwrap().id);
    update.content = "two".into();

    library::save_staged_item_with_state(&staged, &state, &update).unwrap();
    assert!(backup_names(&state).is_empty());

    let selection = LibraryImportSelection {
        candidate_id: "c".into(),
        category: ConfigCategory::Rules,
        agent: None,
        name: "r".into(),
        source_kind: ImportSourceKind::Global,
        source_path: "/tmp/source".into(),
        project_id: None,
        ssh_env_id: None,
        mcp_server_name: None,
        conflict_action: ImportConflictAction::Overwrite,
        confirm_literal_secrets: None,
        source_sha256: None,
    };
    let result = library::import_single_item_with_options(
        &staged,
        &state,
        &selection,
        "three",
        None,
        None,
        &ImportOptions {
            back_up: false,
            prepare_skill: None,
        },
    );
    assert!(result.error.is_none(), "{:?}", result.error);
    assert!(backup_names(&state).is_empty());
}

#[test]
fn an_import_that_cannot_be_finished_leaves_the_library_unchanged() {
    let tmp = tempdir().unwrap();
    let (lib, state) = (tmp.path().join("lib"), tmp.path().join("state"));
    let selection = LibraryImportSelection {
        candidate_id: "c".into(),
        category: ConfigCategory::Skills,
        agent: None,
        name: "tool".into(),
        source_kind: ImportSourceKind::Ssh,
        source_path: "skills/tool/SKILL.md".into(),
        project_id: None,
        ssh_env_id: None,
        mcp_server_name: None,
        conflict_action: ImportConflictAction::Rename,
        confirm_literal_secrets: None,
        source_sha256: None,
    };
    let result = library::import_single_item_with_options(
        &lib,
        &state,
        &selection,
        "# tool",
        Some(&[]),
        None,
        &ImportOptions {
            back_up: true,
            prepare_skill: Some(&|_| Err(CoreError::ExternalConflict)),
        },
    );
    assert!(result.error.is_some());
    assert!(library::list_items(&lib).unwrap().is_empty());
}

#[test]
fn a_local_target_of_an_ssh_item_is_compared_with_the_remote_content() {
    let tmp = tempdir().unwrap();
    let state = tmp.path().join("state");
    let content = r#"{"mcpServers":{"a":{"command":"x"}}}"#;
    let dest = tmp.path().join("claude.json");
    let id = {
        let staged = tempdir().unwrap();
        let id = library::save_item(staged.path(), &request(ConfigCategory::Mcps, "a", content))
            .unwrap()
            .id;
        let t = target(ConfigCategory::Mcps, ConfigFormat::Json, &dest, true);
        apply("env", staged.path(), &state, &id, &t);
        id
    };
    // An edit that has nothing to do with the item.
    let mut file: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&dest).unwrap()).unwrap();
    file["theme"] = "dark".into();
    fs::write(&dest, file.to_string()).unwrap();

    let status = |remote: &str| {
        let snapshot = SourceSnapshot::new(ConfigCategory::Mcps, "mcps/a.json", remote, &[]);
        library::list_state_targets_for_ssh(&state, &id, "env", Some(&snapshot)).unwrap()[0].status
    };
    assert_eq!(status(content), SyncTargetStatus::InSync);
    assert_eq!(
        status(r#"{"mcpServers":{"a":{"command":"y"}}}"#),
        SyncTargetStatus::Outdated
    );
    let links = fs::read_to_string(state.join("sync-state.json")).unwrap();
    assert!(links.contains(r#""sourcePath": """#), "{links}");
}

#[test]
fn a_remote_skill_snapshot_matches_the_copied_tree() {
    let tmp = tempdir().unwrap();
    let state = tmp.path().join("state");
    let dest = tmp.path().join("agent/skills/s/SKILL.md");
    let staged = tempdir().unwrap();
    let (id, dir) = skill(staged.path(), "s");
    let aux = [ImportSkillFile {
        relative_path: "refs/a.md".into(),
        bytes: b"aux".to_vec(),
    }];
    fs::create_dir_all(dir.join("refs")).unwrap();
    fs::write(dir.join("refs/a.md"), "aux").unwrap();
    let t = target(ConfigCategory::Skills, ConfigFormat::Markdown, &dest, true);
    apply("env", staged.path(), &state, &id, &t);

    let status = |remote: &str| {
        let snapshot =
            SourceSnapshot::new(ConfigCategory::Skills, "skills/s/SKILL.md", remote, &aux);
        library::list_state_targets_for_ssh(&state, &id, "env", Some(&snapshot)).unwrap()[0].status
    };
    assert_eq!(status("# skill"), SyncTargetStatus::InSync);
    assert_eq!(status("# changed"), SyncTargetStatus::Outdated);
    // Not read whole: it cannot be told whether the copy is current.
    let unread = library::list_state_targets_for_ssh(&state, &id, "env", None).unwrap();
    assert_eq!(unread[0].status, SyncTargetStatus::Unknown);
}

#[test]
fn unlinking_an_item_keeps_the_link_another_item_made_there() {
    let tmp = tempdir().unwrap();
    let (lib, state) = (tmp.path().join("lib"), tmp.path().join("state"));
    let (first, _) = skill(&lib, "first");
    let (second, second_dir) = skill(&lib, "second");
    let dest = tmp.path().join("agent/skills/shared");
    let t = target(
        ConfigCategory::Skills,
        ConfigFormat::Markdown,
        &dest.join("SKILL.md"),
        false,
    );
    apply(library::LOCAL_SOURCE_ID, &lib, &state, &first, &t);
    fs::remove_file(&dest).unwrap();
    apply(library::LOCAL_SOURCE_ID, &lib, &state, &second, &t);

    library::unlink_with_state(&lib, &state, &first, &dest.join("SKILL.md")).unwrap();
    assert_eq!(fs::read_link(&dest).unwrap(), second_dir);
}

#[test]
fn json_with_comments_can_be_promoted() {
    let tmp = tempdir().unwrap();
    let lib = tmp.path().join("lib");
    let source = tmp.path().join("settings.json");
    fs::write(&source, "{\n  // why\n  \"theme\": \"dark\"\n}\n").unwrap();
    let entry = ConfigFileEntry {
        agent: AgentKind::ClaudeCode,
        category: ConfigCategory::Settings,
        label: "settings".into(),
        path: source.display().to_string(),
        format: ConfigFormat::Json,
        exists: true,
    };
    let item = library::promote(&lib, entry, "s", None, None).unwrap();
    let stored: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(item.source_path).unwrap()).unwrap();
    assert_eq!(stored["theme"], "dark");
}
