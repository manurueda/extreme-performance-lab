//! What a line says that happened. What was said is in it too, and here it is only skipped.
//!
//! A line is an object, and we care about a few of its fields. The others are not looked at, whatever they have. A field
//! that is not what we expect is a field that is not there: only what is no object at all is broken.

use super::clean;
use crate::model::{Ms, Sender, Tokens, What};
use jiff::Timestamp;
use memchr::memchr;
use serde::de::{DeserializeSeed, Deserializer as _, Error, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::Deserializer;
use serde_json::value::RawValue;
use std::borrow::Cow;
use std::fmt;

/// A value as it is written, without having looked inside.
type Raw<'a> = Option<&'a RawValue>;

/// So many letters are enough to know how a text begins.
const BEGINNING: usize = 32;
/// So many folders without a name can be at the end of a path before we stop looking for one with it.
const NAMELESS: usize = 8;

/// A line, with what we care about.
pub(super) struct Line<'a> {
    /// When. Nothing, if it does not say it.
    pub at: Option<Ms>,
    /// It says who wrote it, or how: older versions did not.
    pub prompted: bool,
    /// What it is.
    pub what: Kind<'a>,
    cwd: Raw<'a>,
}

/// What a line is.
pub(super) enum Kind<'a> {
    /// A piece of an answer.
    Answer(Answer<'a>),
    /// Something that came in, and it is not always from a person.
    Input(Input<'a>),
    /// Whatever else, and it counts for nothing.
    Other,
}

/// A piece of an answer of the model.
#[derive(Default)]
pub(super) struct Answer<'a> {
    /// Which answer.
    pub request: Option<Cow<'a, str>>,
    /// Who answered.
    pub model: Option<Cow<'a, str>>,
    /// With how much effort.
    pub effort: Option<Cow<'a, str>>,
    /// How many tokens it says that all of the answer has.
    pub tokens: Option<Tokens>,
    /// The tools that it calls.
    pub calls: Vec<Called<'a>>,
}

/// A call of a tool.
pub(super) struct Called<'a> {
    pub id: Option<Cow<'a, str>>,
    pub tool: Option<Cow<'a, str>>,
}

/// Something that came in.
#[derive(Default)]
pub(super) struct Input<'a> {
    /// The results that it has.
    pub results: Vec<Answered<'a>>,
    /// Who sent it, if it says it.
    origin: Option<Cow<'a, str>>,
    /// How it was written.
    prompt: Option<Cow<'a, str>>,
    /// Claude Code wrote it.
    meta: bool,
    /// It says in fewer words what there was before.
    summary: bool,
    /// It was for a subagent.
    aside: bool,
    /// How its texts begin.
    begins: Begins,
}

/// What a tool answered.
pub(super) struct Answered<'a> {
    pub call: Option<Cow<'a, str>>,
    pub failed: bool,
}

/// What we know of the texts of a message.
#[derive(Default)]
struct Begins {
    /// There is a text, or an image.
    some: bool,
    /// The person stopped it.
    stopped: bool,
    /// It is a command that goes to the model.
    command: bool,
    /// One of them is not something that Claude Code wrote, for that begins with `<`.
    own: bool,
}

/// Whose file an [`Input`] is in.
pub(super) enum Of {
    /// Of the main agent.
    Main {
        /// Nobody has said yet in this file how anything was written.
        old: bool,
    },
    /// Of another one.
    Agent {
        /// It has had the order that it was born with.
        born: bool,
    },
}

impl<'a> Line<'a> {
    /// Reads a line. Nothing, if it is not an object.
    pub fn of(json: &'a str) -> Option<Self> {
        let names = [
            "type",
            "timestamp",
            "cwd",
            "message",
            "effort",
            "promptSource",
            "origin",
            "isMeta",
            "isCompactSummary",
            "isSidechain",
        ];
        let [kind, at, cwd, message, effort, prompt, origin, meta, summary, aside] = object(json, names)?;
        let prompt = text(prompt);
        let prompted = prompt.is_some();
        let what = match text(kind).as_deref() {
            Some("assistant") => Kind::Answer(Answer { effort: text(effort), ..Answer::of(message) }),
            Some("user") => Kind::Input(Input {
                prompt,
                origin: text(inside(origin, ["kind"])[0]),
                meta: yes(meta),
                summary: yes(summary),
                aside: yes(aside),
                ..Input::of(message)
            }),
            _ => Kind::Other,
        };
        let at = text(at).and_then(|at| u64::try_from(at.parse::<Timestamp>().ok()?.as_millisecond()).ok());
        Some(Self { at, prompted, what, cwd })
    }

    /// How the folder is called where it was written, and nothing of where that one is. A path of Windows has other bars.
    pub fn project(&self) -> Option<String> {
        let path = text(self.cwd)?;
        let names = path
            .rsplit(if crate::broken(1) { &['/'][..] } else { &['/', '\\'][..] })
            .filter(|name| !name.trim().is_empty());
        names.take(NAMELESS).map(clean).find(|name| !name.is_empty())
    }
}

impl<'a> Answer<'a> {
    fn of(message: Raw<'a>) -> Self {
        let [id, model, content, usage] = inside(message, ["id", "model", "content", "usage"]);
        let mut calls = Vec::new();
        each(content, |block| {
            let [kind, id, tool] = inside(Some(block), ["type", "id", "name"]);
            if text(kind).as_deref() == Some("tool_use") {
                calls.push(Called { id: text(id), tool: text(tool) });
            }
        });
        Self { request: text(id), model: text(model), effort: None, tokens: usage.and_then(tokens), calls }
    }
}

impl<'a> Input<'a> {
    fn of(message: Raw<'a>) -> Self {
        let [content] = inside(message, ["content"]);
        let (mut results, mut begins) = (Vec::new(), Begins::default());
        if let Some(text) = content.and_then(quoted) {
            begins.with(text);
        }
        each(content, |block| {
            let [kind, call, failed, said] = inside(Some(block), ["type", "tool_use_id", "is_error", "text"]);
            match text(kind).as_deref() {
                Some("tool_result") => {
                    results.push(Answered { call: text(call), failed: yes(failed) && !crate::broken(13) })
                }
                Some("text") => begins.with(said.and_then(quoted).unwrap_or_default()),
                Some("image") => (begins.some, begins.own) = (true, begins.own || !crate::broken(2)),
                _ => {}
            }
        });
        Self { results, begins, ..Self::default() }
    }

    /// What it is for whoever gets it, apart from its results. Nothing, if it is for nobody.
    ///
    /// The first thing that is true of it decides, so the order is the one of the table of how these files are.
    pub fn what(&self, of: &Of) -> Option<What> {
        if self.begins.stopped {
            return Some(What::Stopped);
        }
        if self.summary && !crate::broken(3) {
            return None;
        }
        let sender = match self.origin.as_deref() {
            Some("coordinator" | "channel") if crate::broken(4) => None,
            Some("peer" | "coordinator" | "channel") => Some(Sender::Peer),
            Some("auto-continuation") if !crate::broken(5) => Some(Sender::Notice),
            origin => match of {
                Of::Main { old } => self.for_main(*old),
                Of::Agent { born } => self.for_agent(*born, origin),
            },
        };
        sender.map(What::Message)
    }

    fn for_main(&self, old: bool) -> Option<Sender> {
        if self.meta && !crate::broken(6) {
            return None;
        }
        match self.prompt.as_deref() {
            // Something has ended, or it was the hour of something.
            Some("system") => Some(Sender::Notice),
            Some("queued" | "suggestion_accepted") if crate::broken(7) => None,
            Some("typed" | "queued" | "sdk" | "suggestion_accepted") => Some(Sender::Person),
            // A command that stays in the program begins with `<command-name>`, and is for nobody.
            _ if self.begins.command && !crate::broken(8) => Some(Sender::Person),
            None if old && (!self.aside || crate::broken(9)) && self.begins.own => Some(Sender::Person),
            _ => None,
        }
    }

    fn for_agent(&self, born: bool, origin: Option<&str>) -> Option<Sender> {
        match self.prompt.as_deref() {
            _ if !self.begins.some && !crate::broken(10) => None,
            _ if !born => Some(Sender::Agent),
            _ if origin == Some("task-notification") && !crate::broken(11) => Some(Sender::Notice),
            _ if self.meta => Some(Sender::Agent),
            Some("system") => Some(Sender::Notice),
            _ => None,
        }
    }
}

impl Begins {
    /// One more text, as it is written between its quotes.
    fn with(&mut self, written: &str) {
        let begins = unescape(written, BEGINNING);
        self.some = true;
        self.stopped |= begins.starts_with("[Request interrupted");
        self.command |= begins.starts_with("<command-message>");
        self.own |= !begins.starts_with('<');
    }
}

/// How many tokens an answer has. What went into the cache and does not say for how long is there for five minutes.
fn tokens(usage: &RawValue) -> Option<Tokens> {
    let [input, output, cache_read, written, parts] = object(
        usage.get(),
        ["input_tokens", "output_tokens", "cache_read_input_tokens", "cache_creation_input_tokens", "cache_creation"],
    )?;
    let [five, hour] = inside(parts, ["ephemeral_5m_input_tokens", "ephemeral_1h_input_tokens"]).map(number);
    let written = number(written).unwrap_or(0);
    let (cache_write_5m, cache_write_1h) = match (five, hour) {
        (Some(five), Some(hour)) => (five, hour),
        (Some(five), None) if crate::broken(12) => (five, 0),
        (Some(five), None) => (five, written.saturating_sub(five)),
        (None, hour) => (written.saturating_sub(hour.unwrap_or(0)), hour.unwrap_or(0)),
    };
    let [input, output, cache_read] = [input, output, cache_read].map(|count| number(count).unwrap_or(0));
    Some(Tokens { input, output, cache_read, cache_write_5m, cache_write_1h })
}

/// The fields of an object that have these names, as they are written. If one is there twice the last one counts, as for
/// whoever writes these files. Nothing, if it is not an object, or if there is anything else.
pub(super) fn object<'a, const N: usize>(json: &'a str, names: [&str; N]) -> Option<[Raw<'a>; N]> {
    let mut from = Deserializer::from_str(json);
    let found = from.deserialize_map(Fields(names)).ok()?;
    from.end().ok()?;
    Some(found)
}

/// The same for a value that somebody has found. What is not an object has none of them.
fn inside<'a, const N: usize>(value: Raw<'a>, names: [&str; N]) -> [Raw<'a>; N] {
    value.and_then(|value| object(value.get(), names)).unwrap_or([None; N])
}

/// A text. Nothing, if it is something else.
pub(super) fn text(value: Raw<'_>) -> Option<Cow<'_, str>> {
    let written = quoted(value?)?;
    Some(match memchr(b'\\', written.as_bytes()) {
        None => Cow::Borrowed(written),
        Some(_) => Cow::Owned(unescape(written, usize::MAX)),
    })
}

/// A text as it is written between its quotes.
fn quoted(value: &RawValue) -> Option<&str> {
    value.get().strip_prefix('"')?.strip_suffix('"')
}

fn number(value: Raw<'_>) -> Option<u64> {
    value?.get().parse().ok()
}

fn yes(value: Raw<'_>) -> bool {
    value.is_some_and(|value| value.get() == "true")
}

/// The first letters of a text, as somebody reads it. JavaScript can cut a text in the middle of an emoji, and then writes
/// half of it: that is no letter, and here it is `\u{fffd}`.
fn unescape(written: &str, most: usize) -> String {
    let (mut said, mut rest) = (String::new(), written.chars());
    for _ in 0..most {
        said.push(match rest.next() {
            Some('\\') => match rest.next() {
                Some('n') => '\n',
                Some('r') => '\r',
                Some('t') => '\t',
                Some('b') => '\u{8}',
                Some('f') => '\u{c}',
                Some('u') => letter(&mut rest),
                Some(itself) => itself,
                None => break,
            },
            Some(one) => one,
            None => break,
        });
    }
    said
}

/// A letter that is written with its number, or in two halves with two of them.
fn letter(rest: &mut std::str::Chars<'_>) -> char {
    let four = |from: &mut std::str::Chars<'_>| {
        (0..4).try_fold(0, |number, _| Some(number * 16 + from.next()?.to_digit(16)?)).unwrap_or(0xFFFD)
    };
    let mut number = four(rest);
    if (0xD800..0xDC00).contains(&number) {
        let mut after = rest.clone();
        if (after.next(), after.next()) == (Some('\\'), Some('u')) {
            let low = four(&mut after);
            if (0xDC00..0xE000).contains(&low) {
                number = 0x10000 + ((number - 0xD800) << 10) + (low - 0xDC00);
                *rest = after;
            }
        }
    }
    char::from_u32(number).unwrap_or(char::REPLACEMENT_CHARACTER)
}

/// Does something with each element of a list, as it is written. What is not a list has none.
fn each<'a>(list: Raw<'a>, then: impl FnMut(&'a RawValue)) {
    if let Some(list) = list.filter(|list| list.get().starts_with('[')) {
        // It was read once already, so nothing here is new.
        let _ = Deserializer::from_str(list.get()).deserialize_seq(Elements(then));
    }
}

/// Reads an object, and keeps the values of these names.
struct Fields<'n, const N: usize>([&'n str; N]);

impl<'a, const N: usize> Visitor<'a> for Fields<'_, N> {
    type Value = [Raw<'a>; N];

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "an object")
    }

    fn visit_map<A: MapAccess<'a>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut found = [None; N];
        while let Some(which) = map.next_key_seed(Name(&self.0))? {
            match which {
                Some(which) => found[which] = Some(map.next_value()?),
                None => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        Ok(found)
    }
}

/// Which of these names comes next.
struct Name<'n>(&'n [&'n str]);

impl<'a> DeserializeSeed<'a> for Name<'_> {
    type Value = Option<usize>;

    fn deserialize<D: serde::Deserializer<'a>>(self, from: D) -> Result<Self::Value, D::Error> {
        // As bytes, for a name can have half an emoji too.
        from.deserialize_bytes(self)
    }
}

impl Visitor<'_> for Name<'_> {
    type Value = Option<usize>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "a name")
    }

    fn visit_bytes<E: Error>(self, name: &[u8]) -> Result<Self::Value, E> {
        Ok(self.0.iter().position(|one| one.as_bytes() == name))
    }
}

/// Reads a list, and gives each element to somebody.
struct Elements<F>(F);

impl<'a, F: FnMut(&'a RawValue)> Visitor<'a> for Elements<F> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "a list")
    }

    fn visit_seq<A: SeqAccess<'a>>(mut self, mut list: A) -> Result<(), A::Error> {
        while let Some(one) = list.next_element()? {
            (self.0)(one);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_what_somebody_reads() {
        for (written, said) in [
            (r#""shop""#, Some("shop")),
            (r#""a\"b\\c\/d\n\t\r\b\f""#, Some("a\"b\\c/d\n\t\r\u{8}\u{c}")),
            (r#""\u00e9\u003ccommand""#, Some("é<command")),
            (r#""\ud83d\ude80 \ud83d \ude80\ud83d\n\ud83d\u0041""#, Some("🚀 \u{fffd} \u{fffd}\u{fffd}\n\u{fffd}A")),
            (r#""""#, Some("")),
            ("5", None),
            ("null", None),
            (r#"["shop"]"#, None),
        ] {
            let value: &RawValue = serde_json::from_str(written).unwrap();
            assert_eq!(text(Some(value)).as_deref(), said, "{written}");
        }
        assert_eq!(unescape(r"\u0041\u0042CD", 3), "ABC");
    }

    #[test]
    fn a_field_is_found_wherever_and_however_it_is_written() {
        let read = |json| object(json, ["a", "b"]).map(|found| found.map(|value| value.map(RawValue::get)));
        assert_eq!(read(r#"{"b": [1, 2] ,"x":{"a":3},"a":1}"#), Some([Some("1"), Some("[1, 2]")]));
        assert_eq!(read(r#"{"a":1,"\u0061":2,"\ud83d":3}"#), Some([Some("2"), None]));
        assert_eq!(read(" {} "), Some([None, None]));
        for broken in ["", "[]", "5", "\"a\"", "{", "{}{}", "{\"a\":}", "{\"a\":1,}", "{\"a\" 1}", "{a:1}", "{\"x\":[}"]
        {
            assert_eq!(read(broken), None, "{broken}");
        }
        // However deep, it is a line as any other.
        let deep = format!("{{\"a\":{}{},\"b\":1}}", "[".repeat(100_000), "]".repeat(100_000));
        assert_eq!(read(&deep).unwrap()[1], Some("1"));
    }
}
