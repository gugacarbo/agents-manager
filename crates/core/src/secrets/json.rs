//! Tolerant JSON walk that keeps byte offsets; it also reads unfinished drafts.
use super::{Block, Scan};

const MAX_DEPTH: usize = 128;

pub(super) fn walk(scan: &mut Scan<'_>) {
    let mut pos = 0;
    while pos < scan.content.len() {
        pos = value(scan, pos, "", Block::Plain, 0).max(pos + 1);
    }
}

/// Skips whitespace, separators left to the caller, and JSONC comments.
fn skip(content: &str, mut pos: usize) -> usize {
    let bytes = content.as_bytes();
    loop {
        match (bytes.get(pos), bytes.get(pos + 1)) {
            (Some(b), _) if b.is_ascii_whitespace() => pos += 1,
            (Some(b'/'), Some(b'/')) => {
                while bytes.get(pos).is_some_and(|b| *b != b'\n') {
                    pos += 1;
                }
            }
            (Some(b'/'), Some(b'*')) => {
                pos += 2;
                while pos < bytes.len() && !bytes[pos..].starts_with(b"*/") {
                    pos += 1;
                }
                pos += 2;
            }
            _ => return pos,
        }
    }
}

/// Returns the inner range of the string opening at `pos` and the next offset.
fn string(content: &str, pos: usize) -> (usize, usize, usize) {
    let bytes = content.as_bytes();
    let start = pos + 1;
    let mut end = start;
    while let Some(byte) = bytes.get(end) {
        match byte {
            b'"' => return (start, end, end + 1),
            b'\n' => break,
            b'\\' => end += 2,
            _ => end += 1,
        }
    }
    let end = end.min(bytes.len());
    (start, end, end)
}

fn value(scan: &mut Scan<'_>, pos: usize, key: &str, block: Block, depth: usize) -> usize {
    let content = scan.content;
    let bytes = content.as_bytes();
    let mut pos = skip(content, pos);
    match bytes.get(pos) {
        Some(b'{') if depth < MAX_DEPTH => {
            pos += 1;
            loop {
                pos = skip(content, pos);
                match bytes.get(pos) {
                    None => return pos,
                    Some(b'}') => return pos + 1,
                    Some(b'"') => {
                        let (start, end, next) = string(content, pos);
                        let name = content.get(start..end).unwrap_or_default();
                        pos = skip(content, next);
                        if bytes.get(pos) == Some(&b':') {
                            let inner = block.enter(name);
                            pos = value(scan, pos + 1, name, inner, depth + 1);
                        }
                    }
                    Some(_) => pos += 1,
                }
            }
        }
        Some(b'[') if depth < MAX_DEPTH => {
            pos += 1;
            let mut previous: Option<&str> = None;
            loop {
                pos = skip(content, pos);
                match bytes.get(pos) {
                    None => return pos,
                    Some(b']') => return pos + 1,
                    Some(b'}') => return pos,
                    Some(b',') => pos += 1,
                    Some(b'"') => {
                        let (start, end, next) = string(content, pos);
                        scan.element(previous, start, end);
                        scan.scalar(key, block, start, end);
                        previous = content.get(start..end);
                        pos = next;
                    }
                    Some(_) => {
                        previous = None;
                        pos = value(scan, pos, key, block, depth + 1).max(pos + 1);
                    }
                }
            }
        }
        Some(b'"') => {
            let (start, end, next) = string(content, pos);
            scan.scalar(key, block, start, end);
            next
        }
        Some(b) if b.is_ascii_digit() || *b == b'-' => {
            let start = pos;
            while bytes
                .get(pos)
                .is_some_and(|b| b.is_ascii_alphanumeric() || b"+-.".contains(b))
            {
                pos += 1;
            }
            scan.scalar(key, block, start, pos);
            pos
        }
        Some(b'}' | b']') | None => pos,
        Some(_) => pos + 1,
    }
}
