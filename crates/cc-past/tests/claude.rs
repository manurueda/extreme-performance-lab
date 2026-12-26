//! What the real Claude Code leaves on the disk of a session, read by `cc-past`, against `cc-sim`, which knows what
//! happened in it.
//!
//! Only where `CC_E2E_CLAUDE` says which `claude` to start, as `.github/workflows/e2e.yml` does. `CC_E2E_OUT` is a folder
//! to leave there what was seen.

mod common;

use cc_sim::{Options, Report, Scenario, Server};
use common::{World, both, everything};
use jiff::Timestamp;
use lab_core::event::{Body, Event, Usage};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

/// What everything that somebody says in these scenarios has in it. What an agent is launched for has it not.
const SAID: &str = "quiet-horse";
/// How long Claude Code may take for what takes a second or two.
const LIMIT: Duration = Duration::from_secs(100);
/// The session that begins, that goes on, and from which another one goes on.
const SESSION: &str = "5b1c0a52-7b0e-4c53-9d1a-1c2b3a4d5e6f";

/// A task, another message in the same session, and one more in a session that begins with a copy of that one. In the
/// task there is a tool that fails, and ends before the answer that uses it does. There is an agent for which the main one
/// waits and that has something more to do later, one for which that one waits, and one that goes on behind. Each answer
/// has tokens that no other one has.
const TASK: &str = r#"
[defaults]
first_event_ms = 40

[[rule]]
name = "a second message"
expected = true
when = { agent = "main", text = "SECOND" }
answer = [{ text = "quiet-horse-again" }]
usage = { input = 7, output = 701, cache_read = 9000, cache_write = 77 }

[[rule]]
name = "a message in another session"
expected = true
when = { agent = "main", text = "THIRD" }
answer = [{ text = "quiet-horse-other" }]
usage = { input = 9, output = 907, cache_read = 9100, cache_write = 99 }

[[rule]]
name = "write"
expected = true
when = { agent = "main", turn = 1 }
answer = [
  { thinking = 30 },
  { text = "quiet-horse-begins" },
  { tool = "ToolSearch", input = { query = "select:SendMessage" } },
  { tool = "Write", input = { file_path = "${dir}/quiet-horse.txt", content = "quiet-horse-content\n" } },
]
usage = { input = 101, output = 1009, cache_write = 5003 }

[[rule]]
name = "one that fails, and one that does not"
expected = true
when = { agent = "main", turn = 2 }
answer = [
  { tool = "Bash", input = { command = "exit 3", description = "quiet-horse-fails" } },
  { tokens = 400 },
  { tool = "Bash", input = { command = "cat quiet-horse.txt", description = "quiet-horse-reads" } },
]
usage = { input = 53, output = 499, cache_read = 5003, cache_write = 211 }

[[rule]]
name = "agents"
expected = true
when = { agent = "main", turn = 3 }
answer = [
  { tool = "Agent", input = { description = "Look for the slow test", prompt = "quiet-horse ONE", subagent_type = "general-purpose", run_in_background = false } },
  { tool = "Agent", input = { description = "Count the tests", prompt = "quiet-horse TWO", subagent_type = "Explore", run_in_background = true } },
]
usage = { input = 59, output = 307, cache_read = 5200, cache_write = 307 }

[[rule]]
name = "an agent launches another one"
expected = true
when = { agent = "sub", turn = 1, prompt = "quiet-horse ONE" }
answer = [
  { tool = "Agent", input = { description = "Read the old notes", prompt = "quiet-horse THREE", subagent_type = "general-purpose", run_in_background = false } },
]
usage = { input = 1, output = 13, cache_write = 2003 }

[[rule]]
name = "and answers"
expected = true
when = { agent = "sub", turn = 2, prompt = "quiet-horse ONE" }
answer = [{ text = "quiet-horse-one" }]
usage = { input = 3, output = 19, cache_read = 2017 }

[[rule]]
name = "an agent runs a command"
expected = true
when = { agent = "sub", turn = 1 }
answer = [{ tool = "Bash", input = { command = "cat quiet-horse.txt", description = "quiet-horse-looks" } }]
usage = { input = 2, output = 17, cache_write = 2011 }

[[rule]]
name = "and answers too"
expected = true
when = { agent = "sub", turn = 2 }
answer = [{ text = "quiet-horse-two" }]
usage = { input = 5, output = 23, cache_read = 2027 }

[[rule]]
name = "one more thing for the first agent"
expected = true
when = { agent = "main", turn = 4 }
answer = [
  { tool = "SendMessage", input = { to = { "$find" = "agentId: ([A-Za-z0-9_-]+) .use SendMessage" }, summary = "quiet-horse-more", message = "quiet-horse MORE" } },
]
usage = { input = 61, output = 311, cache_read = 5400, cache_write = 313 }

[[rule]]
name = "and it answers"
expected = true
when = { agent = "sub", turn = 3, prompt = "quiet-horse ONE" }
answer = [{ text = "quiet-horse-more" }]
usage = { input = 11, output = 31, cache_read = 2029 }

[[rule]]
name = "put it together"
expected = true
when = { agent = "main", turn_from = 5 }
answer = [{ text = "quiet-horse-ends" }]
usage = { input = 97, output = 29, cache_read = 5500 }
"#;

/// The real one in a folder of its own, a provider that plays a scenario, and what both leave.
struct Play {
    claude: OsString,
    world: World,
    server: Server,
    out: PathBuf,
    /// Variables that the real one gets besides.
    variables: Vec<(&'static str, &'static str)>,
}

impl Play {
    /// Nothing if there is no Claude Code here.
    async fn new(name: &str, scenario: &str) -> Option<Self> {
        let Some(claude) = std::env::var_os("CC_E2E_CLAUDE") else {
            eprintln!("skipped: CC_E2E_CLAUDE does not say where a Claude Code is");
            return None;
        };
        let world = World::new();
        let work = world.path("work/shop");
        std::fs::create_dir_all(&work).unwrap();
        let out = std::env::var_os("CC_E2E_OUT").map_or_else(|| world.path("out"), PathBuf::from);
        let out = out.join(format!("past-{name}"));
        std::fs::create_dir_all(&out).unwrap();
        let values = [("dir".to_owned(), work.to_str().unwrap().to_owned())].into();
        let options = Options { events: Some(out.join("truth.jsonl")), ..Default::default() };
        let server = Server::start(Scenario::parse(scenario, &values).unwrap(), options).await.unwrap();
        Some(Self { claude, world, server, out, variables: Vec::new() })
    }

    /// The real one with these arguments. Its home is a new folder, and nobody has configured anything there.
    fn command(&self, arguments: &[&str]) -> Command {
        let mut command = Command::new(&self.claude);
        command
            .args(["--model", "claude-opus-5-6", "--permission-mode", "bypassPermissions"])
            .args(arguments)
            .current_dir(self.world.path("work/shop"))
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", self.world.path("home"))
            .env("CLAUDE_CONFIG_DIR", self.world.path("home/.claude"))
            .env("ANTHROPIC_BASE_URL", self.server.url())
            .env("ANTHROPIC_API_KEY", cc_sim::key::DUMMY)
            .env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1")
            .env("CLAUDE_CODE_DISABLE_FAST_MODE", "1")
            .envs(self.variables.iter().copied())
            .stdin(Stdio::null())
            .kill_on_drop(true);
        command
    }

    /// Says something to it, and waits until it has answered.
    async fn say(&self, words: &str, more: &[&str]) {
        let mut command = self.command(&[&["-p", words], more].concat());
        let output = tokio::time::timeout(LIMIT, command.output())
            .await
            .expect("Claude Code ends in time")
            .expect("Claude Code starts");
        let (out, err) = both(&output);
        assert_eq!(output.status.code(), Some(0), "{words}: {out}\n{err}");
    }

    /// The end of it: what the provider knows, and every line that Claude Code has left.
    async fn end(self) -> (World, Report, Vec<Asked>, Vec<Value>) {
        let report = self.server.stop().await;
        let mut lines = Vec::new();
        for (path, text, _) in everything(&self.world.projects()).into_iter().filter(|(path, ..)| path.is_file()) {
            let copy = self.out.join("projects").join(path.strip_prefix(self.world.projects()).unwrap());
            std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
            std::fs::write(copy, &text).unwrap();
            if path.extension().is_some_and(|end| end == "jsonl") {
                let text = String::from_utf8(text).unwrap();
                lines.extend(text.lines().map(|line| serde_json::from_str::<Value>(line).unwrap()));
            }
        }
        let (events, broken) = lab_core::jsonl::read_all::<Event>(&self.out.join("truth.jsonl")).unwrap();
        assert_eq!(broken, 0);
        (self.world, report, Asked::all(&events), lines)
    }
}

/// A request, as the provider knows it.
#[derive(Debug)]
struct Asked {
    session: String,
    agent: String,
    parent: Option<String>,
    model: String,
    began: Timestamp,
    /// When its answer began to leave.
    first: Option<Timestamp>,
    /// Nothing if the answer did not end.
    usage: Option<Usage>,
}

impl Asked {
    fn all(events: &[Event]) -> Vec<Self> {
        let mut all: BTreeMap<&str, Self> = BTreeMap::new();
        for event in events {
            let Some(request) = &event.request_id else { continue };
            match &event.body {
                Body::RequestStarted { model } => {
                    let main = || "main".to_owned();
                    let one = Self {
                        session: event.session_id.as_ref().unwrap().to_string(),
                        agent: event.agent_id.as_ref().map_or_else(main, ToString::to_string),
                        parent: event.parent_id.as_ref().map(ToString::to_string),
                        model: model.clone().unwrap(),
                        began: event.at.utc,
                        first: None,
                        usage: None,
                    };
                    all.insert(request.as_str(), one);
                }
                Body::RequestFirstEvent => all.get_mut(request.as_str()).unwrap().first = Some(event.at.utc),
                Body::RequestFinished(done) => all.get_mut(request.as_str()).unwrap().usage = Some(done.usage),
                _ => {}
            }
        }
        all.into_values().collect()
    }
}

/// How many requests, their tokens as `cc-past` says them, and what they cost with the prices of the tests.
fn sum<'a>(asked: impl IntoIterator<Item = &'a Asked>) -> (usize, Value, f64) {
    let all: Vec<&Asked> = asked.into_iter().collect();
    let total = |all: &mut dyn Iterator<Item = &&Asked>| all.filter_map(|one| one.usage).sum::<Usage>();
    let Usage { input, output, cache_read, cache_write } = total(&mut all.iter());
    let tokens = json!({
        "input": input, "output": output, "cache_read": cache_read, "cache_write_5m": cache_write, "cache_write_1h": 0,
    });
    let paid = total(&mut all.iter().filter(|one| one.model == "claude-opus-5-6"));
    let price = [(paid.input, 4.0), (paid.output, 20.0), (paid.cache_read, 0.2), (paid.cache_write, 5.0)];
    (all.len(), tokens, price.iter().map(|(tokens, price)| *tokens as f64 * price / 1e6).sum())
}

/// Whether what `cc-past` says of some requests is what the provider knows of them.
fn same<'a>(said: &Value, asked: impl IntoIterator<Item = &'a Asked>) {
    let (requests, tokens, cost) = sum(asked);
    assert_eq!((&said["requests"], &said["tokens"]), (&json!(requests), &tokens), "{said:#}");
    assert!((said["cost_known_usd"].as_f64().unwrap() - cost).abs() < 1e-9, "{cost}: {said:#}");
}

fn number(value: &Value) -> u64 {
    value.as_u64().unwrap_or_else(|| panic!("{value} is not a number"))
}

fn list(value: &Value) -> &[Value] {
    value.as_array().unwrap_or_else(|| panic!("{value} is not a list"))
}

/// Milliseconds since 1970, which is how exact the files are.
fn moment(value: &Value) -> i64 {
    value.as_str().unwrap().parse::<Timestamp>().unwrap().as_millisecond()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_is_what_happened_in_it() {
    let Some(play) = Play::new("task", TASK).await else { return };
    let before = Timestamp::now().as_millisecond();
    play.say("quiet-horse FIRST", &["--session-id", SESSION]).await;
    play.say("quiet-horse SECOND", &["--resume", SESSION]).await;
    play.say("quiet-horse THIRD", &["--resume", SESSION, "--fork-session"]).await;
    let after = Timestamp::now().as_millisecond();
    let (world, report, asked, lines) = play.end().await;
    assert!(report.good(), "{report:?}");
    let of = |session: &str| asked.iter().filter(move |one| one.session == session).collect::<Vec<_>>();

    // The whole of it.
    let all = world.json(&["list"]);
    let [other, whole] = &all[..] else { panic!("{all:#?}") };
    let show = world.one(&["show", SESSION]);
    for one in [whole, &show] {
        same(one, of(SESSION));
        assert_eq!((&one["session"], &one["project"]), (&json!(SESSION), &json!("shop")));
        assert_eq!((&one["rounds"], &one["agents"], &one["broken_lines"]), (&json!(2), &json!(3), &json!(0)));
    }

    // Each agent: who it is, who launched it, and what it asked.
    let agents = list(&show["by_agent"]);
    let named = |name: &str| agents.iter().find(|one| one["name"] == name).unwrap_or_else(|| panic!("{name}"));
    let main = &agents[0];
    let [one, two, three] = ["Look for the slow test", "Count the tests", "Read the old notes"].map(named);
    assert_eq!(agents.len(), 4);
    assert_eq!((&main["agent"], &main["name"], &main["parent"]), (&json!("main"), &Value::Null, &Value::Null));
    for (agent, kind, parent, output, stretches) in [
        (one, "general-purpose", &json!("main"), 13 + 19 + 31, 2),
        (two, "Explore", &json!("main"), 17 + 23, 1),
        (three, "general-purpose", &one["agent"], 17 + 23, 1),
    ] {
        assert_eq!((&agent["type"], &agent["parent"]), (&json!(kind), parent));
        assert_eq!((&agent["tokens"]["output"], &agent["tools"]), (&json!(output), &json!(1)));
        assert_eq!(agent["stretches"], stretches, "{agent:#}");
        let lasted = moment(&agent["ended"]) - moment(&agent["started"]);
        assert!(agent["working_ms"] == lasted || stretches > 1, "{agent:#}");
    }
    for agent in agents {
        let asked: Vec<&Asked> = of(SESSION).into_iter().filter(|one| agent["agent"] == *one.agent).collect();
        same(agent, asked.iter().copied());
        assert!(asked.iter().all(|one| one.parent.is_none() || agent["parent"] == *one.parent.as_ref().unwrap()));
        assert!(asked.iter().all(|one| list(&agent["models"]).contains(&json!(one.model))), "{agent:#}");
        // It worked before it asked for the first time and until it had the last answer.
        let (begin, end) = (moment(&agent["started"]), moment(&agent["ended"]));
        assert!(before <= begin && begin <= end && end <= after);
        for one in asked {
            assert!(begin <= one.began.as_millisecond(), "{agent:#}\n{one:?}");
            assert!(one.first.unwrap().as_millisecond() <= end, "{agent:#}\n{one:?}");
        }
    }

    // Each tool.
    let tools: BTreeMap<_, _> = list(&show["by_tool"])
        .iter()
        .map(|tool| (tool["tool"].as_str().unwrap(), ["calls", "failed", "unfinished"].map(|what| number(&tool[what]))))
        .collect();
    assert_eq!(
        tools,
        [
            ("Agent", [3, 0, 0]),
            ("Bash", [4, 1, 0]),
            ("SendMessage", [1, 0, 0]),
            ("ToolSearch", [1, 0, 0]),
            ("Write", [1, 0, 0])
        ]
        .into()
    );
    let launching = list(&show["by_tool"]).iter().find(|tool| tool["tool"] == "Agent").unwrap();
    assert!(number(&launching["longest_ms"]) >= number(&three["working_ms"]), "{launching:#}");

    // Each round.
    let rounds = list(&show["by_round"]);
    assert_eq!(
        rounds.iter().map(|round| number(&round["requests"])).collect::<Vec<_>>(),
        [of(SESSION).len() as u64 - 1, 1]
    );
    let cost = (7.0 * 4.0 + 701.0 * 20.0 + 9000.0 * 0.2 + 77.0 * 5.0) / 1e6;
    assert!((rounds[1]["cost_usd"].as_f64().unwrap() - cost).abs() < 1e-9, "{cost}: {:#}", rounds[1]);

    // And the time. Between both messages one program ended and another one began.
    let [elapsed, working, waiting] = ["elapsed_ms", "working_ms", "waiting_ms"].map(|what| number(&show[what]));
    assert!(working > 0 && waiting > 0, "{working} and {waiting}");
    assert_eq!(elapsed, working + waiting);
    assert_eq!(elapsed as i64, moment(&show["ended"]) - moment(&show["started"]));
    let add = |all: &Value, what: &str| list(all).iter().map(|one| number(&one[what])).sum::<u64>();
    assert_eq!(add(&show["path"], "ms"), working);
    assert_eq!(add(&show["by_agent"], "path_ms"), working);
    assert_eq!(add(&show["by_round"], "working_ms"), working);
    assert_eq!(show["at_once"]["ms"].as_object().unwrap().values().map(number).sum::<u64>(), elapsed);
    for waited in [main, one, three] {
        assert!(number(&waited["path_ms"]) > 0, "{waited:#}");
    }

    // The session that goes on with this one has a copy of what the main agent did, and nothing is paid twice.
    let copied = of(SESSION).into_iter().filter(|one| one.agent == "main");
    let new = of(other["session"].as_str().unwrap());
    assert_eq!(new.len(), 1);
    same(other, copied.chain(new));
    assert_eq!((&other["rounds"], &other["broken_lines"]), (&json!(3), &json!(0)));
    let cost = world.json(&["cost", "--by", "project"]);
    assert_eq!((cost.len(), &cost[0]["key"], &cost[0]["sessions"]), (1, &json!("shop"), &json!(2)));
    same(&cost[0], &asked);

    // What it says of an agent that has to go on behind: that it has to, and soon after that an answer in a line of its own.
    let blocks = |line: &Value| line["message"]["content"].as_array().cloned().unwrap_or_default();
    let find = |good: &dyn Fn(&Value) -> bool| lines.iter().find(|line| blocks(line).iter().any(good)).unwrap();
    let behind = |block: &Value| block["input"]["run_in_background"] == true;
    let launch = find(&behind);
    let call = blocks(launch).into_iter().find(behind).unwrap()["id"].clone();
    let answer = find(&|block| block["tool_use_id"] == call);
    assert_eq!(blocks(answer).len(), 1, "{answer:#}");
    assert!(moment(&answer["timestamp"]) - moment(&launch["timestamp"]) < 1000, "{launch:#}\n{answer:#}");

    // What anybody said is in the files, and nowhere else.
    let there = |kind: &str| lines.iter().any(|line| line["type"] == kind && line.to_string().contains(SAID));
    assert!(there("user") && there("assistant"));
    let page = world.path("page.html");
    let other = other["session"].as_str().unwrap();
    let mut answers = Vec::new();
    for more in [&[][..], &["--json"]] {
        for arguments in [
            &["list"][..],
            &["show", SESSION],
            &["show", other],
            &["cost", "--by", "day"],
            &["cost", "--by", "project"],
            &["cost", "--by", "model"],
            &["cost", "--by", "agent"],
            &["compare", SESSION, other],
            &["page", SESSION, "--out", page.to_str().unwrap()],
        ] {
            let output = world.run(&[arguments, more].concat());
            let (out, err) = both(&output);
            assert_eq!(output.status.code(), Some(0), "{arguments:?}: {err}");
            answers.push(out + &err);
        }
    }
    answers.push(std::fs::read_to_string(page).unwrap());
    for answer in answers {
        for secret in [SAID, world.path("").to_str().unwrap(), "system-reminder"] {
            assert!(!answer.contains(secret), "{secret} is in\n{answer}");
        }
    }
}

/// The main agent and another one are cut in the middle of an answer, once each, and ask for the rest.
const CUT: &str = r#"
[[rule]]
name = "the main one is cut"
expected = true
times = 1
when = { agent = "main" }
answer = [{ thinking = 20 }, { text = "quiet-horse-half" }, { tokens = 200 }]
usage = { input = 61, output = 6007, cache_read = 300, cache_write = 16 }
fail = { cut = { after_tokens = 100 } }

[[rule]]
name = "it launches an agent"
expected = true
times = 1
when = { agent = "main" }
answer = [
  { text = "quiet-horse-rest" },
  { tool = "Agent", input = { description = "Look for the slow test", prompt = "quiet-horse ONE", subagent_type = "general-purpose", run_in_background = false } },
]
usage = { input = 71, output = 7001, cache_read = 400, cache_write = 17 }

[[rule]]
name = "that one is cut"
expected = true
times = 1
when = { agent = "sub" }
answer = [{ text = "quiet-horse-half" }, { tokens = 200 }]
usage = { input = 41, output = 4001, cache_read = 500, cache_write = 18 }
fail = { cut = { after_tokens = 100 } }

[[rule]]
name = "it answers"
expected = true
when = { agent = "sub" }
answer = [{ text = "quiet-horse-rest" }]
usage = { input = 51, output = 5003, cache_read = 600, cache_write = 19 }

[[rule]]
name = "the end"
expected = true
answer = [{ text = "quiet-horse-ends" }]
usage = { input = 31, output = 3001, cache_read = 700, cache_write = 20 }
"#;

/// An answer says at its beginning how many tokens it has in front of it, and only at its end how many it has written.
/// Claude Code waits for that before anything of it goes to the disk, so each of its lines has the right number. If the
/// end never comes, there is what stood in its place at the beginning, and `stop_details` is not there.
#[tokio::test(flavor = "multi_thread")]
async fn only_an_answer_that_ended_says_how_much_was_written() {
    let Some(play) = Play::new("cut", CUT).await else { return };
    play.say("quiet-horse FIRST", &["--session-id", SESSION]).await;
    let (world, report, asked, lines) = play.end().await;
    assert!(report.good(), "{report:?}");
    assert_eq!(asked.iter().filter(|one| one.usage.is_none()).count(), 2);
    // What each line of an answer says that was read and written, and whether it knows that the answer ended.
    let answers: BTreeSet<(u64, u64, bool)> = lines
        .iter()
        .filter(|line| line["type"] == "assistant" && line["message"]["model"] != "<synthetic>")
        .map(|line| {
            let (message, usage) = (line["message"].as_object().unwrap(), &line["message"]["usage"]);
            (number(&usage["input_tokens"]), number(&usage["output_tokens"]), message.contains_key("stop_details"))
        })
        .collect();
    let right = [(61, 1, false), (71, 7001, true), (41, 1, false), (51, 5003, true), (31, 3001, true)];
    assert_eq!(answers, right.into());

    // All were asked, and what is known of each one counts. Who is told to go on has no new message.
    let show = world.one(&["show", SESSION]);
    let tokens = &show["tokens"];
    assert_eq!((&show["requests"], &show["rounds"], &show["broken_lines"]), (&json!(5), &json!(1), &json!(0)));
    assert_eq!(
        (&tokens["input"], &tokens["cache_read"], &tokens["cache_write_5m"]),
        (&json!(255), &json!(2500), &json!(90))
    );
    assert!(number(&tokens["output"]) >= 7001 + 5003 + 3001, "{tokens}");
    let agents = list(&show["by_agent"]);
    assert_eq!(agents.iter().map(|agent| number(&agent["requests"])).collect::<Vec<_>>(), [3, 2]);
    assert_eq!(agents.iter().map(|agent| number(&agent["stretches"])).collect::<Vec<_>>(), [1, 1]);
}

/// The main agent launches a copy of itself, which goes on behind it.
const COPY: &str = r#"
[[rule]]
name = "a copy"
expected = true
when = { agent = "main", turn = 1 }
answer = [{ tool = "Agent", input = { description = "Look for the slow test", prompt = "quiet-horse ONE", subagent_type = "fork" } }]
usage = { input = 11, output = 101, cache_write = 1000 }

[[rule]]
name = "what the copy does"
expected = true
first_event_ms = 500
when = { agent = "sub" }
answer = [{ text = "quiet-horse-one" }]
usage = { input = 13, output = 103, cache_read = 1000 }

[[rule]]
name = "the end"
expected = true
when = { agent = "main" }
answer = [{ text = "quiet-horse-ends" }]
usage = { input = 17, output = 107, cache_read = 1100 }
"#;

/// Its file begins with a copy of the answer that launched it, and its task is in the line of what the tool answered.
#[tokio::test(flavor = "multi_thread")]
async fn a_copy_of_the_main_agent_has_a_time_of_its_own() {
    let Some(mut play) = Play::new("copy", COPY).await else { return };
    play.variables.push(("CLAUDE_CODE_FORK_SUBAGENT", "1"));
    play.say("quiet-horse FIRST", &["--session-id", SESSION]).await;
    let (world, report, asked, _) = play.end().await;
    assert!(report.good(), "{report:?}");
    let show = world.one(&["show", SESSION]);
    same(&show, &asked);
    assert_eq!((&show["rounds"], &show["untimed_requests"]), (&json!(1), &json!(0)));
    let [_, copy] = list(&show["by_agent"]) else { panic!("{show:#}") };
    same(copy, asked.iter().filter(|one| copy["agent"] == *one.agent));
    assert_eq!((&copy["type"], &copy["stretches"], &copy["tools"]), (&json!("fork"), &json!(1), &json!(0)));
    assert!(number(&copy["working_ms"]) >= 500 && number(&copy["path_ms"]) > 0, "{copy:#}");
    let [tool] = list(&show["by_tool"]) else { panic!("{show:#}") };
    assert_eq!((&tool["tool"], &tool["calls"]), (&json!("Agent"), &json!(1)));
}

const PLAIN: &str = r#"
[[rule]]
name = "whatever it is"
expected = true
answer = [{ text = "quiet-horse-ends" }]
usage = { input = 31, output = 3001 }
"#;

/// A command that somebody has written for Claude is a message, and does not say that it was typed.
#[tokio::test(flavor = "multi_thread")]
async fn a_command_for_claude_begins_a_round() {
    let Some(play) = Play::new("command", PLAIN).await else { return };
    let commands = play.world.path("work/shop/.claude/commands");
    std::fs::create_dir_all(&commands).unwrap();
    std::fs::write(commands.join("greet.md"), "---\ndescription: Says hello\n---\nquiet-horse, say hello.\n").unwrap();
    play.say("quiet-horse FIRST", &["--session-id", SESSION]).await;
    play.say("/greet", &["--resume", SESSION]).await;
    let (world, report, asked, _) = play.end().await;
    assert!(report.good(), "{report:?}");
    let show = world.one(&["show", SESSION]);
    same(&show, &asked);
    let rounds: Vec<_> = list(&show["by_round"]).iter().map(|round| number(&round["requests"])).collect();
    assert_eq!((&show["rounds"], rounds), (&json!(2), vec![1, 1]));
    assert_eq!(show["by_agent"][0]["stretches"], 2);
    assert!(number(&show["waiting_ms"]) > 0, "{show:#}");
}

/// A command that goes on until there is a file.
const LONG: &str = r#"
[[rule]]
name = "wait"
expected = true
when = { turn = 1 }
answer = [{ tool = "Bash", input = { command = "until [ -e go ]; do sleep 0.05; done", description = "quiet-horse-waits" } }]
usage = { input = 11, output = 1009 }

[[rule]]
name = "the end"
expected = true
answer = [{ text = "quiet-horse-ends" }]
usage = { input = 31, output = 3001 }
"#;

/// What a person writes while Claude works does not wait for the end of that work. Claude has it with the next result of a
/// tool, and Claude Code writes it down as an `attachment`.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_that_comes_in_the_middle_begins_a_round() {
    let Some(play) = Play::new("middle", LONG).await else { return };
    let mut child = play
        .command(&["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose"])
        .args(["--session-id", SESSION])
        .stdin(Stdio::piped())
        .stdout(std::fs::File::create(play.out.join("stdout.jsonl")).unwrap())
        .spawn()
        .unwrap();
    let mut person = child.stdin.take().unwrap();
    for words in ["quiet-horse FIRST", "quiet-horse SECOND"] {
        let line = json!({ "type": "user", "message": { "role": "user", "content": words } });
        person.write_all(format!("{line}\n").as_bytes()).await.unwrap();
        // It has it when it says so in its file, and it works when somebody has been asked.
        let there = || {
            let files = everything(&play.world.projects());
            let has = |text: &[u8]| String::from_utf8_lossy(text).contains(words);
            play.server.report().requests > 0 && files.iter().any(|(_, text, _)| has(text))
        };
        look(there).await;
    }
    drop(person);
    std::fs::write(play.world.path("work/shop/go"), "").unwrap();
    let ended = tokio::time::timeout(LIMIT, child.wait()).await.expect("Claude Code ends in time").unwrap();
    assert_eq!(ended.code(), Some(0));
    let (world, report, asked, _) = play.end().await;
    assert!(report.good(), "{report:?}");
    let show = world.one(&["show", SESSION]);
    same(&show, &asked);
    let rounds: Vec<_> = list(&show["by_round"]).iter().map(|round| number(&round["requests"])).collect();
    assert_eq!((&show["rounds"], rounds), (&json!(2), vec![1, 1]));
}

/// Looks until it is so.
async fn look(is: impl Fn() -> bool) {
    let so = async {
        while !is() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(LIMIT, so).await.expect("what we wait for comes in time");
}
