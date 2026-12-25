//! A session of hours, in seconds: `tests/stand-in.py` is in the place of Claude Code. The real one is in `tests/e2e.rs`.

mod common;

use common::Lab;
use lab_core::run::{Outcome, RunRecord};
use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::time::{Duration, Instant};

const TASK: &str = r#"
title = "Say hello"
size = "small"
split = "development"
timeout_s = 600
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
    let lab = lab(
        "for_s = 9\ncuts_s = [0.01]\nfacts = 5",
        &[("one", "0.5", ""), ("each", "0.1", r#"conversation = "each""#)],
    );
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
        // How many there are is how fast this machine is now. One after another, and then from the first one again.
        for (piece, task) in all.iter().zip(["EP-90", "EP-91"].into_iter().cycle()) {
            assert_eq!(piece["task"], task);
            assert!(piece["tvc_ms"].as_f64().unwrap() > 100.0);
        }
        assert!(number(record, "ran_ms") >= 9000.0);
        assert!(record.gone.contains_key("piece-0001.patch") && record.tvc_ms.is_none());
        assert!(record.gone.keys().all(|name| !lab.folder_of(record).join(name).exists()), "{:?}", record.gone);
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
    for one in &saw {
        assert_eq!(one["left"].as_array().unwrap().len(), 0, "{one}");
        assert!(one["test"].as_str().unwrap().contains("everybody sees"), "{one}");
    }
}

/// The same conversation in both arms, in one process or in a new one for each piece.
#[test]
fn a_new_process_for_each_piece_takes_the_conversation_up() {
    let lab = lab(
        "for_s = 600\npieces = 4\nfacts = 2",
        &[("one", "0.3", r#"process = "one""#), ("each", "0.3", r#"process = "each""#)],
    );
    let file = lab.path().join("experiments/EXP-0001.toml");
    let text = fs::read_to_string(&file).unwrap().replace("TAKES =", "PIECES = \"1\", TAKES =");
    fs::write(file, text).unwrap();
    assert_eq!(lab.bench(&PAY).0, Some(0));
    let records = lab.records();
    for record in &records {
        assert_eq!((record.outcome.clone(), record.problems.clone()), (Outcome::Accepted, Vec::new()));
        assert_eq!((number(record, "pieces"), number(record, "pieces_accepted")), (4.0, 4.0));
        assert_eq!((number(record, "sessions_lost"), number(record, "cuts")), (0.0, 0.0));
        // Nothing was forgotten, so it was one conversation.
        assert_eq!(number(record, "facts_right_ratio"), 1.0);
        let first = number(record, "piece_first_request_ms_p50");
        assert!(first > 0.0 && first < number(record, "piece_tvc_ms_p50"), "{first}");
        assert!(number(record, "claude_cpu_ms") > 0.0);
    }
    let (one, each) = (of(&records, "one"), of(&records, "each"));
    assert_eq!(number(one, "processes"), 1.0);
    // One that heard the facts, and one for each piece.
    assert_eq!(number(each, "processes"), 5.0);
    // Python has to start before each request, and only for the first one in the other arm.
    assert!(number(each, "piece_first_request_ms_p50") > number(one, "piece_first_request_ms_p50"));
    assert!(number(each, "claude_cpu_ms") > number(one, "claude_cpu_ms"));
    let starts = lines(lab.path().join("saw/starts"));
    let new = |resumed: bool| starts.iter().filter(|one| one["fork"] == false && one["resumed"] == resumed).count();
    assert_eq!((new(false), new(true)), (2, 4), "{starts:?}");
}

fn start(lab: &Lab, words: &[&str]) -> Child {
    lab.command(words).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap()
}

/// Nobody waits longer than this for something that comes in a moment, unless the machine is full.
const LATE: Duration = Duration::from_secs(150);

/// Waits until so many pieces have begun.
fn until(lab: &Lab, begun: usize) {
    let late = Instant::now() + LATE;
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
    let mut with_the_lab = Duration::ZERO;
    // First as with Ctrl-C.
    let began = Instant::now();
    let mut child = start(&lab, &only);
    until(&lab, 2);
    signal(&child, "-INT");
    assert_eq!(child.wait().unwrap().code(), Some(130));
    with_the_lab += began.elapsed();
    let folders = || fs::read_dir(lab.path().join("data/runs")).unwrap().map(|one| one.unwrap().path());
    assert!(folders().count() == 1 && folders().all(|folder| !folder.join("run.json").exists()));
    let (code, _, why) = lab.bench(&only);
    assert!(code == Some(2) && why.contains("--resume goes on"), "{why}");
    // What was said until then went already, and the record will know it.
    let stream = "claude-01.stream.jsonl";
    let here = folders().next().unwrap();
    assert!(!here.join(stream).exists() && fs::read_to_string(here.join("gone.jsonl")).unwrap().contains(stream));
    // Then without any chance to say goodbye.
    let began = Instant::now();
    let mut child = start(&lab, &again);
    until(&lab, 3);
    // On a Mac nobody tells it that the lab has gone. It must not work where the session goes on.
    let pid = lines(lab.path().join("saw/pieces")).last().unwrap()["pid"].as_u64().unwrap();
    let orphan = cc_host::Who::now(pid.try_into().unwrap()).unwrap();
    signal(&child, "-KILL");
    child.wait().unwrap();
    let (code, said, _) = lab.bench(&again);
    assert!(!orphan.is_there());
    with_the_lab += began.elapsed();
    assert_eq!(code, Some(0), "{said}");
    let records = lab.records();
    assert_eq!(records.len(), 1);
    let one = &records[0];
    assert!(one.gone[stream] > 0 && one.files.contains_key(stream), "{:?}", one.gone);
    assert_eq!((one.outcome.clone(), one.problems.clone()), (Outcome::Accepted, Vec::new()));
    assert_eq!((number(one, "lab_stops"), number(one, "sessions_lost")), (2.0, 0.0));
    assert_eq!(number(one, "facts_right_ratio"), 1.0);
    let all = lines(lab.folder_of(one).join("pieces.jsonl"));
    let numbers: Vec<_> = all.iter().map(|piece| piece["number"].as_u64().unwrap()).collect();
    assert_eq!(numbers, (1..=all.len() as u64).collect::<Vec<_>>());
    // Whoever is told of a piece for the second time hears that it was stopped.
    let saw = lines(lab.path().join("saw/pieces"));
    let mut heard = BTreeSet::new();
    for one in &saw {
        let first = heard.insert(one["piece"].to_string());
        assert!(first || one["again"] == true, "{saw:?}");
    }
    assert!(saw.iter().any(|one| one["again"] == true), "{saw:?}");
    // Its lab is the same one every day, who gives the turns is another one each time, and nothing of them stays.
    let different = |name: &str| -> BTreeSet<&str> { saw.iter().map(|one| one[name].as_str().unwrap()).collect() };
    assert_eq!((different("lab").len(), different("turns").len()), (1, 3), "{saw:?}");
    for folder in different("lab").into_iter().chain(different("turns")) {
        let folder = Path::new(folder);
        assert!(!folder.exists() && !lab_core::lab::sockets_of(folder).exists(), "{}", folder.display());
    }
    if common::built("cc-resources") {
        // Each server counts from one, and the run has no ticket twice.
        let events = lines(lab.folder_of(one).join("events.jsonl"));
        let of = |kind: &str| -> Vec<u64> {
            let queued = events.iter().filter(|event| event["kind"] == kind);
            queued.map(|event| event["ticket"].as_u64().unwrap()).collect()
        };
        let queued = of("build_queued");
        assert_eq!(queued.iter().collect::<BTreeSet<_>>().len(), queued.len(), "{queued:?}");
        // One for each piece, but for those of the time when nobody could say goodbye.
        assert!(queued.len() >= 2 && of("build_finished").len() >= 2, "{queued:?}");
        assert!(one.metrics["queue_ms"].measured().is_some(), "{:?}", one.metrics["queue_ms"]);
    }
    // The time without the lab is not of the session.
    let (ran, most) = (number(one, "ran_ms"), with_the_lab.as_secs_f64() * 1e3);
    assert!((12_000.0..most).contains(&ran), "{ran} of {most}");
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
    // With half a dollar there were two.
    assert!(records.len() == 1 && number(&records[0], "pieces") >= 2.0);
    assert_eq!(records[0].cost_usd.measured(), Some(&(number(&records[0], "pieces") * 0.25)));
}

#[test]
fn a_session_that_is_not_there_any_more_begins_again() {
    let lab = lab("for_s = 2\ncuts_s = [0.01]\nfacts = 1", &[("one", "0.1", ""), ("two", "0.1", "")]);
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
macro_rules! moments {
    ($($name:ident: $moments:literal, $facts:literal;)*) => {
        mod a_cut_at_any_bad_moment_loses_nothing {
            $(#[test] fn $name() { super::cut($moments, $facts); })*
        }
        mod a_lab_that_is_killed_at_any_bad_moment_loses_nothing {
            $(#[test] fn $name() { super::kill($moments, $facts); })*
        }
    };
}

moments! {
    start: "start", 0;
    init: "init", 0;
    read: "read", 0;
    asking: "asking", 0;
    read_with_facts: "read", 3;
    asking_with_facts: "asking", 3;
    working: "working", 3;
    done: "done", 3;
    again: "working again", 3;
    dies: "working dies", 3;
}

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

fn cut(moments: &str, facts: u32) {
    let lab = at(moments, facts);
    let the_lab = lab_core::lab::Lab::open(lab.path()).unwrap();
    let experiment = lab.path().join("experiments/EXP-0001.toml");
    let loaded = cc_bench::experiments::Loaded::read(&the_lab, &experiment).unwrap();
    let places = cc_bench::copy::Places::new(None, the_lab.data().join("git")).unwrap();
    let options = cc_bench::run::Options {
        choice: cc_bench::plan::Choice { only: vec!["one".into()], ..Default::default() },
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
    let one = &lab.records()[0];
    assert_eq!(number(one, "cuts"), cuts as f64, "{moments}");
    // Each of them was in the middle of the first piece.
    let first = &lines(lab.folder_of(one).join("pieces.jsonl"))[0];
    assert_eq!(first["cuts"], cuts, "{first}");
}

fn kill(moments: &str, facts: u32) {
    let only = [&PAY[..], &["--only", "one"]].concat();
    let again = [&only[..], &["--resume"]].concat();
    let lab = at(moments, facts);
    let file = lab.path().join("experiments/EXP-0001.toml");
    let text = fs::read_to_string(&file).unwrap().replace("cuts_s = [0.1, 0.2, 0.3]\n", "");
    fs::write(file, text).unwrap();
    let mut words = &only;
    for moment in moments.split(' ').filter(|moment| *moment != "dies") {
        let mut child = start(&lab, words);
        let late = Instant::now() + LATE;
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
