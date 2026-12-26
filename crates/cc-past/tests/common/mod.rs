//! The sessions of `cc_past::example` as Claude Code writes them, and a home for them. Nobody said any of it.
//!
//! [`SAID`] is in every text, order, result and path. A test that finds it in an answer has found something that got
//! out.
#![allow(dead_code, reason = "each file of tests uses a part")]

use cc_past::example::{self, DAY, HAIKU, NEXT, OPUS, RESUMED, SESSION};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::SystemTime;

/// What somebody said.
pub const SAID: &str = "xyzzy-said";
/// Where they worked. Only the name of the last folder may be said.
pub const CWD: &str = "/home/ana/xyzzy-said/shop";
/// What Claude Code calls the folder with those sessions.
pub const SLUG: &str = "-home-ana-xyzzy-said-shop";
/// A line that is broken.
pub const BROKEN: &str = "{\"type\":\"user\",\"message\":{\"content\":\"xyzzy-said\n";
/// A line that is still being written.
pub const HALF: &str = "{\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"xyzzy-said";

/// The same line, with these fields too.
pub fn with(mut line: Value, more: Value) -> Value {
    let (Value::Object(all), Value::Object(more)) = (&mut line, more) else { panic!("both are objects") };
    all.extend(more);
    line
}

/// The same line, without this field.
pub fn without(mut line: Value, field: &str) -> Value {
    line.as_object_mut().unwrap().remove(field);
    line
}

/// A line of the main agent with what all of them have, and this. Each one has another `uuid`.
pub fn line(kind: &str, ms: i64, more: Value) -> Value {
    static LINES: AtomicUsize = AtomicUsize::new(0);
    let common = json!({
        "type": kind,
        "uuid": format!("u{}", LINES.fetch_add(1, Ordering::Relaxed)),
        "timestamp": example::at(ms).to_string(),
        "sessionId": "s",
        "cwd": CWD,
        "isSidechain": false,
        "gitBranch": SAID,
        "version": "2.1.358",
    });
    with(common, more)
}

/// A line `user` with this content.
pub fn user(ms: i64, content: Value, more: Value) -> Value {
    with(line("user", ms, json!({ "message": { "role": "user", "content": content } })), more)
}

/// What a person writes.
pub fn person(ms: i64) -> Value {
    user(ms, json!(SAID), json!({ "promptSource": "typed" }))
}

/// What a person writes while Claude works, with a picture.
pub fn queued(ms: i64) -> Value {
    let picture = json!({ "type": "image", "source": { "type": "base64", "data": SAID } });
    user(ms, json!([{ "type": "text", "text": SAID }, picture]), json!({ "promptSource": "queued" }))
}

/// Something has ended.
pub fn notice(ms: i64) -> Value {
    user(ms, json!(SAID), json!({ "promptSource": "system", "origin": { "kind": "task-notification" } }))
}

/// A message of another session.
pub fn peer(ms: i64) -> Value {
    user(ms, json!(SAID), json!({ "isMeta": true, "origin": { "kind": "peer", "from": SAID } }))
}

/// What an agent is launched with: the first line of its file.
pub fn task(ms: i64) -> Value {
    user(ms, json!(SAID), json!({}))
}

/// A message that an agent gets later.
pub fn later(ms: i64) -> Value {
    user(ms, json!(SAID), json!({ "isMeta": true }))
}

/// Lines `user` that are a message for nobody in the file of the main agent.
pub fn nobodys(ms: i64) -> Vec<Value> {
    vec![
        user(ms, json!([{ "type": "text", "text": "[Request interrupted by user] xyzzy-said" }]), json!({})),
        line("system", ms, json!({ "subtype": "compact_boundary", "content": SAID })),
        user(ms, json!(SAID), json!({ "isCompactSummary": true })),
        user(ms, json!("<command-name>/xyzzy-said</command-name>"), json!({})),
        user(ms, json!("<local-command-stdout>xyzzy-said</local-command-stdout>"), json!({})),
        user(ms, json!("<local-command-caveat>xyzzy-said</local-command-caveat>"), json!({ "isMeta": true })),
        user(ms, json!("<system-reminder>xyzzy-said</system-reminder>"), json!({ "isMeta": true })),
    ]
}

/// Lines that are nobody's time. Some say no time, and some have what was said.
pub fn others(ms: i64) -> Vec<Value> {
    vec![
        json!({ "type": "mode", "mode": "normal", "sessionId": "s" }),
        json!({ "type": "file-history-snapshot", "messageId": "u", "snapshot": { "path": CWD } }),
        json!({ "type": "summary", "summary": SAID, "leafUuid": "u" }),
        json!({ "type": "last-prompt", "lastPrompt": SAID, "sessionId": "s" }),
        json!({ "type": "ai-title", "aiTitle": SAID, "sessionId": "s" }),
        line("queue-operation", ms, json!({ "operation": "enqueue", "content": SAID })),
        line("attachment", ms, json!({ "attachment": { "type": "file", "filename": CWD } })),
        line("system", ms, json!({ "subtype": "local_command", "content": SAID })),
        // A type that nobody knows, and that looks like a message.
        line("something-new", ms, json!({ "message": { "content": SAID }, "promptSource": "typed" })),
    ]
}

/// A line of an answer of the model. The tokens are in the order of `Tokens`.
pub fn wrote(ms: i64, id: &str, model: &str, tokens: [i64; 5], blocks: &[Value]) -> Value {
    let [input, output, read, short, long] = tokens;
    let usage = json!({
        "input_tokens": input,
        "output_tokens": output,
        "cache_read_input_tokens": read,
        "cache_creation_input_tokens": short + long,
        "cache_creation": { "ephemeral_5m_input_tokens": short, "ephemeral_1h_input_tokens": long },
    });
    let message = json!({ "id": id, "role": "assistant", "model": model, "content": blocks, "usage": usage });
    line("assistant", ms, json!({ "effort": "medium", "message": message }))
}

/// A line of an answer with one use of a tool.
pub fn asks(ms: i64, id: &str, call: &str) -> Value {
    wrote(ms, id, OPUS, [1, 2, 3, 4, 5], &[uses(call, "Bash")])
}

/// The same line, that says how much was written to the cache and not for how long.
pub fn summed(mut line: Value) -> Value {
    if let Some(usage) = line.pointer_mut("/message/usage").and_then(Value::as_object_mut) {
        usage.remove("cache_creation");
    }
    line
}

/// An error that Claude Code writes in the place of an answer.
pub fn synthetic(ms: i64) -> Value {
    with(wrote(ms, "msg_error", "<synthetic>", [0; 5], &[says()]), json!({ "isApiErrorMessage": true }))
}

/// A block with what the model thinks.
pub fn thinks() -> Value {
    json!({ "type": "thinking", "thinking": SAID, "signature": SAID })
}

/// A block with what it says.
pub fn says() -> Value {
    json!({ "type": "text", "text": SAID })
}

/// A block with a tool that it uses.
pub fn uses(id: &str, tool: &str) -> Value {
    json!({ "type": "tool_use", "id": id, "name": tool, "input": { "command": SAID, "file_path": CWD } })
}

/// What tools answered: the id of each call, and whether it failed.
pub fn answered(ms: i64, results: &[(&str, bool)]) -> Value {
    let block = |&(id, failed): &(&str, bool)| {
        let block = json!({ "type": "tool_result", "tool_use_id": id, "content": SAID });
        if failed { with(block, json!({ "is_error": true })) } else { block }
    };
    let blocks: Vec<Value> = results.iter().map(block).collect();
    user(ms, json!(blocks), json!({ "toolUseResult": { "stdout": SAID, "filePath": CWD } }))
}

/// These lines, as they are in a file.
pub fn text(lines: &[Value]) -> String {
    lines.iter().flat_map(|line| [line.to_string(), "\n".to_owned()]).collect()
}

/// The same lines in the file of this session. Those that say no session stay as they are.
pub fn of(session: &str, lines: &[Value]) -> Vec<Value> {
    let mut lines = lines.to_vec();
    for id in lines.iter_mut().filter_map(|line| line.get_mut("sessionId")) {
        *id = json!(session);
    }
    lines
}

/// The same lines in the file of this agent.
pub fn aside(agent: &str, lines: &[Value]) -> Vec<Value> {
    lines.iter().map(|line| with(line.clone(), json!({ "isSidechain": true, "agentId": agent }))).collect()
}

/// The file of the main agent of both sessions.
fn main_lines() -> Vec<Value> {
    let mut lines = others(0);
    lines.extend([
        person(0),
        // An answer has a line for each block, and only the last one says all that it wrote.
        wrote(1_200, "msg_01", OPUS, [12, 1, 18_000, 400, 500], &[thinks()]),
        wrote(4_000, "msg_01", OPUS, [12, 1, 18_000, 400, 500], &[says()]),
        wrote(5_000, "msg_01", OPUS, [12, 340, 18_000, 400, 500], &[uses("toolu_01", "Bash")]),
        answered(8_000, &[("toolu_01", true)]),
        wrote(10_000, "msg_02", OPUS, [10, 200, 20_000, 1_000, 0], &[uses("toolu_02", "Agent")]),
        wrote(10_000, "msg_02", OPUS, [10, 200, 20_000, 1_000, 0], &[uses("toolu_03", "Agent")]),
        answered(20_000, &[("toolu_02", false)]),
        answered(40_000, &[("toolu_03", false)]),
        wrote(45_000, "msg_03", OPUS, [10, 500, 21_000, 1_000, 0], &[says()]),
    ]);
    lines.extend(nobodys(50_000));
    lines.extend([
        queued(100_000),
        wrote(103_000, "msg_04", OPUS, [10, 100, 22_000, 2_000, 0], &[uses("toolu_04", "Agent")]),
        answered(103_100, &[("toolu_04", false)]),
        wrote(106_000, "msg_05", OPUS, [10, 50, 24_000, 0, 0], &[says()]),
        notice(131_000),
        synthetic(133_000),
        wrote(135_000, "msg_06", OPUS, [10, 300, 24_000, 500, 0], &[says()]),
        with(person(140_000), json!({ "promptSource": "sdk" })),
    ]);
    lines
}

/// What `agent-….meta.json` says of an agent that the main one launched.
pub fn meta(kind: &str, name: &str, call: &str, effort: &str) -> Value {
    json!({
        "agentType": kind,
        "description": name,
        "toolUseId": call,
        "spawnDepth": 1,
        "model": OPUS,
        "effort": effort,
        "finished": true,
        "cwd": CWD,
    })
}

/// A home with the files of Claude Code, and a lab with the prices of the example. They go away with this.
pub struct World {
    folder: tempfile::TempDir,
}

impl World {
    /// Without any session.
    pub fn empty() -> Self {
        let world = Self { folder: tempfile::tempdir().unwrap() };
        std::fs::create_dir_all(world.project()).unwrap();
        std::fs::create_dir_all(world.lab()).unwrap();
        std::fs::write(world.lab().join("prices.toml"), example::PRICES).unwrap();
        world
    }

    /// With both sessions of the example.
    pub fn example() -> Self {
        let world = Self::empty();
        let main = main_lines();
        let (before, after) = main.split_at(main.len() / 2);
        let (before, after) = (text(&of(SESSION, before)), text(&of(SESSION, after)));
        world.session(SESSION, &format!("{before}{BROKEN}{after}{HALF}"));
        let mut again = main;
        again.push(person(DAY));
        again.push(wrote(DAY + 5_000, "msg_07", NEXT, [10, 100, 30_000, 0, 0], &[says()]));
        world.session(RESUMED, &text(&of(RESUMED, &again)));

        // The lines of this one do not say its effort, nor for how long the cache was written.
        let a1 = [
            task(10_100),
            wrote(12_000, "msg_a1", HAIKU, [100, 200, 0, 8_000, 0], &[uses("toolu_a1", "Read")]),
            answered(13_000, &[("toolu_a1", false)]),
            wrote(19_800, "msg_a2", HAIKU, [10, 400, 8_000, 0, 0], &[says()]),
        ]
        .map(|line| without(summed(line), "effort"));
        let about = meta("general-purpose", "Look for the slow test", "toolu_02", "low");
        world.agent(SESSION, "a1", Some(&about), &text(&aside("a1", &a1)));

        // The lines of this one say another effort than the file with its name, and one is broken.
        let b2 = [
            task(10_200),
            wrote(14_000, "msg_b1", OPUS, [10, 100, 0, 0, 10_000], &[uses("toolu_b1", "Agent")]),
            answered(30_000, &[("toolu_b1", false)]),
            wrote(39_900, "msg_b2", OPUS, [10, 600, 10_000, 0, 0], &[says()]),
        ];
        let (before, after) = (text(&aside("b2", &b2[..2])), text(&aside("b2", &b2[2..])));
        let about = meta("Explore", "Read the tests", "toolu_03", "high");
        world.agent(SESSION, "b2", Some(&about), &format!("{before}{BROKEN}{after}"));

        let d4 = [
            task(14_100),
            wrote(16_000, "msg_d1", OPUS, [10, 50, 10_000, 0, 0], &[uses("toolu_d1", "Bash")]),
            answered(26_000, &[("toolu_d1", false)]),
            wrote(29_900, "msg_d2", OPUS, [10, 250, 10_000, 0, 0], &[says()]),
        ];
        let about = meta("general-purpose", "Count the tests", "toolu_b1", "medium");
        let about = with(about, json!({ "spawnDepth": 2, "parentAgentId": "b2" }));
        world.agent(SESSION, "d4", Some(&about), &text(&aside("d4", &d4)));

        // Its tool never ends, and somebody is writing in its file.
        let c3 = [
            task(103_100),
            wrote(110_000, "msg_c1", OPUS, [10, 100, 0, 10_000, 0], &[uses("toolu_c1", "Bash")]),
            wrote(125_000, "msg_c2", OPUS, [10, 1_000, 10_000, 0, 0], &[says()]),
            later(128_000),
            wrote(130_000, "msg_c3", OPUS, [10, 30, 11_000, 0, 0], &[says()]),
        ];
        let about = meta("general-purpose", "Write the notes", "toolu_04", "medium");
        world.agent(SESSION, "c3", Some(&about), &format!("{}{HALF}", text(&aside("c3", &c3))));

        let results = world.project().join(SESSION).join("tool-results");
        std::fs::create_dir_all(&results).unwrap();
        std::fs::write(results.join("toolu_01.txt"), SAID).unwrap();
        world
    }

    /// The home.
    pub fn home(&self) -> PathBuf {
        self.folder.path().join("home")
    }

    /// The folder of Claude Code.
    pub fn claude(&self) -> PathBuf {
        self.home().join(".claude")
    }

    /// The folder with the sessions of the project.
    pub fn project(&self) -> PathBuf {
        self.claude().join("projects").join(SLUG)
    }

    /// The lab.
    pub fn lab(&self) -> PathBuf {
        self.folder.path().join("lab")
    }

    /// Writes the file of a session.
    pub fn session(&self, id: &str, text: &str) {
        std::fs::write(self.project().join(format!("{id}.jsonl")), text).unwrap();
    }

    /// Writes the files of an agent. Without `meta`, nobody says what it is called.
    pub fn agent(&self, session: &str, id: &str, meta: Option<&Value>, text: &str) {
        self.agent_in("", session, id, meta, text);
    }

    /// The same in a folder that is deeper, as each workflow has one.
    pub fn agent_in(&self, deeper: &str, session: &str, id: &str, meta: Option<&Value>, text: &str) {
        let folder = self.project().join(session).join("subagents").join(deeper);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(format!("agent-{id}.jsonl")), text).unwrap();
        if let Some(meta) = meta {
            std::fs::write(folder.join(format!("agent-{id}.meta.json")), meta.to_string()).unwrap();
        }
    }

    /// Everything in the folder of Claude Code: when it changed, and what is inside.
    pub fn everything(&self) -> BTreeMap<PathBuf, (SystemTime, Vec<u8>)> {
        fn look(path: &Path, all: &mut BTreeMap<PathBuf, (SystemTime, Vec<u8>)>) {
            let about = std::fs::symlink_metadata(path).unwrap();
            let inside = if about.is_file() { std::fs::read(path).unwrap_or_default() } else { Vec::new() };
            all.insert(path.to_owned(), (about.modified().unwrap(), inside));
            if about.is_dir() {
                std::fs::read_dir(path).unwrap().for_each(|entry| look(&entry.unwrap().path(), all));
            }
        }
        let mut all = BTreeMap::new();
        look(&self.claude(), &mut all);
        all
    }

    /// The program in this home and this lab, with its clock at UTC and nothing of whoever runs the test.
    pub fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_cc-past"));
        command.env_clear().env("HOME", self.home()).env("CC_LAB_HOME", self.lab()).env("TZ", "UTC");
        command.current_dir(self.home());
        command
    }

    /// Everything that the program says to these arguments.
    pub fn ask(&self, arguments: &[&str]) -> Output {
        self.command().args(arguments).output().unwrap()
    }

    /// Its answer, if it ends with this code.
    #[track_caller]
    pub fn said(&self, arguments: &[&str], code: i32) -> String {
        let output = self.ask(arguments);
        let complaints = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(code), "{arguments:?}: {complaints}");
        String::from_utf8(output.stdout).unwrap()
    }

    /// Its answer with `--json`, line by line.
    #[track_caller]
    pub fn lines(&self, arguments: &[&str], code: i32) -> Vec<Value> {
        let arguments: Vec<&str> = arguments.iter().copied().chain(["--json"]).collect();
        self.said(&arguments, code).lines().map(|line| serde_json::from_str(line).unwrap()).collect()
    }
}

/// Fails if two answers are not the same in JSON. Dollars have a billionth of room, because whoever adds them up can do
/// it in another order.
#[track_caller]
pub fn same(got: &impl Serialize, wanted: &impl Serialize) {
    let (got, wanted) = (serde_json::to_value(got).unwrap(), serde_json::to_value(wanted).unwrap());
    let mut all = Vec::new();
    differences("", &got, &wanted, &mut all);
    assert!(all.is_empty(), "{}", all.join("\n"));
}

fn differences(place: &str, got: &Value, wanted: &Value, all: &mut Vec<String>) {
    match (got, wanted) {
        (Value::Object(got), Value::Object(wanted)) => {
            let names: BTreeSet<&String> = got.keys().chain(wanted.keys()).collect();
            for name in names {
                match (got.get(name), wanted.get(name)) {
                    (Some(got), Some(wanted)) => differences(&format!("{place}.{name}"), got, wanted, all),
                    (Some(_), None) => all.push(format!("{place}.{name}: nobody wants it")),
                    (None, _) => all.push(format!("{place}.{name}: it is missing")),
                }
            }
        }
        (Value::Array(got), Value::Array(wanted)) if got.len() == wanted.len() => {
            for (at, (got, wanted)) in got.iter().zip(wanted).enumerate() {
                differences(&format!("{place}[{at}]"), got, wanted, all);
            }
        }
        (Value::Number(a), Value::Number(b)) if (a.as_f64().unwrap() - b.as_f64().unwrap()).abs() < 1e-9 => {}
        _ if got == wanted => {}
        _ => all.push(format!("{place}: {got}, and not {wanted}")),
    }
}
