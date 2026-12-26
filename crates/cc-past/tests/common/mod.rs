//! Writes invented sessions as Claude Code does, on a temporary folder. Times are milliseconds from [`BEGIN`].
//!
//! Wherever somebody would have said something, there is [`SECRET`] in it: whoever finds it in an answer has found a leak.
#![allow(dead_code, reason = "each file of tests uses a part")]

use cc_past::Past;
use cc_past::answer::{Agent, Show};
use cc_past::prices::Prices;
use jiff::Timestamp;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// A word that nobody may see again.
pub const SECRET: &str = "SECRET";
/// When every session begins.
pub const BEGIN: &str = "2026-12-01T10:00:00Z";
/// Where they worked, if nobody says another thing. Only the last folder is not a secret.
pub const SHOP: &str = "/home/SECRET-ana/shop";
/// The model of every answer, if nobody says another one.
pub const OPUS: &str = "claude-opus-5-6";
/// What an answer uses, if nobody says it: input, output, read from the cache, and written there for 5 minutes and an hour.
pub const TOKENS: [u64; 5] = [10, 200, 3000, 400, 50];

/// The moment so many milliseconds after the beginning.
pub fn at(ms: i64) -> Timestamp {
    let begin: Timestamp = BEGIN.parse().unwrap();
    Timestamp::from_millisecond(begin.as_millisecond() + ms).unwrap()
}

/// The stretches of an agent, in milliseconds from the beginning.
pub fn stretches(agent: &Agent) -> Vec<(i64, i64)> {
    agent.spans.iter().map(|span| (since_begin(span.started), since_begin(span.ended))).collect()
}

/// So many milliseconds after the beginning.
pub fn since_begin(moment: Timestamp) -> i64 {
    moment.as_millisecond() - at(0).as_millisecond()
}

/// The folder with all the sessions. It goes when the test ends.
pub struct Folder {
    folder: tempfile::TempDir,
}

impl Folder {
    /// One without any session.
    pub fn new() -> Self {
        Self { folder: tempfile::tempdir().unwrap() }
    }

    /// One with these files, without the names of the agents.
    pub fn with(files: &[&Lines]) -> Self {
        let folder = Self::new();
        files.iter().for_each(|lines| folder.write(lines));
        folder
    }

    pub fn path(&self) -> &Path {
        self.folder.path()
    }

    pub fn past(&self) -> Past {
        Past::open(self.path()).unwrap()
    }

    /// This session from the inside, without prices. There is nothing to remark.
    #[track_caller]
    pub fn show(&self, session: &str) -> Show {
        let told = self.past().show(session, &Prices::default()).unwrap();
        assert_eq!(told.remarks, [""; 0]);
        told.answer
    }

    /// Writes the file of an agent where it belongs.
    pub fn write(&self, lines: &Lines) {
        let path = self.file(lines);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, &lines.bytes).unwrap();
    }

    /// Writes the file of a subagent, and next to it what it is called.
    pub fn agent(&self, lines: &Lines, meta: &Value) {
        self.write(lines);
        self.meta(lines, &meta.to_string());
    }

    /// Writes what a subagent is called, as it is here.
    pub fn meta(&self, lines: &Lines, text: &str) {
        std::fs::write(self.file(lines).with_extension("meta.json"), text).unwrap();
    }

    /// Where the file of an agent is.
    pub fn file(&self, lines: &Lines) -> PathBuf {
        let plain = |letter: char| if letter.is_ascii_alphanumeric() { letter } else { '-' };
        let project = self.path().join(lines.cwd.chars().map(plain).collect::<String>());
        match &lines.agent {
            None => project.join(format!("{}.jsonl", lines.session)),
            Some(id) => project.join(&lines.session).join("subagents").join(format!("agent-{id}.jsonl")),
        }
    }

    /// Writes a table of prices next to the projects, and reads it.
    pub fn prices(&self, table: &str) -> Prices {
        let path = self.path().join("prices.toml");
        std::fs::write(&path, table).unwrap();
        Prices::read(&path).unwrap()
    }
}

/// A price for [`OPUS`]: an answer with [`TOKENS`] costs 0.00834 dollars.
pub const PRICES: &str =
    "[claude-opus-5-6]\ninput = 4.0\noutput = 20.0\ncache_read = 0.5\ncache_write_5m = 5.0\ncache_write_1h = 16.0\n";

/// What the `meta.json` of an agent of the main one says.
pub fn meta(kind: &str, name: &str, call: &str) -> Value {
    json!({
        "agentType": kind, "description": name, "toolUseId": call, "spawnDepth": 1, "model": OPUS, "effort": "medium",
        "finished": true,
    })
}

/// The same for one that another subagent launched.
pub fn meta_below(kind: &str, name: &str, call: &str, parent: &str) -> Value {
    let mut meta = meta(kind, name, call);
    meta["parentAgentId"] = parent.into();
    meta["spawnDepth"] = 2.into();
    meta
}

/// The lines of the file of an agent, in the order in which they are added.
#[derive(Debug, Clone)]
pub struct Lines {
    session: String,
    agent: Option<String>,
    cwd: String,
    count: u64,
    /// Whether somebody has already sent it something.
    begun: bool,
    bytes: Vec<u8>,
}

impl Lines {
    /// Those of the main agent of a session.
    pub fn main(session: &str) -> Self {
        Self { session: session.into(), agent: None, cwd: SHOP.into(), count: 0, begun: false, bytes: Vec::new() }
    }

    /// Those of one of its subagents.
    pub fn agent(session: &str, id: &str) -> Self {
        Self { agent: Some(id.into()), ..Self::main(session) }
    }

    /// The same in another place of work. It is for before the first line.
    pub fn working_in(mut self, cwd: &str) -> Self {
        self.cwd = cwd.into();
        self
    }

    /// A person writes.
    pub fn person(&mut self, ms: i64) -> &mut Self {
        self.user(ms, json!("SECRET question"), json!({"promptSource": "typed"}))
    }

    /// A notice that an agent or a command has ended.
    pub fn notice(&mut self, ms: i64) -> &mut Self {
        let says = json!("<task-notification>SECRET result</task-notification>");
        self.user(ms, says, json!({"promptSource": "system", "origin": {"kind": "task-notification"}}))
    }

    /// A message of another session.
    pub fn peer(&mut self, ms: i64) -> &mut Self {
        self.user(ms, json!("SECRET message"), json!({"isMeta": true, "origin": {"kind": "peer"}}))
    }

    /// Another agent asks this one for something: the first time it is born with it, and later it comes with `isMeta`.
    pub fn errand(&mut self, ms: i64) -> &mut Self {
        let more = if self.begun { json!({"isMeta": true}) } else { json!({}) };
        self.begun = true;
        self.user(ms, json!("SECRET errand"), more)
    }

    /// A line that comes in, with this content and these fields.
    pub fn user(&mut self, ms: i64, content: Value, more: Value) -> &mut Self {
        self.line("user", ms, json!({"role": "user", "content": content}), more)
    }

    /// An answer that uses [`TOKENS`] of [`OPUS`].
    pub fn answer(&mut self, ms: i64) -> &mut Self {
        let id = self.fresh("msg");
        self.request(ms, &id, OPUS, TOKENS)
    }

    /// A piece of the answer with this id.
    pub fn request(&mut self, ms: i64, id: &str, model: &str, tokens: [u64; 5]) -> &mut Self {
        self.piece(ms, id, model, tokens, json!([{"type": "text", "text": "SECRET answer"}]))
    }

    /// An answer that uses these tools: the id of each call, and the name of the tool.
    pub fn uses(&mut self, ms: i64, tools: &[(&str, &str)]) -> &mut Self {
        let id = self.fresh("msg");
        let one = |(id, name): &(&str, &str)| json!({"type": "tool_use", "id": id, "name": name, "input": {"command": "SECRET command", "path": "/SECRET"}});
        let mut blocks = vec![json!({"type": "thinking", "thinking": "SECRET thought", "signature": "SECRET"})];
        blocks.extend(tools.iter().map(one));
        self.piece(ms, &id, OPUS, TOKENS, blocks.into())
    }

    /// The result of a call.
    pub fn result(&mut self, ms: i64, call: &str) -> &mut Self {
        self.results(ms, &[(call, false)])
    }

    /// Several results in one line, and whether each one failed.
    pub fn results(&mut self, ms: i64, calls: &[(&str, bool)]) -> &mut Self {
        let one = |(call, failed): &(&str, bool)| {
            let mut block = json!({"type": "tool_result", "tool_use_id": call, "content": "SECRET output"});
            if *failed {
                block["is_error"] = true.into();
            }
            block
        };
        let blocks: Vec<Value> = calls.iter().map(one).collect();
        self.user(ms, blocks.into(), json!({"toolUseResult": {"stdout": "SECRET output", "filePath": "/SECRET/file"}}))
    }

    /// An error that the program itself writes in the place of an answer.
    pub fn error(&mut self, ms: i64) -> &mut Self {
        let id = self.fresh("msg");
        self.piece(ms, &id, "<synthetic>", [0; 5], json!([{"type": "text", "text": "SECRET error"}]))
    }

    /// These bytes and a line break.
    pub fn raw(&mut self, line: impl AsRef<[u8]>) -> &mut Self {
        self.cut(line);
        self.bytes.push(b'\n');
        self
    }

    /// These bytes alone, as when somebody is still writing.
    pub fn cut(&mut self, part: impl AsRef<[u8]>) -> &mut Self {
        self.bytes.extend_from_slice(part.as_ref());
        self
    }

    /// Changes these fields of the last line.
    pub fn change_last(&mut self, fields: &Value) -> &mut Self {
        let begin = self.without_break().iter().rposition(|byte| *byte == b'\n').map_or(0, |end| end + 1);
        let mut line: Value = serde_json::from_slice(&self.bytes[begin..]).unwrap();
        for (name, value) in fields.as_object().unwrap() {
            line[name.as_str()] = value.clone();
        }
        self.bytes.truncate(begin);
        self.raw(line.to_string())
    }

    /// All of it but the last line break.
    pub fn without_break(&self) -> &[u8] {
        self.bytes.strip_suffix(b"\n").unwrap_or(&self.bytes)
    }

    /// Whether they are those of the main agent.
    pub fn is_main(&self) -> bool {
        self.agent.is_none()
    }

    /// The same lines at the beginning of the file of another session, which is what taking one up again does.
    pub fn taken_up_in(&self, session: &str) -> Self {
        let text = String::from_utf8(self.bytes.clone()).unwrap();
        let bytes =
            text.replace(&format!("\"sessionId\":\"{}\"", self.session), &format!("\"sessionId\":\"{session}\""));
        Self { session: session.into(), bytes: bytes.into(), ..self.clone() }
    }

    fn piece(&mut self, ms: i64, id: &str, model: &str, tokens: [u64; 5], blocks: Value) -> &mut Self {
        let [input, output, read, short, long] = tokens;
        let usage = json!({
            "input_tokens": input, "output_tokens": output, "cache_read_input_tokens": read,
            "cache_creation_input_tokens": short + long,
            "cache_creation": {"ephemeral_5m_input_tokens": short, "ephemeral_1h_input_tokens": long},
        });
        let message = json!({"id": id, "role": "assistant", "model": model, "content": blocks, "usage": usage});
        self.line("assistant", ms, message, json!({"effort": "high"}))
    }

    fn line(&mut self, kind: &str, ms: i64, message: Value, more: Value) -> &mut Self {
        let mut line = json!({
            "type": kind, "uuid": self.fresh("uuid"), "timestamp": format!("{:.3}", at(ms)), "sessionId": self.session,
            "cwd": self.cwd, "isSidechain": self.agent.is_some(), "gitBranch": "SECRET-branch", "version": "2.1.358",
            "message": message,
        });
        if let Some(id) = &self.agent {
            line["agentId"] = id.as_str().into();
        }
        for (name, value) in more.as_object().unwrap() {
            line[name.as_str()] = value.clone();
        }
        self.raw(line.to_string())
    }

    /// A name that nobody else has.
    fn fresh(&mut self, what: &str) -> String {
        self.count += 1;
        format!("{what}_{}_{}_{}", self.session, self.agent.as_deref().unwrap_or("main"), self.count)
    }
}

/// A session with agents that wait for each other. The main one launches A and B in one answer, and waits for both. B
/// launches C and waits for it. Later the person writes again.
pub fn team(folder: &Folder, session: &str) {
    let mut main = Lines::main(session);
    main.person(0).uses(5_000, &[("toolu_a", "Agent"), ("toolu_b", "Agent")]);
    main.result(21_000, "toolu_a").result(51_000, "toolu_b").answer(55_000);
    main.person(100_000).answer(103_000);
    let (mut a, mut b, mut c) = (Lines::agent(session, "a1"), Lines::agent(session, "b2"), Lines::agent(session, "c3"));
    a.errand(6_000).answer(20_000);
    b.errand(6_000).uses(10_000, &[("toolu_c", "Agent")]).result(41_000, "toolu_c").answer(50_000);
    c.errand(11_000).answer(40_000);
    folder.write(&main);
    folder.agent(&a, &meta("general-purpose", "Look for the slow test", "toolu_a"));
    folder.agent(&b, &meta("Explore", "Read the documents", "toolu_b"));
    folder.agent(&c, &meta_below("shop-reviewer", "Check the links", "toolu_c", "b2"));
}

/// A session with agents in the background. The main one launches A and B, ends, and comes back for each notice.
pub fn background(folder: &Folder, session: &str) {
    let mut main = Lines::main(session);
    main.person(0).uses(5_000, &[("toolu_a", "Agent")]).result(5_000, "toolu_a");
    main.uses(6_000, &[("toolu_b", "Agent")]).result(6_000, "toolu_b").answer(10_000);
    main.notice(60_500).answer(70_000).notice(121_000).answer(130_000);
    let (mut a, mut b) = (Lines::agent(session, "a1"), Lines::agent(session, "b2"));
    a.errand(6_000).answer(60_000);
    b.errand(7_000).answer(120_000);
    folder.write(&main);
    folder.agent(&a, &meta("general-purpose", "Mend the cart", "toolu_a"));
    folder.agent(&b, &meta("general-purpose", "Mend the search", "toolu_b"));
}
