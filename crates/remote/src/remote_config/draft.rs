//! Validation of a draft remote config document before it is written.
use agents_manager_core::{
    domain::{RemoteConfigDocument, RemoteConfigId},
    error::CoreError,
};

/// Minimal JSON scanner rejecting duplicate keys in any object. `serde_json`
/// silently keeps the last duplicate, while the remote Python writer stores
/// the raw text — a duplicated `"projects"` key must not slip through.
fn reject_duplicate_json_keys(content: &str) -> Result<(), CoreError> {
    struct Scanner<'a> {
        chars: std::iter::Peekable<std::str::Chars<'a>>,
    }
    impl<'a> Scanner<'a> {
        fn skip_ws(&mut self) {
            while matches!(self.chars.peek(), Some(c) if c.is_whitespace()) {
                self.chars.next();
            }
        }
        fn parse_string(&mut self) -> Option<String> {
            if self.chars.next()? != '"' {
                return None;
            }
            let mut out = String::new();
            loop {
                match self.chars.next()? {
                    '"' => return Some(out),
                    '\\' => match self.chars.next()? {
                        'n' => out.push('\n'),
                        't' => out.push('\t'),
                        'r' => out.push('\r'),
                        'b' => out.push('\u{8}'),
                        'f' => out.push('\u{c}'),
                        '/' => out.push('/'),
                        '\\' => out.push('\\'),
                        '"' => out.push('"'),
                        'u' => {
                            let read_hex4 =
                                |chars: &mut std::iter::Peekable<std::str::Chars<'a>>| {
                                    let mut code = 0u32;
                                    for _ in 0..4 {
                                        code = code * 16 + chars.next()?.to_digit(16)?;
                                    }
                                    Some(code)
                                };
                            let code = read_hex4(&mut self.chars)?;
                            if (0xD800..0xDC00).contains(&code) {
                                // High surrogate: valid JSON pairs it with a
                                // following \uDC00-\uDFFF escape; combine the
                                // pair into the scalar it encodes.
                                if self.chars.next()? != '\\' || self.chars.next()? != 'u' {
                                    return None;
                                }
                                let low = read_hex4(&mut self.chars)?;
                                if !(0xDC00..0xE000).contains(&low) {
                                    return None;
                                }
                                let scalar = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                                out.push(char::from_u32(scalar)?);
                            } else if (0xDC00..0xE000).contains(&code) {
                                // Lone low surrogate: not a valid scalar.
                                return None;
                            } else {
                                out.push(char::from_u32(code)?);
                            }
                        }
                        _ => return None,
                    },
                    other => out.push(other),
                }
            }
        }
        fn parse_value(&mut self) -> Option<()> {
            self.skip_ws();
            match self.chars.peek()? {
                '{' => {
                    self.chars.next();
                    let mut keys = std::collections::HashSet::new();
                    self.skip_ws();
                    if self.chars.peek() == Some(&'}') {
                        self.chars.next();
                        return Some(());
                    }
                    loop {
                        self.skip_ws();
                        let key = self.parse_string()?;
                        if !keys.insert(key) {
                            return None;
                        }
                        self.skip_ws();
                        if self.chars.next()? != ':' {
                            return None;
                        }
                        self.parse_value()?;
                        self.skip_ws();
                        match self.chars.next()? {
                            ',' => continue,
                            '}' => return Some(()),
                            _ => return None,
                        }
                    }
                }
                '[' => {
                    self.chars.next();
                    self.skip_ws();
                    if self.chars.peek() == Some(&']') {
                        self.chars.next();
                        return Some(());
                    }
                    loop {
                        self.parse_value()?;
                        self.skip_ws();
                        match self.chars.next()? {
                            ',' => continue,
                            ']' => return Some(()),
                            _ => return None,
                        }
                    }
                }
                '"' => {
                    self.parse_string()?;
                    Some(())
                }
                _ => {
                    // Number / true / false / null: consume to a delimiter.
                    while matches!(self.chars.peek(), Some(c) if !c.is_whitespace() && !matches!(c, ',' | '}' | ']'))
                    {
                        self.chars.next();
                    }
                    Some(())
                }
            }
        }
    }
    let mut scanner = Scanner {
        chars: content.chars().peekable(),
    };
    // Content was already parsed successfully by serde_json before this runs;
    // a scanner failure here means malformed input, reported the same way.
    scanner.parse_value().ok_or_else(|| CoreError::SyntaxError {
        message: "Duplicate or malformed JSON keys in draft.".into(),
    })
}

pub fn validate_draft(doc: &RemoteConfigDocument, content: &str) -> Result<(), CoreError> {
    match doc.entry.format {
        agents_manager_core::domain::ConfigFormat::Json => {
            let value: serde_json::Value =
                serde_json::from_str(content).map_err(|e| CoreError::SyntaxError {
                    message: e.to_string(),
                })?;
            if matches!(
                doc.entry.id,
                RemoteConfigId::ClaudeHome | RemoteConfigId::ClaudeNested
            ) {
                // The protected-field comparison below is value-based
                // (last-duplicate-wins in serde); reject duplicate keys so
                // the textual remote write cannot disagree with it.
                reject_duplicate_json_keys(content)?;
            }
            if matches!(
                doc.entry.id,
                RemoteConfigId::ClaudeHome | RemoteConfigId::ClaudeNested
            ) {
                let old: serde_json::Value =
                    serde_json::from_str(&doc.content).map_err(|e| CoreError::SyntaxError {
                        message: e.to_string(),
                    })?;
                if old.get("projects") != value.get("projects") {
                    return Err(CoreError::ProtectedField);
                }
            }
        }
        agents_manager_core::domain::ConfigFormat::Toml => {
            content
                .parse::<toml::Table>()
                .map_err(|e| CoreError::SyntaxError {
                    message: e.to_string(),
                })?;
        }
        _ => {
            return Err(CoreError::PathNotAllowed {
                path: doc.path.clone(),
            });
        }
    }
    Ok(())
}
