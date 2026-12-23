#![allow(clippy::unwrap_used, clippy::expect_used)]
use agents_manager_core::domain::*;
use agents_manager_core::library::{apply_sync, list_items, preview_sync, save_item};
use std::path::{Path, PathBuf};

struct Env {
    _temp: tempfile::TempDir,
    root: PathBuf,
    library: PathBuf,
}

impl Env {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let library = root.join("library");
        Self {
            _temp: temp,
            root,
            library,
        }
    }

    fn save(
        &self,
        id: Option<&str>,
        category: ConfigCategory,
        name: &str,
        content: &str,
    ) -> String {
        save_item(
            &self.library,
            &SaveLibraryItemRequest {
                item_id: id.map(Into::into),
                category,
                agent: None,
                name: name.into(),
                content: content.into(),
                confirm_literal_secrets: None,
                expected_sha256: None,
            },
        )
        .unwrap()
        .id
    }

    fn sync(&self, id: &str, category: ConfigCategory, path: &Path, copy: bool) -> SyncApplyResult {
        let target = ResolvedSyncTarget {
            entry: ConfigFileEntry {
                agent: AgentKind::ClaudeCode,
                category,
                label: "target".into(),
                path: path.display().to_string(),
                format: if category == ConfigCategory::Rules {
                    ConfigFormat::Markdown
                } else {
                    ConfigFormat::Json
                },
                exists: path.exists(),
            },
            scope: ConfigScope::Global,
            project_id: None,
            ssh_env_id: None,
            copy,
        };
        let targets = [target];
        let previews = preview_sync(&self.library, id, &targets).unwrap();
        apply_sync(
            &self.library,
            &self.root.join("backups"),
            id,
            &targets,
            &previews,
        )
        .unwrap()
        .remove(0)
    }

    fn status(&self, id: &str) -> SyncTargetStatus {
        list_items(&self.library)
            .unwrap()
            .into_iter()
            .find(|item| item.id == id)
            .unwrap()
            .targets[0]
            .status
    }
}

#[test]
fn editing_the_item_marks_a_copy_as_outdated_not_in_sync() {
    let env = Env::new();
    let id = env.save(None, ConfigCategory::Rules, "r", "v1");
    let target = env.root.join("CLAUDE.md");
    env.sync(&id, ConfigCategory::Rules, &target, true);
    assert_eq!(env.status(&id), SyncTargetStatus::InSync);
    env.save(Some(&id), ConfigCategory::Rules, "r", "v2");
    assert_eq!(env.status(&id), SyncTargetStatus::Outdated);
    std::fs::write(&target, "mine").unwrap();
    assert_eq!(env.status(&id), SyncTargetStatus::Drifted);
}

#[test]
fn servers_sharing_a_file_are_tracked_separately() {
    let env = Env::new();
    let server = |command: &str, name: &str| {
        format!(r#"{{"mcpServers":{{"{name}":{{"command":"{command}"}}}}}}"#)
    };
    let a = env.save(None, ConfigCategory::Mcps, "a", &server("one", "a"));
    let b = env.save(None, ConfigCategory::Mcps, "b", &server("two", "b"));
    let target = env.root.join(".claude.json");
    env.sync(&a, ConfigCategory::Mcps, &target, false);
    env.sync(&b, ConfigCategory::Mcps, &target, false);
    assert_eq!(env.status(&a), SyncTargetStatus::InSync);
    env.save(Some(&a), ConfigCategory::Mcps, "a", &server("new", "a"));
    assert_eq!(env.status(&a), SyncTargetStatus::Outdated);
    assert_eq!(env.status(&b), SyncTargetStatus::InSync);
    let edited = std::fs::read_to_string(&target)
        .unwrap()
        .replace("two", "hand");
    std::fs::write(&target, edited).unwrap();
    assert_eq!(env.status(&b), SyncTargetStatus::Drifted);
}

#[cfg(unix)]
#[test]
fn switching_a_symlink_to_a_copy_replaces_the_link() {
    let env = Env::new();
    let target = env.root.join("skills/s/SKILL.md");
    let category = ConfigCategory::Skills;
    let id = env.save(None, category, "s", "v1");
    assert!(env.sync(&id, category, &target, false).applied);
    let result = env.sync(&id, category, &target, true);
    assert!(result.applied, "{:?}", result.error);
    let actual = target.parent().unwrap();
    assert!(!std::fs::symlink_metadata(actual).unwrap().is_symlink());
    env.save(Some(&id), category, "s", "v2");
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "v1");
}

#[test]
fn saving_and_deleting_an_item_check_the_hash_and_keep_backups() {
    let env = Env::new();
    let id = env.save(None, ConfigCategory::Rules, "r", "v1");
    let source = env.library.join("rules/r.md");
    std::fs::write(&source, "edited elsewhere").unwrap();
    let mut request = SaveLibraryItemRequest {
        item_id: Some(id.clone()),
        category: ConfigCategory::Rules,
        agent: None,
        name: "r".into(),
        content: "mine".into(),
        confirm_literal_secrets: None,
        expected_sha256: Some(agents_manager_core::library::content_sha256(b"v1")),
    };
    assert!(matches!(
        save_item(&env.library, &request),
        Err(agents_manager_core::error::CoreError::ExternalConflict)
    ));
    request.expected_sha256 = None;
    save_item(&env.library, &request).unwrap();
    agents_manager_core::library::delete_item(&env.library, &id).unwrap();
    let mut saved: Vec<String> = std::fs::read_dir(env.library.join("backups"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.file_name().is_some_and(|name| name != "manifest.json"))
        .map(|path| std::fs::read_to_string(path).unwrap())
        .collect();
    saved.sort();
    assert_eq!(saved, ["edited elsewhere", "mine"]);
}

#[test]
fn an_edit_elsewhere_in_a_commented_json_target_stays_in_sync() {
    let env = Env::new();
    let id = env.save(
        None,
        ConfigCategory::Mcps,
        "server",
        r#"{"mcpServers":{"s":{"command":"run"}}}"#,
    );
    let target = env.root.join(".claude.json");
    std::fs::write(&target, "{\n  // mine\n  \"theme\": \"dark\"\n}\n").unwrap();
    assert!(env.sync(&id, ConfigCategory::Mcps, &target, true).applied);
    let synced = std::fs::read_to_string(&target).unwrap();
    assert!(synced.contains("// mine"), "{synced}");
    std::fs::write(&target, synced.replace("dark", "light")).unwrap();
    assert_eq!(env.status(&id), SyncTargetStatus::InSync);
}
