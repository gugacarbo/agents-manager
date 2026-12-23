#![allow(clippy::unwrap_used, clippy::expect_used)]
use super::*;
use crate::entries::entry_from_path;
use crate::probe::{unavailable_reason, usable_file};
use agents_manager_core::domain::{AgentDetection, ConfigFormat};
use std::fs;
use tempfile::tempdir;

#[test]
fn detect_all_returns_all_agents_when_none_present() {
    let temp = tempdir().unwrap();
    let summaries = detect_all(temp.path());

    assert_eq!(summaries.len(), 3);
    assert!(
        summaries
            .iter()
            .all(|summary| summary.detection == AgentDetection::Missing)
    );
}

#[test]
fn detect_all_reports_detected_agents_only() {
    let temp = tempdir().unwrap();
    fs::create_dir_all(temp.path().join(".claude")).unwrap();
    fs::write(temp.path().join(".claude/settings.json"), "{}").unwrap();
    fs::create_dir_all(temp.path().join(".gemini/config")).unwrap();
    fs::write(temp.path().join(".gemini/config/config.json"), "{}").unwrap();

    let summaries = detect_all(temp.path());
    assert_eq!(summaries.len(), 3);

    let claude = summaries
        .iter()
        .find(|s| s.kind == AgentKind::ClaudeCode)
        .unwrap();
    assert!(claude.detection.config_path().unwrap().ends_with(".claude"));

    let codex = summaries
        .iter()
        .find(|s| s.kind == AgentKind::Codex)
        .unwrap();
    assert_eq!(codex.detection, AgentDetection::Missing);

    let antigravity = summaries
        .iter()
        .find(|s| s.kind == AgentKind::Antigravity)
        .unwrap();
    assert!(
        antigravity
            .detection
            .config_path()
            .unwrap()
            .ends_with(".gemini/config")
    );
}

#[test]
fn resolve_sync_target_maps_every_supported_agent_scope_category() {
    let root = tempdir().unwrap();
    let slug = "my_skill-1";
    let cases = [
        (
            AgentKind::ClaudeCode,
            ConfigScope::Global,
            ConfigCategory::Mcps,
            ".claude.json",
            ConfigFormat::Json,
        ),
        (
            AgentKind::ClaudeCode,
            ConfigScope::Project,
            ConfigCategory::Mcps,
            ".mcp.json",
            ConfigFormat::Json,
        ),
        (
            AgentKind::ClaudeCode,
            ConfigScope::Global,
            ConfigCategory::Settings,
            ".claude/settings.json",
            ConfigFormat::Json,
        ),
        (
            AgentKind::ClaudeCode,
            ConfigScope::Project,
            ConfigCategory::Settings,
            ".claude/settings.json",
            ConfigFormat::Json,
        ),
        (
            AgentKind::ClaudeCode,
            ConfigScope::Global,
            ConfigCategory::Rules,
            ".claude/CLAUDE.md",
            ConfigFormat::Markdown,
        ),
        (
            AgentKind::ClaudeCode,
            ConfigScope::Project,
            ConfigCategory::Rules,
            "CLAUDE.md",
            ConfigFormat::Markdown,
        ),
        (
            AgentKind::ClaudeCode,
            ConfigScope::Global,
            ConfigCategory::Skills,
            ".claude/skills/my_skill-1/SKILL.md",
            ConfigFormat::Markdown,
        ),
        (
            AgentKind::ClaudeCode,
            ConfigScope::Project,
            ConfigCategory::Skills,
            ".claude/skills/my_skill-1/SKILL.md",
            ConfigFormat::Markdown,
        ),
        (
            AgentKind::Codex,
            ConfigScope::Global,
            ConfigCategory::Mcps,
            ".codex/config.toml",
            ConfigFormat::Toml,
        ),
        (
            AgentKind::Codex,
            ConfigScope::Project,
            ConfigCategory::Mcps,
            ".codex/config.toml",
            ConfigFormat::Toml,
        ),
        (
            AgentKind::Codex,
            ConfigScope::Global,
            ConfigCategory::Settings,
            ".codex/config.toml",
            ConfigFormat::Toml,
        ),
        (
            AgentKind::Codex,
            ConfigScope::Project,
            ConfigCategory::Settings,
            ".codex/config.toml",
            ConfigFormat::Toml,
        ),
        (
            AgentKind::Codex,
            ConfigScope::Global,
            ConfigCategory::Rules,
            ".codex/AGENTS.md",
            ConfigFormat::Markdown,
        ),
        (
            AgentKind::Codex,
            ConfigScope::Project,
            ConfigCategory::Rules,
            "AGENTS.md",
            ConfigFormat::Markdown,
        ),
        (
            AgentKind::Codex,
            ConfigScope::Global,
            ConfigCategory::Skills,
            ".codex/skills/my_skill-1/SKILL.md",
            ConfigFormat::Markdown,
        ),
        (
            AgentKind::Codex,
            ConfigScope::Project,
            ConfigCategory::Skills,
            ".agents/skills/my_skill-1/SKILL.md",
            ConfigFormat::Markdown,
        ),
        (
            AgentKind::Antigravity,
            ConfigScope::Global,
            ConfigCategory::Mcps,
            ".gemini/config/mcp_config.json",
            ConfigFormat::Json,
        ),
        (
            AgentKind::Antigravity,
            ConfigScope::Project,
            ConfigCategory::Mcps,
            ".agents/mcp_config.json",
            ConfigFormat::Json,
        ),
        (
            AgentKind::Antigravity,
            ConfigScope::Global,
            ConfigCategory::Settings,
            ".gemini/config/config.json",
            ConfigFormat::Json,
        ),
        (
            AgentKind::Antigravity,
            ConfigScope::Global,
            ConfigCategory::Rules,
            ".gemini/GEMINI.md",
            ConfigFormat::Markdown,
        ),
        (
            AgentKind::Antigravity,
            ConfigScope::Project,
            ConfigCategory::Rules,
            "GEMINI.md",
            ConfigFormat::Markdown,
        ),
        (
            AgentKind::Antigravity,
            ConfigScope::Global,
            ConfigCategory::Skills,
            ".gemini/config/skills/my_skill-1/SKILL.md",
            ConfigFormat::Markdown,
        ),
        (
            AgentKind::Antigravity,
            ConfigScope::Project,
            ConfigCategory::Skills,
            ".agents/skills/my_skill-1/SKILL.md",
            ConfigFormat::Markdown,
        ),
    ];

    for (agent, scope, category, relative, format) in cases {
        let entry = resolve_sync_target(agent, scope, root.path(), category, slug).unwrap();
        assert_eq!(entry.agent, agent);
        assert_eq!(entry.category, category);
        assert_eq!(entry.format, format);
        assert_eq!(entry.path, root.path().join(relative).to_string_lossy());
    }
    // Antigravity has no settings file per project.
    assert!(
        resolve_sync_target(
            AgentKind::Antigravity,
            ConfigScope::Project,
            root.path(),
            ConfigCategory::Settings,
            slug,
        )
        .is_none()
    );
}

#[test]
fn resolve_sync_target_antigravity_global_settings_fallback() {
    let root = tempdir().unwrap();

    let default_entry = resolve_sync_target(
        AgentKind::Antigravity,
        ConfigScope::Global,
        root.path(),
        ConfigCategory::Settings,
        "example",
    )
    .unwrap();
    assert!(default_entry.path.ends_with(".gemini/config/config.json"));

    fs::create_dir_all(root.path().join(".gemini")).unwrap();
    fs::write(root.path().join(".gemini/settings.json"), "{}").unwrap();
    let legacy_entry = resolve_sync_target(
        AgentKind::Antigravity,
        ConfigScope::Global,
        root.path(),
        ConfigCategory::Settings,
        "example",
    )
    .unwrap();
    assert!(legacy_entry.path.ends_with(".gemini/settings.json"));

    fs::create_dir_all(root.path().join(".gemini/config")).unwrap();
    fs::write(root.path().join(".gemini/config/config.json"), "{}").unwrap();
    let config_entry = resolve_sync_target(
        AgentKind::Antigravity,
        ConfigScope::Global,
        root.path(),
        ConfigCategory::Settings,
        "example",
    )
    .unwrap();
    assert!(config_entry.path.ends_with(".gemini/config/config.json"));
}

#[cfg(unix)]
#[test]
fn fifo_candidate_is_unusable_and_never_blocks() {
    let temp = tempdir().unwrap();
    let fifo = temp.path().join("settings.json");
    let made = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if !made {
        return;
    }
    // usable_file/unavailable_reason open O_NONBLOCK and validate on
    // the fd: reaching these assertions at all proves neither blocked
    // on the FIFO (a blocking open would hang the test binary).
    assert!(!usable_file(temp.path(), &fifo));
    let entry = entry_from_path(
        temp.path(),
        AgentKind::ClaudeCode,
        ConfigCategory::Settings,
        ConfigFormat::Json,
        &fifo,
    );
    assert!(!entry.exists);
    assert!(
        unavailable_reason(&[], std::slice::from_ref(&fifo))
            .is_some_and(|reason| reason.contains("settings.json"))
    );
}

#[test]
fn resolve_sync_target_rejects_invalid_slugs() {
    let root = tempdir().unwrap();
    for bad in ["", "../escape", "nested/skill", "UpperCase", "bad.dot"] {
        assert!(
            resolve_sync_target(
                AgentKind::ClaudeCode,
                ConfigScope::Global,
                root.path(),
                ConfigCategory::Skills,
                bad,
            )
            .is_none(),
            "expected None for slug {bad:?}"
        );
        assert!(
            resolve_sync_target(
                AgentKind::Codex,
                ConfigScope::Global,
                root.path(),
                ConfigCategory::Mcps,
                bad,
            )
            .is_none(),
            "expected None for slug {bad:?}"
        );
    }
}

#[test]
fn manifest_gives_at_most_one_sync_destination_per_scope_and_category() {
    use crate::manifest::{MANIFEST, RowKind, rows};
    for adapter in all_adapters() {
        for scope in [ConfigScope::Global, ConfigScope::Project] {
            for category in [
                ConfigCategory::Mcps,
                ConfigCategory::Settings,
                ConfigCategory::Rules,
                ConfigCategory::Skills,
            ] {
                let synced = rows(adapter.kind(), scope)
                    .filter(|row| row.category == category && row.sync)
                    .count();
                // Antigravity has no settings file per project.
                let expected = usize::from(
                    (adapter.kind(), scope, category)
                        != (
                            AgentKind::Antigravity,
                            ConfigScope::Project,
                            ConfigCategory::Settings,
                        ),
                );
                assert_eq!(
                    synced,
                    expected,
                    "{:?} {scope:?} {category:?}",
                    adapter.kind()
                );
            }
        }
    }
    for pair in MANIFEST.windows(2) {
        if pair[1].kind == RowKind::FallbackFile {
            assert_eq!(pair[0].kind, RowKind::File);
            assert_eq!(
                (pair[0].agent, pair[0].scope, pair[0].category),
                (pair[1].agent, pair[1].scope, pair[1].category),
            );
        }
    }
}

#[test]
fn a_custom_config_dir_replaces_one_of_the_agents_own_directories() {
    for adapter in all_adapters() {
        let dirs = adapter.config_dirs();
        assert!(!dirs.is_empty(), "{:?}", adapter.kind());
        if let Some(prefix) = adapter.config_prefix() {
            assert!(dirs.contains(&prefix), "{:?}", adapter.kind());
        }
    }
}

#[test]
fn a_broken_shared_skills_folder_does_not_make_an_agent_unavailable() {
    let home = tempdir().unwrap();
    fs::create_dir(home.path().join(".agents")).unwrap();
    fs::write(home.path().join(".agents/skills"), "not a folder").unwrap();
    for adapter in all_adapters() {
        assert_eq!(
            adapter.detect(home.path().into()).detection,
            AgentDetection::Missing,
            "{:?}",
            adapter.kind()
        );
    }
}
