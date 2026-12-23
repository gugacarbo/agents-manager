use std::path::Path;

use agents_manager_core::domain::{AgentKind, AgentSummary};

use crate::{
    AgentAdapter, AgentRoots, detect_from_usable_global_entries, non_utf8_usable_child_reason,
    unavailable_reason,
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

    fn config_prefix(&self) -> Option<&'static str> {
        Some(".codex")
    }

    fn detect(&self, roots: AgentRoots<'_>) -> AgentSummary {
        let entries = self.list_global_configs(roots);
        let anchor = roots
            .config_dir
            .map(Path::to_path_buf)
            .unwrap_or_else(|| roots.home.join(".codex"));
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
            // `~/.agents/skills` is shared between tools, so it is not evidence of Codex.
            |entry| Path::new(&entry.path).starts_with(&anchor),
            |_| anchor.to_string_lossy().into_owned(),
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
    fn detects_codex_directory_when_present() {
        let temp = tempdir().unwrap();
        let expected = temp.path().join(".codex");
        fs::create_dir_all(&expected).unwrap();
        fs::write(expected.join("config.toml"), "").unwrap();

        let summary = CodexAdapter.detect(temp.path().into());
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

        let summary = CodexAdapter.detect(temp.path().into());
        assert_eq!(summary.detection, AgentDetection::Missing);
    }

    #[test]
    fn shared_skills_are_listed_but_are_not_evidence_of_codex() {
        let temp = tempdir().unwrap();
        let skill = temp.path().join(".agents/skills/demo/SKILL.md");
        fs::create_dir_all(skill.parent().unwrap()).unwrap();
        fs::write(&skill, "skill").unwrap();

        let custom = temp.path().join("custom-codex");
        for config_dir in [None, Some(custom.as_path())] {
            let roots = AgentRoots {
                home: temp.path(),
                config_dir,
            };
            assert_eq!(
                CodexAdapter.detect(roots).detection,
                AgentDetection::Missing
            );
            assert!(
                CodexAdapter
                    .list_global_configs(roots)
                    .iter()
                    .any(|entry| entry.exists && Path::new(&entry.path) == skill)
            );
        }
    }

    #[test]
    fn reports_missing_when_absent_and_unavailable_when_candidate_is_file() {
        let temp = tempdir().unwrap();
        let summary = CodexAdapter.detect(temp.path().into());
        assert_eq!(summary.detection, AgentDetection::Missing);

        fs::write(temp.path().join(".codex"), "not a directory").unwrap();
        let summary = CodexAdapter.detect(temp.path().into());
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

        let summary = CodexAdapter.detect(AgentRoots {
            home: &home,
            config_dir: Some(&custom),
        });
        assert_eq!(
            summary.detection,
            AgentDetection::Detected {
                path: custom.to_string_lossy().into_owned()
            }
        );
        let entries = CodexAdapter.list_global_configs(AgentRoots {
            home: &home,
            config_dir: Some(&custom),
        });
        assert!(
            entries
                .iter()
                .any(|e| e.path == custom.join("config.toml").to_string_lossy() && e.exists)
        );
        // Injected home is preserved when no override is given.
        assert_eq!(
            CodexAdapter.detect(home.as_path().into()).detection,
            AgentDetection::Missing
        );
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_codex_home_is_not_detected_or_authorized() {
        use crate::{
            ConfigDirs, allowed_config_with_config_dirs, resolve_sync_target_with_config_dirs,
        };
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
        let entries = CodexAdapter.list_global_configs(AgentRoots {
            home: &home,
            config_dir: Some(&link),
        });
        assert!(entries.iter().all(|entry| !entry.exists));
        let summary = CodexAdapter.detect(AgentRoots {
            home: &home,
            config_dir: Some(&link),
        });
        assert!(matches!(
            summary.detection,
            AgentDetection::Unavailable { ref reason } if reason.contains("link-codex")
        ));
        // Not authorized through the lexically-under-the-link spelling.
        assert!(
            allowed_config_with_config_dirs(
                &home,
                &link.join("config.toml"),
                &ConfigDirs::default().with(AgentKind::Codex, Some(&link))
            )
            .is_none()
        );
        // And sync refuses to target under a symlinked root.
        assert!(
            resolve_sync_target_with_config_dirs(
                AgentKind::Codex,
                S::Global,
                &home,
                C::Settings,
                "example",
                &ConfigDirs::default().with(AgentKind::Codex, Some(&link)),
            )
            .is_none()
        );
    }

    #[test]
    fn sync_target_under_custom_codex_home() {
        use crate::{ConfigDirs, resolve_sync_target_with_config_dirs};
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
                &ConfigDirs::default().with(AgentKind::Codex, Some(&custom)),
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
            &ConfigDirs::default().with(AgentKind::Codex, Some(&custom)),
        )
        .unwrap();
        assert_eq!(project.path, home.join("AGENTS.md").to_string_lossy());
    }

    #[test]
    fn reports_unavailable_when_config_toml_is_a_directory() {
        let temp = tempdir().unwrap();
        fs::create_dir_all(temp.path().join(".codex/config.toml")).unwrap();

        let summary = CodexAdapter.detect(temp.path().into());
        assert!(matches!(
            summary.detection,
            AgentDetection::Unavailable { ref reason } if reason.contains("config.toml")
        ));
    }
}
