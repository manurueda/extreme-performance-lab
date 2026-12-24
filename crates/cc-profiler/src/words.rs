//! What the sources have in common: names of tools, and what is private.

use lab_core::Stamp;
use lab_core::event::{Body, Event, Source};
use lab_core::private::{Sealed, Sealer};
use serde_json::Value;

/// The server in the name of a tool, as Claude Code writes it: `mcp__server__tool`.
pub fn mcp_server(tool: &str) -> Option<String> {
    let (server, _) = tool.strip_prefix("mcp__")?.split_once("__")?;
    Some(server.to_owned())
}

/// Something private as we keep it. Without a key, only its size.
pub fn seal(sealer: Option<&Sealer>, value: &Value) -> Sealed {
    let text = canonical(value);
    match sealer {
        Some(sealer) => sealer.seal(&text),
        None => Sealed::size_only(text.len() as u64),
    }
}

/// The same value always as the same text: a text as it is, and the fields of an object by their name. The stream and
/// the hooks write them in different orders, and the fingerprints have to be the same.
pub fn canonical(value: &Value) -> String {
    fn write(value: &Value, out: &mut String) {
        match value {
            Value::Object(fields) => {
                let mut fields: Vec<_> = fields.iter().collect();
                fields.sort_by_key(|(name, _)| *name);
                out.push('{');
                for (at, (name, value)) in fields.into_iter().enumerate() {
                    if at > 0 {
                        out.push(',');
                    }
                    out.push_str(&Value::from(name.as_str()).to_string());
                    out.push(':');
                    write(value, out);
                }
                out.push('}');
            }
            Value::Array(all) => {
                out.push('[');
                for (at, value) in all.iter().enumerate() {
                    if at > 0 {
                        out.push(',');
                    }
                    write(value, out);
                }
                out.push(']');
            }
            other => out.push_str(&other.to_string()),
        }
    }
    if let Value::String(text) = value {
        return text.clone();
    }
    let mut out = String::new();
    write(value, &mut out);
    out
}

/// A name that somebody else gave to something, if it can be a name: short, and with nothing that looks private.
pub fn name(value: &Value) -> Option<String> {
    let text = value.as_str().filter(|text| !text.is_empty() && text.len() <= 200)?;
    Some(lab_core::private::scrub(text))
}

/// The names of the one that all of these events are about.
#[derive(Debug, Clone, Default)]
pub struct Names {
    /// The session.
    pub session: Option<String>,
    /// The subagent.
    pub agent: Option<String>,
    /// Who launched it, if it was another one.
    pub parent: Option<String>,
    /// The request.
    pub request: Option<String>,
    /// The use of a tool.
    pub tool: Option<String>,
}

impl Names {
    /// Something that happened, with these names.
    pub fn event(&self, at: Stamp, source: Source, body: Body) -> Event {
        let mut event = Event::new(at, source, body);
        event.session_id = self.session.as_deref().map(Into::into);
        event.agent_id = self.agent.as_deref().map(Into::into);
        event.parent_id = self.parent.as_deref().map(Into::into);
        event.request_id = self.request.as_deref().map(Into::into);
        event.tool_call_id = self.tool.as_deref().map(Into::into);
        event
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_order_of_the_fields_does_not_matter() {
        let one: Value = serde_json::from_str(r#"{"b":[1,{"y":"\"","x":null}],"a":2.5}"#).unwrap();
        assert_eq!(canonical(&one), r#"{"a":2.5,"b":[1,{"x":null,"y":"\""}]}"#);
        assert_eq!(canonical(&json!("as it is")), "as it is");
        assert_eq!(seal(None, &json!("four")), Sealed::size_only(4));
    }

    #[test]
    fn servers_and_names() {
        assert_eq!(mcp_server("mcp__my_files__read_all").as_deref(), Some("my_files"));
        assert_eq!(mcp_server("Bash"), None);
        assert_eq!(name(&json!("general-purpose")).as_deref(), Some("general-purpose"));
        assert_eq!(name(&json!("x".repeat(201))), None);
        assert_eq!(name(&json!("of jane@example.com")).as_deref(), Some("of <email>"));
    }
}
