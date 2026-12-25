//! What Claude Code tells a hook, as events.
//!
//! A hook is a program that Claude Code starts at a moment of its work, with a JSON object on standard input. Ours only
//! looks. It says nothing on standard output, because that would reach the model, and it always ends with 0, because
//! with 2 it would stop what was going to happen.

use crate::words::{Names, exit_code, mcp_server, name, seal, seal_answer};
use lab_core::Stamp;
use lab_core::event::{Body, Event, RequestFailed, SessionFinished, SessionStarted, Source};
use lab_core::private::Sealer;
use serde_json::Value;

/// The moments for which our hook makes sense, and whether Claude Code may go on without waiting for it.
///
/// Those that do not wait cost nothing to whoever works. But when the program is about to end nobody waits for them, so
/// at an end they are of the others.
pub const EVENTS: [(&str, bool); 14] = [
    ("SessionStart", true),
    ("UserPromptSubmit", true),
    ("PreToolUse", true),
    ("PostToolUse", true),
    ("PostToolUseFailure", true),
    ("PermissionRequest", true),
    ("PermissionDenied", true),
    ("SubagentStart", true),
    ("SubagentStop", false),
    ("PreCompact", true),
    ("PostCompact", true),
    ("Stop", false),
    ("StopFailure", false),
    ("SessionEnd", false),
];

/// What this input of a hook says that happened at this moment. Nothing if it is about something that we do not keep.
pub fn events(input: &Value, at: Stamp, sealer: Option<&Sealer>) -> Vec<Event> {
    let get = |field: &str| input[field].as_str().filter(|text| !text.is_empty()).map(str::to_owned);
    let mut names = Names {
        session: get("session_id"),
        agent: get("agent_id"),
        parent: get("parent_agent_id"),
        request: None,
        tool: get("tool_use_id"),
    };
    let tool = || name(&input["tool_name"]).unwrap_or_else(|| "?".to_owned());
    let agent_type = || name(&input["agent_type"]);
    let finished = |ok: bool, output: &Value| Body::ToolFinished {
        tool: tool(),
        ok: Some(ok),
        duration_ms: input["duration_ms"].as_f64(),
        output: Some(seal_answer(sealer, output)),
        exit_code: if ok { None } else { exit_code(&tool(), output) },
    };
    let event = input["hook_event_name"].as_str().unwrap_or_default();
    // Claude Code has helpers of its own, such as the one that writes a summary. Nobody launched them and nothing says
    // that they begin. They have the name of an agent and no type, and what they do is of whoever they work for.
    if matches!(event, "SubagentStop" | "StopFailure") && agent_type().is_none() {
        names.agent = None;
        if event == "SubagentStop" {
            return Vec::new();
        }
    }
    let body = match event {
        "SessionStart" => Body::SessionStarted(SessionStarted {
            model: name(&input["model"]),
            effort: name(&input["effort"]["level"]),
            permission_mode: name(&input["permission_mode"]),
            start: name(&input["source"]),
            ..Default::default()
        }),
        "SessionEnd" => Body::SessionFinished(SessionFinished { reason: name(&input["reason"]), ..Default::default() }),
        // When an agent of the background ends, Claude Code tells itself so, and it is not somebody with a task.
        "UserPromptSubmit" if input["prompt"].as_str().is_some_and(|said| said.starts_with("<task-notification>")) => {
            return Vec::new();
        }
        "UserPromptSubmit" => Body::PromptSent,
        "PreToolUse" => {
            let tool = tool();
            let mcp_server = name(&input["mcp_server"]["name"]).or_else(|| mcp_server(&tool));
            Body::ToolStarted { tool, mcp_server, input: Some(seal(sealer, &input["tool_input"])) }
        }
        "PostToolUse" => finished(true, &input["tool_response"]),
        "PostToolUseFailure" => finished(false, &input["error"]),
        "PermissionRequest" => Body::PermissionAsked { tool: tool() },
        // Only the mode `auto` calls it.
        "PermissionDenied" => {
            Body::PermissionAnswered { tool: tool(), allowed: false, by: Some("classifier".into()), waited_ms: None }
        }
        "SubagentStart" => Body::AgentStarted { agent_type: agent_type(), background: None },
        "SubagentStop" => {
            Body::AgentFinished { agent_type: agent_type(), ok: None, duration_ms: None, tool_uses: None, tokens: None }
        }
        "PreCompact" => Body::CompactionStarted { trigger: name(&input["trigger"]) },
        "PostCompact" => Body::CompactionFinished {
            trigger: name(&input["trigger"]),
            tokens_before: None,
            tokens_after: None,
            duration_ms: None,
            // Nobody calls it if there is no summary.
            ok: Some(true),
        },
        "Stop" => {
            // The main agent has nothing more to say, but those of the background may go on.
            let going = input["background_tasks"].as_array().into_iter().flatten();
            let going = going.filter(|task| task["status"] == "running").count();
            Body::Note { text: format!("the main agent stops, with {going} in the background") }
        }
        "StopFailure" => {
            Body::RequestFailed(RequestFailed { error: name(&input["error"]), last: true, ..Default::default() })
        }
        _ => return Vec::new(),
    };
    vec![names.event(at, Source::Hook, body)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use lab_core::Clock;
    use lab_core::clock::ManualClock;
    use serde_json::json;

    fn one(input: Value) -> Event {
        let mut all = events(&input, ManualClock::new().now(), Some(&Sealer::new([1; 32])));
        assert_eq!(all.len(), 1, "{input}");
        all.remove(0)
    }

    #[test]
    fn what_the_real_one_says() {
        let lines = include_str!("../tests/data/hooks.jsonl").lines().filter(|line| !line.is_empty());
        let clock = ManualClock::new();
        let all: Vec<_> =
            lines.flat_map(|line| events(&serde_json::from_str(line).unwrap(), clock.now(), None)).collect();
        let count = |is: fn(&Body) -> bool| all.iter().filter(|event| is(&event.body)).count();
        assert_eq!(count(|body| matches!(body, Body::ToolStarted { .. })), 8);
        assert_eq!(count(|body| matches!(body, Body::ToolFinished { ok: Some(true), .. })), 8);
        assert_eq!(count(|body| matches!(body, Body::AgentStarted { .. })), 3);
        assert_eq!(count(|body| matches!(body, Body::AgentFinished { .. })), 3);
        // Four prompts, and three of them are only agents that have ended.
        assert_eq!(count(|body| matches!(body, Body::PromptSent)), 1);
        assert!(all.iter().all(|event| event.session_id.is_some()));
        let written = serde_json::to_string(&all).unwrap();
        for private in ["hello from", "PART-", "/tmp", "scenario says"] {
            assert!(!written.contains(private), "{private}");
        }
    }

    #[test]
    fn a_tool_of_a_subagent() {
        let event = one(json!({
            "hook_event_name": "PreToolUse", "session_id": "s", "agent_id": "a", "tool_use_id": "t",
            "tool_name": "mcp__files__read", "tool_input": { "b": 1, "a": 2 },
        }));
        assert_eq!((event.agent_id, event.tool_call_id), (Some("a".into()), Some("t".into())));
        let Body::ToolStarted { mcp_server, input, .. } = event.body else { panic!() };
        assert_eq!(mcp_server.as_deref(), Some("files"));
        assert_eq!(input.unwrap(), Sealer::new([1; 32]).seal(r#"{"a":2,"b":1}"#));
    }

    #[test]
    fn an_answer_in_blocks_is_as_large_as_its_text() {
        let event = one(json!({
            "hook_event_name": "PostToolUse", "session_id": "s", "tool_use_id": "t", "tool_name": "mcp__files__read",
            "tool_response": [{ "type": "text", "text": "{\"a\": 1}" }],
        }));
        let Body::ToolFinished { output, .. } = event.body else { panic!() };
        assert_eq!(output.unwrap().bytes, 8);
    }

    #[test]
    fn whoever_writes_a_summary_is_no_agent() {
        // As the real one says it, when a summary ends well and when it does not.
        let input = |event: &str| {
            json!({
                "hook_event_name": event, "session_id": "s", "agent_id": "a72e", "agent_type": "", "error": "unknown",
                "stop_hook_active": false,
            })
        };
        assert_eq!(events(&input("SubagentStop"), ManualClock::new().now(), None), []);
        let failed = one(input("StopFailure"));
        assert!(matches!(failed.body, Body::RequestFailed(RequestFailed { last: true, .. })));
        assert_eq!(failed.agent_id, None);
        let mut of_agent = input("StopFailure");
        of_agent["agent_type"] = "general-purpose".into();
        assert_eq!(one(of_agent).agent_id, Some("a72e".into()));
    }

    #[test]
    fn what_makes_no_sense_is_nothing() {
        for odd in [json!(null), json!([1]), json!({ "hook_event_name": 3 }), json!({ "hook_event_name": "Tomorrow" })]
        {
            assert_eq!(events(&odd, ManualClock::new().now(), None), []);
        }
        let event = one(json!({ "hook_event_name": "PostToolUseFailure", "tool_name": 7, "error": "no" }));
        assert!(matches!(event.body, Body::ToolFinished { ok: Some(false), exit_code: None, .. }));
        let code = |event: &str, field: &str| {
            let mut input = json!({ "hook_event_name": event, "tool_name": "Bash" });
            input[field] = "Exit code 3\nit is not there".into();
            let Body::ToolFinished { exit_code, .. } = one(input).body else { panic!("no tool") };
            exit_code.and_then(|code| code.value().copied())
        };
        assert_eq!(code("PostToolUseFailure", "error"), Some(3));
        // A command that went well can print anything.
        assert_eq!(code("PostToolUse", "tool_response"), None);
    }
}
