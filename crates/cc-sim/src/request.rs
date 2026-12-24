//! What Claude Code asks, as far as a rule can look at it.

use hyper::HeaderMap;
use serde_json::Value;
use std::collections::BTreeMap;

/// A request to the model.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Asked {
    /// The session, as Claude Code calls it.
    pub session: Option<String>,
    /// The subagent, if it is not the main one.
    pub agent: Option<String>,
    /// Who launched that subagent, if it was another one.
    pub parent: Option<String>,
    /// The type of the agent, if Claude Code says it.
    pub agent_type: Option<String>,
    /// What the request is for, if Claude Code says it.
    pub class: Option<String>,
    /// The model.
    pub model: String,
    /// Whether the answer has to come in pieces.
    pub stream: bool,
    /// How many answers there will be in the conversation with this one.
    pub turn: u64,
    /// The first thing that somebody said.
    pub prompt: String,
    /// What was said after the last answer.
    pub text: String,
    /// The results of tools that came after the last answer.
    pub results: Vec<ToolResult>,
    /// The names of the tools that the model has.
    pub tools: Vec<String>,
    /// How many tokens this is, more or less: a token for every four bytes.
    pub tokens: u64,
}

/// What a tool answered.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolResult {
    /// The name of the tool. Nothing if nobody had used it.
    pub tool: Option<String>,
    /// The words.
    pub text: String,
    /// Whether it says that it went wrong.
    pub failed: bool,
}

/// How many tokens so many bytes are, more or less.
pub fn estimate(bytes: usize) -> u64 {
    (bytes as u64).div_ceil(4)
}

impl Asked {
    /// Reads a request. An error is what is wrong with it.
    pub fn read(headers: &HeaderMap, body: &[u8]) -> Result<Self, String> {
        let body: Value = serde_json::from_slice(body).map_err(|problem| format!("this is not JSON: {problem}"))?;
        let messages = body["messages"].as_array().ok_or("messages: Field required")?;
        let model = body["model"].as_str().ok_or("model: Field required")?.to_owned();
        let header = |name: &str| headers.get(name).and_then(|value| value.to_str().ok()).map(str::to_owned);
        let role = |message: &Value| message["role"].as_str().unwrap_or_default().to_owned();

        let mut names = BTreeMap::new();
        let mut answers = 0;
        let mut last_answer = None;
        for (at, message) in messages.iter().enumerate() {
            if role(message) != "assistant" {
                continue;
            }
            // Two in a row are one answer that somebody has cut in two.
            if last_answer.is_none_or(|last| last + 1 != at) {
                answers += 1;
            }
            last_answer = Some(at);
            for block in message["content"].as_array().into_iter().flatten() {
                if let (Some("tool_use"), Some(id), Some(name)) =
                    (block["type"].as_str(), block["id"].as_str(), block["name"].as_str())
                {
                    names.insert(id, name);
                }
            }
        }

        let said = |message: &Value| {
            if role(message) == "user" { words(&message["content"]) } else { String::new() }
        };
        let after = &messages[last_answer.map_or(0, |last| last + 1)..];
        let mut results = Vec::new();
        for block in after.iter().filter_map(|message| message["content"].as_array()).flatten() {
            if block["type"] == "tool_result" {
                results.push(ToolResult {
                    tool: block["tool_use_id"].as_str().and_then(|id| names.get(id)).map(|name| (*name).to_owned()),
                    text: words(&block["content"]),
                    failed: block["is_error"].as_bool().unwrap_or(false),
                });
            }
        }
        let size = |part: &str| body.get(part).map_or(0, |part| part.to_string().len());
        Ok(Self {
            session: header("x-claude-code-session-id"),
            agent: header("x-claude-code-agent-id"),
            parent: header("x-claude-code-parent-agent-id"),
            agent_type: header("x-claude-code-agent-type"),
            class: header("x-claude-code-request-class"),
            model,
            stream: body["stream"].as_bool().unwrap_or(false),
            turn: answers + 1,
            prompt: messages.iter().map(said).find(|text| !text.is_empty()).unwrap_or_default(),
            text: after.iter().map(said).filter(|text| !text.is_empty()).collect::<Vec<_>>().join("\n"),
            results,
            tools: body["tools"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|tool| tool["name"].as_str().map(str::to_owned))
                .collect(),
            tokens: estimate(size("messages") + size("system") + size("tools")),
        })
    }
}

/// The text of a content, that is a text or a list of blocks. What tools answered is not here.
fn words(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(blocks) => blocks
            .iter()
            .filter(|block| block["type"] == "text")
            .filter_map(|block| block["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_conversation_with_tools() {
        let mut headers = HeaderMap::new();
        headers.insert("x-claude-code-agent-id", "a1".parse().unwrap());
        let body = json!({
            "model": "m", "stream": true, "tools": [{ "name": "Bash" }, { "type": "odd" }],
            "messages": [
                { "role": "user", "content": [{ "type": "text", "text": "do" }, { "type": "text", "text": "it" }] },
                { "role": "assistant", "content": [{ "type": "tool_use", "id": "t1", "name": "Bash", "input": {} }] },
                { "role": "assistant", "content": [{ "type": "tool_use", "id": "t2", "name": "Read", "input": {} }] },
                { "role": "user", "content": [
                    { "type": "tool_result", "tool_use_id": "t1", "content": "fine" },
                    { "type": "tool_result", "tool_use_id": "t2", "is_error": true, "content": [{ "type": "text", "text": "no" }] },
                    { "type": "text", "text": "go on" },
                ] },
            ],
        });
        let asked = Asked::read(&headers, body.to_string().as_bytes()).unwrap();
        assert_eq!((asked.turn, asked.prompt.as_str(), asked.text.as_str()), (2, "do\nit", "go on"));
        assert_eq!(asked.agent.as_deref(), Some("a1"));
        assert_eq!(asked.tools, ["Bash"]);
        assert_eq!(
            asked.results,
            [
                ToolResult { tool: Some("Bash".into()), text: "fine".into(), failed: false },
                ToolResult { tool: Some("Read".into()), text: "no".into(), failed: true },
            ]
        );
    }

    #[test]
    fn what_is_not_a_request_is_an_error_and_not_a_panic() {
        let read = |body: &str| Asked::read(&HeaderMap::new(), body.as_bytes());
        for bad in ["", "[]", "{}", r#"{"messages":[]}"#, r#"{"model":3,"messages":[]}"#, "nothing"] {
            assert!(read(bad).is_err(), "{bad}");
        }
        let odd = read(r#"{"model":"m","messages":[1,{"role":2},{"role":"user","content":{"a":1}}]}"#).unwrap();
        assert_eq!((odd.turn, odd.prompt.as_str()), (1, ""));
    }
}
