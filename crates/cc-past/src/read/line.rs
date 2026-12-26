//! What counts of one line, borrowed from it. The rest is not looked at.

use super::json::{beginning, fields, items, moment, number, word, yes};
use crate::answer::Tokens;
use serde_json::value::RawValue;
use std::borrow::Cow;

type Word<'a> = Option<Cow<'a, str>>;

/// A line of the file of an agent.
#[derive(Default)]
pub struct Line<'a> {
    /// `type`.
    pub kind: Word<'a>,
    /// When it was written.
    pub at: Option<i64>,
    pub uuid: Word<'a>,
    pub cwd: Word<'a>,
    pub effort: Word<'a>,
    /// `promptSource`: who wrote what comes in, since the versions that say it.
    pub source: Word<'a>,
    /// The `kind` of its `origin`.
    pub origin: Word<'a>,
    /// `isMeta`: the program wrote it.
    pub meta: bool,
    /// `isCompactSummary`.
    pub summary: bool,
    pub message: Message<'a>,
}

/// The `message` of an `assistant` or a `user`.
#[derive(Default)]
pub struct Message<'a> {
    /// As it is written, for the one that has no name.
    pub written: &'a str,
    pub id: Word<'a>,
    pub model: Word<'a>,
    pub usage: Option<Tokens>,
    /// How its first text begins, if it has one.
    pub text: Option<Text>,
    /// The tools that it uses.
    pub uses: Vec<Use<'a>>,
    /// The tools whose result it brings.
    pub results: Vec<Outcome<'a>>,
}

/// How a text begins, which is all that anybody wants to know of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Text {
    pub begins: Begins,
    /// Whether it is a block in a list, and not all that there is.
    pub in_a_list: bool,
}

/// With what mark a text begins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Begins {
    /// That of a command with a slash, or of what it prints.
    Command,
    /// That of a notice that something has ended.
    Notice,
    /// That of a person who interrupts.
    Interruption,
    /// None of these.
    Other,
}

/// A `tool_use`.
pub struct Use<'a> {
    pub id: Cow<'a, str>,
    pub name: Word<'a>,
}

/// A `tool_result`.
pub struct Outcome<'a> {
    /// The `id` of its `tool_use`.
    pub of: Word<'a>,
    pub failed: bool,
}

impl<'a> Line<'a> {
    /// Nothing if this is not a JSON object.
    pub fn read(bytes: &'a [u8]) -> Option<Self> {
        let (mut line, mut message) = (Self::default(), None);
        let whole = fields(std::str::from_utf8(bytes).ok()?, |name, value| match name {
            "type" => line.kind = word(value),
            "timestamp" => line.at = moment(value),
            "uuid" => line.uuid = word(value),
            "cwd" => line.cwd = word(value),
            "effort" => line.effort = word(value),
            "promptSource" => line.source = word(value),
            "origin" => line.origin = inside(value, "kind").and_then(word),
            "isMeta" => line.meta = yes(value),
            "isCompactSummary" => line.summary = yes(value),
            "message" => message = Some(value),
            _ => {}
        });
        if !whole {
            return None;
        }
        // Only these two have one that counts, and the others can be long.
        if let (Some("assistant" | "user"), Some(message)) = (line.kind.as_deref(), message) {
            line.message = Message::read(message);
        }
        Some(line)
    }
}

/// One field of an object.
fn inside<'a>(value: &'a RawValue, wanted: &str) -> Option<&'a RawValue> {
    let mut found = None;
    let whole = fields(value.get(), |name, value| {
        if name == wanted {
            found = Some(value);
        }
    });
    found.filter(|_| whole)
}

impl<'a> Message<'a> {
    fn read(value: &'a RawValue) -> Self {
        let mut message = Self { written: value.get(), ..Self::default() };
        let mut content = None;
        fields(value.get(), |name, value| match name {
            "id" => message.id = word(value),
            "model" => message.model = word(value),
            "usage" => message.usage = usage(value),
            "content" => content = Some(value),
            _ => {}
        });
        if let Some(content) = content {
            message.text = Text::read(content, false);
            items(content.get(), |block| message.block(block));
        }
        message
    }

    fn block(&mut self, value: &'a RawValue) {
        let (mut kind, mut id, mut name, mut of, mut text, mut failed) = (None, None, None, None, None, false);
        fields(value.get(), |field, value| match field {
            "type" => kind = word(value),
            "id" => id = word(value),
            "name" => name = word(value),
            "tool_use_id" => of = word(value),
            "is_error" => failed = yes(value),
            "text" => text = Some(value),
            _ => {}
        });
        match kind.as_deref() {
            Some("tool_use") => self.uses.extend(id.map(|id| Use { id, name })),
            Some("tool_result") => self.results.push(Outcome { of, failed }),
            Some("text") if self.text.is_none() => self.text = text.and_then(|text| Text::read(text, true)),
            _ => {}
        }
    }
}

impl Text {
    fn read(value: &RawValue, in_a_list: bool) -> Option<Self> {
        let text = beginning(value)?;
        let is = |marks: &[&str]| marks.iter().any(|mark| text.starts_with(mark));
        let begins = if is(&["<command-name>", "<local-command-stdout>", "<local-command-caveat>"]) {
            Begins::Command
        } else if is(&["<task-notification>"]) {
            Begins::Notice
        } else if is(&["[Request interrupted"]) {
            Begins::Interruption
        } else {
            Begins::Other
        };
        Some(Self { begins, in_a_list })
    }
}

/// The tokens of an answer. `cache_creation_input_tokens` is the sum of the two parts, so what they do not say comes
/// from it, and when none of them is there everything is of five minutes.
fn usage(value: &RawValue) -> Option<Tokens> {
    let mut tokens = Tokens::default();
    let (mut written, mut short, mut long) = (0, None, None);
    let whole = fields(value.get(), |name, value| match name {
        "input_tokens" => tokens.input = number(value).unwrap_or(0),
        "output_tokens" => tokens.output = number(value).unwrap_or(0),
        "cache_read_input_tokens" => tokens.cache_read = number(value).unwrap_or(0),
        "cache_creation_input_tokens" => written = number(value).unwrap_or(0),
        "cache_creation" => {
            short = inside(value, "ephemeral_5m_input_tokens").and_then(number);
            long = inside(value, "ephemeral_1h_input_tokens").and_then(number);
        }
        _ => {}
    });
    tokens.cache_write_1h = long.unwrap_or_else(|| short.map_or(0, |short| written.saturating_sub(short)));
    tokens.cache_write_5m = short.unwrap_or_else(|| written.saturating_sub(tokens.cache_write_1h));
    whole.then_some(tokens)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(usage: &str) -> [u64; 2] {
        let line = format!(r#"{{"type":"assistant","message":{{"usage":{usage}}}}}"#);
        let tokens = Line::read(line.as_bytes()).unwrap().message.usage.unwrap();
        [tokens.cache_write_5m, tokens.cache_write_1h]
    }

    #[test]
    fn what_nobody_says_of_the_cache_is_of_five_minutes() {
        let both = r#""ephemeral_5m_input_tokens":400,"ephemeral_1h_input_tokens":500"#;
        assert_eq!(
            written(&format!(r#"{{"cache_creation_input_tokens":900,"cache_creation":{{{both}}}}}"#)),
            [400, 500]
        );
        assert_eq!(written(&format!(r#"{{"cache_creation":{{{both}}}}}"#)), [400, 500]);
        assert_eq!(written(r#"{"cache_creation_input_tokens":900}"#), [900, 0]);
        assert_eq!(written(r#"{"cache_creation_input_tokens":900,"cache_creation":"none"}"#), [900, 0]);
        let one = r#"{"cache_creation_input_tokens":900,"cache_creation":{"ephemeral_1h_input_tokens":500}}"#;
        assert_eq!(written(one), [400, 500]);
        let other = r#"{"cache_creation_input_tokens":900,"cache_creation":{"ephemeral_5m_input_tokens":300}}"#;
        assert_eq!(written(other), [300, 600]);
        assert_eq!(written("{}"), [0, 0]);
    }

    #[test]
    fn the_last_of_two_fields_with_a_name_is_the_one_that_counts() {
        let line = Line::read(br#"{"type":"user","type":"system","cwd":"/a","cwd":7}"#).unwrap();
        assert_eq!((line.kind.as_deref(), line.cwd), (Some("system"), None));
    }

    #[test]
    fn what_is_deep_inside_does_not_break_a_line() {
        let deep = format!("{}{}", "[".repeat(5000), "]".repeat(5000));
        let line = format!(
            r#"{{"message":{{"content":[{{"type":"tool_use","input":{deep},"id":"t","name":"Bash"}}]}},"type":"assistant"}}"#
        );
        assert_eq!(Line::read(line.as_bytes()).unwrap().message.uses.len(), 1);
    }
}
