//! What the two ages of the protocol say, in our words.
//!
//! Until `2025-11-25`, a client and a server begin with `initialize` and remember each other. Since `2026-07-28`, each
//! request says everything about itself and nobody remembers anything. Servers of both kinds are in use.

use crate::rpc::{Raw, field, fields};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// The revision without a beginning that we speak.
pub const MODERN: &str = "2026-07-28";
/// Those with `initialize` that we speak, the newest first.
pub const LEGACY: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// Fields of `_meta` that a modern request has.
pub const META_VERSION: &str = "io.modelcontextprotocol/protocolVersion";
/// What the client can do.
pub const META_CAPABILITIES: &str = "io.modelcontextprotocol/clientCapabilities";
/// Who the client says that it is.
pub const META_CLIENT: &str = "io.modelcontextprotocol/clientInfo";
/// Who the server says that it is.
pub const META_SERVER: &str = "io.modelcontextprotocol/serverInfo";
/// Of which `subscriptions/listen` a notification is.
pub const META_SUBSCRIPTION: &str = "io.modelcontextprotocol/subscriptionId";

/// One of the two ages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Era {
    /// `2026-07-28` and later: every request on its own.
    Modern,
    /// `2025-11-25` and before: with `initialize`.
    Legacy,
}

impl Era {
    /// Its name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Modern => "modern",
            Self::Legacy => "legacy",
        }
    }
}

/// Who we say that we are.
pub fn us() -> Value {
    json!({"name": "cc-mcp", "version": env!("CARGO_PKG_VERSION")})
}

/// The `_meta` that every modern request of ours has. We can do nothing for a server, and say so.
pub fn meta() -> Map<String, Value> {
    let mut meta = Map::new();
    meta.insert(META_VERSION.to_owned(), MODERN.into());
    meta.insert(META_CLIENT.to_owned(), us());
    meta.insert(META_CAPABILITIES.to_owned(), json!({}));
    meta
}

/// The version that a request says in its `_meta`. Nothing if it is one of the old ones.
pub fn modern_version(params: Option<&Raw>) -> Option<String> {
    let meta: Raw = field(params, "_meta")?;
    serde_json::from_str(fields(&meta).get(META_VERSION)?.get()).ok()
}

/// A tool, as a server tells about it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tool {
    /// Its name.
    pub name: String,
    /// Its name for people.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// What it does. The model reads this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// What it takes.
    #[serde(default)]
    pub input_schema: Value,
    /// What it answers, if it says so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_schema: Option<Value>,
    /// What it says about itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub annotations: Option<Hints>,
    /// Only in `2025-11-25`: whether it can or must be called as a task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub execution: Option<Value>,
    /// What it says to one client and not to all.
    #[serde(default, rename = "_meta", skip_serializing_if = "Option::is_none")]
    pub meta: Option<Value>,
}

/// What a tool says about itself. Nobody checks it, so it is as true as the server is honest.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Hints {
    /// It changes nothing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub read_only_hint: Option<bool>,
    /// It can destroy something.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub destructive_hint: Option<bool>,
    /// To do it twice is the same as to do it once.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub idempotent_hint: Option<bool>,
    /// It deals with what is outside, such as the web.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open_world_hint: Option<bool>,
}

/// The four hints of a tool once what it does not say is what the protocol says that it means: the worst.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[allow(missing_docs)]
pub struct Effects {
    pub read_only: bool,
    pub destructive: bool,
    pub idempotent: bool,
    pub open_world: bool,
}

impl Tool {
    /// What it says that it does.
    pub fn effects(&self) -> Effects {
        let hints = self.annotations.clone().unwrap_or_default();
        let read_only = hints.read_only_hint.unwrap_or(false);
        Effects {
            read_only,
            destructive: !read_only && hints.destructive_hint.unwrap_or(true),
            idempotent: read_only || hints.idempotent_hint.unwrap_or(false),
            open_world: hints.open_world_hint.unwrap_or(true),
        }
    }

    /// Whether to do it twice does no harm, if it is honest.
    pub fn repeatable(&self) -> bool {
        self.effects().idempotent
    }

    /// Whether it cannot be called as any other.
    pub fn only_as_a_task(&self) -> bool {
        self.execution.as_ref().is_some_and(|execution| execution["taskSupport"] == "required")
    }

    /// How many characters it asks Claude Code to let through in one answer.
    pub fn asks_for_chars(&self) -> Option<u64> {
        self.meta.as_ref()?.get("anthropic/maxResultSizeChars")?.as_u64()
    }

    /// The names of what it cannot do without.
    pub fn required(&self) -> Vec<&str> {
        self.input_schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str).collect()
    }

    /// How many bytes of it the model has in front: its name, its description and what it takes.
    pub fn bytes(&self) -> u64 {
        let schema = self.input_schema.to_string().len();
        (self.name.len() + self.description.as_deref().unwrap_or_default().len() + schema) as u64
    }

    /// Headers that a call has to have over HTTP: for each parameter with `x-mcp-header`, its path and the name of the
    /// header. An error if the server wrote one that cannot be, and then nobody may use the tool.
    pub fn header_params(&self) -> Result<Vec<(Vec<String>, String)>, String> {
        let mut found = Vec::new();
        headers_in(&self.input_schema, &mut Vec::new(), &mut found)?;
        for (at, (_, name)) in found.iter().enumerate() {
            if found[..at].iter().any(|(_, other): &(Vec<String>, String)| other.eq_ignore_ascii_case(name)) {
                return Err(format!("two parameters have the header {name}"));
            }
        }
        Ok(found)
    }
}

fn headers_in(schema: &Value, path: &mut Vec<String>, found: &mut Vec<(Vec<String>, String)>) -> Result<(), String> {
    if path.len() > 16 {
        return Err("a schema that is too deep".to_owned());
    }
    for (name, inside) in schema["properties"].as_object().into_iter().flatten() {
        path.push(name.clone());
        if let Some(header) = inside.get("x-mcp-header") {
            let header = header.as_str().unwrap_or_default();
            let token = !header.is_empty()
                && header.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b));
            let simple = matches!(inside["type"].as_str(), Some("string" | "integer" | "boolean"));
            if !token || !simple {
                return Err(format!("the header of `{}` cannot be", path.join(".")));
            }
            found.push((path.clone(), header.to_owned()));
        }
        headers_in(inside, path, found)?;
        path.pop();
    }
    Ok(())
}

/// The value of a header with something that may not fit in one.
pub fn header_value(text: &str) -> String {
    let plain = text.bytes().all(|b| (0x20..0x7f).contains(&b)) && text.trim() == text;
    if plain && !(text.starts_with("=?base64?") && text.ends_with("?=")) {
        text.to_owned()
    } else {
        format!("=?base64?{}?=", base64(text.as_bytes()))
    }
}

/// What [`header_value`] wrote. Nothing if it is wrong.
pub fn read_header_value(text: &str) -> Option<String> {
    match text.strip_prefix("=?base64?").and_then(|text| text.strip_suffix("?=")) {
        Some(coded) => String::from_utf8(from_base64(coded)?).ok(),
        None => Some(text.to_owned()),
    }
}

const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64(bytes: &[u8]) -> String {
    let mut out = String::new();
    for three in bytes.chunks(3) {
        let number = three.iter().fold(0u32, |all, byte| all << 8 | u32::from(*byte)) << (8 * (3 - three.len()));
        for at in 0..4 {
            let letter = LETTERS[(number >> (18 - 6 * at) & 63) as usize];
            out.push(if at <= three.len() { char::from(letter) } else { '=' });
        }
    }
    out
}

fn from_base64(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(4) {
        return None;
    }
    let text = text.strip_suffix("==").or_else(|| text.strip_suffix('=')).unwrap_or(text);
    let mut out = Vec::new();
    for four in text.as_bytes().chunks(4) {
        let mut number = 0u32;
        for letter in four {
            number = number << 6 | LETTERS.iter().position(|one| one == letter)? as u32;
        }
        number <<= 6 * (4 - four.len());
        out.extend_from_slice(&number.to_be_bytes()[1..four.len().max(1)]);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn tool(value: Value) -> Tool {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn what_a_tool_does_not_say_is_the_worst() {
        let silent = tool(json!({"name": "a", "inputSchema": {"type": "object"}}));
        assert_eq!(
            silent.effects(),
            Effects { read_only: false, destructive: true, idempotent: false, open_world: true }
        );
        let reader = tool(json!({"name": "a", "inputSchema": {}, "annotations": {"readOnlyHint": true, "title": "A"}}));
        assert!(reader.repeatable() && !reader.effects().destructive);
        assert!(!silent.repeatable());
    }

    #[test]
    fn headers_of_parameters() {
        let with = |schema: Value| tool(json!({"name": "a", "inputSchema": schema})).header_params();
        let good = json!({"properties": {
            "region": {"type": "string", "x-mcp-header": "Region"},
            "in": {"type": "object", "properties": {"n": {"type": "integer", "x-mcp-header": "N"}}},
        }});
        assert_eq!(
            with(good).unwrap(),
            [(vec!["in".into(), "n".into()], "N".into()), (vec!["region".into()], "Region".into())]
        );
        for bad in [
            json!({"properties": {"a": {"type": "number", "x-mcp-header": "A"}}}),
            json!({"properties": {"a": {"type": "string", "x-mcp-header": "A B"}}}),
            json!({"properties": {"a": {"type": "string", "x-mcp-header": "A"}, "b": {"type": "string", "x-mcp-header": "a"}}}),
        ] {
            assert!(with(bad).is_err());
        }
    }

    #[test]
    fn values_of_headers() {
        assert_eq!(header_value("us-west1"), "us-west1");
        // RFC 4648 has these.
        assert_eq!(base64(b"fooba"), "Zm9vYmE=");
        assert_eq!(base64(b"foob"), "Zm9vYg==");
        assert_eq!(header_value(" a"), "=?base64?IGE=?=");
        assert_eq!(header_value("=?base64?x?="), "=?base64?PT9iYXNlNjQ/eD89?=");
        assert_eq!(read_header_value("=?base64?*?="), None);
    }

    proptest! {
        #[test]
        fn a_header_says_what_was_put_in_it(text: String) {
            let value = header_value(&text);
            prop_assert!(value.bytes().all(|b| (0x20..0x7f).contains(&b)));
            prop_assert_eq!(read_header_value(&value), Some(text));
        }
    }
}
