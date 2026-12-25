//! The experiments about our own pieces, as they are in `experiments/`, with the real Claude Code and our provider: each
//! arm is set up, what it offers is there, and the run says whether it was used.
//!
//! Only the task, the number of blocks and copies, and the provider are others. It needs `CC_E2E_CLAUDE`, and
//! `cc-resources`, `cc-mcp`, `cc-disk` and `rust-analyzer` in the PATH, as `.github/workflows/e2e.yml` has them.

mod common;

use common::Lab;
use lab_core::run::{Outcome, RunRecord};
use std::path::Path;
use toml::Value;

/// A crate that says the wrong word. It is compiled before anybody works, as Dardo is.
const TASK: &str = r#"
id = "EP-90"
title = "Say hello"
size = "small"
split = "development"
timeout_s = 160
[[start]]
from = "folder"
path = "start"
[[setup]]
command = ["cargo", "test", "--offline", "--locked", "--no-run"]
[[check]]
name = "it says hello"
command = ["cargo", "test", "--offline", "--locked", "--test", "hello"]
hidden = "hidden"
"#;

/// Runs an experiment of the repository with this scenario, after `change`. Nothing if there is no Claude Code here.
fn play(id: &str, scenario: &str, change: impl FnOnce(&mut Value)) -> Option<Lab> {
    let Some(claude) = std::env::var_os("CC_E2E_CLAUDE") else {
        eprintln!("skipped: CC_E2E_CLAUDE does not say where a Claude Code is");
        return None;
    };
    let lab = Lab::new();
    for (name, text) in [
        ("task.toml", TASK),
        ("prompt.md", "Make the crate say hello."),
        ("start/.gitignore", "/target\n"),
        ("start/Cargo.toml", "[package]\nname = \"word\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n"),
        ("start/Cargo.lock", "version = 3\n\n[[package]]\nname = \"word\"\nversion = \"0.1.0\"\n"),
        ("start/src/lib.rs", "pub fn word() -> &'static str {\n    \"bye\"\n}\n"),
        ("hidden/tests/hello.rs", "#[test]\nfn it_says_hello() {\n    assert_eq!(word::word(), \"hello\");\n}\n"),
    ] {
        lab.write(&format!("fixtures/ep-90/{name}"), text);
    }
    lab.write("experiments/scenario.toml", scenario);
    let ours = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../experiments");
    cc_bench::files::copy(&ours.join("files"), &lab.path().join("experiments/files"), false).unwrap();
    let text = std::fs::read_to_string(ours.join(format!("{id}.toml"))).unwrap();
    let mut experiment: Value = toml::from_str(&text).unwrap();
    experiment["workload"]["tasks"] = vec!["EP-90"].into();
    experiment["schedule"]["blocks"] = 1.into();
    let common = experiment["workload"]["claude"].as_table_mut().unwrap();
    common.insert("program".into(), claude.to_str().unwrap().into());
    common.insert("simulate".into(), "scenario.toml".into());
    change(&mut experiment);
    lab.write(&format!("experiments/{id}.toml"), &toml::to_string(&experiment).unwrap());

    let (code, _, _) = lab.bench(&["run", id, "--keep-conversation"]);
    if let Some(out) = std::env::var_os("CC_E2E_OUT") {
        let to = Path::new(&out).join(format!("bench-{id}"));
        cc_bench::files::copy(&lab.path().join("data/runs"), &to, false).unwrap();
    }
    for record in lab.records() {
        eprintln!("{}", serde_json::to_string_pretty(&record).unwrap());
        assert_eq!((&record.outcome, &record.problems), (&Outcome::Accepted, &Vec::new()), "{}", record.arm);
    }
    assert_eq!(code, Some(0));
    Some(lab)
}

fn uses(record: &RunRecord) -> Option<f64> {
    record.metrics.get("offered_uses").map(|uses| *uses.value().expect("somebody knows"))
}

fn of<'a>(records: &'a [RunRecord], arm: &str) -> &'a RunRecord {
    records.iter().find(|record| record.arm == arm).unwrap_or_else(|| panic!("nobody ran {arm}"))
}

#[test]
fn builds_of_several_sessions_take_turns() {
    let two = |experiment: &mut Value| experiment["workload"]["copies"] = vec![2].into();
    let Some(lab) = play("EXP-0052", include_str!("scenarios/turns.toml"), two) else { return };
    let records = lab.records();
    assert_eq!(records.len(), 4);
    for record in &records {
        // The scenario only takes a turn if the paragraph was in front of the model.
        assert_eq!(uses(record), (record.arm == "turns").then_some(1.0), "{}", record.arm);
        // It compiled. What is over between two of our looks has no name, and then the number says so.
        let compilers = &record.metrics["compilers_cpu_ms"];
        assert!(*compilers.value().unwrap() > 0.0 || compilers.measured().is_none(), "{}", record.arm);
        // Nobody had a server.
        let of = |name: &str| *record.metrics[name].value().unwrap();
        assert_eq!((of("mcp_cpu_ms"), of("mcp_rss_bytes")), (0.0, 0.0), "{}", record.arm);
    }
    // Four builds, and each has a constant that keeps the compiler busy while we look several times.
    let saw_a_compiler =
        |record: &RunRecord| record.metrics["compilers_rss_bytes"].value().is_some_and(|bytes| *bytes > 1e6);
    assert!(records.iter().any(saw_a_compiler));
}

#[test]
fn what_a_build_says_is_shortened_for_agents_too() {
    let Some(lab) = play("EXP-0053", include_str!("scenarios/digest.toml"), |_| {}) else { return };
    let records = lab.records();
    assert_eq!(uses(of(&records, "standard")), None);
    // Once the main agent, and once the one that it launched.
    assert_eq!(uses(of(&records, "digest")), Some(2.0));
}

#[test]
fn the_index_is_there_and_answers() {
    // The tools are there from the beginning, and nobody has to look for them, which our provider does not know how to do.
    let at_once = |experiment: &mut Value| {
        let env: toml::Table = [("ENABLE_TOOL_SEARCH".to_owned(), "false".into())].into_iter().collect();
        experiment["workload"]["claude"]["settings"].as_table_mut().unwrap().insert("env".into(), env.into());
    };
    let Some(lab) = play("EXP-0054", include_str!("scenarios/index.toml"), at_once) else { return };
    let records = lab.records();
    assert_eq!(uses(of(&records, "the tools that it brings")), None);
    assert_eq!(uses(of(&records, "and an index")), Some(1.0));
}

#[test]
fn each_way_to_search_is_there_and_answers() {
    let Some(lab) = play("EXP-0060", include_str!("scenarios/search.toml"), |_| {}) else { return };
    let records = lab.records();
    assert_eq!(uses(of(&records, "the shell")), None);
    // The scenario takes the best that the model has in front, and goes on only if that finds the word.
    for arm in ["Grep and Glob", "rust-analyzer", "an index"] {
        assert_eq!(uses(of(&records, arm)), Some(1.0), "{arm}");
    }
}

#[test]
fn an_agent_gets_its_worktree_warm() {
    // The disk of a machine of GitHub cannot share blocks.
    let copied = |experiment: &mut Value| {
        let arms = experiment["arm"].as_array_mut().unwrap();
        let ours = arms.iter_mut().find(|arm| arm["name"].as_str() == Some("cc-disk")).unwrap();
        let hook = &mut ours["claude"]["settings"]["hooks"]["WorktreeCreate"][0]["hooks"][0];
        hook["args"].as_array_mut().unwrap().push("--or-copy".into());
    };
    let Some(lab) = play("EXP-0055", include_str!("scenarios/worktree.toml"), copied) else { return };
    let records = lab.records();
    for (arm, how, used) in [
        ("as Claude Code makes it", "cold", None),
        ("with .worktreeinclude", "warm", None),
        ("cc-disk", "warm", Some(1.0)),
    ] {
        let record = of(&records, arm);
        assert_eq!(uses(record), used, "{arm}");
        let said = lab.file_of(record, "claude.stream.jsonl");
        assert!(said.contains(&format!("the worktree was {how}")), "{arm} was not {how}");
    }
}
