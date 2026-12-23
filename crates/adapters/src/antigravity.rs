use std::path::Path;

use agents_manager_core::domain::{AgentKind, AgentSummary};

use crate::{
    AgentAdapter, AgentRoots, detect_from_usable_global_entries, non_utf8_usable_child_reason,
    unavailable_reason, usable_file,
};

const CONFIG_SETTINGS_RELATIVE: &str = ".gemini/config/config.json";
const LEGACY_SETTINGS_RELATIVE: &str = ".gemini/settings.json";

/// A settings file is only preferred for sync when it is usable and parses
/// as JSON; an empty or malformed `config.json` must not shadow a valid
/// legacy file.
fn readable_settings_file(home: &Path, relative: &str) -> bool {
    let path = home.join(relative);
    usable_file(home, &path)
        && std::fs::read_to_string(&path)
            .is_ok_and(|content| serde_json::from_str::<serde_json::Value>(&content).is_ok())
}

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

    // Lists both settings files when both are usable so the legacy file is never
    // hidden behind the preferred one.
    fn listed_files(
        &self,
        home: &Path,
        primary: &'static str,
        fallback: &'static str,
    ) -> Vec<&'static str> {
        let primary_usable = usable_file(home, &home.join(primary));
        match (primary_usable, usable_file(home, &home.join(fallback))) {
            (true, true) => vec![primary, fallback],
            (false, true) => vec![fallback],
            _ => vec![primary],
        }
    }

    fn sync_file(
        &self,
        home: &Path,
        primary: &'static str,
        fallback: &'static str,
    ) -> &'static str {
        if !readable_settings_file(home, primary) && usable_file(home, &home.join(fallback)) {
            fallback
        } else {
            primary
        }
    }

    fn detect(&self, roots: AgentRoots<'_>) -> AgentSummary {
        let home = roots.home;
        let entries = self.list_global_configs(roots);
        let config_dir = home.join(".gemini/config");
        let antigravity_dir = home.join(".gemini/antigravity");
        let legacy_settings = home.join(LEGACY_SETTINGS_RELATIVE);
        // Shared between tools, so its skills are not evidence of Antigravity.
        let shared_dir = home.join(".agents");
        // Detected only when >=1 managed file is usable (empty
        // .gemini/config or .gemini/antigravity dirs are not evidence).
        // A lone legacy .gemini/settings.json stays Gemini-CLI-only.
        // The legacy Gemini-CLI settings file is deliberately not a
        // probe candidate: alone it stays `Missing` (Gemini CLI only).
        let unavailable = unavailable_reason(
            &[
                home.join(".gemini"),
                config_dir.clone(),
                antigravity_dir.clone(),
                config_dir.join("skills"),
                config_dir.join("rules"),
                home.join(".gemini/skills"),
            ],
            &[
                home.join(CONFIG_SETTINGS_RELATIVE),
                home.join(".gemini/config/mcp_config.json"),
                home.join(".gemini/GEMINI.md"),
            ],
        )
        .or_else(|| non_utf8_usable_child_reason(home, ".gemini/config/skills", true))
        .or_else(|| non_utf8_usable_child_reason(home, ".gemini/skills", true))
        .or_else(|| non_utf8_usable_child_reason(home, ".gemini/config/rules", false));
        detect_from_usable_global_entries(
            self.kind(),
            self.name(),
            &entries,
            |entry| {
                let path = Path::new(&entry.path);
                path != legacy_settings && !path.starts_with(&shared_dir)
            },
            |entry| {
                let path = Path::new(&entry.path);
                if path.starts_with(&config_dir) {
                    config_dir.to_string_lossy().into_owned()
                } else if path.starts_with(&antigravity_dir) {
                    antigravity_dir.to_string_lossy().into_owned()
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
    use std::fs;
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
