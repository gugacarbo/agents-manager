//! Checks on every path and slug before it is sent to, or accepted from, the host.

use std::path::{Path, PathBuf};

use agents_manager_core::{
    domain::{AgentKind, ConfigCategory},
    error::CoreError,
};

pub(super) fn is_safe_relative(relative_path: &str) -> bool {
    !relative_path.is_empty()
        && !relative_path.starts_with('/')
        && !relative_path.contains('\0')
        && !relative_path.contains('\\')
        && Path::new(relative_path)
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
}

pub(super) fn is_valid_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub(super) fn validate_slug(slug: &str) -> Result<(), CoreError> {
    if !is_valid_slug(slug) {
        return Err(CoreError::PathNotAllowed {
            path: slug.to_owned(),
        });
    }
    Ok(())
}

pub(super) fn validate_remote_root_path(remote_path: &str) -> Result<(), CoreError> {
    if remote_path.trim().is_empty() || remote_path.contains('\0') || remote_path.contains('\\') {
        return Err(CoreError::PathNotAllowed {
            path: remote_path.to_owned(),
        });
    }
    if remote_path.starts_with('~') && remote_path != "~" && !remote_path.starts_with("~/") {
        return Err(CoreError::PathNotAllowed {
            path: remote_path.to_owned(),
        });
    }
    let rest = if remote_path == "~" {
        ""
    } else if let Some(after) = remote_path.strip_prefix("~/") {
        after
    } else if let Some(after) = remote_path.strip_prefix('/') {
        after
    } else {
        remote_path
    };
    if rest.split('/').any(|seg| seg == "." || seg == "..") {
        return Err(CoreError::PathNotAllowed {
            path: remote_path.to_owned(),
        });
    }
    Ok(())
}

pub(super) fn resolve_expected_root(home: &str, remote_path: &str) -> Result<PathBuf, CoreError> {
    validate_remote_root_path(remote_path)?;
    if remote_path == "~" {
        return Ok(PathBuf::from(home));
    }
    let (mut base, rest) = if let Some(after) = remote_path.strip_prefix("~/") {
        (PathBuf::from(home), after)
    } else if let Some(after) = remote_path.strip_prefix('/') {
        (PathBuf::from("/"), after)
    } else {
        (PathBuf::from(home), remote_path)
    };
    for segment in rest.split('/').filter(|s| !s.is_empty()) {
        base.push(segment);
    }
    Ok(base)
}

pub(super) fn validate_library_rel_path(rel_path: &str) -> Result<bool, CoreError> {
    if rel_path.is_empty()
        || rel_path.starts_with('/')
        || rel_path.contains('\0')
        || rel_path.contains('\\')
    {
        return Err(CoreError::PathNotAllowed {
            path: rel_path.to_owned(),
        });
    }
    let parts: Vec<&str> = rel_path.split('/').collect();
    if parts
        .iter()
        .any(|p| p.is_empty() || *p == "." || *p == "..")
    {
        return Err(CoreError::PathNotAllowed {
            path: rel_path.to_owned(),
        });
    }
    match parts.as_slice() {
        ["mcps", filename] => {
            if let Some(slug) = filename.strip_suffix(".json")
                && is_valid_slug(slug)
            {
                return Ok(false);
            }
        }
        ["rules", filename] => {
            if let Some(slug) = filename.strip_suffix(".md")
                && is_valid_slug(slug)
            {
                return Ok(false);
            }
        }
        ["settings", filename] => {
            if let Some(slug) = filename.strip_suffix(".json")
                && is_valid_slug(slug)
            {
                return Ok(false);
            }
        }
        ["settings", agent, filename]
            if matches!(*agent, "claude-code" | "codex" | "antigravity") =>
        {
            if let Some(slug) = filename
                .strip_suffix(".json")
                .or_else(|| filename.strip_suffix(".toml"))
                && is_valid_slug(slug)
            {
                return Ok(false);
            }
        }
        ["skills", slug, "SKILL.md"] if is_valid_slug(slug) => {
            return Ok(true);
        }
        _ => {}
    }
    Err(CoreError::PathNotAllowed {
        path: rel_path.to_owned(),
    })
}

pub(super) fn validate_sync_target_args(
    category: ConfigCategory,
    slug: &str,
) -> Result<(), CoreError> {
    if slug.contains('\0')
        || slug.contains('\\')
        || slug.contains('/')
        || slug == "."
        || slug == ".."
    {
        return Err(CoreError::PathNotAllowed {
            path: slug.to_owned(),
        });
    }
    if category == ConfigCategory::Skills {
        validate_slug(slug)?;
    }
    Ok(())
}

pub(super) fn allowed_sync_target_paths(
    home: &str,
    agent: AgentKind,
    category: ConfigCategory,
    slug: &str,
) -> Result<Vec<PathBuf>, CoreError> {
    validate_sync_target_args(category, slug)?;
    let home_path = Path::new(home);
    let paths = match (agent, category) {
        (AgentKind::ClaudeCode, ConfigCategory::Mcps) => vec![home_path.join(".claude.json")],
        (AgentKind::ClaudeCode, ConfigCategory::Settings) => {
            vec![home_path.join(".claude/settings.json")]
        }
        (AgentKind::ClaudeCode, ConfigCategory::Rules) => {
            vec![home_path.join(".claude/CLAUDE.md")]
        }
        (AgentKind::ClaudeCode, ConfigCategory::Skills) => {
            vec![home_path.join(format!(".claude/skills/{slug}/SKILL.md"))]
        }
        (AgentKind::Codex, ConfigCategory::Mcps | ConfigCategory::Settings) => {
            vec![home_path.join(".codex/config.toml")]
        }
        (AgentKind::Codex, ConfigCategory::Rules) => vec![home_path.join(".codex/AGENTS.md")],
        (AgentKind::Codex, ConfigCategory::Skills) => {
            vec![home_path.join(format!(".codex/skills/{slug}/SKILL.md"))]
        }
        (AgentKind::Antigravity, ConfigCategory::Mcps) => {
            vec![home_path.join(".gemini/config/mcp_config.json")]
        }
        (AgentKind::Antigravity, ConfigCategory::Settings) => vec![
            home_path.join(".gemini/config/config.json"),
            home_path.join(".gemini/settings.json"),
        ],
        (AgentKind::Antigravity, ConfigCategory::Rules) => {
            vec![home_path.join(".gemini/GEMINI.md")]
        }
        (AgentKind::Antigravity, ConfigCategory::Skills) => {
            vec![home_path.join(format!(".gemini/config/skills/{slug}/SKILL.md"))]
        }
    };
    Ok(paths)
}
