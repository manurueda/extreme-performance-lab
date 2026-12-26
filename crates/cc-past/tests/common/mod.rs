//! Writes invented sessions as Claude Code writes the real ones, and runs the program on them.
//!
//! Nobody ever reads the real ones here. Wherever they have what was said, a command, a result or a path, these have
//! [`SAID`], and [`Place::run`] looks for a piece of it in all that the program answers. So every test is also a test of that.
#![allow(dead_code, reason = "each file of tests uses a part")]

use cc_past::json::{AtOnce, ByAgent, ByRound, ByTool, Cost, Listed, PathPiece, Shown, Utc};
use cc_past::model::Tokens;
use serde_json::{Value, json};
use std::ffi::{OsStr, OsString};
use std::fs::{File, OpenOptions, create_dir_all};
use std::io::Write as _;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use tempfile::TempDir;

/// What nobody may ever read. It says the same again and again, so that any five letters of it have [`PIECE`]: a text that
/// was cut and the bit that an error repeats are seen too. It is in the lines that count for nothing, and in the name of the
/// folder where all of it is, so a path of there cannot get out either. In a path it is never the folder of a person: that
/// one is taken out of every name, and nobody would see that the rest got out.
pub const SAID: &str = "zq7zq7zq7zq7zq7zq7";
/// The least that anybody could see of [`SAID`].
const PIECE: &str = "zq7";

/// Whether some of what nobody may read is in a text.
pub fn tells(text: &str) -> bool {
    text.to_lowercase().contains(PIECE)
}

/// The moment 0 of every invented session: 2026-12-01T10:00:00.000Z.
pub const START: u64 = 1_796_119_200_000;

/// What a request has, if nobody says anything else. It costs [`USD`].
pub const TOKENS: [u64; 5] = [10, 100, 1_000, 200, 50];
/// What one with [`TOKENS`] costs with `claude-opus-5-6`: 0.00004 + 0.002 + 0.0002 + 0.001 + 0.0004.
pub const USD: f64 = 0.00364;

/// Invented prices. `claude-mystery-1` has none.
pub const PRICES: &str = "
[claude-opus-5-6]
input = 4.0
output = 20.0
cache_read = 0.2
cache_write_5m = 5.0
cache_write_1h = 8.0

[claude-sonnet-5-6]
input = 2.0
output = 10.0
cache_read = 0.1
cache_write_5m = 2.5
cache_write_1h = 4.0

[claude-haiku-5-5]
input = 0.1
output = 0.5
cache_read = 0.01
cache_write_5m = 0.125
cache_write_1h = 0.2

[claude-haiku-5-5.long]
over = 100_000
input = 0.5
output = 2.5
cache_read = 0.05
cache_write_5m = 0.625
cache_write_1h = 1.0
";

/// A moment, in seconds after [`START`]. It can be before.
pub fn at(seconds: f64) -> Utc {
    Utc(START.saturating_add_signed((seconds * 1000.0).round() as i64))
}

/// A folder `projects` with invented sessions, a table of prices beside it, and a home with nothing.
pub struct Place {
    folder: TempDir,
}

impl Place {
    pub fn new() -> Self {
        let folder = tempfile::Builder::new().prefix(SAID).tempdir().unwrap();
        let place = Self { folder };
        create_dir_all(place.projects()).unwrap();
        create_dir_all(place.home()).unwrap();
        std::fs::write(place.prices(), PRICES).unwrap();
        place
    }

    pub fn path(&self) -> PathBuf {
        self.folder.path().to_owned()
    }

    pub fn projects(&self) -> PathBuf {
        self.folder.path().join("projects")
    }

    pub fn prices(&self) -> PathBuf {
        self.folder.path().join("prices.toml")
    }

    /// The program runs here, and thinks that it is the home of somebody.
    pub fn home(&self) -> PathBuf {
        self.folder.path().join("home")
    }

    /// The folder of a project, as Claude Code calls it.
    pub fn project(&self, project: &str) -> PathBuf {
        self.projects().join(format!("-home-{SAID}-{project}"))
    }

    /// The file of a session. If it is there already, what is written goes after.
    pub fn session(&self, project: &str, id: &str) -> Writer {
        Writer::of(self.project(project).join(format!("{id}.jsonl")), project, id, None)
    }

    /// The file of an agent of a session, and the one beside it if somebody says what it has.
    pub fn agent(&self, project: &str, session: &str, id: &str, about: Option<Value>) -> Writer {
        let folder = self.project(project).join(session).join("subagents");
        let writer = Writer::of(folder.join(format!("agent-{id}.jsonl")), project, session, Some(id));
        if let Some(about) = about {
            std::fs::write(folder.join(format!("agent-{id}.meta.json")), about.to_string()).unwrap();
        }
        writer
    }

    /// Runs the program on these sessions and with these prices, if `words` do not say others.
    pub fn run(&self, words: &[&str]) -> Output {
        let mut all: Vec<OsString> = words.iter().map(OsString::from).collect();
        for (option, value) in [("--from", self.projects()), ("--prices", self.prices())] {
            if !words.iter().any(|word| word.split('=').next() == Some(option)) {
                all.extend([option.into(), value.into_os_string()]);
            }
        }
        self.run_with(&all, &[])
    }

    /// Runs the program with these words and these variables, and nothing else of whoever tests: in UTC, and in a home
    /// where there is nothing. Whatever it answers, it says nothing that was said and no path.
    pub fn run_with(&self, words: &[impl AsRef<OsStr>], variables: &[(&str, &OsStr)]) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_cc-past"));
        command.args(words).current_dir(self.home()).env_clear().env("HOME", self.home()).env("TZ", "UTC");
        if let Some(which) = std::env::var_os("CC_PAST_BREAK") {
            command.env("CC_PAST_BREAK", which);
        }
        let output = command.envs(variables.iter().copied()).stdin(Stdio::null()).output().unwrap();
        for text in [&output.stdout, &output.stderr] {
            let text = String::from_utf8_lossy(text);
            assert!(!tells(&text), "it says what nobody may read: {text}");
        }
        output
    }

    /// What it answers with `--json`, line by line.
    pub fn json(&self, words: &[&str]) -> Vec<Value> {
        let output = self.run(&[words, &["--json"]].concat());
        assert_eq!(output.status.code(), Some(0), "{words:?}: {}", String::from_utf8_lossy(&output.stderr));
        let text = String::from_utf8(output.stdout).unwrap();
        text.lines().map(|line| serde_json::from_str(line).unwrap()).collect()
    }
}

/// How an agent is called, for [`Place::agent`]: what it was launched for, its type, and the call that did it.
pub fn about(name: &str, kind: &str, call: &str) -> Value {
    json!({
        "agentType": kind, "description": name, "toolUseId": call, "spawnDepth": 1, "model": "claude-opus-5-6",
        "effort": "medium", "finished": true, "prompt": SAID,
    })
}

/// Writes the lines of one agent. Moments are in seconds after [`START`], and can go back.
pub struct Writer {
    file: File,
    project: String,
    session: String,
    agent: Option<String>,
    model: String,
    tokens: [u64; 5],
    lines: u64,
}

impl Writer {
    /// The lines of an agent in any file, for those that are not where [`Place::session`] and [`Place::agent`] put them.
    pub fn of(path: PathBuf, project: &str, session: &str, agent: Option<&str>) -> Self {
        create_dir_all(path.parent().unwrap()).unwrap();
        Self {
            file: OpenOptions::new().create(true).append(true).open(path).unwrap(),
            project: project.to_owned(),
            session: session.to_owned(),
            agent: agent.map(str::to_owned),
            model: "claude-opus-5-6".to_owned(),
            tokens: TOKENS,
            lines: 0,
        }
    }

    /// The person writes.
    pub fn person(&mut self, at: f64) -> &mut Self {
        self.user(at, json!(SAID), json!({"promptSource": "typed"}))
    }

    /// What a subagent is born with.
    pub fn order(&mut self, at: f64) -> &mut Self {
        self.user(at, json!(SAID), json!({}))
    }

    /// A later message for a subagent.
    pub fn message(&mut self, at: f64) -> &mut Self {
        self.user(at, json!(SAID), json!({"isMeta": true}))
    }

    /// Claude Code says that an agent or a command has ended.
    pub fn notice(&mut self, at: f64) -> &mut Self {
        let more = json!({"promptSource": "system", "origin": {"kind": "task-notification"}});
        self.user(at, json!(format!("<task-notification>{SAID}</task-notification>")), more)
    }

    /// Another session writes.
    pub fn peer(&mut self, at: f64) -> &mut Self {
        self.user(at, json!(SAID), json!({"isMeta": true, "origin": {"kind": "peer"}}))
    }

    /// The person interrupts.
    pub fn stops(&mut self, at: f64) -> &mut Self {
        self.user(at, json!([{"type": "text", "text": "[Request interrupted by user]"}]), json!({}))
    }

    /// A piece of an answer with words.
    pub fn says(&mut self, at: f64, request: &str) -> &mut Self {
        self.answer(at, request, json!({"type": "text", "text": SAID}))
    }

    /// A piece of an answer that calls a tool.
    pub fn calls(&mut self, at: f64, request: &str, tool: &str, call: &str) -> &mut Self {
        let input = json!({"command": SAID, "file_path": format!("/home/somebody/{SAID}/notes.txt")});
        self.answer(at, request, json!({"type": "tool_use", "id": call, "name": tool, "input": input}))
    }

    /// What a tool answered.
    pub fn result(&mut self, at: f64, call: &str) -> &mut Self {
        self.user(at, json!([{"type": "tool_result", "tool_use_id": call, "content": SAID}]), json!({}))
    }

    /// The same, and it failed.
    pub fn fails(&mut self, at: f64, call: &str) -> &mut Self {
        let result = json!([{"type": "tool_result", "tool_use_id": call, "content": SAID, "is_error": true}]);
        self.user(at, result, json!({"toolUseResult": {"stdout": SAID}}))
    }

    /// Who answers from now on, and with how many tokens: input, output, read from the cache, written to it for five
    /// minutes, and for an hour.
    pub fn uses(&mut self, model: &str, tokens: [u64; 5]) -> &mut Self {
        (self.model, self.tokens) = (model.to_owned(), tokens);
        self
    }

    /// Lines that are in the real files and count for nothing. Most have no time, and some have what was said.
    pub fn noise(&mut self, at: f64) -> &mut Self {
        self.line(json!({"type": "custom-title", "customTitle": SAID, "sessionId": self.session}));
        self.line(json!({"type": "last-prompt", "lastPrompt": SAID, "sessionId": self.session}));
        self.line(json!({"type": "summary", "summary": SAID, "leafUuid": "u1"}));
        self.line(json!({"type": "queue-operation", "operation": "enqueue", "content": SAID}));
        self.line(json!({"type": "file-history-snapshot", "snapshot": {"trackedFileBackups": {SAID: SAID}}}));
        self.line(json!({"type": "what-nobody-knows-yet", "text": SAID, "message": SAID}));
        self.put(at, "system", json!({"subtype": "compact_boundary", "content": SAID}));
        self.put(at, "attachment", json!({"attachment": {"type": "file", "filename": SAID, "content": SAID}}));
        self.user(at, json!(SAID), json!({"isCompactSummary": true}));
        self.user(at, json!(format!("<command-name>{SAID}</command-name>")), json!({}));
        self.user(at, json!(format!("<local-command-stdout>{SAID}</local-command-stdout>")), json!({}));
        self.user(at, json!(format!("<local-command-caveat>{SAID}</local-command-caveat>")), json!({"isMeta": true}))
    }

    /// Any line.
    pub fn line(&mut self, any: Value) -> &mut Self {
        self.raw(&format!("{any}\n"))
    }

    /// Any text, as it is.
    pub fn raw(&mut self, text: &str) -> &mut Self {
        self.file.write_all(text.as_bytes()).unwrap();
        self
    }

    /// A piece of an answer, with any block.
    pub fn answer(&mut self, at: f64, request: &str, block: Value) -> &mut Self {
        let [input, output, cache_read, five_minutes, an_hour] = self.tokens;
        let usage = json!({
            "input_tokens": input, "output_tokens": output, "cache_read_input_tokens": cache_read,
            "cache_creation_input_tokens": five_minutes + an_hour,
            "cache_creation": {"ephemeral_5m_input_tokens": five_minutes, "ephemeral_1h_input_tokens": an_hour},
        });
        let message = json!({
            "id": request, "role": "assistant", "model": self.model, "content": [block], "usage": usage,
        });
        self.put(at, "assistant", json!({"effort": "medium", "message": message}))
    }

    /// Anything that comes in, with any content, and with `more` in the line, such as who sent it.
    pub fn user(&mut self, at: f64, content: Value, more: Value) -> &mut Self {
        let mut line = json!({"message": {"role": "user", "content": content}});
        add(&mut line, more);
        self.put(at, "user", line)
    }

    /// A line of any kind, with all that those with a time have.
    pub fn put(&mut self, at: f64, kind: &str, more: Value) -> &mut Self {
        self.lines += 1;
        let mut line = json!({
            "type": kind, "uuid": format!("{}-{}-{}", self.session, self.agent.as_deref().unwrap_or("main"), self.lines),
            "timestamp": self::at(at).to_string(), "sessionId": self.session, "version": "2.1.358",
            "cwd": format!("/home/somebody/{SAID}/{}", self.project), "gitBranch": SAID,
            "isSidechain": self.agent.is_some(),
        });
        if let Some(agent) = &self.agent {
            line["agentId"] = json!(agent);
        }
        add(&mut line, more);
        self.line(line)
    }
}

fn add(line: &mut Value, more: Value) {
    let (Value::Object(line), Value::Object(more)) = (line, more) else { panic!("a line is an object") };
    line.extend(more);
}

/// An agent that waits for two at once: the main one goes from 0 to 80, A from 10 to 40 and B from 10 to 70.
pub const FOREGROUND: &str = "1f0e4c1d-0001-4000-8000-000000000001";
/// Two agents that tell when they end: the main one goes from 0 to 12, from 40 to 45 and from 100 to 110, A from 10 to 40 and
/// B from 10 to 100.
pub const BACKGROUND: &str = "2b0e4c1d-0002-4000-8000-000000000002";
/// An agent with agents of its own: the main one goes from 0 to 100, X from 10 to 90, and inside of it Y from 20 to 60 and Z
/// from 20 to 80.
pub const NESTED: &str = "3e0e4c1d-0003-4000-8000-000000000003";

/// Writes [`FOREGROUND`]: 4 requests with [`TOKENS`].
pub fn foreground(place: &Place) {
    let mut main = place.session("shop", FOREGROUND);
    main.noise(0.0).person(0.0).calls(10.0, "f1", "Agent", "call-a").calls(10.0, "f1", "Agent", "call-b");
    main.result(40.0, "call-a").result(70.0, "call-b").says(80.0, "f2");
    let agent = |id, name, kind, call| place.agent("shop", FOREGROUND, id, Some(about(name, kind, call)));
    agent("a1a1a1", "Look for the slow test", "Explore", "call-a").order(10.0).says(40.0, "f3");
    agent("b1b1b1", "Rewrite the discounts", "shop-tester", "call-b").order(10.0).says(70.0, "f4");
}

/// Writes [`BACKGROUND`]: 6 requests with [`TOKENS`].
pub fn background(place: &Place) {
    let mut main = place.session("shop", BACKGROUND);
    main.noise(0.0).person(0.0).calls(10.0, "b1", "Agent", "call-a").calls(10.0, "b1", "Agent", "call-b");
    main.result(10.5, "call-a").result(10.5, "call-b").says(12.0, "b2");
    main.notice(40.0).says(45.0, "b3").notice(100.0).says(110.0, "b4");
    let agent = |id, name, call| place.agent("shop", BACKGROUND, id, Some(about(name, "general-purpose", call)));
    agent("a2a2a2", "Read how the cart adds up", "call-a").order(10.0).says(40.0, "b5");
    agent("b2b2b2", "Run the whole suite again", "call-b").order(10.0).says(100.0, "b6");
}

/// Writes [`NESTED`]: 6 requests with [`TOKENS`].
pub fn nested(place: &Place) {
    let mut main = place.session("weather", NESTED);
    main.noise(0.0).person(0.0).calls(10.0, "n1", "Agent", "call-x").result(90.0, "call-x").says(100.0, "n2");
    let x = about("Review the forecast", "general-purpose", "call-x");
    let mut x = place.agent("weather", NESTED, "c3c3c3", Some(x));
    x.order(10.0).calls(20.0, "n3", "Agent", "call-y").calls(20.0, "n3", "Agent", "call-z");
    x.result(60.0, "call-y").result(80.0, "call-z").says(90.0, "n4");
    for (id, name, call, end, request) in
        [("d3d3d3", "Look for old data", "call-y", 60.0, "n5"), ("e3e3e3", "Try to break it", "call-z", 80.0, "n6")]
    {
        let mut about = about(name, "Explore", call);
        about["parentAgentId"] = json!("c3c3c3");
        place.agent("weather", NESTED, id, Some(about)).order(20.0).says(end, request);
    }
}

/// What `show` says of an invented session, for whoever draws it. All of its numbers agree with each other. The person
/// writes at 0 and at 1000, and it has an agent that is waited for (1), one in the background (2) with one of its own (3),
/// and one of which nobody knows anything but its work (4), with a model without a price.
pub fn shown() -> Shown {
    let id = "5f3c2a1b-7c1d-4e0a-9b1e-2d3c4b5a6f70";
    let text = |text: &str| Some(text.to_owned());
    let tokens = |[input, output, cache_read, cache_write_5m, cache_write_1h]: [u64; 5]| Tokens {
        input,
        output,
        cache_read,
        cache_write_5m,
        cache_write_1h,
    };
    let mystery = "claude-mystery-1";
    let known = |usd: f64| Cost { cost_usd: Some(usd), cost_known_usd: usd, no_price: Vec::new() };
    let part = |usd: f64| Cost { cost_usd: None, cost_known_usd: usd, no_price: vec![mystery.to_owned()] };
    let agent = |number: usize, agent: &str, spans: &[(f64, f64)]| {
        let spans: Vec<(u64, u64)> = spans.iter().map(|(from, until)| (at(*from).0, at(*until).0)).collect();
        ByAgent {
            agent: agent.to_owned(),
            number,
            effort: text("medium"),
            started: spans.first().map(|span| Utc(span.0)),
            ended: spans.last().map(|span| Utc(span.1)),
            stretches: spans.len(),
            working_ms: spans.iter().map(|span| span.1 - span.0).sum(),
            spans,
            ..ByAgent::default()
        }
    };
    let by_agent = vec![
        ByAgent {
            kind: text("main"),
            models: vec!["claude-opus-5-6".to_owned()],
            path_ms: 120_000,
            requests: 6,
            tokens: tokens([60, 6_000, 600_000, 30_000, 10_000]),
            cost: known(0.47024),
            tools: 5,
            ..agent(0, "main", &[(0.0, 100.0), (160.0, 200.0), (1000.0, 1060.0)])
        },
        ByAgent {
            name: text("Look for the slow test"),
            kind: text("Explore"),
            parent: text("main"),
            background: Some(false),
            models: vec!["claude-sonnet-5-6".to_owned()],
            path_ms: 50_000,
            requests: 3,
            tokens: tokens([30, 3_000, 90_000, 12_000, 0]),
            cost: known(0.06906),
            tools: 4,
            ..agent(1, "a1b2c3", &[(10.0, 60.0)])
        },
        ByAgent {
            name: text("Rewrite the discounts"),
            kind: text("shop-tester"),
            parent: text("main"),
            background: Some(true),
            models: vec!["claude-opus-5-6".to_owned()],
            path_ms: 30_000,
            requests: 4,
            tokens: tokens([40, 2_500, 120_000, 20_000, 0]),
            cost: known(0.17416),
            tools: 5,
            ..agent(2, "a2c3d4", &[(70.0, 160.0)])
        },
        ByAgent {
            name: text("Write the cases that nobody tests"),
            kind: text("general-purpose"),
            parent: text("a2c3d4"),
            background: Some(false),
            models: vec!["claude-sonnet-5-6".to_owned()],
            path_ms: 60_000,
            requests: 2,
            tokens: tokens([20, 1_000, 40_000, 8_000, 0]),
            cost: known(0.03404),
            tools: 3,
            ..agent(3, "a3d4e5", &[(80.0, 140.0)])
        },
        ByAgent {
            effort: None,
            models: vec![mystery.to_owned()],
            requests: 2,
            tokens: tokens([10, 500, 10_000, 0, 0]),
            cost: part(0.0),
            tools: 1,
            ..agent(4, "a4e5f6", &[(1010.0, 1050.0)])
        },
    ];
    let round = |n, from, until, working_ms, waiting_ms, requests, cost| ByRound {
        n,
        started: at(from),
        ended: at(until),
        working_ms,
        waiting_ms,
        requests,
        cost,
    };
    let tool = |tool: &str, [calls, failed, unfinished]: [usize; 3], total_ms, longest_ms| ByTool {
        tool: tool.to_owned(),
        calls,
        failed,
        unfinished,
        total_ms,
        longest_ms,
    };
    let piece = |agent: &str, from, until| PathPiece {
        agent: agent.to_owned(),
        started: at(from),
        ms: at(until).0 - at(from).0,
    };
    Shown {
        whole: Listed {
            session: id.to_owned(),
            project: text("shop"),
            started: at(0.0),
            ended: at(1060.0),
            elapsed_ms: 1_060_000,
            working_ms: 260_000,
            waiting_ms: 800_000,
            rounds: 2,
            agents: 4,
            most_at_once: 3,
            requests: 17,
            tokens: by_agent.iter().map(|one| one.tokens).sum(),
            cost: part(0.7475),
            broken_lines: 0,
            unread: Vec::new(),
        },
        by_round: vec![
            round(1, 0.0, 1000.0, 200_000, 800_000, 13, known(0.6475)),
            round(2, 1000.0, 1060.0, 60_000, 0, 4, part(0.1)),
        ],
        by_agent,
        by_tool: vec![
            tool("Agent", [4, 0, 0], 150_500, 60_000),
            tool("Bash", [5, 1, 1], 42_000, 20_000),
            tool("mcp__browser__screenshot", [2, 0, 0], 3_000, 1_800),
            tool("Read", [7, 0, 0], 1_400, 400),
        ],
        at_once: AtOnce { most: 3, ms: [(0, 800_000), (1, 100_000), (2, 140_000), (3, 20_000)].into() },
        path: vec![
            piece("main", 0.0, 10.0),
            piece("a1b2c3", 10.0, 60.0),
            piece("main", 60.0, 70.0),
            piece("a2c3d4", 70.0, 80.0),
            piece("a3d4e5", 80.0, 140.0),
            piece("a2c3d4", 140.0, 160.0),
            piece("main", 160.0, 200.0),
            piece("main", 1000.0, 1060.0),
        ],
    }
}
