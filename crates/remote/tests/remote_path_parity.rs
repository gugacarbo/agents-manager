#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Keeps remote discovery (`remote_config.py`) in step with the local
//! adapters, which share one path table: both must report the same global config files for a home.

use agents_manager_core::domain::{AgentKind, ConfigCategory};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

type Entry = (String, String, String);

const KNOWN_REMOTE_GAPS: &[(&str, &str, &str)] = &[("codex", "mcps", ".codex/config.toml")];

const DRIVER: &str = r#"
import json, os, sys
import remote_config as rc
rc.configure(json.loads(os.environ["AGENTS_MANAGER_MANIFEST"]))
rc.home = sys.argv[1]
print(json.dumps(rc.discover_library()["items"]))
"#;

fn write(home: &Path, relative: &str, contents: &str) {
    let path = home.join(relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, contents).unwrap();
}

fn remote_discovery(home: &Path) -> BTreeSet<Entry> {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let output = Command::new("/usr/bin/python3")
        .arg("-c")
        .arg(DRIVER)
        .arg(home)
        .env("PYTHONPATH", &src)
        .env(
            "AGENTS_MANAGER_MANIFEST",
            agents_manager_adapters::manifest::global_manifest_json(),
        )
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "discovery driver failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let items: Vec<serde_json::Value> = serde_json::from_slice(&output.stdout).unwrap();
    items
        .iter()
        .filter(|item| item["category"] != "skills")
        .map(|item| {
            (
                item["agent"].as_str().unwrap().to_owned(),
                item["category"].as_str().unwrap().to_owned(),
                item["relative_path"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn local_adapters(home: &Path) -> BTreeSet<Entry> {
    let mut found = BTreeSet::new();
    for kind in [
        AgentKind::ClaudeCode,
        AgentKind::Codex,
        AgentKind::Antigravity,
    ] {
        let agent = match kind {
            AgentKind::ClaudeCode => "claude-code",
            AgentKind::Codex => "codex",
            AgentKind::Antigravity => "antigravity",
        };
        for entry in agents_manager_adapters::list_agent_configs(kind, home) {
            if !entry.exists {
                continue;
            }
            let category = match entry.category {
                ConfigCategory::Mcps => "mcps",
                ConfigCategory::Settings => "settings",
                ConfigCategory::Rules => "rules",
                ConfigCategory::Skills => continue,
            };
            let relative = Path::new(&entry.path)
                .strip_prefix(home)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            found.insert((agent.to_owned(), category.to_owned(), relative));
        }
    }
    found
}

#[test]
fn remote_discovery_matches_local_adapters_for_global_configs() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    write(&home, ".claude/settings.json", "{}");
    write(&home, ".claude/CLAUDE.md", "rule");
    write(&home, ".claude/rules/extra.md", "rule");
    write(&home, ".claude/rules/notes.txt", "ignored");
    write(&home, ".claude.json", "{}");
    write(&home, ".codex/config.toml", "model = \"x\"");
    write(&home, ".codex/AGENTS.md", "rule");
    write(&home, ".gemini/config/config.json", "{}");
    write(&home, ".gemini/config/mcp_config.json", "{}");
    write(&home, ".gemini/GEMINI.md", "rule");
    write(&home, ".gemini/config/rules/g.md", "rule");

    let remote = remote_discovery(&home);
    let mut local = local_adapters(&home);
    // Known gap, tracked as a follow-up: the local Codex adapter also lists
    // config.toml as MCP config, which remote discovery does not yet do.
    for gap in KNOWN_REMOTE_GAPS {
        local.remove(&(gap.0.to_owned(), gap.1.to_owned(), gap.2.to_owned()));
    }
    assert!(local.contains(&(
        "claude-code".into(),
        "rules".into(),
        ".claude/rules/extra.md".into()
    )));
    assert_eq!(remote, local);
}
