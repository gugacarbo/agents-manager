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

/// Adapter for OpenAI Codex CLI configuration under `~/.codex`.
#[derive(Debug, Default, Clone, Copy)]
pub struct CodexAdapter;

impl AgentAdapter for CodexAdapter {
    fn kind(&self) -> AgentKind {
        AgentKind::Codex
    }

    fn name(&self) -> &'static str {
        "Codex"
    }

    fn detect(&self, home: &Path) -> AgentSummary {
        self.detect_with_codex_home(home, None)
    }

    fn detect_with_codex_home(&self, home: &Path, codex_home: Option<&Path>) -> AgentSummary {
        let entries = self.list_global_configs_with_codex_home(home, codex_home);
        let anchor = codex_home
            .map(std::path::Path::to_path_buf)
            .unwrap_or_else(|| home.join(".codex"));
        // Detected only when >=1 managed file under the anchor is usable;
        // an empty anchor directory alone is not evidence.
        let unavailable = unavailable_reason(
            &[anchor.clone(), anchor.join("skills")],
            &[anchor.join("config.toml"), anchor.join("AGENTS.md")],
        )
        .or_else(|| non_utf8_usable_child_reason(&anchor, "skills", true));
        detect_from_usable_global_entries(
            self.kind(),
            self.name(),
            &entries,
            |_| true,
            |_| anchor.to_string_lossy().into_owned(),
            unavailable,
        )
    }

    fn list_global_configs_with_codex_home(
        &self,
        home: &Path,
        codex_home: Option<&Path>,
    ) -> Vec<ConfigFileEntry> {
        let Some(dir) = codex_home else {
            return self.list_global_configs(home);
        };
        let kind = self.kind();
        let mut entries = Vec::new();
        entries.push(entry_from_path(
            dir,
            kind,
            C::Settings,
            F::Toml,
            &dir.join("config.toml"),
        ));
        entries.push(entry_from_path(
            dir,
            kind,
            C::Mcps,
            F::Toml,
            &dir.join("config.toml"),
        ));
        entries.push(entry_from_path(
            dir,
            kind,
            C::Rules,
            F::Markdown,
            &dir.join("AGENTS.md"),
        ));
        add_children(&mut entries, dir, kind, C::Skills, "skills", true);
        // A symlinked CODEX_HOME root is not followed: its entries stay
        // listed but `exists=false`, and detection surfaces `Unavailable`
        // from the anchor probe instead of `Detected`.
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
            F::Toml,
            ".codex/config.toml",
        );
        add(
            &mut entries,
            home,
            kind,
            C::Mcps,
            F::Toml,
            ".codex/config.toml",
        );
        add(
            &mut entries,
            home,
            kind,
            C::Rules,
            F::Markdown,
            ".codex/AGENTS.md",
        );
        add_children(&mut entries, home, kind, C::Skills, ".codex/skills", true);
        entries
    }
    fn list_project_configs(&self, root: &Path) -> Vec<ConfigFileEntry> {
        let mut entries = Vec::new();
        let kind = self.kind();
        add(
            &mut entries,
            root,
            kind,
            C::Settings,
            F::Toml,
            ".codex/config.toml",
        );
        add(
            &mut entries,
            root,
            kind,
            C::Mcps,
            F::Toml,
            ".codex/config.toml",
        );
        add(&mut entries, root, kind, C::Rules, F::Markdown, "AGENTS.md");
        add(
            &mut entries,
            root,
            kind,
            C::Rules,
            F::Markdown,
            "AGENTS.override.md",
        );
        add_children(&mut entries, root, kind, C::Skills, ".agents/skills", true);
        add_children(&mut entries, root, kind, C::Skills, ".codex/skills", true);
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
            (_, C::Mcps | C::Settings) => (".codex/config.toml", F::Toml),
            (S::Global, C::Rules) => (".codex/AGENTS.md", F::Markdown),
            (S::Project, C::Rules) => ("AGENTS.md", F::Markdown),
            (S::Global, C::Skills) => {
                return build_skill_sync_entry(root, self.kind(), ".codex/skills", slug);
            }
            (S::Project, C::Skills) => {
                return build_skill_sync_entry(root, self.kind(), ".agents/skills", slug);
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

    fn resolve_sync_target_with_codex_home(
        &self,
        scope: ConfigScope,
        root: &Path,
        category: ConfigCategory,
        slug: &str,
        codex_home: Option<&Path>,
    ) -> Option<ConfigFileEntry> {
        // Global sync follows the resolved CODEX_HOME (mirroring global
        // discovery); project sync and the no-override default keep the
        // home-relative mapping. A symlinked CODEX_HOME root is refused,
        // like discovery/authorization refuse to follow it.
        let Some(dir) = codex_home.filter(|_dir| scope == S::Global) else {
            return self.resolve_sync_target(scope, root, category, slug);
        };
        if is_symlinked_root(dir) {
            return None;
        }
        let kind = self.kind();
        let (filename, format) = match category {
            C::Mcps | C::Settings => ("config.toml", F::Toml),
            C::Rules => ("AGENTS.md", F::Markdown),
            C::Skills => {
                return build_skill_sync_entry(dir, kind, "skills", slug);
            }
        };
        Some(entry_from_path(
            dir,
            kind,
            category,
            format,
            &dir.join(filename),
        ))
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
    fn detects_codex_directory_when_present() {
        let temp = tempdir().unwrap();
        let expected = temp.path().join(".codex");
        fs::create_dir_all(&expected).unwrap();
        fs::write(expected.join("config.toml"), "").unwrap();

        let summary = CodexAdapter.detect(temp.path());
        assert_eq!(summary.kind, AgentKind::Codex);
        assert_eq!(summary.name, "Codex");
        assert_eq!(
            summary.detection,
            AgentDetection::Detected {
                path: expected.to_string_lossy().into_owned()
            }
        );
    }

    #[test]
    fn reports_missing_when_codex_directory_is_empty() {
        let temp = tempdir().unwrap();
        fs::create_dir(temp.path().join(".codex")).unwrap();

        let summary = CodexAdapter.detect(temp.path());
        assert_eq!(summary.detection, AgentDetection::Missing);
    }

    #[test]
    fn reports_missing_when_absent_and_unavailable_when_candidate_is_file() {
        let temp = tempdir().unwrap();
        let summary = CodexAdapter.detect(temp.path());
        assert_eq!(summary.detection, AgentDetection::Missing);

        fs::write(temp.path().join(".codex"), "not a directory").unwrap();
        let summary = CodexAdapter.detect(temp.path());
        assert!(matches!(
            summary.detection,
            AgentDetection::Unavailable { ref reason } if reason.contains(".codex")
        ));
    }

    #[test]
    fn detects_and_lists_under_custom_codex_home() {
        let temp = tempdir().unwrap();
        let home = temp.path().join("home");
        let custom = temp.path().join("custom-codex");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&custom).unwrap();
        fs::write(custom.join("config.toml"), "").unwrap();

        let summary = CodexAdapter.detect_with_codex_home(&home, Some(&custom));
        assert_eq!(
            summary.detection,
            AgentDetection::Detected {
                path: custom.to_string_lossy().into_owned()
            }
        );
        let entries = CodexAdapter.list_global_configs_with_codex_home(&home, Some(&custom));
        assert!(
            entries
                .iter()
                .any(|e| e.path == custom.join("config.toml").to_string_lossy() && e.exists)
        );
        // Injected home is preserved when no override is given.
        assert_eq!(
            CodexAdapter.detect(&home).detection,
            AgentDetection::Missing
        );
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_codex_home_is_not_detected_or_authorized() {
        use crate::{allowed_config_with_codex_home, resolve_sync_target_with_codex_home};
        let temp = tempdir().unwrap();
        let home = temp.path().join("home");
        let real = temp.path().join("real-codex");
        let link = temp.path().join("link-codex");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&real).unwrap();
        fs::write(real.join("config.toml"), "").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();

        // Not detected: entries under the symlinked root stay exists=false
        // and the anchor probe reports Unavailable instead of Detected.
        let entries = CodexAdapter.list_global_configs_with_codex_home(&home, Some(&link));
        assert!(entries.iter().all(|entry| !entry.exists));
        let summary = CodexAdapter.detect_with_codex_home(&home, Some(&link));
        assert!(matches!(
            summary.detection,
            AgentDetection::Unavailable { ref reason } if reason.contains("link-codex")
        ));
        // Not authorized through the lexically-under-the-link spelling.
        assert!(
            allowed_config_with_codex_home(&home, &link.join("config.toml"), Some(&link)).is_none()
        );
        // And sync refuses to target under a symlinked root.
        assert!(
            resolve_sync_target_with_codex_home(
                AgentKind::Codex,
                S::Global,
                &home,
                C::Settings,
                "example",
                Some(&link),
            )
            .is_none()
        );
    }

    #[test]
    fn sync_target_under_custom_codex_home() {
        use crate::resolve_sync_target_with_config_dirs;
        let temp = tempdir().unwrap();
        let home = temp.path().join("home");
        let custom = temp.path().join("custom-codex");
        fs::create_dir_all(&home).unwrap();

        for (category, relative) in [
            (C::Settings, "config.toml"),
            (C::Mcps, "config.toml"),
            (C::Rules, "AGENTS.md"),
            (C::Skills, "skills/example/SKILL.md"),
        ] {
            let entry = resolve_sync_target_with_config_dirs(
                AgentKind::Codex,
                S::Global,
                &home,
                category,
                "example",
                None,
                Some(&custom),
            )
            .unwrap();
            assert_eq!(entry.path, custom.join(relative).to_string_lossy());
        }
        // Project scope keeps the root-relative mapping.
        let project = resolve_sync_target_with_config_dirs(
            AgentKind::Codex,
            S::Project,
            &home,
            C::Rules,
            "example",
            None,
            Some(&custom),
        )
        .unwrap();
        assert_eq!(project.path, home.join("AGENTS.md").to_string_lossy());
    }

    #[test]
    fn reports_unavailable_when_config_toml_is_a_directory() {
        let temp = tempdir().unwrap();
        fs::create_dir_all(temp.path().join(".codex/config.toml")).unwrap();

        let summary = CodexAdapter.detect(temp.path());
        assert!(matches!(
            summary.detection,
            AgentDetection::Unavailable { ref reason } if reason.contains("config.toml")
        ));
    }
}
