//! Sessions that the tests make up, in a folder like the one of Claude Code, and the program that reads them.
#![allow(dead_code, reason = "each file of tests uses a part of this")]

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// The folder of the project of most of these sessions, as Claude Code calls it, and as it is.
pub const SHOP: &str = "-home-ana-shop";
pub const SHOP_IS: &str = "/home/ana/shop";
/// The two sessions that most of the tests ask about.
pub const FIRST: &str = "5f3c0000-aaaa-4aaa-8aaa-0000000000e1";
pub const SECOND: &str = "77ab0000-bbbb-4bbb-8bbb-0000000000e2";

/// What an hour of these costs is easy to work out by hand.
pub const PRICES: &str = "\
[claude-opus-5-6]
input = 4.0
output = 20.0
cache_read = 0.2
cache_write_5m = 5.0
cache_write_1h = 8.0

[claude-haiku-9]
input = 1
output = 2
cache_read = 0
cache_write_5m = 1
cache_write_1h = 1
";

/// A home with sessions of Claude Code, a lab, and a file with prices.
pub struct World {
    folder: tempfile::TempDir,
}

impl World {
    pub fn new() -> Self {
        let world = Self { folder: tempfile::tempdir().unwrap() };
        world.write("lab/lab.toml", "");
        world.write("prices.toml", PRICES);
        std::fs::create_dir_all(world.projects()).unwrap();
        world
    }

    pub fn path(&self, name: &str) -> PathBuf {
        std::fs::canonicalize(self.folder.path()).unwrap().join(name)
    }

    pub fn projects(&self) -> PathBuf {
        self.path("home/.claude/projects")
    }

    pub fn write(&self, name: &str, text: impl AsRef<[u8]>) -> PathBuf {
        let path = self.path(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path
    }

    /// The file of a session.
    pub fn session(&self, project: &str, id: &str, lines: &[Value]) -> PathBuf {
        self.write(&format!("home/.claude/projects/{project}/{id}.jsonl"), text(lines))
    }

    /// The file of a subagent, and the one that says what it is called.
    pub fn agent(&self, session: &str, id: &str, about: Option<Value>, lines: &[Value]) -> PathBuf {
        let name = format!("home/.claude/projects/{SHOP}/{session}/subagents/agent-{id}");
        if let Some(about) = about {
            self.write(&format!("{name}.meta.json"), about.to_string());
        }
        self.write(&format!("{name}.jsonl"), text(lines))
    }

    pub fn command(&self, arguments: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_cc-past"));
        command
            .args(arguments)
            .env_clear()
            .env("HOME", self.path("home"))
            .env("TZ", "UTC")
            .env("CC_LAB_HOME", self.path("lab"))
            .current_dir(self.path("lab"));
        command
    }

    pub fn run(&self, arguments: &[&str]) -> Output {
        self.command(arguments).output().unwrap()
    }

    /// What it answers with `--json` and the prices of the tests, one for each line.
    pub fn json(&self, arguments: &[&str]) -> Vec<Value> {
        let prices = self.path("prices.toml");
        let output = self.run(&[arguments, &["--json", "--prices", prices.to_str().unwrap()]].concat());
        let (out, err) = both(&output);
        assert_eq!(output.status.code(), Some(0), "{arguments:?}: {err}");
        out.lines().map(|line| serde_json::from_str(line).unwrap_or_else(|_| panic!("{line}"))).collect()
    }

    /// The same, for what answers with one thing.
    pub fn one(&self, arguments: &[&str]) -> Value {
        let mut all = self.json(arguments);
        assert_eq!(all.len(), 1, "{arguments:?}: {all:#?}");
        all.remove(0)
    }

    /// What a person reads, with the prices of the tests.
    pub fn say(&self, arguments: &[&str]) -> String {
        let prices = self.path("prices.toml");
        let output = self.run(&[arguments, &["--prices", prices.to_str().unwrap()]].concat());
        let (out, err) = both(&output);
        assert_eq!(output.status.code(), Some(0), "{arguments:?}: {err}");
        out
    }
}

/// This part of an answer, as numbers or words that are easy to compare.
pub fn pick(value: &Value, names: &[&str]) -> Vec<Value> {
    names.iter().map(|name| value[*name].clone()).collect()
}

pub fn both(output: &Output) -> (String, String) {
    let text = |bytes: &[u8]| String::from_utf8(bytes.to_vec()).unwrap();
    (text(&output.stdout), text(&output.stderr))
}

pub fn text(lines: &[Value]) -> String {
    lines.iter().map(|line| format!("{line}\n")).collect()
}

/// So many seconds after ten in the morning of the first of December, as Claude Code writes it.
pub fn at(seconds: f64) -> String {
    let ms = 1_796_119_200_000 + (seconds * 1000.0).round() as i64;
    let time = jiff::Timestamp::from_millisecond(ms).unwrap();
    format!("{}.{:03}Z", time.strftime("%Y-%m-%dT%H:%M:%S"), ms.rem_euclid(1000))
}

/// A line with what all of them have, and with this besides.
pub fn line(kind: &str, seconds: f64, more: Value) -> Value {
    let mut line = json!({
        "type": kind, "uuid": format!("u-{kind}-{seconds}"), "timestamp": at(seconds), "sessionId": FIRST,
        "cwd": SHOP_IS, "isSidechain": false, "version": "2.1.358",
    });
    merge(&mut line, more);
    line
}

pub fn merge(line: &mut Value, more: Value) {
    let Value::Object(more) = more else { panic!("it is not an object") };
    line.as_object_mut().unwrap().extend(more);
}

/// What a person writes.
pub fn person(seconds: f64, text: &str) -> Value {
    line("user", seconds, json!({ "promptSource": "typed", "message": { "role": "user", "content": text } }))
}

/// What an agent is asked when it is born.
pub fn task(seconds: f64, text: &str) -> Value {
    line("user", seconds, json!({ "isSidechain": true, "message": { "role": "user", "content": text } }))
}

/// What says that something has ended.
pub fn notice(seconds: f64) -> Value {
    let about = json!({
        "promptSource": "system", "origin": { "kind": "task-notification" },
        "message": { "role": "user", "content": "<task-notification>it has ended</task-notification>" },
    });
    line("user", seconds, about)
}

/// The tokens of the request: input, output, read from the cache, and written there for five minutes and for an hour.
pub fn usage(tokens: [u64; 5]) -> Value {
    json!({
        "input_tokens": tokens[0], "output_tokens": tokens[1], "cache_read_input_tokens": tokens[2],
        "cache_creation_input_tokens": tokens[3] + tokens[4],
        "cache_creation": { "ephemeral_5m_input_tokens": tokens[3], "ephemeral_1h_input_tokens": tokens[4] },
    })
}

/// The tokens of a request that nobody cares about: 10 of input and 1 of output, that cost 60 millionths of a dollar.
pub const FEW: [u64; 5] = [10, 1, 0, 0, 0];

/// A piece of an answer.
pub fn answer(seconds: f64, id: &str, tokens: [u64; 5], block: Value) -> Value {
    let message = json!({
        "id": id, "role": "assistant", "model": "claude-opus-5-6", "content": [block], "usage": usage(tokens),
    });
    line("assistant", seconds, json!({ "effort": "medium", "message": message }))
}

/// An answer in words.
pub fn says(seconds: f64, id: &str) -> Value {
    answer(seconds, id, FEW, json!({ "type": "text", "text": "it is done" }))
}

/// An answer that uses a tool.
pub fn uses(seconds: f64, id: &str, tool: &str, call: &str) -> Value {
    answer(seconds, id, FEW, json!({ "type": "tool_use", "id": call, "name": tool, "input": { "command": "ls" } }))
}

/// What the tool answers.
pub fn result(seconds: f64, call: &str) -> Value {
    let block = json!({ "type": "tool_result", "tool_use_id": call, "content": "a file" });
    line("user", seconds, json!({ "message": { "role": "user", "content": [block] } }))
}

/// The same, when it has failed.
pub fn failure(seconds: f64, call: &str) -> Value {
    let block = json!({ "type": "tool_result", "tool_use_id": call, "is_error": true, "content": "no" });
    line("user", seconds, json!({ "message": { "role": "user", "content": [block] } }))
}

/// The same line in another model.
pub fn with_model(mut line: Value, model: &str) -> Value {
    line["message"]["model"] = json!(model);
    line
}

/// The same line with something else in it.
pub fn with(mut line: Value, more: Value) -> Value {
    merge(&mut line, more);
    line
}

/// What the file next to that of an agent says.
pub fn about(kind: &str, description: &str, call: &str) -> Value {
    json!({
        "agentType": kind, "description": description, "toolUseId": call, "spawnDepth": 1,
        "model": "claude-opus-5-6", "effort": "medium", "finished": true,
    })
}

/// A session with three agents. The main one launches two and waits for both, and the second one launches another.
///
/// ```text
/// second    0    10    20    40    50    70    90 … 200   210
/// main      ##########################################   ######
/// a1             ###############
/// b2             ###########################
/// c3                   ###############
/// ```
pub fn shop(world: &World) {
    world.session(
        SHOP,
        FIRST,
        &[
            person(0.0, "find the slow test"),
            answer(5.0, "msg_1", [100, 200, 3000, 40, 50], json!({ "type": "text", "text": "I ask two" })),
            answer(10.0, "msg_1", [100, 200, 3000, 40, 50], call("Agent", "toolu_a")),
            answer(10.0, "msg_1", [100, 200, 3000, 40, 50], call("Agent", "toolu_b")),
            result(40.0, "toolu_a"),
            result(70.0, "toolu_b"),
            uses(75.0, "msg_2", "Bash", "toolu_x"),
            failure(85.0, "toolu_x"),
            says(90.0, "msg_3"),
            person(200.0, "thanks"),
            says(210.0, "msg_4"),
        ],
    );
    let first = [task(10.0, "look here"), uses(12.0, "msg_a1", "Bash", "toolu_y"), result(20.0, "toolu_y")];
    let first = [&first[..], &[says(40.0, "msg_a2")]].concat();
    world.agent(FIRST, "a1", Some(about("general-purpose", "Look for the slow test", "toolu_a")), &first);
    let second = [
        task(10.0, "look there"),
        with_model(uses(15.0, "msg_b1", "Agent", "toolu_c"), "claude-haiku-9"),
        result(50.0, "toolu_c"),
        with_model(says(70.0, "msg_b2"), "claude-haiku-9"),
    ];
    world.agent(FIRST, "b2", Some(about("Explore", "Read the old notes", "toolu_b")), &second);
    let mut third = about("Explore", "Count the tests", "toolu_c");
    merge(&mut third, json!({ "parentAgentId": "b2", "spawnDepth": 2 }));
    world.agent(FIRST, "c3", Some(third), &[task(20.0, "count"), says(50.0, "msg_c1")]);
}

pub fn call(tool: &str, id: &str) -> Value {
    json!({ "type": "tool_use", "id": id, "name": tool, "input": { "prompt": "look" } })
}

/// Everything that is in a folder: each file with its content and when it changed.
pub fn everything(folder: &Path) -> Vec<(PathBuf, Vec<u8>, std::time::SystemTime)> {
    let mut all = Vec::new();
    let mut left = vec![folder.to_owned()];
    while let Some(folder) = left.pop() {
        all.push((folder.clone(), Vec::new(), folder.metadata().unwrap().modified().unwrap()));
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                left.push(path);
            } else {
                all.push((path.clone(), std::fs::read(&path).unwrap(), path.metadata().unwrap().modified().unwrap()));
            }
        }
    }
    all.sort();
    all
}
