//! Events that a server sends one after another in the same answer (`text/event-stream`).

/// One event.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Event {
    /// Its type. `message` if it does not say.
    pub kind: String,
    /// What it brings.
    pub data: String,
    /// Its name, to go on from here if the connection breaks.
    pub id: Option<String>,
    /// How many milliseconds to wait before connecting again.
    pub retry: Option<u64>,
}

/// Puts events together from pieces of any size.
#[derive(Debug)]
pub struct Events {
    largest: usize,
    line: Vec<u8>,
    /// The last byte was a `\r`, so a `\n` now is of the same end of line.
    after_return: bool,
    started: bool,
    now: Event,
    some: bool,
}

impl Events {
    /// With no event larger than this.
    pub fn new(largest: usize) -> Self {
        Self { largest, line: Vec::new(), after_return: false, started: false, now: Event::default(), some: false }
    }

    /// Takes the next bytes, and gives the events that end in them. An error if one is too large.
    pub fn add(&mut self, bytes: &[u8]) -> Result<Vec<Event>, String> {
        let mut events = Vec::new();
        for &byte in bytes {
            let after_return = std::mem::replace(&mut self.after_return, byte == b'\r');
            match byte {
                b'\n' if after_return => {}
                b'\n' | b'\r' => events.extend(self.line_ended()),
                _ => {
                    if self.line.len() + self.now.data.len() >= self.largest {
                        return Err(format!("an event of more than {} bytes", self.largest));
                    }
                    self.line.push(byte);
                }
            }
        }
        Ok(events)
    }

    fn line_ended(&mut self) -> Option<Event> {
        let line = std::mem::take(&mut self.line);
        let mut line = &line[..];
        if !std::mem::replace(&mut self.started, true) {
            line = line.strip_prefix(b"\xef\xbb\xbf").unwrap_or(line);
        }
        if line.is_empty() {
            let mut event = std::mem::take(&mut self.now);
            if !std::mem::take(&mut self.some) {
                return None;
            }
            // Each line of data brought an end of line, and the last one does not count.
            event.data.pop();
            if event.kind.is_empty() {
                event.kind = "message".to_owned();
            }
            return Some(event);
        }
        let line = String::from_utf8_lossy(line);
        let (name, value) = line.split_once(':').unwrap_or((&line, ""));
        let value = value.strip_prefix(' ').unwrap_or(value);
        match name {
            "event" => value.clone_into(&mut self.now.kind),
            "data" => {
                self.now.data.push_str(value);
                self.now.data.push('\n');
            }
            "id" if !value.contains('\0') => self.now.id = Some(value.to_owned()),
            "retry" => self.now.retry = value.parse().ok(),
            // A comment, that keeps the connection alive, or something new.
            _ => return None,
        }
        self.some = true;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn event(kind: &str, data: &str) -> Event {
        Event { kind: kind.into(), data: data.into(), ..Event::default() }
    }

    #[test]
    fn known_events() {
        let mut events = Events::new(1000);
        let text = b"\xef\xbb\xbf: hello\n\nid: 7\nretry: 50\ndata:\n\nevent: endpoint\r\ndata: /a\r\ndata:b\r\n\r\ndata: half";
        let found = events.add(text).unwrap();
        assert_eq!(
            found,
            [Event { id: Some("7".into()), retry: Some(50), ..event("message", "") }, event("endpoint", "/a\nb")]
        );
        assert_eq!(events.add(b"\r\r").unwrap(), [event("message", "half")]);
        assert!(Events::new(10).add(b"data: 1234567").is_err());
    }

    proptest! {
        #[test]
        fn how_the_bytes_come_does_not_matter(
            text in "((data|event|id|retry|x)?:? ?[a\u{f1}0-9]{0,3}(\n|\r|\r\n)){0,20}",
            cuts in prop::collection::vec(any::<prop::sample::Index>(), 0..6),
        ) {
            let whole = Events::new(10_000).add(text.as_bytes()).unwrap();
            let mut cuts: Vec<usize> = cuts.iter().map(|cut| cut.index(text.len() + 1)).collect();
            cuts.extend([0, text.len()]);
            cuts.sort_unstable();
            let mut events = Events::new(10_000);
            let parts: Vec<Event> =
                cuts.windows(2).flat_map(|cut| events.add(&text.as_bytes()[cut[0]..cut[1]]).unwrap()).collect();
            prop_assert_eq!(parts, whole);
        }
    }
}
