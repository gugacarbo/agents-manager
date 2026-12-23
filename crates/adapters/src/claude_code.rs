use std::path::Path;

use agents_manager_core::domain::{
    AgentKind, AgentSummary, ConfigCategory, ConfigCategory as C, ConfigFileEntry,
    ConfigFormat as F, ConfigScope, ConfigScope as S,
};

use crate::{
    AgentAdapter, add, add_children, build_config_entry, build_skill_sync_entry,
    detect_from_usable_global_entries, entry_from_path, is_symlinked_root,
    non_utf8_usable_child_reason, reject_symlinked_root_entries, unavailable_reason,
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

    fn detect(&self, home: &Path) -> AgentSummary {
        self.detect_with_claude_config_dir(home, None)
    }

    fn detect_with_claude_config_dir(
        &self,
        home: &Path,
        claude_config_dir: Option<&Path>,
    ) -> AgentSummary {
        let effective_dir = claude_config_dir
            .map(std::path::Path::to_path_buf)
            .unwrap_or_else(|| home.join(".claude"));
        let entries = self.list_global_configs_with_claude_config_dir(home, claude_config_dir);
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

    fn list_global_configs_with_claude_config_dir(
        &self,
        home: &Path,
        claude_config_dir: Option<&Path>,
    ) -> Vec<ConfigFileEntry> {
        let Some(dir) = claude_config_dir else {
            return self.list_global_configs(home);
        };
        let kind = self.kind();
        let mut entries = Vec::new();
        entries.push(entry_from_path(
            dir,
            kind,
            C::Settings,
            F::Json,
            &dir.join("settings.json"),
        ));
        add(&mut entries, home, kind, C::Mcps, F::Json, ".claude.json");
        entries.push(entry_from_path(
            dir,
            kind,
            C::Mcps,
            F::Json,
            &dir.join(".claude.json"),
        ));
        entries.push(entry_from_path(
            dir,
            kind,
            C::Rules,
            F::Markdown,
            &dir.join("CLAUDE.md"),
        ));
        add_children(&mut entries, dir, kind, C::Rules, "rules", false);
        add_children(&mut entries, dir, kind, C::Skills, "skills", true);
        // A symlinked CLAUDE_CONFIG_DIR root is not followed (parity with
        // CODEX_HOME): entries under it stay listed with `exists=false`;
        // the home-level `.claude.json` entry keeps its own verdict.
        reject_symlinked_root_entries(dir, &mut entries);
        entries
    }

    fn list_global_configs(&self, home: &Path) -> Vec<ConfigFileEntry> {
        let kind = self.kind();
        let mut entries = Vec::new();
        add(
            &mut entries,
            home,
            kind,
            C::Settings,
            F::Json,
            ".claude/settings.json",
        );
        add(&mut entries, home, kind, C::Mcps, F::Json, ".claude.json");
        add(
            &mut entries,
            home,
            kind,
            C::Mcps,
            F::Json,
            ".claude/.claude.json",
        );
        add(
            &mut entries,
            home,
            kind,
            C::Rules,
            F::Markdown,
            ".claude/CLAUDE.md",
        );
        add_children(&mut entries, home, kind, C::Rules, ".claude/rules", false);
        add_children(&mut entries, home, kind, C::Skills, ".claude/skills", true);
        entries
    }
    fn list_project_configs(&self, root: &Path) -> Vec<ConfigFileEntry> {
        let mut entries = Vec::new();
        let kind = self.kind();
        add(&mut entries, root, kind, C::Mcps, F::Json, ".mcp.json");
        add(
            &mut entries,
            root,
            kind,
            C::Settings,
            F::Json,
            ".claude/settings.json",
        );
        add(
            &mut entries,
            root,
            kind,
            C::Settings,
            F::Json,
            ".claude/settings.local.json",
        );
        add(&mut entries, root, kind, C::Rules, F::Markdown, "CLAUDE.md");
        add(
            &mut entries,
            root,
            kind,
            C::Rules,
            F::Markdown,
            "CLAUDE.local.md",
        );
        add_children(&mut entries, root, kind, C::Rules, ".claude/rules", false);
        add_children(&mut entries, root, kind, C::Skills, ".claude/skills", true);
        entries
    }

    fn resolve_sync_target(
        &self,
        scope: ConfigScope,
        root: &Path,
        category: ConfigCategory,
        slug: &str,
    ) -> Option<ConfigFileEntry> {
        let (relative, format) = match (scope, category) {
            (S::Global, C::Mcps) => (".claude.json", F::Json),
            (S::Project, C::Mcps) => (".mcp.json", F::Json),
            (_, C::Settings) => (".claude/settings.json", F::Json),
            (S::Global, C::Rules) => (".claude/CLAUDE.md", F::Markdown),
            (S::Project, C::Rules) => ("CLAUDE.md", F::Markdown),
            (_, C::Skills) => {
                return build_skill_sync_entry(root, self.kind(), ".claude/skills", slug);
            }
        };
        Some(build_config_entry(
            root,
            self.kind(),
            category,
            format,
            relative,
        ))
    }

    fn resolve_sync_target_with_claude_config_dir(
        &self,
        scope: ConfigScope,
        root: &Path,
        category: ConfigCategory,
        slug: &str,
        claude_config_dir: Option<&Path>,
    ) -> Option<ConfigFileEntry> {
        // Global Settings/Rules/Skills/Mcps follow the explicitly set
        // CLAUDE_CONFIG_DIR (Claude Code reads `<dir>/.claude.json` then);
        // project sync keeps the root-relative mapping. A symlinked
        // config-dir root is refused, like discovery/authorization refuse
        // to follow it. An unset variable arrives as `None` and keeps the
        // home-level `.claude.json`.
        let Some(dir) = claude_config_dir.filter(|_dir| scope == S::Global) else {
            return self.resolve_sync_target(scope, root, category, slug);
        };
        if is_symlinked_root(dir) {
            return None;
        }
        let kind = self.kind();
        match category {
            C::Mcps => Some(entry_from_path(
                dir,
                kind,
                category,
                F::Json,
                &dir.join(".claude.json"),
            )),
            C::Settings => Some(entry_from_path(
                dir,
                kind,
                category,
                F::Json,
                &dir.join("settings.json"),
            )),
            C::Rules => Some(entry_from_path(
                dir,
                kind,
                category,
                F::Markdown,
                &dir.join("CLAUDE.md"),
            )),
            C::Skills => build_skill_sync_entry(dir, kind, "skills", slug),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use agents_manager_core::domain::AgentDetection;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn detects_claude_directory_when_present() {
        let temp = tempdir().unwrap();
        let expected = temp.path().join(".claude");
        fs::create_dir_all(&expected).unwrap();
        fs::write(expected.join("settings.json"), "{}").unwrap();

        let summary = ClaudeCodeAdapter.detect(temp.path());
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

        let summary = ClaudeCodeAdapter.detect(temp.path());
        assert_eq!(summary.detection, AgentDetection::Missing);
    }

    #[test]
    fn reports_missing_when_absent_and_unavailable_when_candidate_is_file() {
        let temp = tempdir().unwrap();
        let summary = ClaudeCodeAdapter.detect(temp.path());
        assert_eq!(summary.detection, AgentDetection::Missing);

        fs::write(temp.path().join(".claude"), "not a directory").unwrap();
        let summary = ClaudeCodeAdapter.detect(temp.path());
        assert!(matches!(
            summary.detection,
            AgentDetection::Unavailable { ref reason } if reason.contains(".claude")
        ));
    }

    #[test]
    fn reports_unavailable_when_settings_json_is_a_directory() {
        let temp = tempdir().unwrap();
        fs::create_dir_all(temp.path().join(".claude/settings.json")).unwrap();

        let summary = ClaudeCodeAdapter.detect(temp.path());
        assert!(matches!(
            summary.detection,
            AgentDetection::Unavailable { ref reason } if reason.contains("settings.json")
        ));
        // The discovered entry itself stays exists=false (round-1 rule).
        assert!(
            ClaudeCodeAdapter
                .list_global_configs(temp.path())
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

        let summary = ClaudeCodeAdapter.detect(temp.path());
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

        let summary = ClaudeCodeAdapter.detect(temp.path());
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

        let summary = ClaudeCodeAdapter.detect(temp.path());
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

        let summary = ClaudeCodeAdapter.detect(temp.path());
        // Partial breakage stays visible in Configs (exists=false) while
        // detection follows the readable evidence (no warnings[] channel).
        let entries = ClaudeCodeAdapter.list_global_configs(temp.path());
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

        let entries = ClaudeCodeAdapter.list_global_configs(temp.path());
        let skill_entries: Vec<_> = entries
            .iter()
            .filter(|entry| entry.category == C::Skills)
            .collect();
        assert_eq!(skill_entries.len(), 1);
        assert!(!skill_entries[0].exists);
        assert!(matches!(
            ClaudeCodeAdapter.detect(temp.path()).detection,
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

        let entries = ClaudeCodeAdapter.list_global_configs(&home);
        assert!(
            entries
                .iter()
                .filter(|entry| entry.path.ends_with("settings.json"))
                .all(|entry| !entry.exists)
        );
        assert!(matches!(
            ClaudeCodeAdapter.detect(&home).detection,
            AgentDetection::Unavailable { ref reason } if reason.contains("UTF-8")
        ));
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_claude_config_dir_is_not_detected_or_authorized() {
        use crate::allowed_config_with_claude_config_dir;
        let temp = tempdir().unwrap();
        let home = temp.path().join("home");
        let real = temp.path().join("real-claude");
        let link = temp.path().join("link-claude");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&real).unwrap();
        fs::write(real.join("settings.json"), "{}").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();

        let entries =
            ClaudeCodeAdapter.list_global_configs_with_claude_config_dir(&home, Some(&link));
        assert!(
            entries
                .iter()
                .filter(|entry| entry.path.ends_with("settings.json"))
                .all(|entry| !entry.exists)
        );
        let summary = ClaudeCodeAdapter.detect_with_claude_config_dir(&home, Some(&link));
        assert!(matches!(
            summary.detection,
            AgentDetection::Unavailable { ref reason } if reason.contains("link-claude")
        ));
        assert!(
            allowed_config_with_claude_config_dir(&home, &link.join("settings.json"), Some(&link))
                .is_none()
        );
    }

    #[test]
    fn sync_target_under_custom_claude_config_dir() {
        use crate::resolve_sync_target_with_config_dirs;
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
                Some(&custom),
                None,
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

        let entries = ClaudeCodeAdapter.list_global_configs(temp.path());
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
