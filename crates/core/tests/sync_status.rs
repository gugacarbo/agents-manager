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
