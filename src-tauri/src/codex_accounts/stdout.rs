//! Forwards the Codex app-server stdout to the request loop, one JSON message per item.

use std::{
    io::{BufRead, Read},
    sync::mpsc::SyncSender,
};

use serde_json::Value;

/// Longest accepted line, newline included; app-server responses are a few kilobytes.
pub(super) const MAX_LINE_BYTES: u64 = 1024 * 1024;
/// Messages waiting to be read before the reader stops draining the pipe.
pub(super) const QUEUE_CAPACITY: usize = 64;

/// Sends each JSON line as `Some`, skipping lines that are not JSON, and a final
/// `None` at end of input or at a line longer than [`MAX_LINE_BYTES`].
pub(super) fn forward_json_lines(mut input: impl BufRead, sender: &SyncSender<Option<Value>>) {
    let mut line = Vec::new();
    loop {
        line.clear();
        let limited = (&mut input)
            .take(MAX_LINE_BYTES + 1)
            .read_until(b'\n', &mut line);
        if !matches!(limited, Ok(read) if read > 0 && read as u64 <= MAX_LINE_BYTES) {
            break;
        }
        let Ok(message) = serde_json::from_slice::<Value>(&line) else {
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
        let (sender, receiver) = mpsc::sync_channel(QUEUE_CAPACITY);

        forward_json_lines(input, &sender);

        assert_eq!(
            receiver.try_recv(),
            Ok(Some(json!({"id": 1, "result": {}})))
        );
        assert_eq!(receiver.try_recv(), Ok(None));
        assert!(receiver.try_recv().is_err());
    }

    #[test]
    fn an_oversized_line_ends_the_stream_without_being_buffered() {
        let mut bytes = vec![b'x'; MAX_LINE_BYTES as usize * 2];
        bytes.extend_from_slice(b"\n{\"id\":1}\n");
        let mut input = Cursor::new(bytes);
        let (sender, receiver) = mpsc::sync_channel(QUEUE_CAPACITY);

        forward_json_lines(&mut input, &sender);

        assert_eq!(receiver.try_recv(), Ok(None));
        assert!(receiver.try_recv().is_err());
        assert_eq!(input.position(), MAX_LINE_BYTES + 1);
    }
}
