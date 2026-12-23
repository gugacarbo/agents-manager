//! TOML walk over the parser's own spans.
use super::{Block, Scan};
use toml_edit::{ImDocument, Item, TableLike, Value};

/// Returns false when the text is not valid TOML.
pub(super) fn walk(scan: &mut Scan<'_>) -> bool {
    let Ok(document) = ImDocument::parse(scan.content.to_owned()) else {
        return false;
    };
    table(scan, document.as_table(), Block::Plain);
    true
}

fn table(scan: &mut Scan<'_>, entries: &dyn TableLike, block: Block) {
    for (key, item) in entries.iter() {
        let inner = block.enter(key);
        match item {
            Item::Value(found) => value(scan, key, found, inner),
            Item::Table(child) => table(scan, child, inner),
            Item::ArrayOfTables(array) => {
                for child in array.iter() {
                    table(scan, child, inner);
                }
            }
            Item::None => {}
        }
    }
}

/// The value's range without its quotes.
fn range(content: &str, found: &Value) -> Option<(usize, usize)> {
    let span = found.span()?;
    let raw = content.get(span.clone())?;
    let quote = ["\"\"\"", "'''", "\"", "'"]
        .into_iter()
        .find(|q| raw.starts_with(q))
        .map_or(0, str::len);
    Some((span.start + quote, span.end.saturating_sub(quote)))
}

fn value(scan: &mut Scan<'_>, key: &str, found: &Value, block: Block) {
    match found {
        Value::InlineTable(child) => table(scan, child, block),
        Value::Array(array) => {
            let mut previous: Option<String> = None;
            for element in array.iter() {
                if let (Some(_), Some((start, end))) =
                    (element.as_str(), range(scan.content, element))
                {
                    scan.element(previous.as_deref(), start, end);
                }
                value(scan, key, element, block);
                previous = element.as_str().map(ToOwned::to_owned);
            }
        }
        Value::Boolean(_) => {}
        _ => {
            if let Some((start, end)) = range(scan.content, found) {
                scan.scalar(key, block, start, end);
            }
        }
    }
}
