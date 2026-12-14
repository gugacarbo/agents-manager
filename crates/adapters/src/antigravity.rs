use std::path::Path;

use agents_manager_core::domain::{
    AgentKind, AgentSummary, ConfigCategory, ConfigCategory as C, ConfigFileEntry,
    ConfigFormat as F, ConfigScope, ConfigScope as S,
};

use crate::{
    AgentAdapter, add, add_children, build_config_entry, build_skill_sync_entry,
    detect_from_usable_global_entries, non_utf8_usable_child_reason, unavailable_reason,
    usable_file,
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

fn global_settings_relative_path(home: &Path) -> &'static str {
    if readable_settings_file(home, CONFIG_SETTINGS_RELATIVE) {
        CONFIG_SETTINGS_RELATIVE
    } else if usable_file(home, &home.join(LEGACY_SETTINGS_RELATIVE)) {
        LEGACY_SETTINGS_RELATIVE
    } else {
        CONFIG_SETTINGS_RELATIVE
    }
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

    fn detect(&self, home: &Path) -> AgentSummary {
        let entries = self.list_global_configs(home);
        let config_dir = home.join(".gemini/config");
        let antigravity_dir = home.join(".gemini/antigravity");
        let legacy_settings = home.join(LEGACY_SETTINGS_RELATIVE);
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
            |entry| Path::new(&entry.path) != legacy_settings,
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

    fn list_global_configs(&self, home: &Path) -> Vec<ConfigFileEntry> {
        let kind = self.kind();
        let mut entries = Vec::new();
        // List both settings files when both are usable so the legacy file is
        // never hidden behind the preferred one; otherwise list the preferred
        // file (or a single not-found placeholder).
        let config_usable = usable_file(home, &home.join(CONFIG_SETTINGS_RELATIVE));
        let legacy_usable = usable_file(home, &home.join(LEGACY_SETTINGS_RELATIVE));
        if config_usable && legacy_usable {
            add(
                &mut entries,
                home,
                kind,
                C::Settings,
                F::Json,
                CONFIG_SETTINGS_RELATIVE,
            );
            add(
                &mut entries,
                home,
                kind,
                C::Settings,
                F::Json,
                LEGACY_SETTINGS_RELATIVE,
            );
        } else if legacy_usable && !readable_settings_file(home, CONFIG_SETTINGS_RELATIVE) {
            add(
                &mut entries,
                home,
                kind,
                C::Settings,
                F::Json,
                LEGACY_SETTINGS_RELATIVE,
            );
            if config_usable {
                add(
                    &mut entries,
                    home,
                    kind,
                    C::Settings,
                    F::Json,
                    CONFIG_SETTINGS_RELATIVE,
                );
            }
        } else {
            add(
                &mut entries,
                home,
                kind,
                C::Settings,
                F::Json,
                global_settings_relative_path(home),
            );
        }
        add(
            &mut entries,
            home,
            kind,
            C::Mcps,
            F::Json,
            ".gemini/config/mcp_config.json",
        );
        add(
            &mut entries,
            home,
            kind,
            C::Rules,
            F::Markdown,
            ".gemini/GEMINI.md",
        );
        add_children(
            &mut entries,
            home,
            kind,
            C::Rules,
            ".gemini/config/rules",
            false,
        );
        add_children(
            &mut entries,
            home,
            kind,
            C::Skills,
            ".gemini/config/skills",
            true,
        );
        add_children(&mut entries, home, kind, C::Skills, ".gemini/skills", true);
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
            F::Json,
            ".gemini/settings.json",
        );
        add(
            &mut entries,
            root,
            kind,
            C::Mcps,
            F::Json,
            ".gemini/mcp_config.json",
        );
        add(&mut entries, root, kind, C::Rules, F::Markdown, "AGENTS.md");
        add(
            &mut entries,
            root,
            kind,
            C::Rules,
            F::Markdown,
            ".gemini/GEMINI.md",
        );
        add_children(&mut entries, root, kind, C::Rules, ".agents/rules", false);
        add_children(&mut entries, root, kind, C::Skills, ".agents/skills", true);
        add_children(&mut entries, root, kind, C::Skills, ".gemini/skills", true);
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
            (S::Global, C::Mcps) => (".gemini/config/mcp_config.json", F::Json),
            (S::Project, C::Mcps) => (".gemini/mcp_config.json", F::Json),
            (S::Global, C::Settings) => (global_settings_relative_path(root), F::Json),
            (S::Project, C::Settings) => (".gemini/settings.json", F::Json),
            (_, C::Rules) => (".gemini/GEMINI.md", F::Markdown),
            (S::Global, C::Skills) => {
                return build_skill_sync_entry(root, self.kind(), ".gemini/config/skills", slug);
            }
            (S::Project, C::Skills) => {
                return build_skill_sync_entry(root, self.kind(), ".gemini/skills", slug);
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

        let summary = AntigravityAdapter.detect(temp.path());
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

        let summary = AntigravityAdapter.detect(temp.path());
        assert_eq!(summary.detection, AgentDetection::Missing);
    }

    #[test]
    fn reports_missing_for_gemini_cli_only() {
        let temp = tempdir().unwrap();
        let gemini_dir = temp.path().join(".gemini");
        fs::create_dir(&gemini_dir).unwrap();
        fs::write(gemini_dir.join("settings.json"), "{}").unwrap();

        let summary = AntigravityAdapter.detect(temp.path());
        assert_eq!(summary.detection, AgentDetection::Missing);
    }

    #[test]
    fn reports_missing_when_absent_and_unavailable_when_candidate_is_file() {
        let temp = tempdir().unwrap();
        let summary = AntigravityAdapter.detect(temp.path());
        assert_eq!(summary.detection, AgentDetection::Missing);

        fs::write(temp.path().join(".gemini"), "not a directory").unwrap();
        let summary = AntigravityAdapter.detect(temp.path());
        assert!(matches!(
            summary.detection,
            AgentDetection::Unavailable { ref reason } if reason.contains(".gemini")
        ));
    }

    #[test]
    fn reports_unavailable_when_config_json_is_a_directory() {
        let temp = tempdir().unwrap();
        fs::create_dir_all(temp.path().join(".gemini/config/config.json")).unwrap();

        let summary = AntigravityAdapter.detect(temp.path());
        assert!(matches!(
            summary.detection,
            AgentDetection::Unavailable { ref reason } if reason.contains("config.json")
        ));
    }
}
