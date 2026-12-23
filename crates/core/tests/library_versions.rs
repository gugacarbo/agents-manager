#![allow(clippy::unwrap_used, clippy::expect_used)]

use agents_manager_core::{
    domain::{ConfigCategory, SaveLibraryItemRequest},
    error::CoreError,
    library,
};
use std::{fs, path::Path};

fn save(dir: &Path, id: Option<&str>, content: &str) -> String {
    library::save_item(
        dir,
        &SaveLibraryItemRequest {
            item_id: id.map(str::to_owned),
            category: ConfigCategory::Rules,
            agent: None,
            name: "style".into(),
            content: content.into(),
            confirm_literal_secrets: None,
            expected_sha256: None,
        },
    )
    .unwrap()
    .id
}

fn sha(content: &str) -> String {
    library::content_sha256(content.as_bytes())
}

#[test]
fn delete_refuses_content_changed_since_it_was_read() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let id = save(dir, None, "one");
    let stale = sha("zero");

    let result = library::delete_item_with_state(dir, dir, &id, Some(&stale));
    assert!(matches!(result, Err(CoreError::ExternalConflict)));
    assert_eq!(library::read_item(dir, &id).unwrap().content, "one");

    library::delete_item_with_state(dir, dir, &id, Some(&sha("one"))).unwrap();
    assert!(library::list_items(dir).unwrap().is_empty());
}

#[test]
fn a_previous_version_is_restored_through_the_save_path() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let id = save(dir, None, "one");
    save(dir, Some(&id), "two");
    let versions = library::list_item_versions(dir, dir, &id).unwrap();
    assert_eq!(versions.len(), 1);
    let version = versions[0].id.clone();
    let preview = library::read_item_version(dir, dir, &id, &version).unwrap();
    assert_eq!(preview.content, "one");

    let stale = library::restore_item_version(dir, dir, &id, &version, &sha("other"));
    assert!(matches!(stale, Err(CoreError::ExternalConflict)));

    library::restore_item_version(dir, dir, &id, &version, &sha("two")).unwrap();
    assert_eq!(library::read_item(dir, &id).unwrap().content, "one");
    // The replaced content is now a version too.
    assert_eq!(library::list_item_versions(dir, dir, &id).unwrap().len(), 2);
}

#[test]
fn only_the_newest_versions_are_kept_and_listed() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let id = save(dir, None, "0");
    for n in 1..=25 {
        save(dir, Some(&id), &n.to_string());
    }
    assert_eq!(
        library::list_item_versions(dir, dir, &id).unwrap().len(),
        20
    );
}

/// The manifest fields written by v0.18.0.
#[test]
fn a_manifest_written_by_an_older_release_is_still_listed() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let id = save(dir, None, "now");
    let source = library::list_items(dir).unwrap().remove(0).source_path;
    let backups = dir.join("backups");
    fs::create_dir_all(&backups).unwrap();
    fs::write(backups.join("old-file"), "before").unwrap();
    let manifest = serde_json::json!([{
        "file": "old-file",
        "originalPath": source,
        "createdAt": "2026-01-02T03:04:05+00:00",
    }]);
    fs::write(backups.join("manifest.json"), manifest.to_string()).unwrap();

    let versions = library::list_item_versions(dir, dir, &id).unwrap();
    assert_eq!(versions[0].id, "old-file");
    assert_eq!(versions[0].created_at, "2026-01-02T03:04:05+00:00");
}

/// A destination backed up before it became a link to the source held its own
/// content: it is not a version of the item, nor of another linked destination.
#[cfg(unix)]
#[test]
fn what_a_destination_held_before_being_linked_stays_its_own() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let id = save(dir, None, "shared");
    let source = library::list_items(dir).unwrap().remove(0).source_path;
    let (first, second) = (dir.join("first.md"), dir.join("second.md"));
    for link in [&first, &second] {
        std::os::unix::fs::symlink(&source, link).unwrap();
    }
    let backups = dir.join("backups");
    fs::create_dir_all(&backups).unwrap();
    fs::write(backups.join("own"), "first's own text").unwrap();
    let manifest = serde_json::json!([{
        "file": "own",
        "originalPath": first,
        "createdAt": "2026-01-02T03:04:05+00:00",
    }]);
    fs::write(backups.join("manifest.json"), manifest.to_string()).unwrap();

    assert!(
        library::list_item_versions(dir, dir, &id)
            .unwrap()
            .is_empty()
    );
    let dirs = [backups];
    let listed = |path: &Path| agents_manager_core::backups::list(&dirs, path.to_str().unwrap());
    assert!(listed(&second).is_empty());
    assert_eq!(listed(&first).len(), 1);
}
