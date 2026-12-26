//! Looks for a few things in JSON and passes over the rest, without a copy.
//!
//! The format has no documentation, so nothing here fails because a value has another shape: whoever asks gets each one
//! as it is written, and `""` in the place of what is not there. A `struct` of `serde` would lose the whole line for one
//! field, or for a name that is there twice.

use serde::de::{Deserializer as _, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::Deserializer;
use serde_json::value::RawValue;
use std::borrow::Cow;
use std::fmt;

/// What JSON calls space.
const SPACE: [char; 4] = [' ', '\t', '\r', '\n'];

/// The values that have these names in an object, as they are written. The last one counts if there are several. If this
/// is something else it has none of them, and if it is not JSON there is no answer.
pub fn fields<'a, const N: usize>(json: &'a str, names: [&str; N]) -> Option<[&'a str; N]> {
    let mut from = Deserializer::from_str(json);
    let found = if json.trim_start_matches(SPACE).starts_with('{') {
        from.deserialize_map(Names(names)).ok()?
    } else {
        from.deserialize_ignored_any(IgnoredAny).ok()?;
        [""; N]
    };
    from.end().ok()?;
    Some(found)
}

/// The same for a value that came out of here. One that is not there has nothing.
pub fn within<'a, const N: usize>(json: &'a str, names: [&str; N]) -> [&'a str; N] {
    fields(json, names).unwrap_or([""; N])
}

/// Shows each thing of a list, as it is written. What is not a list has nothing.
pub fn each<'a>(json: &'a str, show: impl FnMut(&'a str)) {
    if json.starts_with('[') {
        // It has been read once, so it is right.
        let _ = Deserializer::from_str(json).deserialize_seq(Each(show));
    }
}

/// What a text says. Nothing if this is not a text. Whoever writes the files can cut a letter in two, and `serde` does
/// not take a half: here it is a `�`.
///
/// It makes a copy, so it is only for names, and never for what was said.
pub fn text(json: &str) -> Option<Cow<'_, str>> {
    let inside = json.strip_prefix('"')?.strip_suffix('"')?;
    if !inside.contains('\\') {
        return Some(Cow::Borrowed(inside));
    }
    Deserializer::from_str(json).deserialize_bytes(Text).ok().map(Cow::Owned)
}

/// A number of something that can be counted, from 0 to `most`. Nothing if this is not a number.
pub fn number(json: &str, most: i64) -> Option<i64> {
    // `parse` also takes words such as `inf`, but no JSON has them.
    json.parse::<f64>().ok().map(|number| number.clamp(0.0, most as f64) as i64)
}

struct Names<'n, const N: usize>([&'n str; N]);

impl<'de, const N: usize> Visitor<'de> for Names<'_, N> {
    type Value = [&'de str; N];

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("an object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut found = [""; N];
        // A name can have half of a letter too, so it is not read as a text.
        while let Some(name) = map.next_key::<&RawValue>()? {
            let name = name.get().trim_matches('"');
            match self.0.iter().position(|wanted| *wanted == name) {
                Some(at) => found[at] = map.next_value::<&RawValue>()?.get(),
                None => drop(map.next_value::<IgnoredAny>()?),
            }
        }
        Ok(found)
    }
}

struct Each<F>(F);

impl<'de, F: FnMut(&'de str)> Visitor<'de> for Each<F> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a list")
    }

    fn visit_seq<A: SeqAccess<'de>>(mut self, mut list: A) -> Result<(), A::Error> {
        while let Some(one) = list.next_element::<&RawValue>()? {
            (self.0)(one.get());
        }
        Ok(())
    }
}

struct Text;

impl Visitor<'_> for Text {
    type Value = String;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a text")
    }

    fn visit_bytes<E>(self, bytes: &[u8]) -> Result<String, E> {
        let mut text = String::with_capacity(bytes.len());
        for part in bytes.utf8_chunks() {
            text.push_str(part.valid());
            // Half of a letter comes as three bytes, and only the first one does not say that it goes on.
            if part.invalid().first().is_some_and(|byte| !(0x80..0xC0).contains(byte)) {
                text.push('\u{FFFD}');
            }
        }
        Ok(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_was_asked_for_comes_out() {
        let json = r#" {"a": 1, "b" : [1, {"a": 2}], "a": {"c":"\ud83d"}, "\ud83d": null} "#;
        assert_eq!(fields(json, ["b", "a", "z"]), Some([r#"[1, {"a": 2}]"#, r#"{"c":"\ud83d"}"#, ""]));
        for json in ["7", "null", "[{}]", r#""a""#] {
            assert_eq!(fields(json, ["a"]), Some([""]), "{json}");
        }
        for json in ["", "{", r#"{"a":1"#, r#"{"a":1}}"#, r#"{"a":}"#, "{} {}", "nul"] {
            assert_eq!(fields(json, ["a"]), None, "{json}");
        }
        let mut all = Vec::new();
        each(r#"[1, "a", [2], {"b": 3}]"#, |one| all.push(one));
        assert_eq!(all, ["1", r#""a""#, "[2]", r#"{"b": 3}"#]);
        each("{}", |_| panic!("this is not a list"));
    }

    #[test]
    fn half_of_a_letter_is_still_a_text() {
        assert_eq!(text(r#""plain ñ""#).as_deref(), Some("plain ñ"));
        assert_eq!(text(r#""a\n\ud83d\ude00\u00f1""#).as_deref(), Some("a\n😀ñ"));
        assert_eq!(text(r#""ñ \ud83d""#).as_deref(), Some("ñ \u{FFFD}"));
        assert_eq!(text(r#""\ude00\ud83d end""#).as_deref(), Some("\u{FFFD}\u{FFFD} end"));
        for json in ["", "7", "null", "[]", "\""] {
            assert_eq!(text(json), None, "{json}");
        }
    }

    #[test]
    fn a_number_makes_sense() {
        let numbers = ["12", "-3", "1.0", "99", "1e999", "null", "\"5\"", ""].map(|json| number(json, 50));
        assert_eq!(numbers, [Some(12), Some(0), Some(1), Some(50), Some(50), None, None, None]);
    }
}
