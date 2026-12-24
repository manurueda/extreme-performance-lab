//! Events as the Messages API sends them (`text/event-stream`), written and read.

use serde_json::{Value, json};

/// The largest event that we put together before giving up on whoever sends it.
pub const LARGEST: usize = 16 << 20;

/// One event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    /// Its name. `message` if it has none.
    pub name: String,
    /// What it carries: its `data` lines, joined.
    pub data: String,
}

/// An event is larger than [`LARGEST`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooLarge;

/// Puts events together from pieces that are cut anywhere.
#[derive(Debug, Default)]
pub struct Parser {
    line: Vec<u8>,
    name: String,
    data: String,
    has_data: bool,
    /// The last byte was a carriage return, so a line feed that comes now belongs to it.
    after_return: bool,
    begun: bool,
}

impl Parser {
    /// Takes the next piece, and gives the events that end in it.
    pub fn push(&mut self, piece: &[u8]) -> Result<Vec<Event>, TooLarge> {
        let mut events = Vec::new();
        let mut rest = piece;
        while !rest.is_empty() {
            if std::mem::take(&mut self.after_return) && rest[0] == b'\n' {
                rest = &rest[1..];
                continue;
            }
            let end = rest.iter().position(|byte| matches!(byte, b'\n' | b'\r'));
            let (more, ended) = rest.split_at(end.unwrap_or(rest.len()));
            if self.line.len() + self.data.len() + more.len() > LARGEST {
                return Err(TooLarge);
            }
            self.line.extend_from_slice(more);
            if let Some((last, after)) = ended.split_first() {
                self.after_return = *last == b'\r';
                rest = after;
                events.extend(self.end_line());
            } else {
                rest = ended;
            }
        }
        Ok(events)
    }

    fn end_line(&mut self) -> Option<Event> {
        let mut line = std::mem::take(&mut self.line);
        if !std::mem::replace(&mut self.begun, true) && line.starts_with(b"\xef\xbb\xbf") {
            line.drain(..3);
        }
        if line.is_empty() {
            let name = std::mem::take(&mut self.name);
            let data = std::mem::take(&mut self.data);
            let name = if name.is_empty() { "message".to_owned() } else { name };
            return std::mem::take(&mut self.has_data).then_some(Event { name, data });
        }
        let text = String::from_utf8_lossy(&line);
        let (field, value) = text.split_once(':').unwrap_or((&text, ""));
        let value = value.strip_prefix(' ').unwrap_or(value);
        match field {
            "event" => value.clone_into(&mut self.name),
            "data" => {
                if std::mem::replace(&mut self.has_data, true) {
                    self.data.push('\n');
                }
                self.data.push_str(value);
            }
            // A line that begins with a colon is only there to keep the connection busy.
            _ => {}
        }
        // The room that it had is kept for the next line.
        line.clear();
        self.line = line;
        None
    }
}

/// Writes one event.
pub fn write(name: &str, data: &Value) -> Vec<u8> {
    format!("event: {name}\ndata: {data}\n\n").into_bytes()
}

/// The events of an answer of the Messages API with one block of text, a piece of it for each of these sizes.
pub fn answer(sizes: impl IntoIterator<Item = usize>) -> impl Iterator<Item = (&'static str, Value)> {
    let usage =
        json!({"input_tokens": 25, "cache_creation_input_tokens": 0, "cache_read_input_tokens": 0, "output_tokens": 1});
    let before = [
        (
            "message_start",
            json!({"type": "message_start", "message": {"id": "msg_local", "type": "message", "role": "assistant",
                "model": "none", "content": [], "stop_reason": null, "stop_sequence": null, "usage": usage}}),
        ),
        (
            "content_block_start",
            json!({"type": "content_block_start", "index": 0, "content_block": {"type": "text", "text": ""}}),
        ),
        ("ping", json!({"type": "ping"})),
    ];
    let after = [
        ("content_block_stop", json!({"type": "content_block_stop", "index": 0})),
        (
            "message_delta",
            json!({"type": "message_delta", "delta": {"stop_reason": "end_turn", "stop_sequence": null},
                "usage": {"output_tokens": 15}}),
        ),
        ("message_stop", json!({"type": "message_stop"})),
    ];
    let pieces = sizes.into_iter().map(|size| {
        let text = "a word and \"another\"\n".chars().cycle().take(size).collect::<String>();
        let delta = json!({"type": "text_delta", "text": text});
        ("content_block_delta", json!({"type": "content_block_delta", "index": 0, "delta": delta}))
    });
    before.into_iter().chain(pieces).chain(after)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn all(text: &[u8]) -> Vec<(String, String)> {
        let events = Parser::default().push(text).unwrap();
        events.into_iter().map(|event| (event.name, event.data)).collect()
    }

    fn pair(name: &str, data: &str) -> (String, String) {
        (name.to_owned(), data.to_owned())
    }

    #[test]
    fn lines_are_read_as_the_standard_says() {
        // The examples of the standard, and the three ways to end a line.
        assert_eq!(
            all(b": test\n\ndata: first\nid: 1\n\ndata:second\n\ndata:  third\n\ndata: cut"),
            [pair("message", "first"), pair("message", "second"), pair("message", " third"),]
        );
        assert_eq!(all(b"data\n\ndata\ndata\n\n"), [pair("message", ""), pair("message", "\n")]);
        assert_eq!(
            all(b"\xef\xbb\xbfevent: a\r\ndata: 1\r\ndata: 2\r\n\r\nevent: b\r\rdata: 3\r\r"),
            [pair("a", "1\n2"), pair("message", "3"),]
        );
    }

    #[test]
    fn whoever_never_ends_an_event_is_left() {
        let mut parser = Parser::default();
        let piece = vec![b'x'; 1 << 20];
        let failed = (0..20).find(|_| parser.push(&piece).is_err());
        assert_eq!(failed, Some(16));
    }

    #[test]
    fn an_answer_has_all_that_an_answer_has() {
        let names: Vec<_> = answer([3, 5]).map(|(name, data)| (name, data["type"].clone())).collect();
        assert!(names.iter().all(|(name, kind)| kind == name));
        assert_eq!(names.len(), 8);
        let text: Vec<_> = answer([3, 5]).filter_map(|(_, data)| Some(data["delta"]["text"].as_str()?.len())).collect();
        assert_eq!(text, [3, 5]);
    }

    proptest! {
        #[test]
        fn it_does_not_matter_where_it_is_cut(
            text in "(event: [a-c]{0,3}|data: ?[a-z\"é]{0,6}|: x|data)?(\n|\r|\r\n){1,2}".prop_map(|line| line.repeat(3)),
            more in proptest::collection::vec(any::<u8>(), 0..80),
            cuts in proptest::collection::vec(0_usize..400, 0..8),
        ) {
            let mut whole = text.into_bytes();
            whole.extend_from_slice(&more);
            let mut cuts: Vec<_> = cuts.into_iter().map(|cut| cut % (whole.len() + 1)).collect();
            cuts.sort_unstable();
            cuts.push(whole.len());
            let mut parser = Parser::default();
            let mut events = Vec::new();
            let mut from = 0;
            for cut in cuts {
                events.extend(parser.push(&whole[from..cut]).unwrap());
                from = cut;
            }
            prop_assert_eq!(events, Parser::default().push(&whole).unwrap());
        }

        #[test]
        fn what_is_written_is_read(text in ".{0,60}") {
            let data = json!({"text": text});
            let events = Parser::default().push(&write("delta", &data)).unwrap();
            prop_assert_eq!(events.len(), 1);
            prop_assert_eq!(serde_json::from_str::<Value>(&events[0].data).unwrap(), data);
        }
    }
}
