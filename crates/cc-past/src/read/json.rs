//! Looks inside of JSON without making anything of what nobody asks for.
//!
//! Each value stays as it is written until somebody wants it, and then it is what was expected or nothing. So a field of
//! another shape is as if it were not there, a result of megabytes costs only going over it, and half a letter in what
//! somebody said does not break the line.

use jiff::Timestamp;
use serde::Deserialize;
use serde::de::{Deserializer as _, MapAccess, SeqAccess, Visitor};
use serde_json::value::RawValue;
use std::borrow::Cow;
use std::fmt;

/// How much of a text has to be without a `\` for its beginning to be as it is written. No mark is so long.
const BEGINNING: usize = 64;

/// The name of a field, borrowed if it can be.
#[derive(Deserialize)]
struct Name<'a>(#[serde(borrow)] Cow<'a, str>);

struct Fields<F>(F);

impl<'a, F: FnMut(&str, &'a RawValue)> Visitor<'a> for Fields<F> {
    type Value = ();

    fn expecting(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("an object")
    }

    fn visit_map<A: MapAccess<'a>>(mut self, mut map: A) -> Result<(), A::Error> {
        while let Some((name, value)) = map.next_entry::<Name<'a>, &'a RawValue>()? {
            (self.0)(&name.0, value);
        }
        Ok(())
    }
}

struct Items<F>(F);

impl<'a, F: FnMut(&'a RawValue)> Visitor<'a> for Items<F> {
    type Value = ();

    fn expecting(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("a list")
    }

    fn visit_seq<A: SeqAccess<'a>>(mut self, mut list: A) -> Result<(), A::Error> {
        while let Some(value) = list.next_element::<&'a RawValue>()? {
            (self.0)(value);
        }
        Ok(())
    }
}

/// Goes over the fields of an object. It is `false` if this is not one object, whole and nothing else, and then what it
/// went over does not count.
pub fn fields<'a>(text: &'a str, each: impl FnMut(&str, &'a RawValue)) -> bool {
    let mut from = serde_json::Deserializer::from_str(text);
    from.deserialize_map(Fields(each)).is_ok() && from.end().is_ok()
}

/// Goes over what is in a list. It is `false` if this is not one.
pub fn items<'a>(text: &'a str, each: impl FnMut(&'a RawValue)) -> bool {
    let mut from = serde_json::Deserializer::from_str(text);
    from.deserialize_seq(Items(each)).is_ok() && from.end().is_ok()
}

/// What is between the quotes, as it is written.
fn quoted(value: &RawValue) -> Option<&str> {
    value.get().strip_prefix('"')?.strip_suffix('"')
}

/// A text.
pub fn word(value: &RawValue) -> Option<Cow<'_, str>> {
    let inside = quoted(value)?;
    if memchr::memchr(b'\\', inside.as_bytes()).is_none() {
        return Some(Cow::Borrowed(inside));
    }
    serde_json::from_str(value.get()).ok().map(Cow::Owned)
}

/// Whoever wants to know how a text begins gets this. Only the beginning is sure to be right, and it is not to be kept.
pub fn beginning(value: &RawValue) -> Option<Cow<'_, str>> {
    let inside = quoted(value)?;
    if !inside.as_bytes().iter().take(BEGINNING).any(|letter| *letter == b'\\') {
        return Some(Cow::Borrowed(inside));
    }
    // It is a text, though nobody can say which one.
    Some(word(value).unwrap_or_default())
}

/// A count.
pub fn number(value: &RawValue) -> Option<u64> {
    value.get().parse().ok()
}

/// Whether it says yes.
pub fn yes(value: &RawValue) -> bool {
    value.get() == "true"
}

/// A moment, in whole milliseconds: what is left of one is not in the files, and would not add up.
pub fn moment(value: &RawValue) -> Option<i64> {
    word(value)?.parse::<Timestamp>().ok().map(|at| at.as_millisecond())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(text: &str) -> Box<RawValue> {
        RawValue::from_string(text.to_owned()).unwrap()
    }

    #[test]
    fn only_a_whole_object_has_fields() {
        let names = |text| {
            let mut names = Vec::new();
            let whole = fields(text, |name, _| names.push(name.to_owned()));
            whole.then_some(names)
        };
        assert_eq!(names(r#" {"a": 1, "\u0062": {"c": []}} "#), Some(vec!["a".to_owned(), "b".to_owned()]));
        assert_eq!(names("{}"), Some(vec![]));
        for not_one in ["", "[]", "1", "\"a\"", r#"{"a": 1"#, r#"{"a": 1} {"b": 2}"#, r#"{"a": }"#] {
            assert_eq!(names(not_one), None, "{not_one}");
        }
    }

    #[test]
    fn a_value_of_another_shape_is_nothing() {
        assert_eq!(word(&raw(r#""a\nb""#)).as_deref(), Some("a\nb"));
        assert_eq!(word(&raw("7")), None);
        assert_eq!(number(&raw("7")), Some(7));
        for other in ["-7", "7.5", "\"7\"", "null", "{}", "99999999999999999999999"] {
            assert_eq!(number(&raw(other)), None, "{other}");
        }
        assert!(yes(&raw("true")) && !yes(&raw("\"true\"")) && !yes(&raw("1")));
        assert_eq!(moment(&raw("\"2026-12-01T10:00:00.5Z\"")), Some(1_796_119_200_500));
        assert_eq!(moment(&raw("\"yesterday\"")), None);
        assert!(!items("{}", |_| panic!("there is nothing in it")));
    }

    #[test]
    fn half_a_letter_does_not_hide_how_a_text_begins() {
        // JavaScript cuts a text between the two halves of a letter, and writes the one that is left like this.
        let cut = raw(r#""<command-name> and much more until half a letter, far from the beginning \ud83d""#);
        assert!(beginning(&cut).unwrap().starts_with("<command-name>"));
        assert_eq!(beginning(&raw(r#""\ud83d""#)).as_deref(), Some(""));
        assert_eq!(beginning(&raw(r#""\u003ccommand-name>""#)).as_deref(), Some("<command-name>"));
        assert_eq!(beginning(&raw("[]")), None);
    }
}
