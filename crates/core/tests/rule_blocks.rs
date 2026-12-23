#![allow(clippy::unwrap_used)]
//! Rules are synced as managed blocks of a shared instructions file.
use agents_manager_core::{
    domain::{
        AgentKind, ConfigCategory, ConfigFileEntry, ConfigFormat, ConfigScope, ImportSourceKind,
        LibraryItem, ResolvedSyncTarget, SaveLibraryItemRequest, SyncApplyResult, SyncPreviewItem,
        SyncStrategy, SyncTargetStatus,
    },
    error::CoreError,
    library::{self, ImportSourceEntry},
};
use std::{
    fs,
    path::{Path, PathBuf},
};
use tempfile::{TempDir, tempdir};

const START: &str = "<!-- agents-manager:rule rules--one start -->";
const END: &str = "<!-- agents-manager:rule rules--one end -->";

struct Fixture {
    tmp: TempDir,
    lib: PathBuf,
    dest: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let tmp = tempdir().unwrap();
        let lib = tmp.path().join("library");
        let dest = tmp.path().join("AGENTS.md");
        Self { tmp, lib, dest }
    }

    fn rule(&self, name: &str, content: &str) -> LibraryItem {
        self.save(None, name, content).unwrap()
    }

    fn save(
        &self,
        item_id: Option<String>,
        name: &str,
        content: &str,
    ) -> Result<LibraryItem, CoreError> {
        library::save_item(
            &self.lib,
            &SaveLibraryItemRequest {
                item_id,
                category: ConfigCategory::Rules,
                agent: None,
                name: name.into(),
                content: content.into(),
                confirm_literal_secrets: Some(true),
                expected_sha256: None,
            },
        )
    }

    fn target(&self) -> ResolvedSyncTarget {
        ResolvedSyncTarget {
            entry: ConfigFileEntry {
                agent: AgentKind::Codex,
                category: ConfigCategory::Rules,
                label: "AGENTS.md".into(),
                path: self.dest.display().to_string(),
                format: ConfigFormat::Markdown,
                exists: self.dest.exists(),
            },
            scope: ConfigScope::Global,
            project_id: None,
            ssh_env_id: None,
            copy: true,
        }
    }

    fn preview(&self, id: &str) -> Result<SyncPreviewItem, CoreError> {
        library::preview_sync(&self.lib, id, &[self.target()]).map(|mut p| p.remove(0))
    }

    fn apply(&self, id: &str, preview: &SyncPreviewItem) -> SyncApplyResult {
        library::apply_sync(
            &self.lib,
            &self.tmp.path().join("backups"),
            id,
            &[self.target()],
            std::slice::from_ref(preview),
        )
        .unwrap()
        .remove(0)
    }

    fn sync(&self, id: &str) {
        let preview = self.preview(id).unwrap();
        let result = self.apply(id, &preview);
        assert!(result.applied, "{:?}", result.error);
    }

    fn read(&self) -> String {
        fs::read_to_string(&self.dest).unwrap()
    }

    fn status(&self, id: &str) -> SyncTargetStatus {
        library::list_items(&self.lib)
            .unwrap()
            .into_iter()
            .find(|item| item.id == id)
            .unwrap()
            .targets[0]
            .status
    }

    fn unlink(&self, id: &str) -> Result<(), CoreError> {
        library::unlink(&self.lib, id, &self.dest)
    }

    /// State as written before blocks existed: no `blockSha256`.
    fn legacy_link(&self, item: &LibraryItem, strategy: &str, content: &str) {
        let state = serde_json::json!([{
            "itemId": item.id,
            "targetPath": self.dest.display().to_string(),
            "agent": "codex",
            "scope": "global",
            "projectId": null,
            "strategy": strategy,
            "sourcePath": item.source_path,
            "lastSyncedSha256": library::content_sha256(content.as_bytes()),
            "syncedAt": "2026-01-01T00:00:00Z",
        }]);
        fs::write(self.lib.join("sync-state.json"), state.to_string()).unwrap();
    }
}

fn block(id: &str, body: &str) -> String {
    format!(
        "<!-- agents-manager:rule {id} start -->\n{body}\n<!-- agents-manager:rule {id} end -->\n"
    )
}

#[test]
fn sync_appends_then_replaces_only_its_block() {
    for original in [
        "# Mine\n\ntext\n",
        "\u{feff}# Mine\r\n\r\ntext\r\n",
        "no final newline",
        "",
    ] {
        let fx = Fixture::new();
        fs::write(&fx.dest, original).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&fx.dest, fs::Permissions::from_mode(0o640)).unwrap();
        }
        let id = fx.rule("one", "first\n").id;
        fx.sync(&id);
        let first = fx.read();
        assert!(first.starts_with(original), "{first:?}");
        assert!(first.contains(START) && first.contains("first") && first.contains(END));
        assert!(!fx.preview(&id).unwrap().changed);

        let edited = format!(
            "{first}{}tail",
            if first.ends_with('\n') { "" } else { "\n" }
        );
        fs::write(&fx.dest, &edited).unwrap();
        fx.save(Some(id.clone()), "one", "second\n").unwrap();
        fx.sync(&id);
        assert_eq!(fx.read(), edited.replace("first", "second"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&fx.dest).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o640);
        }
    }
}

#[test]
fn unlink_and_delete_restore_the_bytes_around_the_block() {
    for original in ["a\n", "a", "\u{feff}a\r\nb", ""] {
        let fx = Fixture::new();
        fs::write(&fx.dest, original).unwrap();
        let one = fx.rule("one", "1").id;
        let two = fx.rule("two", "2").id;
        fx.sync(&one);
        let with_one = fx.read();
        fx.sync(&two);
        assert!(fx.read().starts_with(&with_one));
        assert_eq!(fx.status(&one), SyncTargetStatus::InSync);
        assert_eq!(fx.status(&two), SyncTargetStatus::InSync);

        fx.unlink(&two).unwrap();
        assert_eq!(fx.read(), with_one);
        fx.sync(&two);
        library::delete_item(&fx.lib, &one).unwrap();
        assert!(!fx.read().contains("rules--one"));
        assert_eq!(fx.status(&two), SyncTargetStatus::InSync);
        library::delete_item(&fx.lib, &two).unwrap();
        assert_eq!(fx.read(), original);
    }
}

#[test]
fn status_compares_only_the_block() {
    let fx = Fixture::new();
    fs::write(&fx.dest, "mine\n").unwrap();
    let id = fx.rule("one", "body").id;
    fx.sync(&id);
    let synced = fx.read();

    fs::write(&fx.dest, synced.replace("mine", "edited outside")).unwrap();
    assert_eq!(fx.status(&id), SyncTargetStatus::InSync);
    fs::write(&fx.dest, synced.replace('\n', "\r\n")).unwrap();
    assert_eq!(fx.status(&id), SyncTargetStatus::InSync);

    fs::write(&fx.dest, synced.replace("body", "edited inside")).unwrap();
    assert_eq!(fx.status(&id), SyncTargetStatus::Drifted);
    fs::write(&fx.dest, "mine\n").unwrap();
    assert_eq!(fx.status(&id), SyncTargetStatus::Drifted);

    fs::write(&fx.dest, &synced).unwrap();
    fx.save(Some(id.clone()), "one", "new body").unwrap();
    assert_eq!(fx.status(&id), SyncTargetStatus::Outdated);
}

#[test]
fn apply_rechecks_the_whole_file_and_backs_up_first() {
    let fx = Fixture::new();
    fs::write(&fx.dest, "mine\n").unwrap();
    let id = fx.rule("one", "body").id;
    let preview = fx.preview(&id).unwrap();
    fs::write(&fx.dest, "changed\n").unwrap();
    let result = fx.apply(&id, &preview);
    assert_eq!(result.error, Some(CoreError::ExternalConflict));
    assert_eq!(fx.read(), "changed\n");

    let preview = fx.preview(&id).unwrap();
    let backup = fx.apply(&id, &preview).backup_path.unwrap();
    assert_eq!(fs::read_to_string(backup).unwrap(), "changed\n");
}

#[test]
fn broken_markers_are_refused_and_the_file_is_untouched() {
    let other = "<!-- agents-manager:rule rules--two start -->";
    for broken in [
        format!("{START}\nx\n"),
        format!("x\n{END}\n"),
        format!("{START}\n{other}\n{END}\n"),
        format!("{START}\n{END}\n{START}\n{END}\n"),
        format!("{START}\n<!-- agents-manager:rule rules--two end -->\n"),
        format!("  {START}\n{END}\n"),
        "<!--agents-manager:rule rules--one begin-->\n".to_owned(),
    ] {
        let fx = Fixture::new();
        let id = fx.rule("one", "body").id;
        fx.sync(&id);
        fs::write(&fx.dest, &broken).unwrap();
        let malformed = |result: Result<(), CoreError>| {
            assert!(
                matches!(result, Err(CoreError::MalformedRuleMarkers { .. })),
                "{broken:?}: {result:?}"
            );
        };
        malformed(fx.preview(&id).map(|_| ()));
        malformed(fx.unlink(&id));
        malformed(library::delete_item(&fx.lib, &id));
        assert_eq!(fx.read(), broken);
        assert_eq!(fx.status(&id), SyncTargetStatus::Drifted);
    }
}

#[test]
fn rule_content_with_a_marker_is_refused() {
    let fx = Fixture::new();
    let content = format!("a\n{END}\n");
    assert_eq!(
        fx.save(None, "one", &content).unwrap_err(),
        CoreError::RuleContentHasMarker
    );
    let item = fx.rule("one", "body");
    fs::write(&item.source_path, &content).unwrap();
    assert_eq!(
        fx.preview(&item.id).unwrap_err(),
        CoreError::RuleContentHasMarker
    );
    assert!(!fx.dest.exists());
}

#[cfg(unix)]
#[test]
fn legacy_symlink_becomes_a_real_file_on_the_next_sync() {
    let fx = Fixture::new();
    let item = fx.rule("one", "body");
    std::os::unix::fs::symlink(&item.source_path, &fx.dest).unwrap();
    fx.legacy_link(&item, "symlink", "body");
    assert_eq!(fx.status(&item.id), SyncTargetStatus::InSync);
    fx.sync(&item.id);
    assert!(fs::symlink_metadata(&fx.dest).unwrap().is_file());
    assert_eq!(fx.read(), block(&item.id, "body"));
    assert_eq!(fs::read_to_string(&item.source_path).unwrap(), "body");
}

#[cfg(unix)]
#[test]
fn a_symlink_the_user_made_is_never_written_through() {
    let fx = Fixture::new();
    let id = fx.rule("one", "body").id;
    fx.sync(&id);
    let real = fx.tmp.path().join("dotfiles.md");
    fs::rename(&fx.dest, &real).unwrap();
    std::os::unix::fs::symlink(&real, &fx.dest).unwrap();
    let before = fx.read();
    assert!(matches!(
        fx.unlink(&id),
        Err(CoreError::PathNotAllowed { .. })
    ));
    assert_eq!(fx.read(), before);
}

#[test]
fn legacy_full_write_is_not_duplicated_and_user_text_is_kept() {
    let fx = Fixture::new();
    let item = fx.rule("one", "new");
    fs::write(&fx.dest, "old").unwrap();
    fx.legacy_link(&item, "copy", "old");
    assert_eq!(fx.status(&item.id), SyncTargetStatus::Outdated);
    fx.sync(&item.id);
    assert_eq!(fx.read(), block(&item.id, "new"));

    fs::write(&fx.dest, "user edit\n").unwrap();
    fx.legacy_link(&item, "copy", "old");
    assert_eq!(fx.status(&item.id), SyncTargetStatus::Drifted);
    fx.sync(&item.id);
    assert_eq!(fx.read(), format!("user edit\n{}", block(&item.id, "new")));
}

#[test]
fn another_rules_full_write_becomes_that_rules_block() {
    let fx = Fixture::new();
    let one = fx.rule("one", "1");
    let two = fx.rule("two", "2");
    fs::write(&fx.dest, "1").unwrap();
    fx.legacy_link(&one, "copy", "1");
    fx.sync(&two.id);
    assert_eq!(
        fx.read(),
        format!("{}{}", block(&one.id, "1"), block(&two.id, "2"))
    );
    assert_eq!(fx.status(&one.id), SyncTargetStatus::InSync);
}

fn source(path: &Path, content: &str) -> ImportSourceEntry {
    ImportSourceEntry {
        agent: AgentKind::Codex,
        category: ConfigCategory::Rules,
        label: "AGENTS.md".into(),
        content: content.into(),
        format: ConfigFormat::Markdown,
        source_kind: ImportSourceKind::Global,
        source_label: "Codex".into(),
        project_id: None,
        ssh_env_id: None,
        source_path: path.display().to_string(),
        has_aux_secrets: false,
        source_fingerprint: None,
    }
}

#[test]
fn import_and_promote_leave_managed_blocks_out() {
    let fx = Fixture::new();
    let managed = block("rules--x", "synced");
    let mixed = format!("mine\n{managed}");
    let candidates =
        library::build_import_candidates(&fx.lib, &[source(&fx.dest, &mixed)]).unwrap();
    assert_eq!(candidates[0].preview_content, "mine\n");
    for skipped in [managed.as_str(), "<!-- agents-manager:rule x start -->\n"] {
        let found =
            library::build_import_candidates(&fx.lib, &[source(&fx.dest, skipped)]).unwrap();
        assert!(found.is_empty());
    }

    fs::write(&fx.dest, &mixed).unwrap();
    let item = library::promote(&fx.lib, fx.target().entry, "mine", None, None).unwrap();
    assert_eq!(fs::read_to_string(&item.source_path).unwrap(), "mine\n");
    fs::write(&fx.dest, &managed).unwrap();
    assert!(library::promote(&fx.lib, fx.target().entry, "none", None, None).is_err());
}

#[test]
fn ssh_targets_get_the_same_blocks() {
    let fx = Fixture::new();
    let id = fx.rule("one", "body").id;
    let path = "/home/remote/.codex/AGENTS.md";
    let preview = |current: Option<&str>| {
        library::preview_remote_sync(
            &fx.lib,
            &fx.lib,
            &id,
            AgentKind::Codex,
            ConfigScope::Global,
            "env",
            path,
            ConfigFormat::Markdown,
            current,
            current.map(|c| library::content_sha256(c.as_bytes())),
            None,
            &[],
        )
        .unwrap()
    };
    let first = preview(Some("remote\r\n"));
    assert_eq!(first.strategy, SyncStrategy::Merge);
    assert_eq!(
        first.proposed_content,
        format!("remote\r\n{}", block(&id, "body").replace('\n', "\r\n"))
    );
    assert!(!preview(Some(&first.proposed_content)).changed);
    assert_eq!(preview(None).proposed_content, block(&id, "body"));

    let digest = library::content_sha256(first.proposed_content.as_bytes());
    library::record_remote_sync_link(
        &fx.lib,
        &fx.lib,
        &id,
        "env",
        AgentKind::Codex,
        path,
        &digest,
    )
    .unwrap();
    let targets = library::remote_rule_targets(&fx.lib, library::LOCAL_SOURCE_ID, &id).unwrap();
    assert_eq!(targets[0].target_path, path);
    assert_eq!(
        library::remove_rule_block(&first.proposed_content, &id, path).unwrap(),
        Some("remote\r\n".into())
    );

    // A file an older version wrote whole over SSH is not duplicated.
    let state = serde_json::json!([{
        "itemId": id, "targetPath": path, "agent": "codex", "scope": "global",
        "projectId": null, "sshEnvId": "env", "strategy": "copy",
        "lastSyncedSha256": library::content_sha256(b"older"),
        "syncedAt": "2026-01-01T00:00:00Z",
    }]);
    fs::write(fx.lib.join("sync-state.json"), state.to_string()).unwrap();
    assert_eq!(preview(Some("older")).proposed_content, block(&id, "body"));
}

#[test]
fn markers_shown_in_a_code_fence_are_the_users_text() {
    let example = block("rules--one", "example");
    for original in [
        format!("# Doc\n```text\n{example}```\n"),
        format!("\u{feff}~~~~\r\n{}~~~~\r\n", example.replace('\n', "\r\n")),
    ] {
        let fx = Fixture::new();
        fs::write(&fx.dest, &original).unwrap();
        let id = fx.rule("one", "body").id;
        assert_eq!(id, "rules--one");
        fx.sync(&id);
        assert!(fx.read().starts_with(&original), "{:?}", fx.read());
        assert_eq!(fx.status(&id), SyncTargetStatus::InSync);
        fx.unlink(&id).unwrap();
        assert_eq!(fx.read(), original);
    }
}

#[test]
fn an_unclosed_fence_of_the_user_does_not_hide_blocks() {
    let fx = Fixture::new();
    let original = "```\nnever closed\n";
    fs::write(&fx.dest, original).unwrap();
    // The fence inside the rule body must not pair with the user's one.
    let one = fx.rule("one", "```\ncode\n```\n").id;
    let two = fx.rule("two", "```\nmore\n```\n").id;
    fx.sync(&one);
    fx.sync(&two);
    assert!(!fx.preview(&one).unwrap().changed);
    assert!(!fx.preview(&two).unwrap().changed);
    fx.unlink(&one).unwrap();
    fx.unlink(&two).unwrap();
    assert_eq!(fx.read(), original);
}

#[test]
fn an_item_id_with_spaces_names_a_block() {
    let path = "/home/remote/.codex/AGENTS.md";
    let id = "rules--My Rules";
    let synced = "mine\n<!-- agents-manager:rule rules--My Rules start -->\nx\n\
                  <!-- agents-manager:rule rules--My Rules end -->\n";
    assert_eq!(
        library::remove_rule_block(synced, id, path).unwrap(),
        Some("mine\n".to_owned())
    );
}

#[test]
fn an_unreadable_target_is_named_and_keeps_the_item() {
    let fx = Fixture::new();
    let id = fx.rule("one", "body").id;
    fx.sync(&id);
    fs::write(&fx.dest, [0xff, 0xfe, 0x00]).unwrap();
    let Err(CoreError::IoError { message }) = library::delete_item(&fx.lib, &id) else {
        panic!("expected an I/O error");
    };
    assert!(message.contains("AGENTS.md"), "{message}");
    assert_eq!(fs::read(&fx.dest).unwrap(), [0xff, 0xfe, 0x00]);
    assert_eq!(library::list_items(&fx.lib).unwrap().len(), 1);
}
