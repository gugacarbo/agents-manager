//! Managed blocks: each synced rule owns one block, delimited by HTML comments,
//! of a shared instructions file. Everything outside the blocks is the user's
//! and is spliced back byte for byte. Markers that cannot be paired without
//! guessing are an error.
use super::io;
use crate::error::CoreError;
use std::borrow::Cow;

const MARKER: &str = "agents-manager:rule";
const BOM: char = '\u{feff}';

struct Block {
    id: String,
    start: usize,
    body_start: usize,
    body_end: usize,
    /// End of the end marker, before and after its line terminator.
    end: usize,
    end_with_eol: usize,
}

fn is_marker(line: &str) -> bool {
    line.trim_start_matches(BOM)
        .trim_start()
        .strip_prefix("<!--")
        .is_some_and(|rest| rest.trim_start().starts_with(MARKER))
}

/// Whether any line of `text` would be read as a block marker.
pub(super) fn has_marker(text: &str) -> bool {
    text.split(['\n', '\r']).any(is_marker)
}

/// `(id, is_start)` of an exact marker line.
fn marker(line: &str) -> Option<(&str, bool)> {
    let inner = line
        .strip_prefix("<!-- ")?
        .strip_prefix(MARKER)?
        .strip_prefix(' ')?
        .strip_suffix(" -->")?;
    let (id, kind) = inner.split_once(' ')?;
    let is_start = match kind {
        "start" => true,
        "end" => false,
        _ => return None,
    };
    (!id.is_empty() && !id.contains(char::is_whitespace)).then_some((id, is_start))
}

fn parse(content: &str, path: &str) -> Result<Vec<Block>, CoreError> {
    let malformed = |line: usize| CoreError::MalformedRuleMarkers {
        path: path.to_owned(),
        line: u32::try_from(line).unwrap_or(u32::MAX),
    };
    let mut blocks: Vec<Block> = Vec::new();
    // Id, offset, body offset and line number of the block still open.
    let mut open: Option<(&str, usize, usize, usize)> = None;
    let mut offset = 0;
    for (index, raw) in content.split_inclusive('\n').enumerate() {
        let number = index + 1;
        let line_start = offset;
        offset += raw.len();
        let mut line = raw.strip_suffix('\n').unwrap_or(raw);
        line = line.strip_suffix('\r').unwrap_or(line);
        let mut start = line_start;
        if index == 0
            && let Some(rest) = line.strip_prefix(BOM)
        {
            line = rest;
            start += BOM.len_utf8();
        }
        if !is_marker(line) {
            continue;
        }
        let (id, is_start) = marker(line).ok_or_else(|| malformed(number))?;
        match (open, is_start) {
            (None, true) if blocks.iter().all(|block| block.id != id) => {
                open = Some((id, start, offset, number));
            }
            (Some((opened, block_start, body_start, _)), false) if opened == id => {
                blocks.push(Block {
                    id: id.to_owned(),
                    start: block_start,
                    body_start,
                    body_end: line_start,
                    end: start + line.len(),
                    end_with_eol: offset,
                });
                open = None;
            }
            _ => return Err(malformed(number)),
        }
    }
    match open {
        Some((.., number)) => Err(malformed(number)),
        None => Ok(blocks),
    }
}

/// The body a rule source has inside its block, with LF line endings.
pub(super) fn render_body(source: &str) -> Result<String, CoreError> {
    let mut body = source.trim_start_matches(BOM).replace("\r\n", "\n");
    if has_marker(&body) {
        return Err(CoreError::RuleContentHasMarker);
    }
    if !body.is_empty() && !body.ends_with('\n') {
        body.push('\n');
    }
    Ok(body)
}

/// The body of the block of `id`, with LF line endings.
pub(super) fn block_body(content: &str, id: &str, path: &str) -> Result<Option<String>, CoreError> {
    Ok(parse(content, path)?
        .iter()
        .find(|block| block.id == id)
        .map(|block| content[block.body_start..block.body_end].replace("\r\n", "\n")))
}

/// `current` with the block of `id` holding `source`: replaced in place, or
/// appended.
pub(super) fn upsert(
    current: &str,
    id: &str,
    source: &str,
    path: &str,
) -> Result<String, CoreError> {
    if id.is_empty() || id.contains(char::is_whitespace) {
        return Err(io("library item id cannot name a block"));
    }
    let blocks = parse(current, path)?;
    let eol = if current.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let body = render_body(source)?.replace('\n', eol);
    let block = format!("<!-- {MARKER} {id} start -->{eol}{body}<!-- {MARKER} {id} end -->");
    Ok(match blocks.iter().find(|found| found.id == id) {
        Some(found) => [&current[..found.start], &block, &current[found.end..]].concat(),
        None if current.trim_start_matches(BOM).is_empty() || current.ends_with('\n') => {
            [current, &block, eol].concat()
        }
        // A file without a final newline stays without one.
        None => [current, eol, &block].concat(),
    })
}

fn cut(content: &str, block: &Block) -> String {
    let mut head = &content[..block.start];
    // An unterminated last block was appended after a line break of its own.
    if block.end == block.end_with_eol
        && let Some(rest) = head.strip_suffix('\n')
    {
        head = rest.strip_suffix('\r').unwrap_or(rest);
    }
    [head, &content[block.end_with_eol..]].concat()
}

/// `current` without the block of `id`; `None` when it has no such block.
pub fn remove_rule_block(current: &str, id: &str, path: &str) -> Result<Option<String>, CoreError> {
    Ok(parse(current, path)?
        .iter()
        .find(|block| block.id == id)
        .map(|block| cut(current, block)))
}

/// The part of a rules file that can be imported: the text outside managed
/// blocks. `None` when the file holds blocks and nothing else.
pub fn importable_rule_content<'a>(
    content: &'a str,
    path: &str,
) -> Result<Option<Cow<'a, str>>, CoreError> {
    let blocks = parse(content, path)?;
    if blocks.is_empty() {
        return Ok(Some(Cow::Borrowed(content)));
    }
    let rest = blocks
        .iter()
        .rev()
        .fold(content.to_owned(), |text, block| cut(&text, block));
    Ok((!rest.trim_start_matches(BOM).trim().is_empty()).then_some(Cow::Owned(rest)))
}
