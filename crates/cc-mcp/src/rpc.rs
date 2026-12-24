//! Messages of JSON-RPC 2.0, as MCP uses them.
//!
//! What a message carries stays as the bytes that came. Whoever only passes it on does not change a number that is too
//! large for us, and does not pay to read what it does not need.

use crate::queue::Weight;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// A piece of JSON that nobody has read yet.
pub type Raw = Box<RawValue>;

/// What the errors of the protocol are called.
pub mod code {
    #![allow(missing_docs)]
    pub const PARSE: i64 = -32700;
    pub const INVALID_REQUEST: i64 = -32600;
    pub const METHOD_NOT_FOUND: i64 = -32601;
    pub const INVALID_PARAMS: i64 = -32602;
    pub const INTERNAL: i64 = -32603;
    pub const HEADER_MISMATCH: i64 = -32020;
    pub const MISSING_CAPABILITY: i64 = -32021;
    pub const UNSUPPORTED_VERSION: i64 = -32022;
    /// Ours, outside of what JSON-RPC reserves: a server ended with this request inside, and nobody knows what it did.
    pub const SERVER_LOST: i64 = -31001;
    /// Ours: a server cannot be started, or ends again and again.
    pub const SERVER_DOWN: i64 = -31002;
    /// Ours: there are too many requests that wait.
    pub const BUSY: i64 = -31003;
}

/// The name of a request: a number or a text. `1` and `"1"` are not the same.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Id {
    /// A number.
    Number(serde_json::Number),
    /// A text.
    Text(String),
}

impl From<u64> for Id {
    fn from(number: u64) -> Self {
        Self::Number(number.into())
    }
}

impl Id {
    /// The number, if it is one that we could have given.
    pub fn number(&self) -> Option<u64> {
        match self {
            Self::Number(number) => number.as_u64(),
            Self::Text(_) => None,
        }
    }
}

/// Something that failed, as the protocol says it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Failure {
    /// Which kind of failure.
    pub code: i64,
    /// What happened.
    #[serde(default)]
    pub message: String,
    /// More about it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl Failure {
    /// With no more than a code and a message.
    pub fn new(code: i64, message: impl Into<String>) -> Self {
        Self { code, message: message.into(), data: None }
    }

    /// With more about it.
    pub fn with(mut self, data: Value) -> Self {
        self.data = Some(data);
        self
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The server wrote it, so it can have anything in it.
        let message: String = lab_core::private::scrub(&self.message).chars().take(300).collect();
        write!(f, "error {}: {message}", self.code)
    }
}

/// A request, a notification or an answer.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    /// Always `2.0`.
    #[serde(default)]
    pub jsonrpc: String,
    /// Which request it is, or answers. A notification has none, and an error can have none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<Id>,
    /// What is asked or told. An answer has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    /// With what.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<Raw>,
    /// The answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Raw>,
    /// Or why there is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<Failure>,
}

/// What a message is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// Somebody waits for an answer with this name.
    Request(Id),
    /// Nobody waits.
    Notification,
    /// The answer to the request with this name. Nothing if whoever answers did not even understand which one it was.
    Answer(Option<Id>),
}

impl Weight for Message {
    /// What it carries. The rest is a few words.
    fn weight(&self) -> usize {
        let raw = |raw: &Option<Raw>| raw.as_ref().map_or(0, |raw| raw.get().len());
        let error = self.error.as_ref().map_or(0, |failure| failure.message.len());
        raw(&self.params) + raw(&self.result) + error + 100
    }
}

impl Message {
    fn empty() -> Self {
        Self { jsonrpc: "2.0".to_owned(), id: None, method: None, params: None, result: None, error: None }
    }

    /// A request.
    pub fn request(id: impl Into<Id>, method: &str, params: Option<Raw>) -> Self {
        Self { id: Some(id.into()), method: Some(method.to_owned()), params, ..Self::empty() }
    }

    /// A notification.
    pub fn notification(method: &str, params: Option<Raw>) -> Self {
        Self { method: Some(method.to_owned()), params, ..Self::empty() }
    }

    /// A good answer.
    pub fn answer(id: Id, result: Raw) -> Self {
        Self { id: Some(id), result: Some(result), ..Self::empty() }
    }

    /// A bad one.
    pub fn refusal(id: Option<Id>, failure: Failure) -> Self {
        Self { id, error: Some(failure), ..Self::empty() }
    }

    /// Reads one line, or the body of an answer. One revision of the protocol let several come together.
    pub fn read(bytes: &[u8]) -> Result<Vec<Self>, serde_json::Error> {
        if bytes.iter().find(|byte| !byte.is_ascii_whitespace()) == Some(&b'[') {
            serde_json::from_slice(bytes)
        } else {
            serde_json::from_slice(bytes).map(|one| vec![one])
        }
    }

    /// What it is. A server has names of its own for its requests, so what tells them apart is the method and not the
    /// name. Nothing if it is neither one thing nor the other.
    pub fn kind(&self) -> Option<Kind> {
        match (&self.method, &self.id, self.result.is_some() || self.error.is_some()) {
            (Some(_), Some(id), false) => Some(Kind::Request(id.clone())),
            (Some(_), None, false) => Some(Kind::Notification),
            (None, id, true) => Some(Kind::Answer(id.clone())),
            _ => None,
        }
    }

    /// As one line, with its end.
    pub fn line(&self) -> Vec<u8> {
        // Bytes that came inside of a line have no end of line in them, and what we write has none either.
        let mut line = serde_json::to_vec(self).unwrap_or_default();
        line.push(b'\n');
        line
    }
}

/// Any value of ours as a piece of JSON.
pub fn raw(value: &impl Serialize) -> Raw {
    serde_json::value::to_raw_value(value).expect("what we write is JSON")
}

/// The fields of an object, without reading what is in them. Empty if it is no object.
pub fn fields(raw: &RawValue) -> BTreeMap<String, Raw> {
    serde_json::from_str(raw.get()).unwrap_or_default()
}

/// One field, read. Nothing if it is not there or is something else.
pub fn field<T: serde::de::DeserializeOwned>(raw: Option<&Raw>, name: &str) -> Option<T> {
    serde_json::from_str(fields(raw?).get(name)?.get()).ok()
}

/// The same value with its keys in order, so that two that are equal are the same text.
pub fn canonical(value: &Value) -> String {
    match value {
        Value::Object(all) => {
            let mut keys: Vec<_> = all.iter().collect();
            keys.sort_unstable_by_key(|(key, _)| *key);
            let inside: Vec<_> =
                keys.iter().map(|(key, value)| format!("{}:{}", Value::from(key.as_str()), canonical(value))).collect();
            format!("{{{}}}", inside.join(","))
        }
        Value::Array(all) => format!("[{}]", all.iter().map(canonical).collect::<Vec<_>>().join(",")),
        other => other.to_string(),
    }
}

/// The same as [`canonical`], of a piece that nobody has read, with its numbers as they are written: `Value` makes one of
/// two large numbers that differ only at the end. Nothing if it is no JSON, or nobody could read it.
pub fn canonical_raw(raw: &RawValue) -> Option<String> {
    canonical_down(raw, 128)
}

fn canonical_down(raw: &RawValue, deeper: usize) -> Option<String> {
    let (text, deeper) = (raw.get(), deeper.checked_sub(1)?);
    Some(match text.as_bytes().first()? {
        b'{' => {
            let all: BTreeMap<String, Raw> = serde_json::from_str(text).ok()?;
            let one = |(key, value): (&String, &Raw)| {
                Some(format!("{}:{}", Value::from(key.as_str()), canonical_down(value, deeper)?))
            };
            format!("{{{}}}", all.iter().map(one).collect::<Option<Vec<_>>>()?.join(","))
        }
        b'[' => {
            let all: Vec<Raw> = serde_json::from_str(text).ok()?;
            let all = all.iter().map(|one| canonical_down(one, deeper));
            format!("[{}]", all.collect::<Option<Vec<_>>>()?.join(","))
        }
        b'"' => Value::from(serde_json::from_str::<String>(text).ok()?).to_string(),
        _ => text.to_owned(),
    })
}

/// An object with these fields, for what we send.
pub fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn one(text: &str) -> Message {
        Message::read(text.as_bytes()).unwrap().remove(0)
    }

    #[test]
    fn messages_are_told_apart() {
        assert_eq!(one(r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#).kind(), Some(Kind::Request(1.into())));
        assert_eq!(one(r#"{"jsonrpc":"2.0","method":"x","params":{}}"#).kind(), Some(Kind::Notification));
        assert_eq!(
            one(r#"{"jsonrpc":"2.0","id":"a","result":{}}"#).kind(),
            Some(Kind::Answer(Some(Id::Text("a".into()))))
        );
        assert_eq!(one(r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32700}}"#).kind(), Some(Kind::Answer(None)));
        assert_eq!(one(r#"{"jsonrpc":"2.0","id":1}"#).kind(), None);
        assert_ne!(Id::from(1), Id::Text("1".into()));
        assert_eq!(Message::read(br#" [{"method":"a"},{"method":"b"}]"#).unwrap().len(), 2);
        assert!(Message::read(b"Server started").is_err());
        assert!(Message::read(b"").is_err());
    }

    #[test]
    fn what_goes_through_does_not_change() {
        let text = r#"{"jsonrpc":"2.0","id":7,"result":{"n":123456789012345678901234567890,"f":1.10,"s":"\u00e9"}}"#;
        assert_eq!(one(text).line(), format!("{text}\n").into_bytes());
    }

    #[test]
    fn two_large_numbers_are_not_the_same() {
        let of = |text: &str| canonical_raw(&RawValue::from_string(text.to_owned()).unwrap());
        assert_eq!(of(r#"{ "b": [1, {"y":1,"x":2}], "a":"\u0061" }"#).unwrap(), r#"{"a":"a","b":[1,{"x":2,"y":1}]}"#);
        assert_ne!(of(r#"{"id":123456789012345678901}"#), of(r#"{"id":123456789012345678902}"#));
        assert_eq!(of(&("[".repeat(100_000) + &"]".repeat(100_000))), None);
    }

    #[test]
    fn two_equal_values_are_the_same_text() {
        let a: Value = serde_json::from_str(r#"{"b":[1,{"y":1,"x":2}],"a":"\n"}"#).unwrap();
        let b: Value = serde_json::from_str(r#"{"a":"\n","b":[1,{"x":2,"y":1}]}"#).unwrap();
        assert_eq!(canonical(&a), canonical(&b));
        assert_eq!(canonical(&a), r#"{"a":"\n","b":[1,{"x":2,"y":1}]}"#);
        assert_ne!(canonical(&a), canonical(&json!({"a": "\n", "b": [{"x": 2, "y": 1}, 1]})));
    }
}
