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
    play_with(mode, more, include_str!("scenarios/hello.toml"), mode)
}

fn play_with(mode: &str, more: &str, scenario: &str, name: &str) -> Option<Lab> {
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
        ("experiments/scenario.toml", scenario),
        ("experiments/right.txt", "hello\n"),
        ("experiments/wrong.txt", "hullo\n"),
    ] {
        lab.write(name, text);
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
    let (code, _, _) = lab.bench(&["run", "EXP-0001"]);
    if let Some(out) = std::env::var_os("CC_E2E_OUT") {
        let to = Path::new(&out).join(format!("bench-{name}"));
        cc_bench::files::copy(&lab.path().join("data/runs"), &to, false).unwrap();
    }
    for record in lab.records() {
        eprintln!("{}", serde_json::to_string_pretty(&record).unwrap());
    }
    assert_eq!(code, Some(0));
    Some(lab)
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
    let Some(lab) = play_with("interactive", &more, include_str!("scenarios/team.toml"), "team") else { return };
    let records = lab.records();
    for record in &records {
        assert_eq!(record.problems, Vec::<String>::new());
        assert_eq!(record.metrics["team_members"].measured(), Some(&1.0), "{:#?}", record.metrics);
        assert!(record.first_delivery_ms.unwrap() < 60_000.0);
    }
    assert_eq!(of(&records, "right").outcome, Outcome::Accepted);
}

fn of<'a>(records: &'a [lab_core::run::RunRecord], arm: &str) -> &'a lab_core::run::RunRecord {
    records.iter().find(|record| record.arm == arm).unwrap()
}

/// A session with pieces, a cut and facts, in some seconds and with the real Claude Code.
#[test]
fn long() {
    let Some(claude) = std::env::var_os("CC_E2E_CLAUDE") else {
        eprintln!("skipped: CC_E2E_CLAUDE does not say where a Claude Code is");
        return;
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
        for_s = 25
        cuts_s = [10]
        facts = 3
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
    let (code, _, _) = lab.bench(&["run", "EXP-0001", "--only", "one"]);
    if let Some(out) = std::env::var_os("CC_E2E_OUT") {
        cc_bench::files::copy(&lab.path().join("data/runs"), &Path::new(&out).join("bench-long"), false).unwrap();
    }
    assert_eq!(code, Some(0));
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
