//! Tasks that are interrupted at a line of a file, with a program in the place of Claude Code.
#![allow(missing_docs)]

mod common;

use common::Lab;
use lab_core::Observed;
use lab_core::event::{Body, Event};
use lab_core::run::{Outcome, RunRecord};
use std::fs;
use std::os::unix::fs::PermissionsExt;

/// Writes 30 lines into a ledger. With `WAITS` it stops at the 10th and the 20th until somebody kills it, so a cut always
/// comes with that line and not with another one.
const STAND_IN: &str = r#"#!/bin/bash
[ "$1" = --version ] && { echo "2.1.358 (Claude Code)"; exit 0; }
while [ $# -gt 0 ]; do
  case "$1" in
    --model) model="$2"; shift ;;
    --effort) effort="$2"; shift ;;
    --session-id|--resume) how="$1"; session="$2"; shift ;;
  esac
  shift
done
prompt="$(cat)"
echo "$how $session" >> "$SAW/$DOES.turns"
turn="$(grep -c . "$SAW/$DOES.turns")"
printf '%s' "$prompt" > "$SAW/$DOES.prompt.$turn"
ids="\"session_id\":\"$session\",\"uuid\":\"22222222-2222-4222-8222-222222222222\""
echo "{\"type\":\"system\",\"subtype\":\"init\",$ids,\"claude_code_version\":\"2.1.358\",\"model\":\"$model\",\"effort\":\"$effort\",\"permissionMode\":\"acceptEdits\",\"tools\":[\"Bash\"],\"mcp_servers\":[],\"fast_mode_state\":\"off\"}"
mkdir -p shop
count() { if [ -f shop/ledger.log ]; then grep -c . shop/ledger.log; else echo 0; fi; }
print() { while [ "$(count)" -lt "$1" ]; do echo "a line at $PRESS_PACE_MS" >> shop/ledger.log; done; }
case "$DOES$turn" in
  twice1)
    # Somebody with a group of their own, as a press that a runner has started.
    set -m; sleep 600 & echo $! > "$SAW/left"; set +m
    sleep 1; print 10; sleep 600 ;;
  twice2) kill -0 "$(cat "$SAW/left")" && echo yes > "$SAW/stayed"; print 20; sleep 600 ;;
  lost1) print 10; sleep 600 ;;
  lost2) echo "No conversation found with session ID: $session" >&2; exit 1 ;;
  shrinks1) print 10; sleep 600 ;;
  shrinks2) echo "a line at $PRESS_PACE_MS" > shop/ledger.log ;;
  few*) print 5 ;;
esac
case "$DOES" in few|shrinks) ;; *) print 30 ;; esac
echo "{\"type\":\"assistant\",$ids,\"parent_tool_use_id\":null,\"message\":{\"id\":\"msg_$turn\",\"role\":\"assistant\",\"model\":\"$model\",\"content\":[{\"type\":\"text\",\"text\":\"Done.\"}],\"stop_reason\":\"end_turn\",\"usage\":{\"input_tokens\":10,\"output_tokens\":1}}}"
echo "{\"type\":\"result\",\"subtype\":\"success\",$ids,\"is_error\":false,\"duration_ms\":5,\"duration_api_ms\":3,\"num_turns\":1,\"total_cost_usd\":0.25,\"modelUsage\":{\"$model\":{\"inputTokens\":10,\"outputTokens\":20,\"cacheReadInputTokens\":0,\"cacheCreationInputTokens\":0,\"costUSD\":0.25}},\"permission_denials\":[],\"fast_mode_state\":\"off\",\"result\":\"Done.\"}"
"#;

const TASK: &str = r#"
id = "EP-90"
title = "Print the orders"
size = "small"
split = "development"
reference = "reference.patch"
timeout_s = 120
[[start]]
from = "folder"
path = "start"
[[check]]
name = "all of them"
command = ["sh", "-c", "test $(grep -c 'a line at 7' shop/ledger.log) = 30"]
"#;

/// A lab with an experiment where nobody touches the first arm, and the other one is cut at these lines.
fn lab(does: &str, lines: &[u64], claude: &str) -> Lab {
    let lab = Lab::new();
    lab.write("fixtures/ep-90/task.toml", TASK);
    lab.write("fixtures/ep-90/prompt.md", "Print the orders of the shop.");
    lab.write("fixtures/ep-90/reference.patch", "--- a/a.txt\n+++ b/a.txt\n@@ -1 +1 @@\n-a\n+b\n");
    lab.write("fixtures/ep-90/start/a.txt", "a\n");
    let program = lab.write("claude", STAND_IN);
    fs::set_permissions(program, fs::Permissions::from_mode(0o755)).unwrap();
    lab.write("experiments/scenario.toml", "[[rule]]\nname = \"hello\"\nanswer = [{ text = \"Hello.\" }]\n");
    fs::create_dir(lab.path().join("saw")).unwrap();
    let saw = lab.path().join("saw").canonicalize().unwrap();
    let env = |does: &str| format!("{{ DOES = \"{does}\", SAW = \"{}\", PRESS_PACE_MS = \"7\" }}", saw.display());
    let cuts: Vec<String> =
        lines.iter().map(|lines| format!("{{ file = \"shop/ledger.log\", lines = {lines} }}")).collect();
    let text = format!(
        r#"
        id = "EXP-0001"
        title = "t"
        line = "runtime"
        hypothesis = "h"
        impact = "low"
        owner = "ada"
        rollback = "r"
        metrics = {{ primary = "tvc_ms" }}
        schedule = {{ blocks = 1 }}
        [workload]
        kind = "claude"
        tasks = ["EP-90"]
        claude = {{ program = "../claude", model = "claude-opus-5-6", effort = "high", permission_mode = "acceptEdits"{claude} }}
        [[arm]]
        name = "never"
        role = "baseline"
        env = {never}
        [[arm]]
        name = "cut"
        env = {cut}
        cuts = [{cuts}]
        "#,
        never = env("never"),
        cut = env(does),
        cuts = cuts.join(", "),
    );
    lab.write("experiments/EXP-0001.toml", &text);
    lab
}

const SIMULATED: &str = ", simulate = \"scenario.toml\"";

fn arm(lab: &Lab, arm: &str) -> RunRecord {
    lab.records().into_iter().find(|record| record.arm == arm).unwrap()
}

fn saw(lab: &Lab, name: &str) -> String {
    fs::read_to_string(lab.path().join("saw").join(name)).unwrap_or_default()
}

fn events(lab: &Lab, record: &RunRecord) -> Vec<Body> {
    let (all, _) = lab_core::jsonl::read_all::<Event>(&lab.folder_of(record).join("events.jsonl")).unwrap();
    all.into_iter().map(|event| event.body).collect()
}

fn cuts(events: &[Body]) -> usize {
    events.iter().filter(|body| matches!(body, Body::Cut { planned: true })).count()
}

fn has_note(events: &[Body], what: &str) -> bool {
    events.iter().any(|body| matches!(body, Body::Note { text } if text.contains(what)))
}

#[test]
fn a_task_is_cut_twice_and_goes_on_until_it_is_done() {
    let lab = lab("twice", &[10, 20], SIMULATED);
    assert_eq!(lab.bench(&["run", "EXP-0001"]).0, Some(0));
    let cut = arm(&lab, "cut");
    assert_eq!((&cut.outcome, &cut.problems), (&Outcome::Accepted, &Vec::new()));
    assert_eq!(cut.metrics["cuts"], Observed::Known(2.0));
    assert_eq!(cut.metrics["cuts_missed"], Observed::Known(0.0));
    let recovery = *cut.metrics["recovery_ms_p50"].measured().unwrap();
    assert!(recovery > 0.0 && recovery < cut.tvc_ms.unwrap(), "{recovery}");
    // The time goes on through the cuts, and there was a second before the first one.
    assert!(cut.tvc_ms.unwrap() > 1000.0);

    // The same session, and all of the task again.
    let turns = saw(&lab, "twice.turns");
    let turns: Vec<(&str, &str)> = turns.lines().filter_map(|line| line.split_once(' ')).collect();
    assert_eq!(turns.iter().map(|turn| turn.0).collect::<Vec<_>>(), ["--session-id", "--resume", "--resume"]);
    assert!(turns.iter().all(|turn| turn.1 == turns[0].1), "{turns:?}");
    assert_eq!(saw(&lab, "twice.prompt.1"), "Print the orders of the shop.");
    let again = saw(&lab, "twice.prompt.3");
    assert!(again.contains("stopped and started again") && again.contains("Print the orders of the shop."), "{again}");

    let said = lab.file_of(&cut, "cuts.jsonl");
    let said: Vec<serde_json::Value> = said.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    assert_eq!(said.iter().map(|one| one["had"].as_u64()).collect::<Vec<_>>(), [Some(10), Some(20)]);
    assert!(said.iter().all(|one| one["recovery_ms"].as_f64().unwrap() > 0.0));
    let seen = events(&lab, &cut);
    assert_eq!(cuts(&seen), 2);
    // Whoever had a group of their own went on, and nobody is there when the work is checked.
    assert_eq!(saw(&lab, "stayed"), "yes\n");
    assert!(has_note(&seen, "programs of before a cut were still there"));
    let left = saw(&lab, "left").trim().parse().ok().and_then(rustix::process::Pid::from_raw).unwrap();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while rustix::process::test_kill_process(left).is_ok() {
        assert!(std::time::Instant::now() < until, "it is still there");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }

    let never = arm(&lab, "never");
    assert_eq!((&never.outcome, &never.problems), (&Outcome::Accepted, &Vec::new()));
    assert_eq!(never.metrics["cuts"], Observed::Known(0.0));
    assert!(!never.metrics.contains_key("cuts_missed") && !lab.folder_of(&never).join("cuts.jsonl").exists());
    assert_eq!(cuts(&events(&lab, &never)), 0);
    // Our own provider is on this computer.
    assert!(matches!(&never.metrics["rtt_ms"], Observed::Unknown(why) if why.contains("our own provider")));
}

#[test]
fn a_session_that_was_not_kept_begins_again() {
    let lab = lab("lost", &[10], SIMULATED);
    assert_eq!(lab.bench(&["run", "EXP-0001"]).0, Some(0));
    let cut = arm(&lab, "cut");
    assert_eq!((&cut.outcome, &cut.metrics["cuts"]), (&Outcome::Accepted, &Observed::Known(1.0)));
    let turns = saw(&lab, "lost.turns");
    let turns: Vec<&str> = turns.split_whitespace().collect();
    assert_eq!([turns[0], turns[2], turns[4]], ["--session-id", "--resume", "--session-id"]);
    assert!(turns[1] == turns[3] && turns[3] != turns[5], "{turns:?}");
    assert!(has_note(&events(&lab, &cut), "did not find its session"));
    assert!(cut.metrics["recovery_ms_p50"].value().is_some());
}

#[test]
fn a_file_that_gets_shorter_is_a_run_that_does_not_count() {
    let lab = lab("shrinks", &[10], SIMULATED);
    assert_eq!(lab.bench(&["run", "EXP-0001"]).0, Some(0));
    let cut = arm(&lab, "cut");
    assert!(!cut.valid() && cut.problems.iter().any(|one| one.contains("got shorter")), "{:?}", cut.problems);
    assert!(arm(&lab, "never").valid());
}

#[test]
fn a_cut_that_never_comes_is_said_and_is_no_interruption() {
    let lab = lab("few", &[4, 100], SIMULATED);
    // It has five lines at once, and then it is over: the first cut may come too late as well.
    assert_eq!(lab.bench(&["run", "EXP-0001"]).0, Some(0));
    let cut = arm(&lab, "cut");
    assert_eq!(cut.problems, Vec::<String>::new());
    let number = |name: &str| *cut.metrics[name].value().unwrap();
    assert_eq!(number("cuts") + number("cuts_missed"), 2.0);
    assert!(number("cuts_missed") >= 1.0);
    let seen = events(&lab, &cut);
    assert_eq!(cuts(&seen) as f64, number("cuts"));
    assert!(has_note(&seen, "the cut at 100 lines of shop/ledger.log never came: there were 5"));
    let said = lab.file_of(&cut, "cuts.jsonl");
    assert!(said.lines().last().unwrap().contains("\"had\":null"), "{said}");
}

#[test]
fn nobody_goes_on_without_knowing_what_was_spent() {
    // This one says what it cost only at its end, and there it was killed before.
    let lab = lab("twice", &[10, 20], "");
    lab.bench(&["run", "EXP-0001", "--spend", "--limit-usd", "100"]);
    let cut = arm(&lab, "cut");
    let Outcome::Stopped { why } = &cut.outcome else { panic!("{:?}", cut.outcome) };
    assert!(why.contains("nobody knows what it had spent before the cut"), "{why}");
    assert_eq!(saw(&lab, "twice.turns").lines().count(), 1);
}
