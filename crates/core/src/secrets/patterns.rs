//! Text patterns: the fallback for non-structured content and the checks that
//! apply to any text (credential shapes, URLs, inline flags).
use super::{Block, Scan, is_sensitive_key};
use regex::Regex;

const SECRET_WORDS: &str =
    r"(?:token|secret|password|passwd|api[-_]?key|apikey|access[-_]?key|private[-_]?key)";

pub(super) fn is_secret_flag(argument: &str) -> bool {
    argument.starts_with('-')
        && !argument.contains('=')
        && is_sensitive_key(argument)
        && !argument.ends_with("-file")
        && !argument.ends_with("-env-var")
}

fn capture_all(scan: &mut Scan<'_>, pattern: &str, kind: &str) {
    let Ok(regex) = Regex::new(pattern) else {
        return;
    };
    let content = scan.content;
    for found in regex.captures_iter(content) {
        if let Some(value) = found.name("value") {
            scan.push(value.start(), value.end(), kind);
        }
    }
}

pub(super) fn values(scan: &mut Scan<'_>) {
    capture_all(
        scan,
        r"\b(?P<value>(?:gh[pousr]_|github_pat_|glpat-)[A-Za-z0-9_-]{16,}|sk-[A-Za-z0-9_-]{16,}|xox[abprs]-[A-Za-z0-9-]{10,}|AKIA[0-9A-Z]{16}|AIza[0-9A-Za-z_-]{30,})",
        "credential",
    );
    capture_all(
        scan,
        &format!(r#"(?i)[?&][a-z0-9_-]*(?:{SECRET_WORDS}|key)=(?P<value>[^&#\s"']+)"#),
        "url-parameter",
    );
    capture_all(
        scan,
        r#"://[^/\s"':@]+:(?P<value>[^/\s"'@]+)@"#,
        "url-password",
    );
    capture_all(
        scan,
        &format!(r#"(?i)--[a-z0-9-]*{SECRET_WORDS}=(?P<value>[^\s"']+)"#),
        "flag",
    );
    capture_all(
        scan,
        r#"(?i)\b(?:authorization|x-api-key)\s*:\s*(?P<value>(?:bearer |token |basic )?[^\s"'\\]{8,})["']"#,
        "header",
    );
}

/// `key = value` lines, plus `env`/`headers` objects and sections.
pub(super) fn assignments(scan: &mut Scan<'_>) {
    let Ok(assignments) = Regex::new(
        r#"(?i)["']?([a-z0-9_.-]+)["']?\s*[:=]\s*(?:"((?:\\.|[^"\\\r\n])*)"|'([^'\r\n]*)'|([^\s#"'\[\{,\]]+))"#,
    ) else {
        return;
    };
    let Ok(objects) = Regex::new(
        r#"(?i)["']?(?:env|headers|http_headers)["']?\s*[:=]\s*\{((?:\$\{[^{}]*\}|[^{}])*)\}"#,
    ) else {
        return;
    };
    let Ok(sections) = Regex::new(
        r"(?im)^\s*\[(?:[^\]\r\n]*[.])?(?:env|headers|http_headers)\][ \t]*(?:#.*)?\r?$",
    ) else {
        return;
    };
    let Ok(any_section) = Regex::new(r"(?m)^\s*\[[^\]\r\n]+\][ \t]*(?:#.*)?\r?$") else {
        return;
    };
    let content = scan.content;
    let mut blocks: Vec<(usize, usize)> = objects
        .captures_iter(content)
        .filter_map(|c| c.get(1).map(|m| (m.start(), m.end())))
        .collect();
    for section in sections.find_iter(content) {
        let end = any_section
            .find_at(content, section.end())
            .map_or(content.len(), |m| m.start());
        blocks.push((section.end(), end));
    }
    for capture in assignments.captures_iter(content) {
        let (Some(key), Some(value)) = (
            capture.get(1),
            capture
                .get(2)
                .or_else(|| capture.get(3))
                .or_else(|| capture.get(4)),
        ) else {
            continue;
        };
        let inside = blocks
            .iter()
            .any(|(start, end)| value.start() >= *start && value.end() <= *end);
        let block = if inside { Block::Secret } else { Block::Plain };
        scan.scalar(key.as_str(), block, value.start(), value.end());
    }
}
