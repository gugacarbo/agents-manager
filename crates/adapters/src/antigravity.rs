use agents_manager_core::domain::AgentKind;

use crate::AgentAdapter;

/// Adapter for Antigravity configuration under `~/.gemini/antigravity`.
#[derive(Debug, Default, Clone, Copy)]
pub struct AntigravityAdapter;

impl AgentAdapter for AntigravityAdapter {
    fn kind(&self) -> AgentKind {
        AgentKind::Antigravity
    }

    fn name(&self) -> &'static str {
        "Antigravity"
    }

    fn config_dirs(&self) -> &'static [&'static str] {
        &[".gemini/config", ".gemini/antigravity"]
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use agents_manager_core::domain::AgentDetection;
    use std::fs;
    use std::path::Path;
    use tempfile::tempdir;

    #[test]
    fn detects_antigravity_subdirectory_when_present() {
        let temp = tempdir().unwrap();
        let expected = temp.path().join(".gemini/config");
        fs::create_dir_all(&expected).unwrap();
        fs::write(expected.join("config.json"), "{}").unwrap();

        let summary = AntigravityAdapter.detect(temp.path().into());
        assert_eq!(summary.kind, AgentKind::Antigravity);
        assert_eq!(summary.name, "Antigravity");
        assert_eq!(
            summary.detection,
            AgentDetection::Detected {
                path: expected.to_string_lossy().into_owned()
            }
        );
    }

    #[test]
    fn reports_missing_when_gemini_config_is_empty() {
        let temp = tempdir().unwrap();
        fs::create_dir_all(temp.path().join(".gemini/config")).unwrap();
        fs::create_dir_all(temp.path().join(".gemini/antigravity")).unwrap();

        let summary = AntigravityAdapter.detect(temp.path().into());
        assert_eq!(summary.detection, AgentDetection::Missing);
    }

    #[test]
    fn reports_missing_for_gemini_cli_only() {
        let temp = tempdir().unwrap();
        let gemini_dir = temp.path().join(".gemini");
        fs::create_dir(&gemini_dir).unwrap();
        fs::write(gemini_dir.join("settings.json"), "{}").unwrap();

        let summary = AntigravityAdapter.detect(temp.path().into());
        assert_eq!(summary.detection, AgentDetection::Missing);
    }

    #[test]
    fn shared_skills_are_listed_but_are_not_evidence_of_antigravity() {
        let temp = tempdir().unwrap();
        let skill = temp.path().join(".agents/skills/demo/SKILL.md");
        fs::create_dir_all(skill.parent().unwrap()).unwrap();
        fs::write(&skill, "skill").unwrap();

        let summary = AntigravityAdapter.detect(temp.path().into());
        assert_eq!(summary.detection, AgentDetection::Missing);
        assert!(
            AntigravityAdapter
                .list_global_configs(temp.path().into())
                .iter()
                .any(|entry| entry.exists && Path::new(&entry.path) == skill)
        );
    }

    #[test]
    fn reports_missing_when_absent_and_unavailable_when_candidate_is_file() {
        let temp = tempdir().unwrap();
        let summary = AntigravityAdapter.detect(temp.path().into());
        assert_eq!(summary.detection, AgentDetection::Missing);

        fs::write(temp.path().join(".gemini"), "not a directory").unwrap();
        let summary = AntigravityAdapter.detect(temp.path().into());
        assert!(matches!(
            summary.detection,
            AgentDetection::Unavailable { ref reason } if reason.contains(".gemini")
        ));
    }

    #[test]
    fn reports_unavailable_when_config_json_is_a_directory() {
        let temp = tempdir().unwrap();
        fs::create_dir_all(temp.path().join(".gemini/config/config.json")).unwrap();

        let summary = AntigravityAdapter.detect(temp.path().into());
        assert!(matches!(
            summary.detection,
            AgentDetection::Unavailable { ref reason } if reason.contains("config.json")
        ));
    }
}
