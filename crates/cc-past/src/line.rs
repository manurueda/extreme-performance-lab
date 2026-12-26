//! What we look at of a line of Claude Code.
//!
//! The format is of nobody who promises anything: a field can be missing, or be something else in the next version. So
//! whatever is not what we expect is as if it was not there, and a line is only broken if it is not an object of JSON.
//! Of what somebody said nothing is kept, only how it begins, to know what kind of message it is.

use serde::de::value::MapAccessDeserializer;
use serde::de::{Deserialize, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use std::borrow::Cow;
use std::fmt;
use std::marker::PhantomData;

/// A line of a session.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct Line<'a> {
    #[serde(rename = "type", borrow)]
    pub kind: Value<'a>,
    #[serde(borrow)]
    pub uuid: Value<'a>,
    #[serde(borrow)]
    pub timestamp: Value<'a>,
    #[serde(borrow)]
    pub cwd: Value<'a>,
    #[serde(borrow)]
    pub effort: Value<'a>,
    #[serde(borrow)]
    pub is_meta: Value<'a>,
    #[serde(borrow)]
    pub is_compact_summary: Value<'a>,
    #[serde(borrow)]
    pub prompt_source: Value<'a>,
    /// What made a turn begin that no person began.
    #[serde(borrow)]
    pub turn_origin: Value<'a>,
    #[serde(borrow)]
    pub origin: Object<Origin<'a>>,
    #[serde(borrow)]
    pub message: Object<Message<'a>>,
}

/// Where something that comes in comes from.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(default)]
pub(crate) struct Origin<'a> {
    #[serde(borrow)]
    pub kind: Value<'a>,
}

/// What somebody says, or a piece of an answer.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(default)]
pub(crate) struct Message<'a> {
    #[serde(borrow)]
    pub id: Value<'a>,
    #[serde(borrow)]
    pub model: Value<'a>,
    #[serde(borrow)]
    pub content: Content<'a>,
    #[serde(borrow)]
    pub usage: Option<Object<Usage<'a>>>,
}

/// The tokens of an answer.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(default)]
pub(crate) struct Usage<'a> {
    #[serde(borrow)]
    pub input_tokens: Value<'a>,
    #[serde(borrow)]
    pub output_tokens: Value<'a>,
    #[serde(borrow)]
    pub cache_read_input_tokens: Value<'a>,
    #[serde(borrow)]
    pub cache_creation_input_tokens: Value<'a>,
    #[serde(borrow)]
    pub cache_creation: Object<Written<'a>>,
}

/// What was written in the cache, by how long it stays.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(default)]
pub(crate) struct Written<'a> {
    #[serde(borrow)]
    pub ephemeral_5m_input_tokens: Value<'a>,
    #[serde(borrow)]
    pub ephemeral_1h_input_tokens: Value<'a>,
}

/// What the file next to that of a subagent says of it.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct About<'a> {
    #[serde(borrow)]
    pub agent_type: Value<'a>,
    #[serde(borrow)]
    pub description: Value<'a>,
    #[serde(borrow)]
    pub tool_use_id: Value<'a>,
    #[serde(borrow)]
    pub parent_agent_id: Value<'a>,
    #[serde(borrow)]
    pub spawn_depth: Value<'a>,
    #[serde(borrow)]
    pub effort: Value<'a>,
}

/// A piece of a content that is a list.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(default)]
struct Block<'a> {
    #[serde(rename = "type", borrow)]
    kind: Value<'a>,
    #[serde(borrow)]
    id: Value<'a>,
    #[serde(borrow)]
    name: Value<'a>,
    #[serde(borrow)]
    tool_use_id: Value<'a>,
    #[serde(borrow)]
    is_error: Value<'a>,
    text: Opening,
}

/// What a message has.
#[derive(Debug, Default)]
pub(crate) struct Content<'a> {
    /// How its first text begins. Nothing if there is none.
    pub opening: Opening,
    /// Whether it is a list, and not a text alone.
    pub list: bool,
    /// The tools that it uses.
    pub uses: Vec<Use<'a>>,
    /// What tools answered.
    pub results: Vec<Answer<'a>>,
}

/// The use of a tool.
#[derive(Debug)]
pub(crate) struct Use<'a> {
    pub id: Value<'a>,
    pub name: Value<'a>,
}

/// What a tool answered.
#[derive(Debug)]
pub(crate) struct Answer<'a> {
    pub id: Value<'a>,
    pub failed: bool,
}

/// How a text begins, which is all that we want to know of it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Opening {
    /// There is no text.
    #[default]
    Nothing,
    /// Whatever somebody may say.
    Words,
    /// A command with a slash, or what it prints. Claude does nothing about it.
    Command,
    /// A skill with a slash, which is to ask Claude for something.
    Skill,
    /// The person has pressed Escape.
    Interrupted,
}

impl Opening {
    fn of(text: &str) -> Self {
        let commands = ["<command-name>", "<local-command-stdout>", "<local-command-caveat>"];
        if commands.iter().any(|one| text.starts_with(one)) {
            Self::Command
        } else if text.starts_with("<command-message>") {
            Self::Skill
        } else if text.starts_with("[Request interrupted") {
            Self::Interrupted
        } else {
            Self::Words
        }
    }
}

/// A value that is not a list or an object, whatever it is.
#[derive(Debug, Default)]
pub(crate) enum Value<'a> {
    /// It is not there, or it is something that we do not look into.
    #[default]
    Other,
    Text(Cow<'a, str>),
    Flag(bool),
    Number(u64),
}

impl Value<'_> {
    /// The text, if it is one and is not empty.
    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Text(text) if !text.is_empty() => Some(text),
            _ => None,
        }
    }

    /// The text, to keep it.
    pub fn owned(&self) -> Option<String> {
        self.text().map(str::to_owned)
    }

    pub fn is(&self, text: &str) -> bool {
        self.text() == Some(text)
    }

    pub fn yes(&self) -> bool {
        matches!(self, Self::Flag(true))
    }

    /// The number, or none if it is something else.
    pub fn number(&self) -> Option<u64> {
        if let Self::Number(number) = self { Some(*number) } else { None }
    }
}

/// An object, or an empty one if it is something else.
#[derive(Debug, Default)]
pub(crate) struct Object<T>(pub T);

/// What can be made of any value of JSON. Whoever does not say what to do with one gets nothing of it.
trait Any<'de>: Default {
    fn borrowed(text: &'de str) -> Self {
        Self::text(text)
    }
    fn text(_: &str) -> Self {
        Self::default()
    }
    fn flag(_: bool) -> Self {
        Self::default()
    }
    fn number(_: u64) -> Self {
        Self::default()
    }
    fn list<A: SeqAccess<'de>>(mut list: A) -> Result<Self, A::Error> {
        while list.next_element::<IgnoredAny>()?.is_some() {}
        Ok(Self::default())
    }
    fn object<A: MapAccess<'de>>(mut object: A) -> Result<Self, A::Error> {
        while object.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
        Ok(Self::default())
    }
}

struct Reads<T>(PhantomData<T>);

impl<'de, T: Any<'de>> Visitor<'de> for Reads<T> {
    type Value = T;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("anything")
    }
    fn visit_borrowed_str<E>(self, text: &'de str) -> Result<T, E> {
        Ok(T::borrowed(text))
    }
    fn visit_str<E>(self, text: &str) -> Result<T, E> {
        Ok(T::text(text))
    }
    fn visit_bool<E>(self, flag: bool) -> Result<T, E> {
        Ok(T::flag(flag))
    }
    fn visit_u64<E>(self, number: u64) -> Result<T, E> {
        Ok(T::number(number))
    }
    fn visit_i64<E>(self, _: i64) -> Result<T, E> {
        Ok(T::default())
    }
    fn visit_f64<E>(self, _: f64) -> Result<T, E> {
        Ok(T::default())
    }
    fn visit_unit<E>(self) -> Result<T, E> {
        Ok(T::default())
    }
    fn visit_seq<A: SeqAccess<'de>>(self, list: A) -> Result<T, A::Error> {
        T::list(list)
    }
    fn visit_map<A: MapAccess<'de>>(self, object: A) -> Result<T, A::Error> {
        T::object(object)
    }
}

impl<'de> Any<'de> for Value<'de> {
    fn borrowed(text: &'de str) -> Self {
        Self::Text(Cow::Borrowed(text))
    }
    fn text(text: &str) -> Self {
        Self::Text(Cow::Owned(text.to_owned()))
    }
    fn flag(flag: bool) -> Self {
        Self::Flag(flag)
    }
    fn number(number: u64) -> Self {
        Self::Number(number)
    }
}

impl<'de: 'a, 'a> Deserialize<'de> for Value<'a> {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        from.deserialize_any(Reads::<Value<'de>>(PhantomData))
    }
}

impl<'de, T: Deserialize<'de> + Default> Any<'de> for Object<T> {
    fn object<A: MapAccess<'de>>(object: A) -> Result<Self, A::Error> {
        T::deserialize(MapAccessDeserializer::new(object)).map(Self)
    }
}

impl<'de, T: Deserialize<'de> + Default> Deserialize<'de> for Object<T> {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        from.deserialize_any(Reads::<Self>(PhantomData))
    }
}

impl Any<'_> for Opening {
    fn text(text: &str) -> Self {
        Self::of(text)
    }
}

impl<'de> Deserialize<'de> for Opening {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        from.deserialize_any(Reads::<Self>(PhantomData))
    }
}

impl<'de> Any<'de> for Content<'de> {
    fn text(text: &str) -> Self {
        Self { opening: Opening::of(text), ..Self::default() }
    }
    fn list<A: SeqAccess<'de>>(mut list: A) -> Result<Self, A::Error> {
        let mut content = Self { list: true, ..Self::default() };
        while let Some(Object(block)) = list.next_element::<Object<Block<'de>>>()? {
            match block.kind.text() {
                Some("text") if content.opening == Opening::Nothing => content.opening = block.text,
                Some("tool_use") => content.uses.push(Use { id: block.id, name: block.name }),
                Some("tool_result") => {
                    content.results.push(Answer { id: block.tool_use_id, failed: block.is_error.yes() });
                }
                _ => {}
            }
        }
        Ok(content)
    }
}

impl<'de: 'a, 'a> Deserialize<'de> for Content<'a> {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        from.deserialize_any(Reads::<Content<'de>>(PhantomData))
    }
}

/// Why a line says nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Bad {
    /// It is not an object of JSON.
    Broken,
    /// It is the beginning of one.
    Half,
}

/// Reads a line.
pub(crate) fn read<'a, T: Deserialize<'a>>(line: &'a [u8]) -> Result<T, Bad> {
    // For whoever reads structures a list is as good as an object, and for us it is not.
    if line.iter().find(|byte| !byte.is_ascii_whitespace()) != Some(&b'{') {
        return Err(Bad::Broken);
    }
    serde_json::from_slice(line).map_err(|problem| if problem.is_eof() { Bad::Half } else { Bad::Broken })
}

/// The same line without halves of characters, if it has any.
///
/// JSON writes an emoji as two halves, and whoever cuts a text in between leaves only one. That is good JSON and no text,
/// and nobody loses a line for it.
pub(crate) fn mend(line: &[u8]) -> Option<Vec<u8>> {
    let half = |at: usize| {
        let digits = line.get(at..at + 6)?.strip_prefix(b"\\u")?;
        let code = u32::from_str_radix(std::str::from_utf8(digits).ok()?, 16).ok()?;
        (0xd800..0xe000).contains(&code).then_some(code)
    };
    let mut whole: Option<Vec<u8>> = None;
    let mut at = 0;
    while at < line.len() {
        if line[at] != b'\\' {
            at += 1;
            continue;
        }
        at += match (half(at), half(at + 6)) {
            (Some(..0xdc00), Some(0xdc00..)) => 12,
            (Some(_), _) => {
                whole.get_or_insert_with(|| line.to_vec())[at..at + 6].copy_from_slice(b"\\ufffd");
                6
            }
            // Whatever comes behind the bar is of it, also another bar.
            (None, _) => 2,
        };
    }
    whole
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn what_is_something_else_is_as_if_it_was_not_there() {
        let text =
            r#"{"type":["a"],"timestamp":{"a":[1]},"isMeta":"yes","origin":5,"cwd":null,"uuid":-3.5,"message":[{}]}"#;
        let line: Line = read(text.as_bytes()).unwrap();
        assert!(line.kind.text().is_none() && line.timestamp.text().is_none() && !line.is_meta.yes());
        assert!(line.origin.0.kind.text().is_none() && line.uuid.text().is_none());
        let message = line.message.0;
        assert!(message.id.text().is_none() && message.usage.is_none() && !message.content.list);
    }

    #[test]
    fn only_how_a_text_begins_is_known_of_it() {
        let opening = |content: &str| {
            let text = format!(r#"{{"message":{{"content":{content}}}}}"#);
            let line: Line = read(text.as_bytes()).unwrap();
            line.message.0.content.opening
        };
        assert_eq!(opening(r#""hello\n""#), Opening::Words);
        assert_eq!(opening(r#""<command-name>/x""#), Opening::Command);
        assert_eq!(opening(r#""<command-message>x</command-message>""#), Opening::Skill);
        assert_eq!(
            opening(r#"[{"type":"image"},{"type":"text","text":"[Request interrupted by user]"}]"#),
            Opening::Interrupted
        );
        assert_eq!(opening(r#"[{"type":"thinking","thinking":"x"}]"#), Opening::Nothing);
    }

    #[test]
    fn half_a_line_is_not_a_broken_one() {
        let whole = r#"{"type":"user","message":{"content":[{"type":"text","text":"añ\" "}]},"n":12}"#;
        for end in 1..whole.len() {
            assert_eq!(read::<Line>(&whole.as_bytes()[..end]).unwrap_err(), Bad::Half, "{end}");
        }
        for broken in ["[]", "3", "", "  ", "{\"a\" 1}", "{} {}", "nul", "\"{}\""] {
            assert_eq!(read::<Line>(broken.as_bytes()).unwrap_err(), Bad::Broken, "{broken}");
        }
    }

    #[test]
    fn half_an_emoji_breaks_no_line() {
        let mended = |text: &str| mend(text.as_bytes()).map(|text| String::from_utf8(text).unwrap());
        let (first, second) = ("\\ud83d", "\\ude00");
        assert_eq!(mended(&format!("a{first}b")).unwrap(), "a\\ufffdb");
        assert_eq!(
            mended(&format!("{second}{first}{second}{first}")).unwrap(),
            format!("\\ufffd{first}{second}\\ufffd")
        );
        // These are good: a whole one, one behind a bar, and something else. And the last ones are cut.
        for good in [&format!("{first}{second}"), "\\\\ud83d", "\\u00e9", "\\n", "\\", "\\ud8"] {
            assert_eq!(mended(good), None, "{good}");
        }
        let line = format!(r#"{{"cwd":"{first}","message":{{"content":"{second}"}}}}"#);
        assert_eq!(read::<Line>(line.as_bytes()).unwrap_err(), Bad::Broken);
        assert!(read::<Line>(&mend(line.as_bytes()).unwrap()).is_ok());
    }

    fn json() -> impl Strategy<Value = serde_json::Value> {
        let leaf = prop_oneof![
            Just(serde_json::Value::Null),
            any::<bool>().prop_map(Into::into),
            any::<i64>().prop_map(Into::into),
            any::<f64>().prop_map(Into::into),
            ".*".prop_map(Into::into),
            "text|tool_use|tool_result|assistant|user".prop_map(Into::into),
        ];
        let names =
            "type|timestamp|message|content|usage|id|name|text|origin|kind|cache_creation|input_tokens|isMeta|x";
        leaf.prop_recursive(4, 40, 6, move |inner| {
            prop_oneof![
                prop::collection::vec(inner.clone(), 0..6).prop_map(serde_json::Value::from),
                prop::collection::btree_map(names, inner, 0..6)
                    .prop_map(|all| serde_json::Value::Object(all.into_iter().collect())),
            ]
        })
    }

    proptest! {
        #[test]
        fn any_object_can_be_read(value in json()) {
            let text = value.to_string();
            prop_assert_eq!(read::<Line>(text.as_bytes()).is_ok(), value.is_object());
        }
    }
}
