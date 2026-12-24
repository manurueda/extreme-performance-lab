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
fn play(mode: &str) -> Option<Lab> {
    let Some(claude) = std::env::var_os("CC_E2E_CLAUDE") else {
        eprintln!("skipped: CC_E2E_CLAUDE does not say where a Claude Code is");
        return None;
    };
    let lab = Lab::new();
    let scenario = include_str!("scenarios/hello.toml");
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
        let to = Path::new(&out).join(format!("bench-{mode}"));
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
    let of = |arm: &str| records.iter().find(|record| record.arm == arm).unwrap();
    assert_eq!(of("right").outcome, Outcome::Accepted);
    assert!(of("right").tvc_ms.unwrap() >= of("right").first_delivery_ms.unwrap());
    assert_eq!(of("wrong").outcome, Outcome::Rejected { failed: vec!["it says hello".to_owned()] });
    assert_eq!(of("wrong").tvc_ms, None);
    assert!(lab.file_of(of("right"), "work.patch").contains("+hello"));
}

#[test]
fn headless() {
    if let Some(lab) = play("headless") {
        is_right(&lab, "headless");
    }
}

#[test]
fn interactive() {
    if let Some(lab) = play("interactive") {
        is_right(&lab, "interactive");
    }
}
