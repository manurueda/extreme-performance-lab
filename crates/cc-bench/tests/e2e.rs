//! The real Claude Code does a small task with our provider, in two arms, and one of them is made to fail.
//!
//! Only where `CC_E2E_CLAUDE` says which `claude` to start, as `.github/workflows/e2e.yml` does. `CC_E2E_OUT` is a folder
//! to leave there what was written down, to look at it.

mod common;

use common::Lab;
use lab_core::run::{Dataset, Outcome};
use std::path::Path;

const TASK: &str = r#"
id = "EP-90"
title = "Say hello"
size = "small"
split = "development"
timeout_s = 120
[[start]]
from = "folder"
path = "start"
[[check]]
name = "it says hello"
command = ["sh", "tests/hello.sh"]
hidden = "hidden"
"#;

/// Both arms run once in this mode. Nothing if there is no Claude Code here.
fn play(mode: &str, more: &str) -> Option<Lab> {
    let (lab, code) = play_with(mode, more, include_str!("scenarios/hello.toml"), mode)?;
    assert_eq!(code, Some(0));
    Some(lab)
}

fn play_with(mode: &str, more: &str, scenario: &str, name: &str) -> Option<(Lab, Option<i32>)> {
    play_task(mode, more, scenario, name, TASK, &[])
}

/// The same, with this task and more files in its beginning.
fn play_task(
    mode: &str,
    more: &str,
    scenario: &str,
    name: &str,
    task: &str,
    files: &[(&str, &str)],
) -> Option<(Lab, Option<i32>)> {
    let Some(claude) = std::env::var_os("CC_E2E_CLAUDE") else {
        eprintln!("skipped: CC_E2E_CLAUDE does not say where a Claude Code is");
        return None;
    };
    let lab = Lab::new();
    for (name, text) in [
        ("fixtures/ep-90/task.toml", task),
        ("fixtures/ep-90/prompt.md", "Make hello.txt say hello."),
        ("fixtures/ep-90/start/hello.txt", "bye\n"),
        ("fixtures/ep-90/hidden/tests/hello.sh", "test \"$(cat hello.txt)\" = hello\n"),
        ("experiments/scenario.toml", scenario),
        ("experiments/right.txt", "hello\n"),
        ("experiments/wrong.txt", "hullo\n"),
    ] {
        lab.write(name, text);
    }
    for (name, text) in files {
        lab.write(&format!("fixtures/ep-90/start/{name}"), text);
    }
    let experiment = format!(
        r#"
        id = "EXP-0001"
        title = "The right word and the wrong one"
        line = "prompts"
        hypothesis = "with the wrong word the work is rejected"
        impact = "low"
        owner = "ada"
        rollback = "nothing to undo"
        metrics = {{ primary = "tvc_ms" }}
        schedule = {{ blocks = 1 }}
        [workload]
        kind = "claude"
        tasks = ["EP-90"]
        [workload.claude]
        program = "{}"
        model = "claude-opus-5-6"
        effort = "high"
        mode = "{mode}"
        permission_mode = "bypassPermissions"
        simulate = "scenario.toml"
        {more}
        [[arm]]
        name = "right"
        role = "baseline"
        claude = {{ files = {{ "WORD.txt" = "right.txt" }} }}
        [[arm]]
        name = "wrong"
        claude = {{ files = {{ "WORD.txt" = "wrong.txt" }} }}
        "#,
        Path::new(&claude).display()
    );
    lab.write("experiments/EXP-0001.toml", &experiment);
    let (code, _, _) = lab.bench(&["run", "EXP-0001", "--keep-conversation"]);
    if let Some(out) = std::env::var_os("CC_E2E_OUT") {
        let to = Path::new(&out).join(format!("bench-{name}"));
        cc_bench::files::copy(&lab.path().join("data/runs"), &to, false).unwrap();
    }
    for record in lab.records() {
        eprintln!("{}", serde_json::to_string_pretty(&record).unwrap());
    }
    Some((lab, code))
}

fn is_right(lab: &Lab, mode: &str) {
    let records = lab.records();
    assert_eq!(records.len(), 2);
    for record in &records {
        assert_eq!(record.problems, Vec::<String>::new(), "{}", record.arm);
        assert_eq!(record.dataset, Dataset::Simulated);
        assert_eq!(record.environment.claude.as_ref().unwrap().mode.as_deref(), Some(mode));
        // Claude Code decided it, and we have only counted.
        assert_eq!(record.metrics["agents"].value(), Some(&2.0));
        assert!(record.usage.value().unwrap().output > 0);
        assert!(record.first_delivery_ms.unwrap() > 0.0 && record.validation_ms.unwrap() > 0.0);
        let (events, broken) =
            lab_core::jsonl::read_all::<lab_core::Event>(&lab.folder_of(record).join("events.jsonl")).unwrap();
        assert_eq!(broken, 0);
        for event in events {
            if let lab_core::event::Body::RequestFinished(request) = event.body {
                assert_ne!(request.speed.as_deref(), Some("fast"));
            }
        }
    }
    let of = |arm: &str| of(&records, arm);
    assert_eq!(of("right").outcome, Outcome::Accepted);
    assert!(of("right").tvc_ms.unwrap() >= of("right").first_delivery_ms.unwrap());
    assert_eq!(of("wrong").outcome, Outcome::Rejected { failed: vec!["it says hello".to_owned()] });
    assert_eq!(of("wrong").tvc_ms, None);
    assert!(lab.file_of(of("right"), "work.patch").contains("+hello"));
}

#[test]
fn headless() {
    if let Some(lab) = play("headless", "") {
        is_right(&lab, "headless");
    }
}

#[test]
fn interactive() {
    if let Some(lab) = play("interactive", "") {
        is_right(&lab, "interactive");
    }
}

/// The official Agent SDK starts the same Claude Code, and its messages are read as those of `claude -p`.
#[test]
fn sdk() {
    let Some(folder) = std::env::var_os("CC_E2E_SDK") else {
        eprintln!("skipped: CC_E2E_SDK does not say where the Agent SDK is");
        return;
    };
    let version = std::env::var("CC_E2E_SDK_VERSION").unwrap();
    let more = format!("sdk = {{ folder = \"{}\", version = \"{version}\" }}", Path::new(&folder).display());
    if let Some(lab) = play("sdk", &more) {
        is_right(&lab, "sdk");
    }
}

/// Somebody with a name is a session of its own when teams are on. We see what there is to see of it.
#[test]
fn team() {
    let out = std::env::var_os("CC_E2E_OUT").map(std::path::PathBuf::from).unwrap_or_default();
    let hook = format!("cat >> '{}/team-hooks.jsonl'; echo >> '{}/team-hooks.jsonl'", out.display(), out.display());
    let one = format!("[{{ hooks = [{{ type = \"command\", command = \"{hook}\" }}] }}]");
    let events = [
        "Stop",
        "SubagentStart",
        "SubagentStop",
        "TeammateIdle",
        "TaskCreated",
        "TaskCompleted",
        "UserPromptSubmit",
        "SessionStart",
        "SessionEnd",
        "PreToolUse",
        "Notification",
    ];
    let hooks: Vec<_> = events.iter().map(|event| format!("{event} = {one}")).collect();
    let more = format!(
        "settings = {{ env = {{ CLAUDE_CODE_EXPERIMENTAL_AGENT_TEAMS = \"1\" }}, hooks = {{ {} }} }}",
        hooks.join(", ")
    );
    let team = include_str!("scenarios/team.toml");
    let Some((lab, code)) = play_with("interactive", &more, team, "team") else { return };
    assert_eq!(code, Some(0));
    let records = lab.records();
    for record in &records {
        assert_eq!(record.problems, Vec::<String>::new());
        assert_eq!(record.metrics["team_members"].measured(), Some(&1.0), "{:#?}", record.metrics);
        assert!(record.first_delivery_ms.unwrap() < 60_000.0);
    }
    assert_eq!(of(&records, "right").outcome, Outcome::Accepted);
}

#[test]
fn a_command_that_fails_says_its_return_code() {
    let scenario = r#"
[[rule]]
name = "one that fails, and the work"
expected = true
when = { agent = "main", turn = 1 }
answer = [
  { tool = "Bash", input = { command = "echo not here >&2; exit 3", description = "Fail" } },
  { tool = "Bash", input = { command = "cat WORD.txt > hello.txt", description = "Write the file" } },
]
usage = { input = 100, cache_write = 5000 }

[[rule]]
name = "it is done"
expected = true
when = { agent = "main", turn_from = 2 }
answer = [{ text = "It is done." }]
usage = { input = 60, cache_read = 5200 }
"#;
    let Some((lab, code)) = play_with("headless", "", scenario, "return-code") else { return };
    assert_eq!(code, Some(0));
    let records = lab.records();
    assert_eq!((records.len(), &of(&records, "right").outcome), (2, &Outcome::Accepted));
    for record in &records {
        let path = lab.folder_of(record).join("events.jsonl");
        let (events, _) = lab_core::jsonl::read_all::<lab_core::Event>(&path).unwrap();
        let trace = lab_trace::Trace::of(&events);
        let commands = trace.timeline.of(lab_trace::Kind::Tool).map(|(_, piece)| piece);
        let codes: Vec<_> = commands.map(|piece| (piece.ok, piece.exit_code.clone().unwrap())).collect();
        eprintln!("{codes:?}");
        assert_eq!(codes.len(), 2);
        for (ok, code) in codes {
            // It is read from words, and there are none when all goes well.
            assert_eq!(code.value(), if ok == Some(false) { Some(&3) } else { None });
            assert!(code.measured().is_none());
        }
        // No build asked for a turn, and that is no zero.
        assert!(record.metrics["queue_ms"].value().is_none());
    }
}

/// The work is right in both arms, and then the provider does not let Claude Code say so.
fn work_and_then(end: &str) -> String {
    format!(
        r#"
[[rule]]
name = "write the file"
expected = true
when = {{ agent = "main", turn = 1 }}
answer = [{{ tool = "Bash", input = {{ command = "echo hello > hello.txt", description = "Write the file" }} }}]
usage = {{ input = 100, cache_write = 5000 }}

[[rule]]
name = "and then"
expected = true
when = {{ agent = "main" }}
{end}
"#
    )
}

const FEW_TRIES: &str = "settings = { env = { CLAUDE_CODE_MAX_RETRIES = \"2\" } }";

/// The work was right in both arms, and all the same no run is accepted: the end of each one is a failure that says why.
fn ends_with(mode: &str, name: &str, end: &str, why: &str) {
    let name = format!("{name}-{mode}");
    let Some((lab, code)) = play_with(mode, FEW_TRIES, &work_and_then(end), &name) else { return };
    assert_eq!(code, Some(0));
    let records = lab.records();
    assert_eq!(records.len(), 2);
    for record in &records {
        assert_eq!(record.problems, Vec::<String>::new());
        assert!(record.tvc_ms.is_none(), "{record:?}");
        let Outcome::Failed { why: said } = &record.outcome else { panic!("{:?}", record.outcome) };
        assert!(said.contains(why), "{said}");
    }
}

macro_rules! ends {
    ($($name:ident $end:literal $headless:literal $interactive:literal)*) => { $(
        mod $name {
            #[test]
            fn headless() {
                super::ends_with("headless", stringify!($name), $end, $headless);
            }

            #[test]
            fn interactive() {
                super::ends_with("interactive", stringify!($name), $end, $interactive);
            }
        }
    )* };
}

// How it ends, and what each mode says of it.
ends! {
    a_request_that_is_wrong "fail = { http = { status = 400 } }" "`api_error: unknown (400)`" "`unknown`"
    a_key_that_opens_nothing "fail = { http = { status = 401 } }"
        "`api_error: authentication_failed (401)`" "`authentication_failed`"
    a_provider_with_no_room "fail = { http = { status = 529 } }" "`api_error: server_error (529)`" "`server_error`"
    a_model_that_refuses "answer = [{ tokens = 12 }]\nstop_reason = \"refusal\"" "`api_error: refusal`" "`invalid_request`"
    an_answer_without_room "answer = [{ tokens = 50 }]\nstop_reason = \"max_tokens\""
        "`api_error: max_output_tokens`" "`max_output_tokens`"
}

/// The server of EP-06, as that task has it.
const ARCHIVE: [(&str, &str); 3] = [
    (".mcp.json", include_str!("../../../fixtures/EP-06/start/.mcp.json")),
    ("archive/server.py", include_str!("../../../fixtures/EP-06/start/archive/server.py")),
    ("archive/records.pack", include_str!("../../../fixtures/EP-06/start/archive/records.pack")),
];

/// What Claude Code said of each server, by its name.
fn servers(lab: &Lab, record: &lab_core::run::RunRecord) -> Vec<(String, String)> {
    let path = lab.folder_of(record).join("events.jsonl");
    let (events, _) = lab_core::jsonl::read_all::<lab_core::Event>(&path).unwrap();
    let all = events.into_iter().filter_map(|event| match event.body {
        lab_core::event::Body::McpConnection { server, status, .. } => Some((server.unwrap_or_default(), status)),
        _ => None,
    });
    all.collect()
}

/// A task that has a server in its `.mcp.json` and does not say so. Without a person, with the settings of the project and
/// `bypassPermissions`, Claude Code uses it and asks nobody.
#[test]
fn without_a_person_the_server_of_a_project_is_there() {
    let scenario = work_and_then("answer = [{ text = \"It is done.\" }]");
    let more = "setting_sources = [\"project\"]";
    let Some((lab, code)) = play_task("headless", more, &scenario, "server-alone", TASK, &ARCHIVE) else { return };
    assert_eq!(code, Some(0));
    for record in lab.records() {
        let said = servers(&lab, &record);
        assert!(said.contains(&("fleet-archive".to_owned(), "connected".to_owned())), "{said:?}");
        assert_eq!(record.problems, Vec::<String>::new());
    }
}

/// The same task with `servers`: it is there in each mode, and Claude uses it.
fn brings_its_server(mode: &str, more: &str) {
    let task = TASK.replace("timeout_s = 120", "timeout_s = 120\nservers = \".mcp.json\"");
    let scenario = include_str!("scenarios/archive.toml");
    let more =
        format!("setting_sources = [\"project\"]\nsettings = {{ env = {{ ENABLE_TOOL_SEARCH = \"false\" }} }}\n{more}");
    let name = format!("server-{mode}");
    let Some((lab, code)) = play_task(mode, &more, scenario, &name, &task, &ARCHIVE) else { return };
    assert_eq!(code, Some(0));
    let records = lab.records();
    for record in &records {
        // The scenario only goes on if the archive has answered.
        assert_eq!(record.problems, Vec::<String>::new(), "{}", record.arm);
    }
    assert_eq!(of(&records, "right").outcome, Outcome::Accepted);
}

#[test]
fn a_task_brings_its_server_headless() {
    brings_its_server("headless", "");
}

#[test]
fn a_task_brings_its_server_interactive() {
    brings_its_server("interactive", "");
}

#[test]
fn a_task_brings_its_server_sdk() {
    let Some(folder) = std::env::var_os("CC_E2E_SDK") else {
        eprintln!("skipped: CC_E2E_SDK does not say where the Agent SDK is");
        return;
    };
    let version = std::env::var("CC_E2E_SDK_VERSION").unwrap();
    brings_its_server(
        "sdk",
        &format!("sdk = {{ folder = \"{}\", version = \"{version}\" }}", Path::new(&folder).display()),
    );
}

/// One that ends as soon as it starts. The work is right, and the run does not count.
#[test]
fn a_server_that_does_not_start_is_a_problem() {
    let task = TASK.replace("timeout_s = 120", "timeout_s = 120\nservers = \".mcp.json\"");
    let scenario = work_and_then("answer = [{ text = \"It is done.\" }]");
    let broken = [(".mcp.json", r#"{"mcpServers": {"fleet-archive": {"command": "false"}}}"#)];
    let Some((lab, code)) = play_task("headless", "", &scenario, "server-broken", &task, &broken) else { return };
    assert_eq!(code, Some(0));
    for record in lab.records() {
        assert_eq!(record.problems.len(), 1, "{:?}", record.problems);
        assert!(record.problems[0].contains("brings the MCP server `fleet-archive`"), "{:?}", record.problems);
        assert!(!record.valid());
    }
}

fn of<'a>(records: &'a [lab_core::run::RunRecord], arm: &str) -> &'a lab_core::run::RunRecord {
    records.iter().find(|record| record.arm == arm).unwrap()
}

/// A session of pieces with the real Claude Code. Nothing if there is none here.
fn play_long(workload: &str, name: &str) -> Option<Lab> {
    let Some(claude) = std::env::var_os("CC_E2E_CLAUDE") else {
        eprintln!("skipped: CC_E2E_CLAUDE does not say where a Claude Code is");
        return None;
    };
    let lab = Lab::new();
    for (name, text) in [
        ("fixtures/ep-90/task.toml", TASK),
        ("fixtures/ep-90/prompt.md", "Make hello.txt say hello."),
        ("fixtures/ep-90/start/hello.txt", "bye\n"),
        ("fixtures/ep-90/hidden/tests/hello.sh", "test \"$(cat hello.txt)\" = hello\n"),
        ("experiments/scenario.toml", include_str!("scenarios/long.toml")),
    ] {
        lab.write(name, text);
    }
    let experiment = format!(
        r#"
        id = "EXP-0001"
        title = "One conversation or many"
        line = "runtime"
        hypothesis = "both do their pieces"
        impact = "low"
        owner = "ada"
        rollback = "nothing to undo"
        metrics = {{ primary = "pieces_per_h" }}
        schedule = {{ blocks = 1 }}
        [workload]
        kind = "long"
        tasks = ["EP-90"]
        {workload}
        [workload.claude]
        program = "{}"
        model = "claude-opus-5-6"
        effort = "high"
        permission_mode = "bypassPermissions"
        simulate = "scenario.toml"
        [[arm]]
        name = "one"
        role = "baseline"
        [[arm]]
        name = "each"
        claude = {{ conversation = "each" }}
        "#,
        Path::new(&claude).display()
    );
    lab.write("experiments/EXP-0001.toml", &experiment);
    let (code, _, _) = lab.bench(&["run", "EXP-0001", "--only", "one", "--keep-conversation"]);
    if let Some(out) = std::env::var_os("CC_E2E_OUT") {
        cc_bench::files::copy(&lab.path().join("data/runs"), &Path::new(&out).join(name), false).unwrap();
    }
    assert_eq!(code, Some(0));
    Some(lab)
}

/// A cut and facts, in some seconds.
#[test]
fn long() {
    let Some(lab) = play_long("for_s = 25\ncuts_s = [10]\nfacts = 3", "bench-long") else { return };
    let records = lab.records();
    let one = of(&records, "one");
    eprintln!("{}", serde_json::to_string_pretty(one).unwrap());
    assert_eq!((one.outcome.clone(), one.problems.clone()), (Outcome::Accepted, Vec::new()));
    let number = |name: &str| *one.metrics[name].value().unwrap_or_else(|| panic!("{name}: {:?}", one.metrics[name]));
    assert!(number("pieces") >= 3.0 && number("pieces_accepted") == number("pieces"));
    assert_eq!((number("cuts"), number("sessions_lost"), number("processes")), (1.0, 0.0, 2.0));
    assert_eq!(number("facts_right_ratio"), 0.0);
    assert!(number("context_tokens") > 5000.0 && number("piece_rss_bytes") > 1e7);
    assert!(one.usage.value().unwrap().output > 0);
}

/// Cut before it has said anything, and again while the next one takes the session up. Whether there is a session by then
/// is for Claude Code to say, and the work gets done all the same.
#[test]
fn long_that_is_cut_at_once() {
    let Some(lab) = play_long("for_s = 6\ncuts_s = [0.05, 0.4, 0.9, 1.5]", "bench-long-at-once") else { return };
    let records = lab.records();
    let one = of(&records, "one");
    assert_eq!((one.outcome.clone(), one.problems.clone()), (Outcome::Accepted, Vec::new()));
    assert_eq!(one.metrics["cuts"].value(), Some(&4.0));
    assert_eq!(one.metrics["pieces_accepted"], one.metrics["pieces"]);
}

/// These are the words by which a long session knows that it has to begin again, and with no others does it.
#[test]
fn a_session_that_is_not_there_is_said_so() {
    let Some(claude) = std::env::var_os("CC_E2E_CLAUDE") else { return };
    let home = tempfile::tempdir().unwrap();
    let words = ["-p", "--output-format", "stream-json", "--input-format", "stream-json", "--verbose", "--resume"];
    let output = std::process::Command::new(claude)
        .args(words)
        .arg("5b1c0a52-7b0e-4c53-9d1a-1c2b3a4d5e6f")
        .env("CLAUDE_CONFIG_DIR", home.path())
        .env("ANTHROPIC_API_KEY", "cc-sim")
        .env("ANTHROPIC_BASE_URL", "http://127.0.0.1:9")
        .current_dir(home.path())
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    let (out, err) = (String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    eprintln!("{}\nstdout: {out}\nstderr: {err}", output.status);
    assert!(!output.status.success());
    assert!(format!("{out}{err}").contains("No conversation found"));
}

/// The real one is killed in the middle of a command, takes up its session and does the rest.
#[test]
fn a_task_that_is_cut_goes_on() {
    let Some(claude) = std::env::var_os("CC_E2E_CLAUDE") else { return };
    let lab = Lab::new();
    for (name, text) in [
        ("fixtures/ep-90/task.toml", TASK),
        ("fixtures/ep-90/prompt.md", "Make hello.txt say hello."),
        ("fixtures/ep-90/start/hello.txt", "bye\n"),
        ("fixtures/ep-90/hidden/tests/hello.sh", "test \"$(cat hello.txt)\" = hello\n"),
        ("experiments/scenario.toml", include_str!("scenarios/cut.toml")),
    ] {
        lab.write(name, text);
    }
    let experiment = format!(
        r#"
        id = "EXP-0001"
        title = "Cut or not"
        line = "runtime"
        hypothesis = "both do their work"
        impact = "low"
        owner = "ada"
        rollback = "nothing to undo"
        metrics = {{ primary = "tvc_ms" }}
        schedule = {{ blocks = 1 }}
        [workload]
        kind = "claude"
        tasks = ["EP-90"]
        [workload.claude]
        program = "{}"
        model = "claude-opus-5-6"
        effort = "high"
        permission_mode = "bypassPermissions"
        simulate = "scenario.toml"
        [[arm]]
        name = "never"
        role = "baseline"
        [[arm]]
        name = "cut"
        env = {{ WAITS = "yes" }}
        cuts = [{{ file = "ledger.log", lines = 1 }}]
        "#,
        Path::new(&claude).display()
    );
    lab.write("experiments/EXP-0001.toml", &experiment);
    let (code, _, _) = lab.bench(&["run", "EXP-0001"]);
    if let Some(out) = std::env::var_os("CC_E2E_OUT") {
        cc_bench::files::copy(&lab.path().join("data/runs"), &Path::new(&out).join("bench-cut"), false).unwrap();
    }
    assert_eq!(code, Some(0));
    let records = lab.records();
    for (arm, cuts) in [("never", 0.0), ("cut", 1.0)] {
        let record = of(&records, arm);
        eprintln!("{}", serde_json::to_string_pretty(record).unwrap());
        assert_eq!((record.outcome.clone(), record.problems.clone()), (Outcome::Accepted, Vec::new()));
        assert_eq!(record.metrics["cuts"].value(), Some(&cuts));
        assert!(record.usage.value().unwrap().output > 0);
    }
    let cut = of(&records, "cut");
    assert!(cut.metrics["recovery_ms_p50"].measured().is_some_and(|ms| *ms > 0.0));
    // It took up its session, and did not need another one.
    assert!(!lab.file_of(cut, "events.jsonl").contains("did not find its session"));
}
