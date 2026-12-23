#![allow(clippy::unwrap_used)]
use agents_manager_core::{
    config::{read_config, save_config},
    domain::{AgentKind, ConfigCategory, ConfigFileEntry, ConfigFormat, SaveConfigRequest},
    error::CoreError,
};
use std::fs;
use tempfile::tempdir;

fn entry(path: &std::path::Path, format: ConfigFormat) -> ConfigFileEntry {
    ConfigFileEntry {
        agent: AgentKind::Codex,
        category: ConfigCategory::Settings,
        label: "config".into(),
        path: path.display().to_string(),
        format,
        exists: true,
    }
}

#[test]
fn detects_sensitive_value_spans_as_utf8_byte_offsets() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.json");
    let content = r#"{"name":"é", "api_key":"literal-secret", "env":{"TOKEN":"another-secret"}, "password":"${PASSWORD}"}"#;
    fs::write(&path, content).unwrap();
    let doc = read_config(entry(&path, ConfigFormat::Json)).unwrap();
    let spans: Vec<&str> = doc
        .secret_spans
        .iter()
        .map(|span| &content[span.start_byte as usize..span.end_byte as usize])
        .collect();
    assert_eq!(spans, vec!["literal-secret", "another-secret"]);
}

#[test]
fn saves_atomically_with_backup_and_rejects_conflicts_and_invalid_syntax() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.json");
    let backups = dir.path().join("backups");
    fs::write(&path, "{\"a\":1}").unwrap();
    let doc = read_config(entry(&path, ConfigFormat::Json)).unwrap();
    let mut request = SaveConfigRequest {
        path: path.display().to_string(),
        content: "{".into(),
        expected_sha256: doc.sha256,
        force_overwrite: None,
    };
    assert!(matches!(
        save_config(&request, &backups),
        Err(CoreError::SyntaxError { .. })
    ));
    assert!(!backups.exists());
    request.content = "{\"a\":2}".into();
    fs::write(&path, "{\"a\":3}").unwrap();
    assert!(matches!(
        save_config(&request, &backups),
        Err(CoreError::ExternalConflict)
    ));
    assert!(!backups.exists());
    request.force_overwrite = Some(true);
    let result = save_config(&request, &backups).unwrap();
    assert_eq!(fs::read_to_string(result.backup_path).unwrap(), "{\"a\":3}");
    assert_eq!(fs::read_to_string(&path).unwrap(), request.content);
}

#[test]
fn retains_twenty_backups_per_target() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let backups = dir.path().join("backups");
    fs::write(&path, "n = 0\n").unwrap();
    for n in 1..=23 {
        let doc = read_config(entry(&path, ConfigFormat::Toml)).unwrap();
        save_config(
            &SaveConfigRequest {
                path: path.display().to_string(),
                content: format!("n = {n}\n"),
                expected_sha256: doc.sha256,
                force_overwrite: None,
            },
            &backups,
        )
        .unwrap();
    }
    // Twenty snapshots plus the manifest.
    assert_eq!(fs::read_dir(backups).unwrap().count(), 21);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
}

#[test]
fn masks_all_literal_values_in_env_and_headers_for_json_and_toml() {
    let dir = tempdir().unwrap();
    for (name, content, format) in [
        (
            "config.json",
            r#"{"env":{"DATABASE_URL":"postgres://user:pass@host"},"headers":{"X-Custom":"value"}}"#,
            ConfigFormat::Json,
        ),
        (
            "config.toml",
            "[mcp_servers.foo.env]\nDATABASE_URL = \"postgres://user:pass@host\"\n[headers]\nX_Custom = \"value\"\n",
            ConfigFormat::Toml,
        ),
    ] {
        let path = dir.path().join(name);
        fs::write(&path, content).unwrap();
        let doc = read_config(entry(&path, format)).unwrap();
        let spans: Vec<&str> = doc
            .secret_spans
            .iter()
            .map(|span| &content[span.start_byte as usize..span.end_byte as usize])
            .collect();
        assert_eq!(spans, vec!["postgres://user:pass@host", "value"]);
    }
}

#[test]
fn failed_backup_or_temp_write_leaves_target_untouched() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.toml");
    fs::write(&path, "n = 1").unwrap();
    let doc = read_config(entry(&path, ConfigFormat::Toml)).unwrap();
    let backup_file = dir.path().join("not-a-directory");
    fs::write(&backup_file, "occupied").unwrap();
    let result = save_config(
        &SaveConfigRequest {
            path: path.display().to_string(),
            content: "n = 2".into(),
            expected_sha256: doc.sha256,
            force_overwrite: None,
        },
        &backup_file,
    );
    assert!(matches!(result, Err(CoreError::IoError { .. })));
    assert_eq!(fs::read_to_string(path).unwrap(), "n = 1");
}

#[test]
fn save_through_symlink_updates_real_target_and_keeps_link() {
    let dir = tempdir().unwrap();
    let real = dir.path().join("real.json");
    let link = dir.path().join("link.json");
    fs::write(&real, "{\"a\":1}").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let doc = read_config(entry(&link, ConfigFormat::Json)).unwrap();
    let result = save_config(
        &SaveConfigRequest {
            path: link.display().to_string(),
            content: "{\"a\":2}".into(),
            expected_sha256: doc.sha256,
            force_overwrite: None,
        },
        &dir.path().join("backups"),
    )
    .unwrap();
    assert!(
        result
            .backup_path
            .ends_with(|c: char| c.is_ascii_alphanumeric())
    );
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read_to_string(&real).unwrap(), "{\"a\":2}");
}

#[test]
fn missing_file_is_creatable_only_when_hash_indicates_absence() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("new.json");
    let backups = dir.path().join("backups");
    let wrong = SaveConfigRequest {
        path: path.display().to_string(),
        content: "{\"a\":1}".into(),
        expected_sha256: "deadbeef".into(),
        force_overwrite: None,
    };
    assert!(matches!(
        save_config(&wrong, &backups),
        Err(CoreError::ExternalConflict)
    ));
    assert!(!path.exists());
    let absent = SaveConfigRequest {
        expected_sha256: String::new(),
        ..wrong
    };
    let result = save_config(&absent, &backups).unwrap();
    assert_eq!(result.backup_path, "");
    assert_eq!(fs::read_to_string(&path).unwrap(), "{\"a\":1}");
    // Empty-content hash also indicates absence for a second missing file.
    let path2 = dir.path().join("new2.json");
    let empty_hash = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    save_config(
        &SaveConfigRequest {
            path: path2.display().to_string(),
            content: "{\"b\":2}".into(),
            expected_sha256: empty_hash.into(),
            force_overwrite: None,
        },
        &backups,
    )
    .unwrap();
    assert_eq!(fs::read_to_string(&path2).unwrap(), "{\"b\":2}");
}

#[cfg(unix)]
#[test]
fn save_rejects_dangling_file_symlink_and_keeps_link_intact() {
    let dir = tempdir().unwrap();
    let target = dir.path().join("outside/missing.json");
    let link = dir.path().join("link.json");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let result = save_config(
        &SaveConfigRequest {
            path: link.display().to_string(),
            content: "{\"a\":1}".into(),
            expected_sha256: String::new(),
            force_overwrite: None,
        },
        &dir.path().join("backups"),
    );
    assert!(
        matches!(result, Err(CoreError::InvalidPath { .. })),
        "{result:?}"
    );
    if let Err(e) = &result {
        assert!(e.to_string().contains("dangling symlink"), "{e}");
    }
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink(),
        "dangling link must be left intact"
    );
    assert_eq!(fs::read_link(&link).unwrap(), target);
    assert!(!target.exists(), "save must not create the dangling target");
}

#[cfg(unix)]
#[test]
fn save_rejects_dangling_parent_symlink_without_creating_outside_dirs() {
    let dir = tempdir().unwrap();
    let outside = dir.path().join("outside-target");
    let parent_link = dir.path().join(".claude");
    std::os::unix::fs::symlink(&outside, &parent_link).unwrap();
    let path = parent_link.join("settings.json");
    let result = save_config(
        &SaveConfigRequest {
            path: path.display().to_string(),
            content: "{}".into(),
            expected_sha256: String::new(),
            force_overwrite: None,
        },
        &dir.path().join("backups"),
    );
    assert!(
        matches!(result, Err(CoreError::InvalidPath { .. })),
        "{result:?}"
    );
    if let Err(e) = &result {
        assert!(e.to_string().contains("dangling symlink"), "{e}");
    }
    assert!(
        !outside.exists(),
        "save must not create directories through a dangling parent link"
    );
    assert!(
        fs::symlink_metadata(&parent_link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
}

#[test]
fn detects_bare_toml_secrets_and_session_cookie_keys() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let content = "session_id = abcdef123456\ncookie = \"chocolate\"\nnormal = \"visible\"\n";
    fs::write(&path, content).unwrap();
    let doc = read_config(entry(&path, ConfigFormat::Toml)).unwrap();
    let spans: Vec<&str> = doc
        .secret_spans
        .iter()
        .map(|s| &content[s.start_byte as usize..s.end_byte as usize])
        .collect();
    assert_eq!(spans, vec!["abcdef123456", "chocolate"]);
}

#[test]
fn masks_escaped_quotes_in_secret_values() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("config.json");
    let content = r#"{"password":"abc\"secret"}"#;
    fs::write(&path, content).unwrap();
    let doc = read_config(entry(&path, ConfigFormat::Json)).unwrap();
    let span = &doc.secret_spans[0];
    assert_eq!(
        &content[span.start_byte as usize..span.end_byte as usize],
        r#"abc\"secret"#
    );
}

fn request(path: &std::path::Path, content: &str, expected: &str) -> SaveConfigRequest {
    SaveConfigRequest {
        path: path.to_string_lossy().into_owned(),
        content: content.into(),
        expected_sha256: expected.into(),
        force_overwrite: None,
    }
}

#[test]
fn previous_versions_can_be_listed_read_and_restored() {
    use agents_manager_core::backups;
    let dir = tempfile::tempdir().unwrap();
    let backups_dir = dir.path().join("backups");
    let dirs = [backups_dir.clone()];
    let path = dir.path().join("settings.json");
    let text = path.to_string_lossy().into_owned();
    std::fs::write(&path, "{\"env\":{\"API_KEY\":\"sk-old-secret\"}}").unwrap();
    let hash = agents_manager_core::config::disk_sha256(&path).unwrap();
    let saved = save_config(&request(&path, "{\"a\":2}", &hash), &backups_dir).unwrap();

    let listed = backups::list(&dirs, &text);
    assert_eq!(listed.len(), 1);
    let preview = backups::read(&dirs, &text, &listed[0].id).unwrap();
    assert!(preview.content.contains("sk-old-secret"));
    assert!(!preview.secret_spans.is_empty());

    // Ids outside the manifest, and backups of another file, are refused.
    let other = dir.path().join("other.json");
    for (target, id) in [
        (text.as_str(), "../settings.json"),
        (text.as_str(), "manifest.json"),
        (other.to_str().unwrap(), listed[0].id.as_str()),
    ] {
        assert!(backups::read(&dirs, target, id).is_err(), "{target} {id}");
    }
    assert!(matches!(
        backups::restore(&dirs, &backups_dir, &text, &listed[0].id, "stale"),
        Err(CoreError::ExternalConflict)
    ));

    backups::restore(&dirs, &backups_dir, &text, &listed[0].id, &saved.sha256).unwrap();
    assert!(
        std::fs::read_to_string(&path)
            .unwrap()
            .contains("sk-old-secret")
    );
    assert_eq!(
        backups::list(&dirs, &text).len(),
        2,
        "replaced version is kept"
    );
}

#[test]
fn comments_are_accepted_only_where_the_file_already_has_them() {
    let dir = tempfile::tempdir().unwrap();
    let backups_dir = dir.path().join("backups");
    let path = dir.path().join("settings.json");
    for (disk, accepted) in [("{}", false), ("{ /* mine */ }", true)] {
        std::fs::write(&path, disk).unwrap();
        let hash = agents_manager_core::config::disk_sha256(&path).unwrap();
        let result = save_config(&request(&path, "// note\n{}", &hash), &backups_dir);
        assert_eq!(result.is_ok(), accepted, "{disk}");
    }
}

#[cfg(unix)]
#[test]
fn restore_refuses_links_and_paths_named_by_a_tampered_manifest() {
    use agents_manager_core::backups;
    let dir = tempfile::tempdir().unwrap();
    let backups_dir = dir.path().join("backups");
    std::fs::create_dir(&backups_dir).unwrap();
    let dirs = [backups_dir.clone()];
    let path = dir.path().join("settings.json");
    std::fs::write(&path, "{}").unwrap();
    let text = path.to_string_lossy().into_owned();
    let outside = dir.path().join("secret.json");
    std::fs::write(&outside, "{\"k\":1}").unwrap();
    std::os::unix::fs::symlink(&outside, backups_dir.join("link")).unwrap();
    let absolute = outside.to_string_lossy().into_owned();
    let ids = ["link", "../secret.json", absolute.as_str()];
    let manifest: Vec<_> = ids
        .iter()
        .map(|id| serde_json::json!({"file": id, "originalPath": text, "createdAt": "2026"}))
        .collect();
    std::fs::write(
        backups_dir.join("manifest.json"),
        serde_json::to_vec(&manifest).unwrap(),
    )
    .unwrap();
    assert!(backups::list(&dirs, &text).is_empty());
    for id in ids {
        assert!(backups::read(&dirs, &text, id).is_err(), "{id}");
    }
}
