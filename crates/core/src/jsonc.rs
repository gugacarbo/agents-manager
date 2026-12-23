//! JSON that may carry comments: tolerant reading and in-place rewriting.
use crate::error::CoreError;
use jsonc_parser::{
    ParseOptions,
    cst::{CstArray, CstInputValue, CstNode, CstObject, CstRootNode},
};
use serde_json::{Map, Value};

fn syntax(error: impl ToString) -> CoreError {
    CoreError::SyntaxError {
        message: error.to_string(),
    }
}

/// Blanks out `//` and `/* */` comments, keeping every other byte (and the
/// line numbers of parse errors) where it was.
fn without_comments(content: &str) -> String {
    let mut bytes = content.as_bytes().to_vec();
    let (mut pos, mut in_string) = (0, false);
    while pos < bytes.len() {
        let next = bytes.get(pos + 1).copied();
        let end = match (bytes[pos], next) {
            (b'\\', _) if in_string => {
                pos += 2;
                continue;
            }
            (b'"', _) => {
                in_string = !in_string;
                pos += 1;
                continue;
            }
            (b'/', Some(b'/')) if !in_string => content[pos..]
                .find('\n')
                .map_or(bytes.len(), |end| pos + end),
            // An unterminated block is left alone so parsing refuses it.
            (b'/', Some(b'*')) if !in_string => match content[pos + 2..].find("*/") {
                Some(end) => pos + end + 4,
                None => break,
            },
            _ => {
                pos += 1;
                continue;
            }
        };
        for byte in &mut bytes[pos..end] {
            if !matches!(*byte, b'\n' | b'\r') {
                *byte = b' ';
            }
        }
        pos = end;
    }
    String::from_utf8(bytes).unwrap_or_else(|_| content.to_owned())
}

pub(crate) fn has_comments(content: &str) -> bool {
    without_comments(content) != content
}

/// Strict JSON, except that comments are accepted.
pub(crate) fn parse(content: &str) -> Result<Value, CoreError> {
    serde_json::from_str(&without_comments(content)).map_err(syntax)
}

fn input(value: &Value) -> CstInputValue {
    match value {
        Value::Null => CstInputValue::Null,
        Value::Bool(b) => CstInputValue::Bool(*b),
        Value::Number(n) => CstInputValue::Number(n.to_string()),
        Value::String(s) => CstInputValue::String(s.clone()),
        Value::Array(values) => CstInputValue::Array(values.iter().map(input).collect()),
        Value::Object(map) => {
            CstInputValue::Object(map.iter().map(|(k, v)| (k.clone(), input(v))).collect())
        }
    }
}

/// Rewrites `content` so that it holds `target`, touching only the values that
/// differ: everything else keeps its exact text, order and comments.
pub(crate) fn rewrite(content: &str, target: &Value) -> Result<String, CoreError> {
    let old = parse(content)?;
    let root = CstRootNode::parse(
        content,
        &ParseOptions {
            allow_comments: true,
            ..ParseOptions::default()
        },
    )
    .map_err(syntax)?;
    let (Some(old), Some(new), Some(object)) =
        (old.as_object(), target.as_object(), root.object_value())
    else {
        return Err(syntax("JSON root must be an object"));
    };
    sync_object(&object, old, new);
    let text = root.to_string();
    // The tree edit must produce exactly the requested document.
    if parse(&text)? != *target {
        return Err(CoreError::Serialization {
            message: "in-place JSON edit did not produce the requested document".into(),
        });
    }
    Ok(text)
}

fn sync_object(object: &CstObject, old: &Map<String, Value>, new: &Map<String, Value>) {
    for prop in object.properties() {
        if prop
            .name()
            .and_then(|name| name.decoded_value().ok())
            .is_some_and(|name| !new.contains_key(&name))
        {
            prop.remove();
        }
    }
    for (key, value) in new {
        if old.get(key) == Some(value) {
            continue;
        }
        // With a repeated key, the last one is what parsers read.
        let prop = object.properties().into_iter().rfind(|prop| {
            prop.name()
                .and_then(|name| name.decoded_value().ok())
                .is_some_and(|name| name == *key)
        });
        match prop {
            None => {
                object.append(key, input(value));
            }
            Some(prop) => match (prop.value(), old.get(key)) {
                (Some(node), Some(previous)) if sync_node(&node, previous, value) => {}
                _ => prop.set_value(input(value)),
            },
        }
    }
}

/// Edits a container in place; `false` when the node has to be replaced.
fn sync_node(node: &CstNode, old: &Value, new: &Value) -> bool {
    match (old, new) {
        (Value::Object(old), Value::Object(new)) => node
            .as_object()
            .map(|object| sync_object(&object, old, new))
            .is_some(),
        (Value::Array(old), Value::Array(new)) => node
            .as_array()
            .is_some_and(|array| sync_array(&array, old, new)),
        _ => false,
    }
}

fn sync_array(array: &CstArray, old: &[Value], new: &[Value]) -> bool {
    if old.len() == new.len() {
        for (index, (previous, value)) in old.iter().zip(new).enumerate() {
            if previous == value {
                continue;
            }
            let Some(node) = array.elements().into_iter().nth(index) else {
                return false;
            };
            if !sync_node(&node, previous, value) {
                array.insert(index, input(value));
                node.remove();
            }
        }
        return true;
    }
    // Different length: drop the elements that are gone, then insert the new
    // ones. A reorder falls back to replacing the whole list.
    let mut unmatched: Vec<&Value> = new.iter().collect();
    let kept: Vec<bool> = old
        .iter()
        .map(|item| {
            let found = unmatched.iter().position(|other| *other == item);
            found.map(|index| unmatched.remove(index)).is_some()
        })
        .collect();
    let mut remaining = new.iter();
    let in_order = old
        .iter()
        .zip(&kept)
        .filter(|(_, keep)| **keep)
        .all(|(item, _)| remaining.any(|other| other == item));
    if !in_order {
        return false;
    }
    for (node, keep) in array.elements().into_iter().zip(&kept) {
        if !keep {
            node.remove();
        }
    }
    let mut survivors = old
        .iter()
        .zip(&kept)
        .filter(|(_, keep)| **keep)
        .map(|(item, _)| item)
        .peekable();
    for (index, value) in new.iter().enumerate() {
        if survivors.peek() == Some(&value) {
            survivors.next();
        } else {
            array.insert(index, input(value));
        }
    }
    true
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;

    const SOURCE: &str = r#"{
  // keep me
  "big": 12345678901234567890123,
  "args": ["-y", "pkg"],
  "float": 1.50,
  "mcpServers": {
    "a": { "command": "x", "args": ["1"] }, /* trailing */
    "b": { "command": "y" }
  },
  "url": "http://host//path"
}
"#;

    #[test]
    fn untouched_text_survives_an_edit() {
        let mut target = parse(SOURCE).unwrap();
        target["mcpServers"]["b"]["command"] = json!("z");
        let out = rewrite(SOURCE, &target).unwrap();
        assert_eq!(
            out,
            SOURCE.replace(r#""command": "y""#, r#""command": "z""#)
        );
    }

    #[test]
    fn adds_and_removes_keys_and_items() {
        let mut target = parse(SOURCE).unwrap();
        target["mcpServers"].as_object_mut().unwrap().remove("b");
        target["mcpServers"]["c"] = json!({"command": "new"});
        target["args"] = json!(["pkg", "--flag"]);
        let out = rewrite(SOURCE, &target).unwrap();
        for kept in [
            "// keep me",
            "12345678901234567890123",
            "1.50",
            "/* trailing */",
            r#""args": ["pkg", "--flag"]"#,
            r#"{ "command": "x", "args": ["1"] }"#,
        ] {
            assert!(out.contains(kept), "{kept} missing in {out}");
        }
        assert_eq!(parse(&out).unwrap(), target);
    }

    #[test]
    fn fills_an_empty_document_and_refuses_broken_ones() {
        let out = rewrite("{}\n", &json!({"mcpServers": {"a": {"command": "x"}}})).unwrap();
        assert!(out.contains("\n  \"mcpServers\": {\n"), "{out}");
        for broken in ["{\"a\":1,}", "{'a':1}", "{\"a\":1} /* open", "{\"a\""] {
            assert!(parse(broken).is_err(), "{broken}");
        }
        assert!(!has_comments(r#"{"u":"http://x","g":"a/*b"}"#));
    }
}
