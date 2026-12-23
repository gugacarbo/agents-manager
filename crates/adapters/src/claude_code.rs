use std::path::Path;

use agents_manager_core::domain::{AgentKind, AgentSummary};

use crate::{
    AgentAdapter, AgentRoots, detect_from_usable_global_entries, non_utf8_usable_child_reason,
    unavailable_reason,
};

/// Adapter for Anthropic Claude Code configuration under `~/.claude`.
#[derive(Debug, Default, Clone, Copy)]
pub struct ClaudeCodeAdapter;

impl AgentAdapter for ClaudeCodeAdapter {
    fn kind(&self) -> AgentKind {
        AgentKind::ClaudeCode
    }

    fn name(&self) -> &'static str {
        "Claude Code"
    }

    fn config_prefix(&self) -> Option<&'static str> {
        Some(".claude")
    }

    fn detect(&self, roots: AgentRoots<'_>) -> AgentSummary {
        let home = roots.home;
        let effective_dir = roots
            .config_dir
            .map(Path::to_path_buf)
            .unwrap_or_else(|| home.join(".claude"));
        let entries = self.list_global_configs(roots);
        // Aligned with discovery: detected only when >=1 managed file is
        // usable (a lone ~/.claude.json counts; an empty ~/.claude does not).
        let unavailable = unavailable_reason(
            &[
                effective_dir.clone(),
                effective_dir.join("skills"),
                effective_dir.join("rules"),
            ],
            &[
                effective_dir.join("settings.json"),
                home.join(".claude.json"),
                effective_dir.join(".claude.json"),
                effective_dir.join("CLAUDE.md"),
            ],
        )
        .or_else(|| non_utf8_usable_child_reason(&effective_dir, "skills", true))
        .or_else(|| non_utf8_usable_child_reason(&effective_dir, "rules", false));
        detect_from_usable_global_entries(
            self.kind(),
            self.name(),
            &entries,
            |_| true,
            |entry| {
                if Path::new(&entry.path).starts_with(&effective_dir) {
                    effective_dir.to_string_lossy().into_owned()
                } else {
                    entry.path.clone()
                }
            },
            unavailable,
        )
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use agents_manager_core::domain::AgentDetection;
    use agents_manager_core::domain::{ConfigCategory as C, ConfigScope as S};
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn detects_claude_directory_when_present() {
        let temp = tempdir().unwrap();
        let expected = temp.path().join(".claude");
        fs::create_dir_all(&expected).unwrap();
        fs::write(expected.join("settings.json"), "{}").unwrap();

        let summary = ClaudeCodeAdapter.detect(temp.path().into());
        assert_eq!(summary.kind, AgentKind::ClaudeCode);
        assert_eq!(summary.name, "Claude Code");
        assert_eq!(
            summary.detection,
            AgentDetection::Detected {
                path: expected.to_string_lossy().into_owned()
            }
        );
    }

    #[test]
    fn reports_missing_when_claude_directory_is_empty() {
        let temp = tempdir().unwrap();
        fs::create_dir(temp.path().join(".claude")).unwrap();

        let summary = ClaudeCodeAdapter.detect(temp.path().into());
        assert_eq!(summary.detection, AgentDetection::Missing);
    }

    #[test]
    fn reports_missing_when_absent_and_unavailable_when_candidate_is_file() {
        let temp = tempdir().unwrap();
        let summary = ClaudeCodeAdapter.detect(temp.path().into());
        assert_eq!(summary.detection, AgentDetection::Missing);

        fs::write(temp.path().join(".claude"), "not a directory").unwrap();
        let summary = ClaudeCodeAdapter.detect(temp.path().into());
        assert!(matches!(
            summary.detection,
            AgentDetection::Unavailable { ref reason } if reason.contains(".claude")
        ));
    }

    #[test]
    fn reports_unavailable_when_settings_json_is_a_directory() {
        let temp = tempdir().unwrap();
        fs::create_dir_all(temp.path().join(".claude/settings.json")).unwrap();

        let summary = ClaudeCodeAdapter.detect(temp.path().into());
        assert!(matches!(
            summary.detection,
            AgentDetection::Unavailable { ref reason } if reason.contains("settings.json")
        ));
        // The discovered entry itself stays exists=false (round-1 rule).
        assert!(
            ClaudeCodeAdapter
                .list_global_configs(temp.path().into())
                .iter()
                .filter(|entry| entry.path.ends_with("settings.json"))
                .all(|entry| !entry.exists)
        );
    }

    #[test]
    fn reports_unavailable_when_skills_is_a_file() {
        let temp = tempdir().unwrap();
        fs::create_dir(temp.path().join(".claude")).unwrap();
        fs::write(temp.path().join(".claude/skills"), "not a directory").unwrap();

        let summary = ClaudeCodeAdapter.detect(temp.path().into());
        assert!(matches!(
            summary.detection,
            AgentDetection::Unavailable { ref reason } if reason.contains("skills")
        ));
    }

    #[cfg(unix)]
    #[test]
    fn reports_unavailable_when_skills_is_unreadable() {
        use std::os::unix::fs::PermissionsExt;
        let temp = tempdir().unwrap();
        let skills = temp.path().join(".claude/skills");
        fs::create_dir_all(&skills).unwrap();
        fs::set_permissions(&skills, fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read_dir(&skills).is_ok() {
            // Running as root bypasses permissions; nothing to prove.
            let _ = fs::set_permissions(&skills, fs::Permissions::from_mode(0o755));
            return;
        }

        let summary = ClaudeCodeAdapter.detect(temp.path().into());
        let _ = fs::set_permissions(&skills, fs::Permissions::from_mode(0o755));
        assert!(matches!(
            summary.detection,
            AgentDetection::Unavailable { ref reason } if reason.contains("skills")
        ));
    }

    #[cfg(unix)]
    #[test]
    fn reports_unavailable_when_settings_json_is_unreadable_as_only_evidence() {
        use std::os::unix::fs::PermissionsExt;
        let temp = tempdir().unwrap();
        let settings = temp.path().join(".claude/settings.json");
        fs::create_dir_all(settings.parent().unwrap()).unwrap();
        fs::write(&settings, "{}").unwrap();
        fs::set_permissions(&settings, fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::File::open(&settings).is_ok() {
            // Running as root bypasses permissions; nothing to prove.
            let _ = fs::set_permissions(&settings, fs::Permissions::from_mode(0o644));
            return;
        }

        let summary = ClaudeCodeAdapter.detect(temp.path().into());
        let _ = fs::set_permissions(&settings, fs::Permissions::from_mode(0o644));
        assert!(matches!(
            summary.detection,
            AgentDetection::Unavailable { ref reason } if reason.contains("settings.json")
        ));
    }

    #[cfg(unix)]
    #[test]
    fn readable_sibling_evidence_wins_over_unreadable_settings() {
        use std::os::unix::fs::PermissionsExt;
        let temp = tempdir().unwrap();
        let settings = temp.path().join(".claude/settings.json");
        fs::create_dir_all(settings.parent().unwrap()).unwrap();
        fs::write(&settings, "{}").unwrap();
        fs::set_permissions(&settings, fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::File::open(&settings).is_ok() {
            let _ = fs::set_permissions(&settings, fs::Permissions::from_mode(0o644));
            return;
        }
        fs::write(temp.path().join(".claude.json"), "{}").unwrap();

        let summary = ClaudeCodeAdapter.detect(temp.path().into());
        // Partial breakage stays visible in Configs (exists=false) while
        // detection follows the readable evidence (no warnings[] channel).
        let entries = ClaudeCodeAdapter.list_global_configs(temp.path().into());
        let _ = fs::set_permissions(&settings, fs::Permissions::from_mode(0o644));
        assert!(matches!(summary.detection, AgentDetection::Detected { .. }));
        assert!(
            entries
                .iter()
                .filter(|entry| entry.path.ends_with(".claude/settings.json"))
                .all(|entry| !entry.exists)
        );
        assert!(
            entries
                .iter()
                .any(|entry| entry.path.ends_with(".claude.json") && entry.exists)
        );
    }

    // APFS (macOS) rejects invalid-UTF-8 names at creation time, so the
    // non-UTF-8 scenarios below are Linux-only.
    #[cfg(all(unix, not(target_os = "macos")))]
    fn non_utf8_path(bytes: &[u8]) -> std::path::PathBuf {
        use std::os::unix::ffi::OsStringExt;
        std::path::PathBuf::from(std::ffi::OsString::from_vec(bytes.to_vec()))
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn non_utf8_skill_only_evidence_is_unavailable_and_not_exists() {
        use std::os::unix::ffi::OsStringExt;
        let temp = tempdir().unwrap();
        let mut skill_dir = temp.path().join(".claude/skills");
        skill_dir.push(std::path::Path::new(&std::ffi::OsString::from_vec(vec![
            0xff,
        ])));
        fs::create_dir_all(&skill_dir).unwrap();
        fs::write(skill_dir.join("SKILL.md"), "skill").unwrap();

        let entries = ClaudeCodeAdapter.list_global_configs(temp.path().into());
        let skill_entries: Vec<_> = entries
            .iter()
            .filter(|entry| entry.category == C::Skills)
            .collect();
        assert_eq!(skill_entries.len(), 1);
        assert!(!skill_entries[0].exists);
        assert!(matches!(
            ClaudeCodeAdapter.detect(temp.path().into()).detection,
            AgentDetection::Unavailable { ref reason } if reason.contains("UTF-8")
        ));
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn non_utf8_home_is_unavailable_not_detected() {
        use std::os::unix::ffi::OsStrExt;
        let temp = tempdir().unwrap();
        let mut home_bytes = temp.path().as_os_str().as_bytes().to_vec();
        home_bytes.push(b'/');
        home_bytes.extend_from_slice(b"ho\xffme");
        let home = non_utf8_path(&home_bytes);
        fs::create_dir_all(home.join(".claude")).unwrap();
        fs::write(home.join(".claude/settings.json"), "{}").unwrap();

        let entries = ClaudeCodeAdapter.list_global_configs(home.as_path().into());
        assert!(
            entries
                .iter()
                .filter(|entry| entry.path.ends_with("settings.json"))
                .all(|entry| !entry.exists)
        );
        assert!(matches!(
            ClaudeCodeAdapter.detect(home.as_path().into()).detection,
            AgentDetection::Unavailable { ref reason } if reason.contains("UTF-8")
        ));
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_claude_config_dir_is_not_detected_or_authorized() {
        use crate::{ConfigDirs, allowed_config_with_config_dirs};
        let temp = tempdir().unwrap();
        let home = temp.path().join("home");
        let real = temp.path().join("real-claude");
        let link = temp.path().join("link-claude");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&real).unwrap();
        fs::write(real.join("settings.json"), "{}").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();

        let entries = ClaudeCodeAdapter.list_global_configs(AgentRoots {
            home: &home,
            config_dir: Some(&link),
        });
        assert!(
            entries
                .iter()
                .filter(|entry| entry.path.ends_with("settings.json"))
                .all(|entry| !entry.exists)
        );
        let summary = ClaudeCodeAdapter.detect(AgentRoots {
            home: &home,
            config_dir: Some(&link),
        });
        assert!(matches!(
            summary.detection,
            AgentDetection::Unavailable { ref reason } if reason.contains("link-claude")
        ));
        assert!(
            allowed_config_with_config_dirs(
                &home,
                &link.join("settings.json"),
                &ConfigDirs::default().with(AgentKind::ClaudeCode, Some(&link))
            )
            .is_none()
        );
    }

    #[test]
    fn sync_target_under_custom_claude_config_dir() {
        use crate::{ConfigDirs, resolve_sync_target_with_config_dirs};
        let temp = tempdir().unwrap();
        let home = temp.path().join("home");
        let custom = temp.path().join("custom-claude");
        fs::create_dir_all(&home).unwrap();

        for (category, expected) in [
            (C::Settings, custom.join("settings.json")),
            (C::Rules, custom.join("CLAUDE.md")),
            (C::Skills, custom.join("skills/example/SKILL.md")),
            // An explicit CLAUDE_CONFIG_DIR moves global Mcps there too.
            (C::Mcps, custom.join(".claude.json")),
        ] {
            let entry = resolve_sync_target_with_config_dirs(
                AgentKind::ClaudeCode,
                S::Global,
                &home,
                category,
                "example",
                &ConfigDirs::default().with(AgentKind::ClaudeCode, Some(&custom)),
            )
            .unwrap();
            assert_eq!(entry.path, expected.to_string_lossy());
        }
    }

    #[test]
    fn discovers_global_and_project_rules_markdown() {
        let temp = tempdir().unwrap();
        fs::create_dir_all(temp.path().join(".claude/rules")).unwrap();
        fs::write(temp.path().join(".claude/rules/extra.md"), "rule").unwrap();

        let entries = ClaudeCodeAdapter.list_global_configs(temp.path().into());
        assert!(entries.iter().any(|entry| {
            entry.category == C::Rules
                && entry.path.ends_with(".claude/rules/extra.md")
                && entry.exists
        }));

        let project_entries = ClaudeCodeAdapter.list_project_configs(temp.path());
        assert!(project_entries.iter().any(|entry| {
            entry.category == C::Rules && entry.path.ends_with(".claude/rules/extra.md")
        }));
    }
}
