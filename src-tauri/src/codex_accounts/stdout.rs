//! Forwards the Codex app-server stdout to the request loop, one JSON message per item.

use std::{io::BufRead, sync::mpsc::Sender};

use serde_json::Value;

/// Sends each JSON line as `Some`, skipping lines that are not JSON, and a final `None` at end of input.
pub(super) fn forward_json_lines(input: impl BufRead, sender: &Sender<Option<Value>>) {
    for line in input.lines() {
        let Ok(line) = line else { break };
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if sender.send(Some(message)).is_err() {
            return;
        }
    }
    let _ = sender.send(None);
}

#[cfg(test)]
mod tests {
    use std::{io::Cursor, sync::mpsc};

    use serde_json::json;

    use super::*;

    #[test]
    fn non_json_lines_are_skipped_and_end_of_input_is_the_only_none() {
        let input = Cursor::new("warning: starting\n{\"id\":1,\"result\":{}}\n\nnot json\n");
        let (sender, receiver) = mpsc::channel();

        forward_json_lines(input, &sender);

        assert_eq!(
            receiver.try_recv(),
            Ok(Some(json!({"id": 1, "result": {}})))
        );
        assert_eq!(receiver.try_recv(), Ok(None));
        assert!(receiver.try_recv().is_err());
    }
}
