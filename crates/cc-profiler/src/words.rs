//! What the sources have in common: names of tools, and what is private.

use lab_core::event::{Body, Event, Source};
use lab_core::private::{Sealed, Sealer};
use lab_core::{Observed, Stamp};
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

/// What a tool answered. Its size is that of what it says: when that comes in blocks, neither their fields nor the bars
/// before quotes and new lines are of the answer. The fingerprint is of all of it, as for anything else.
pub fn seal_answer(sealer: Option<&Sealer>, answer: &Value) -> Sealed {
    let mut sealed = seal(sealer, answer);
    if let Some(blocks) = answer.as_array().filter(|all| all.iter().all(|one| one["type"].is_string())) {
        let size = |one: &Value| match one["text"].as_str().filter(|_| one["type"] == "text") {
            Some(text) => text.len(),
            // A picture or something else, as it comes.
            None => canonical(one).len(),
        };
        sealed.bytes = blocks.iter().map(size).sum::<usize>() as u64;
    }
    sealed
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

/// What a command ended with, from what Claude Code answers when it fails: `Exit code 3`, alone on the first line. It has
/// no field for it, and says nothing of one that did not fail. Only for the tools that run a command: what another one
/// answers can begin with the same words.
pub fn exit_code(tool: &str, answer: &Value) -> Option<Observed<i32>> {
    if !matches!(tool, "Bash" | "PowerShell") {
        return None;
    }
    let text = answer.as_str().or_else(|| {
        let first = answer.as_array()?.first()?;
        first["text"].as_str().filter(|_| first["type"] == "text")
    })?;
    let digits = text.split('\n').next()?.strip_prefix("Exit code ")?;
    let is_number = (1..=3).contains(&digits.len()) && digits.bytes().all(|byte| byte.is_ascii_digit());
    let code = digits.parse().ok().filter(|code| is_number && *code <= 255)?;
    Some(Observed::estimated(code, "read from the words with which Claude Code tells that a command failed"))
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
    fn an_answer_is_as_large_as_what_it_says() {
        let text = "{\"a\":\n1}".repeat(1000);
        let block = json!({"type": "text", "text": text});
        let size = |answer: &Value| seal_answer(None, answer).bytes;
        assert!(canonical(&json!([block])).len() > 11_000);
        assert_eq!((size(&json!(text)), size(&json!([block])), size(&json!([block, block]))), (8000, 8000, 16_000));
        let picture = json!({"type": "image", "data": "abcd"});
        assert_eq!(size(&json!([block, picture])), 8000 + canonical(&picture).len() as u64);
        // What is no list of blocks has the size that it always had.
        for other in [json!({"stdout": "a\"b"}), json!([1, "two"])] {
            assert_eq!(size(&other), canonical(&other).len() as u64);
        }
        // Two sources see the same answer by its fingerprint, and that does not change.
        let sealer = Sealer::new([1; 32]);
        let whole = json!([block]);
        assert_eq!(seal_answer(Some(&sealer), &whole).fingerprint, seal(Some(&sealer), &whole).fingerprint);
    }

    #[test]
    fn a_return_code_is_only_read_where_it_is_said() {
        let code = |tool: &str, answer: Value| exit_code(tool, &answer).and_then(|code| code.value().copied());
        assert_eq!(code("Bash", json!("Exit code 3\nno such file")), Some(3));
        assert_eq!(code("PowerShell", json!("Exit code 255")), Some(255));
        assert_eq!(code("Bash", json!([{ "type": "text", "text": "Exit code 1\n" }])), Some(1));
        // Known by its words is not known.
        assert_eq!(exit_code("Bash", &json!("Exit code 3")).unwrap().measured(), None);
        for other in [
            "",
            "Exit code ",
            "Exit code 3 or so",
            "Exit code 3: no",
            "Exit code -1",
            "Exit code +1",
            "Exit code 256",
            "Exit code 0003",
            "exit code 3",
            " Exit code 3",
            "It said:\nExit code 3",
            "Command timed out after 2m",
        ] {
            assert_eq!(code("Bash", json!(other)), None, "{other}");
        }
        assert_eq!(code("Read", json!("Exit code 3")), None);
        assert_eq!(code("Bash", json!({ "stdout": "Exit code 3" })), None);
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
