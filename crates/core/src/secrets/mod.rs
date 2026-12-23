//! Literal-secret detection. Well-formed JSON and TOML are walked by a parser
//! (keys, `env`/`headers` blocks, command-line flags); anything else falls back
//! to line patterns. Recognisable credential shapes are matched in every text.
mod json;
mod patterns;
mod toml_walk;

use crate::domain::SecretSpan;

const SENSITIVE_KEYS: [&str; 14] = [
    "token",
    "secret",
    "password",
    "passwd",
    "api_key",
    "api-key",
    "apikey",
    "authorization",
    "credential",
    "cookie",
    "session",
    "dsn",
    "private_key",
    "access_key",
];

fn is_sensitive_key(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    SENSITIVE_KEYS.iter().any(|needle| key.contains(needle))
}

/// `${VAR}` / `$VAR`, optionally after an auth scheme: nothing literal to hide.
fn is_reference(value: &str) -> bool {
    let value = ["Bearer ", "Token ", "Basic "]
        .iter()
        .find_map(|scheme| value.strip_prefix(scheme))
        .unwrap_or(value);
    let Some(rest) = value.strip_prefix('$') else {
        return false;
    };
    let name = rest
        .strip_prefix('{')
        .map_or(Some(rest), |inner| inner.strip_suffix('}'));
    name.is_some_and(|name| {
        !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// Where a value sits in the document.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Block {
    Plain,
    /// Inside `env`/`headers`: every literal value is a secret.
    Secret,
    /// Values are names of environment variables, never secrets.
    Names,
}

impl Block {
    fn enter(self, key: &str) -> Self {
        // A block already inside `env`/`headers` stays secret even when a key
        // happens to be named `env_vars`: its literal values still leak.
        match (self, key.to_ascii_lowercase().as_str()) {
            (Self::Names, _) => Self::Names,
            (Self::Secret, _) => Self::Secret,
            (_, "env_http_headers" | "env_vars") => Self::Names,
            (_, "env" | "headers" | "http_headers") => Self::Secret,
            _ => Self::Plain,
        }
    }
}

struct Scan<'a> {
    content: &'a str,
    spans: Vec<(usize, usize, String)>,
}

impl Scan<'_> {
    fn push(&mut self, start: usize, end: usize, kind: &str) {
        let Some(value) = self.content.get(start..end) else {
            return;
        };
        if !value.is_empty() && !is_reference(value) {
            self.spans.push((start, end, kind.to_ascii_lowercase()));
        }
    }

    /// A string or number stored under `key` (the raw text, without quotes).
    fn scalar(&mut self, key: &str, block: Block, start: usize, end: usize) {
        let key_lower = key.to_ascii_lowercase();
        let named = is_sensitive_key(key)
            && !key_lower.ends_with("_env_var")
            && !key_lower.ends_with("env_key");
        if block == Block::Secret || (block == Block::Plain && named) {
            self.push(start, end, key);
        }
    }

    /// An array element, given the element before it (`--api-key`, `x`).
    fn element(&mut self, previous: Option<&str>, start: usize, end: usize) {
        let Some(value) = self.content.get(start..end) else {
            return;
        };
        if let Some(flag) = previous.filter(|p| patterns::is_secret_flag(p))
            && !value.starts_with('-')
        {
            self.push(start, end, flag.trim_start_matches('-'));
        }
    }

    fn finish(mut self) -> Vec<SecretSpan> {
        self.spans.sort_by_key(|(start, end, _)| (*start, *end));
        let mut merged: Vec<(usize, usize, String)> = Vec::new();
        for span in self.spans {
            match merged.last_mut() {
                Some(last) if span.0 < last.1 => last.1 = last.1.max(span.1),
                _ => merged.push(span),
            }
        }
        merged
            .into_iter()
            .filter_map(|(start, end, kind)| {
                Some(SecretSpan {
                    start_byte: u32::try_from(start).ok()?,
                    end_byte: u32::try_from(end).ok()?,
                    kind,
                })
            })
            .collect()
    }
}

pub fn detect_secrets(content: &str) -> Vec<SecretSpan> {
    let mut scan = Scan {
        content,
        spans: Vec::new(),
    };
    if !toml_walk::walk(&mut scan) {
        let structured = content.trim_start().starts_with(['{', '[']);
        if structured {
            json::walk(&mut scan);
        }
        if !structured || serde_json::from_str::<serde::de::IgnoredAny>(content).is_err() {
            patterns::assignments(&mut scan);
        }
    }
    patterns::values(&mut scan);
    scan.finish()
}
