//! A session of hours, in seconds: `tests/stand-in.py` is in the place of Claude Code. The real one is in `tests/e2e.rs`.

mod common;

use common::Lab;
use lab_core::run::{Outcome, RunRecord};
use serde_json::Value;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Child, Stdio};
use std::time::{Duration, Instant};

const TASK: &str = r#"
title = "Say hello"
size = "small"
split = "development"
timeout_s = 30
[[start]]
from = "folder"
path = "start"
[[check]]
name = "it says hello"
command = ["sh", "tests/hello.sh"]
hidden = "hidden"
critical = true
"#;

const PAY: [&str; 5] = ["run", "EXP-0001", "--spend", "--limit-usd", "100"];

/// A lab with two tasks and an experiment whose workload has this, with these arms.
fn lab(workload: &str, arms: &[(&str, &str, &str)]) -> Lab {
    let lab = Lab::new();
    for id in ["EP-90", "EP-91"] {
        let folder = format!("fixtures/{id}");
        lab.write(&format!("{folder}/task.toml"), &format!("id = \"{id}\"{TASK}"));
        lab.write(&format!("{folder}/prompt.md"), "Make hello.txt say hello.");
        lab.write(&format!("{folder}/start/hello.txt"), "bye\n");
        lab.write(&format!("{folder}/start/tests/hello.sh"), "exit 0 # everybody sees this one\n");
        lab.write(&format!("{folder}/hidden/tests/hello.sh"), "test \"$(cat hello.txt)\" = hello\n");
    }
    let program = lab.write("claude", include_str!("stand-in.py"));
    fs::set_permissions(program, fs::Permissions::from_mode(0o755)).unwrap();
    fs::create_dir(lab.path().join("saw")).unwrap();
    let saw = lab.path().join("saw").canonicalize().unwrap();
    let mut text = format!(
        r#"
        id = "EXP-0001"
        title = "t"
        line = "runtime"
        hypothesis = "h"
        impact = "low"
        owner = "ada"
        rollback = "r"
        metrics = {{ primary = "pieces_per_h" }}
        schedule = {{ blocks = 1 }}
        [workload]
        kind = "long"
        tasks = ["EP-90", "EP-91"]
        {workload}
        claude = {{ program = "../claude", model = "claude-opus-5-6", effort = "high", permission_mode = "acceptEdits" }}
        "#
    );
    for (at, (name, takes, claude)) in arms.iter().enumerate() {
        let role = if at == 0 { "baseline" } else { "candidate" };
        text += &format!(
            "\n[[arm]]\nname = \"{name}\"\nrole = \"{role}\"\nclaude = {{ {claude} }}\n\
             env = {{ SAW = \"{}\", TAKES = \"{takes}\" }}\n",
            saw.display()
        );
    }
    lab.write("experiments/EXP-0001.toml", &text);
    lab
}

fn lines(path: PathBuf) -> Vec<Value> {
    fs::read_to_string(path).unwrap_or_default().lines().filter_map(|line| serde_json::from_str(line).ok()).collect()
}

fn number(record: &RunRecord, name: &str) -> f64 {
    *record.metrics[name].value().unwrap_or_else(|| panic!("{name} is {:?}", record.metrics[name]))
}

fn of<'a>(records: &'a [RunRecord], arm: &str) -> &'a RunRecord {
    records.iter().find(|record| record.arm == arm).unwrap()
}

#[test]
fn one_piece_after_another_with_a_cut_in_the_middle() {
    let lab =
        lab("for_s = 9\ncuts_s = [3]\nfacts = 5", &[("one", "0.5", ""), ("each", "0.1", r#"conversation = "each""#)]);
    let (code, plan, _) = lab.bench(&["plan", "EXP-0001"]);
    assert_eq!(code, Some(0));
    assert!(plan.contains("2 runs, 18 s at most") && plan.contains("somebody pays"), "{plan}");
    assert_eq!(lab.bench(&PAY).0, Some(0));
    let records = lab.records();
    assert_eq!(records.len(), 2);
    for record in &records {
        assert_eq!((record.outcome.clone(), record.problems.clone()), (Outcome::Accepted, Vec::new()));
        let all = lines(lab.folder_of(record).join("pieces.jsonl"));
        assert_eq!(number(record, "pieces"), all.len() as f64);
        assert_eq!(number(record, "pieces"), number(record, "pieces_accepted"));
        assert!(all.len() >= 3, "{}", all.len());
        let tasks: Vec<_> = all.iter().map(|piece| piece["task"].as_str().unwrap()).collect();
        assert_eq!(tasks[..3], ["EP-90", "EP-91", "EP-90"]);
        assert!(number(record, "ran_ms") >= 9000.0 && number(record, "piece_tvc_ms_p50") > 100.0);
        assert!(record.files.contains_key("piece-0001.patch") && record.tvc_ms.is_none());
    }
    let (one, each) = (of(&records, "one"), of(&records, "each"));
    assert_eq!((number(one, "cuts"), number(one, "processes"), number(one, "sessions_lost")), (1.0, 2.0, 0.0));
    // It has all of them after the cut and at the end, and each time is asked in a copy.
    assert_eq!((number(one, "facts_right_first_ratio"), number(one, "facts_right_ratio")), (1.0, 1.0));
    assert_eq!(lines(lab.folder_of(one).join("recalls.jsonl")).len(), 2);
    assert_eq!(each.metrics["facts_right_ratio"].value(), None);
    // The other one has as many conversations as pieces, or one more for the piece that was cut.
    assert!(number(each, "processes") >= number(each, "pieces"));
    // A quarter for each answer: the facts, the pieces, and what was asked aside.
    let turns = 1.0 + number(one, "pieces") + 2.0;
    assert_eq!(one.cost_usd.measured(), Some(&(turns * 0.25)));
    assert_eq!(one.usage.measured().unwrap().output, 20 * (turns as u64 - 2));

    let saw = lines(lab.path().join("saw/pieces"));
    let cut = lines(lab.folder_of(one).join("pieces.jsonl"));
    assert_eq!(cut.iter().map(|piece| piece["cuts"].as_u64().unwrap()).sum::<u64>(), 1);
    for one in &saw {
        assert_eq!(one["left"].as_array().unwrap().len(), 0, "{one}");
        assert!(one["test"].as_str().unwrap().contains("everybody sees"), "{one}");
    }
}

fn start(lab: &Lab, words: &[&str]) -> Child {
    lab.command(words).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap()
}

/// Waits until so many pieces have begun.
fn until(lab: &Lab, begun: usize) {
    let late = Instant::now() + Duration::from_secs(60);
    while lines(lab.path().join("saw/pieces")).len() < begun {
        assert!(Instant::now() < late, "it takes too long");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn signal(child: &Child, name: &str) {
    let sent = std::process::Command::new("kill").args([name, &child.id().to_string()]).status().unwrap();
    assert!(sent.success());
}

#[test]
fn the_lab_can_be_stopped_in_any_way_and_goes_on() {
    let lab = lab("for_s = 12\nfacts = 3", &[("one", "0.7", ""), ("two", "0.1", "")]);
    let only = [&PAY[..], &["--only", "one"]].concat();
    let again = [&only[..], &["--resume"]].concat();
    // First as with Ctrl-C.
    let mut child = start(&lab, &only);
    until(&lab, 2);
    signal(&child, "-INT");
    assert_eq!(child.wait().unwrap().code(), Some(130));
    let folders = || fs::read_dir(lab.path().join("data/runs")).unwrap().map(|one| one.unwrap().path());
    assert!(folders().count() == 1 && folders().all(|folder| !folder.join("run.json").exists()));
    let (code, _, why) = lab.bench(&only);
    assert!(code == Some(2) && why.contains("--resume goes on"), "{why}");
    // Then without any chance to say goodbye.
    let mut child = start(&lab, &again);
    until(&lab, 4);
    signal(&child, "-KILL");
    child.wait().unwrap();
    let (code, said, _) = lab.bench(&again);
    assert_eq!(code, Some(0), "{said}");
    let records = lab.records();
    assert_eq!(records.len(), 1);
    let one = &records[0];
    assert_eq!((one.outcome.clone(), one.problems.clone()), (Outcome::Accepted, Vec::new()));
    assert_eq!((number(one, "lab_stops"), number(one, "sessions_lost")), (2.0, 0.0));
    assert_eq!(number(one, "facts_right_ratio"), 1.0);
    let all = lines(lab.folder_of(one).join("pieces.jsonl"));
    let numbers: Vec<_> = all.iter().map(|piece| piece["number"].as_u64().unwrap()).collect();
    assert_eq!(numbers, (1..=all.len() as u64).collect::<Vec<_>>());
    // Whoever was doing a piece hears that it goes on, and not the whole piece again.
    let saw = lines(lab.path().join("saw/pieces"));
    assert!(saw.iter().any(|one| one["again"] == true), "{saw:?}");
    // The time without the lab is not of the session. What was lost with the last seconds is run again.
    let ran = number(one, "ran_ms");
    assert!((12_000.0..30_000.0).contains(&ran), "{ran}");
}

#[test]
fn when_the_money_is_over_it_waits_for_more() {
    let lab = lab("for_s = 6", &[("one", "0.1", ""), ("two", "0.1", "")]);
    let (code, said, _) = lab.bench(&["run", "EXP-0001", "--spend", "--limit-usd", "0.5", "--only", "one"]);
    assert_eq!(code, Some(1));
    assert!(said.contains("0.50 USD") && said.contains("is spent"), "{said}");
    assert_eq!(lab.records().len(), 0);
    let (code, said, _) = lab.bench(&[&PAY[..], &["--only", "one", "--resume"]].concat());
    assert_eq!(code, Some(0), "{said}");
    let records = lab.records();
    assert!(records.len() == 1 && number(&records[0], "pieces") >= 3.0);
}

#[test]
fn a_session_that_is_not_there_any_more_begins_again() {
    let lab = lab("for_s = 6\ncuts_s = [2]", &[("one", "0.1", ""), ("two", "0.1", "")]);
    // Whoever keeps the sessions loses them all, once.
    let text = include_str!("stand-in.py").replace(
        "if \"--resume\" in words:\n",
        "if \"--resume\" in words:\n    if not (SAW / \"lost\").exists():\n        (SAW / \"lost\").touch()\n        kept.unlink()\n",
    );
    lab.write("claude", &text);
    assert_eq!(lab.bench(&[&PAY[..], &["--only", "one"]].concat()).0, Some(0));
    let records = lab.records();
    assert_eq!((number(&records[0], "sessions_lost"), number(&records[0], "cuts")), (1.0, 1.0));
    // It is not one conversation any more, and that is what this arm is about.
    assert!(records[0].problems.len() == 1 && !records[0].valid(), "{:?}", records[0].problems);
    assert_eq!(number(&records[0], "pieces"), number(&records[0], "pieces_accepted"));
}

/// Every moment at which being stopped is bad, and how many facts there are to lose. The stand-in stays at that moment
/// until somebody ends it, so none of this depends on how fast anything is. `again` is when another process takes the
/// session up. With `dies`, that process ends by itself the first time, for something that has nothing to do with it.
const MOMENTS: [(&str, u32); 10] = [
    ("start", 0),
    ("init", 0),
    ("read", 0),
    ("asking", 0),
    ("read", 3),
    ("asking", 3),
    ("working", 3),
    ("done", 3),
    ("working again", 3),
    ("working dies", 3),
];

/// An experiment whose session stops at these moments. It has as many cuts as it can need, and their times are not used.
fn at(moments: &str, facts: u32) -> Lab {
    let workload = format!("for_s = 1\ncuts_s = [0.1, 0.2, 0.3]\nfacts = {facts}");
    let lab = lab(&workload, &[("one", "0", ""), ("two", "0", "")]);
    let file = lab.path().join("experiments/EXP-0001.toml");
    let text = fs::read_to_string(&file).unwrap().replace("TAKES =", &format!("AT = \"{moments}\", TAKES ="));
    fs::write(file, text).unwrap();
    lab
}

/// Whatever the moment was, nothing is missing.
fn nothing_is_lost(lab: &Lab, moments: &str, facts: u32) {
    let records = lab.records();
    let one = &records[0];
    let about = format!("{moments}, with {facts} facts: {:?} {:?}", one.outcome, one.problems);
    assert!(one.outcome.accepted() && one.problems.is_empty(), "{about}");
    assert_eq!(number(one, "sessions_lost"), 0.0, "{about}");
    assert_eq!(number(one, "pieces"), number(one, "pieces_accepted"), "{about}");
    for moment in moments.split(' ').filter(|moment| *moment != "dies") {
        assert!(lab.path().join(format!("saw/was-{moment}")).exists(), "it never got to {moment}: {about}");
    }
    let starts = lines(lab.path().join("saw/starts"));
    if facts > 0 {
        assert_eq!(starts.iter().filter(|one| one["resumed"] == false).count(), 1, "{about}: {starts:?}");
        assert_eq!(number(one, "facts_right_ratio"), 1.0, "{about}");
    }
    for one in lines(lab.path().join("saw/pieces")) {
        assert_eq!(one["whole"], true, "{about}: whoever goes on has to know what the work is");
    }
}

#[test]
fn a_cut_at_any_bad_moment_loses_nothing() {
    for (moments, facts) in MOMENTS {
        let lab = at(moments, facts);
        let the_lab = lab_core::lab::Lab::open(lab.path()).unwrap();
        let experiment = lab.path().join("experiments/EXP-0001.toml");
        let loaded = cc_bench::experiments::Loaded::read(&the_lab, &experiment).unwrap();
        let places = cc_bench::copy::Places::new(None, the_lab.data().join("git")).unwrap();
        let options = cc_bench::run::Options {
            only: vec!["one".into()],
            spend: true,
            limit_usd: Some(100.0),
            cut_when: Some(lab.path().join("saw/now")),
            ..Default::default()
        };
        let stop = cc_bench::stop::Stop::default();
        let summary = cc_bench::run::run(&the_lab, &loaded, &places, &options, &stop, |_| {}).unwrap();
        assert_eq!((summary.runs, summary.ended_early), (1, None), "{moments}");
        nothing_is_lost(&lab, moments, facts);
        let cuts = moments.split(' ').filter(|moment| *moment != "dies").count();
        assert_eq!(number(&lab.records()[0], "cuts"), cuts as f64, "{moments}");
    }
}

#[test]
fn a_lab_that_is_killed_at_any_bad_moment_loses_nothing() {
    let only = [&PAY[..], &["--only", "one"]].concat();
    let again = [&only[..], &["--resume"]].concat();
    for (moments, facts) in MOMENTS {
        let lab = at(moments, facts);
        let file = lab.path().join("experiments/EXP-0001.toml");
        let text = fs::read_to_string(&file).unwrap().replace("cuts_s = [0.1, 0.2, 0.3]\n", "");
        fs::write(file, text).unwrap();
        let mut words = &only;
        for moment in moments.split(' ').filter(|moment| *moment != "dies") {
            let mut child = start(&lab, words);
            let late = Instant::now() + Duration::from_secs(60);
            while !lab.path().join(format!("saw/was-{moment}")).exists() {
                assert!(Instant::now() < late, "it never gets to {moment}");
                std::thread::sleep(Duration::from_millis(5));
            }
            signal(&child, "-KILL");
            child.wait().unwrap();
            words = &again;
        }
        assert_eq!(lab.bench(&again).0, Some(0), "{moments}");
        nothing_is_lost(&lab, moments, facts);
    }
}
