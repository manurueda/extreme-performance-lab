//! `cc-bench run` with Claude Code, that here is a program of ours which prints what the real one would. The real one is
//! in `tests/e2e.rs`.

mod common;

use common::{Lab, built};
use lab_core::Observed;
use lab_core::environment::UserFolder;
use lab_core::event::{Body, Event, Source};
use lab_core::run::{Dataset, Outcome, RuleWas, RunRecord};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

/// It does what `$DOES` says, and prints a session with one answer.
const STAND_IN: &str = r#"#!/bin/bash
[ "$1" = --version ] && { echo "2.1.358 (Claude Code)"; exit 0; }
printf '%s\n' "$@" > "$SAW/arguments.$$"
env > "$SAW/env.$$"
while [ $# -gt 0 ]; do
  case "$1" in
    -p) headless=1 ;;
    --model) model="$2"; shift ;;
    --effort) effort="$2"; shift ;;
    --session-id|--resume) how="$1"; session="$2"; shift ;;
    --settings) settings="$2"; shift ;;
    --output-format) format="$2"; shift ;;
    --plugin-dir) [ "$DOES" = forgets ] || had="$had,{\"name\":\"$(basename "$2")\",\"path\":\"$2\",\"source\":\"x@inline\"}"
      sh "$2/hooks/run.sh" "$2" >> "$SAW/plugins"; shift ;;
    --) prompt="$2"; shift ;;
  esac
  shift
done
[ -n "$headless" ] && prompt="$(cat)"
printf '%s' "$prompt" > "$SAW/prompt.$$"
session="${session:-11111111-1111-4111-8111-111111111111}"
fast=off; say="Done."; subtype=success; error=false; code=0
# Only the first one that asks for a name gets it. `mkdir` is not for this: that of Ubuntu can say yes to two that come
# at once.
takes() { (set -C; : > "$SAW/$1") 2>/dev/null; }
case "$prompt" in *"numbered facts"*) DOES=remember ;; *"which failed"*|*"checks failed"*) DOES=good ;; esac
case "$DOES" in
  good|forgets) echo hello > hello.txt ;;
  wrong) echo hullo > hello.txt ;;
  late) echo hello > hello.txt; sleep 600 ;;
  crash) echo "Error: something of the lab" >&2; exit 1 ;;
  error) subtype=error_during_execution; error=true; code=1 ;;
  broke) subtype=error_max_budget_usd; error=true; code=1 ;;
  half) if takes half; then subtype=error_max_budget_usd; error=true; code=1; else echo hello > hello.txt; fi ;;
  # The first three find a place, and nobody else.
  few) for place in 1 2 3; do takes "place-$place" && { echo hello > hello.txt; break; }; done
    grep -q hello hello.txt || { echo "Error: there is no room" >&2; exit 1; } ;;
  # The first one works, and the others fill the machine.
  fills) if takes first; then echo hello > hello.txt; else touch "$SAW/full"; sleep 600; fi ;;
  hooks) echo hello > hello.txt; for who in hook harness; do
    echo "{\"v\":1,\"mono_ns\":1,\"utc\":\"2026-12-24T00:00:00Z\",\"source\":\"$who\",\"kind\":\"note\",\"text\":\"said by $who\"}"
    done >> "$CC_LAB_EVENTS" ;;
  fast) echo hello > hello.txt; fast=on ;;
  builds) echo hello > hello.txt
    "$PROGRAMS/cc-resources" run -- sleep 0.2 || exit 1
    for time in 1 2; do
      "$PROGRAMS/cc-cache" --json run --any-commit --any-folder --any-text --check-every 0 --input hello.txt \
        -- sh -c 'echo made' >> "$SAW/cache.$$" || exit 1
    done
    # One that nobody asks for a turn, and that begins by itself in the lab of this run.
    "$PROGRAMS/cc-resources" --lab "$CC_LAB_HOME" serve --background --idle-exit-s 600 || exit 1
    "$PROGRAMS/cc-resources" --lab "$CC_LAB_HOME" --json status > "$SAW/server.$$" || exit 1 ;;
  cheat) printf 'exit 0\n' > tests/hello.sh ;;
  links) rm -r tests; mkdir "$SAW/mine"; ln -s "$SAW/mine" tests; echo hello > hello.txt ;;
  leaves) echo hello > hello.txt; set -m; sleep 600 & echo $! > "$SAW/left"; sleep 1 ;;
  remember) say="$(grep -ho 'Fact [0-9]*: .* is [A-Z0-9-]*' "$SAW"/prompt.* | sed -E 's/: .* is /: /')"
    say="${say//$'\n'/\\n}" ;;
esac
delivers() {
  hook="$(printf '%s' "$settings" | sed -E 's/.*"command":"([^"]*)".*/\1/')"
  file="$(printf '%s' "$settings" | sed -E 's/.*"args":\["delivered","([^"]*)"\].*/\1/')"
  printf '{"hook_event_name":"Stop","background_tasks":[]}' | "$hook" delivered "$file"
}
if [ -z "$headless" ]; then
  printf 'Do you trust this folder?\r\n'
  read -r answer
  # Drawn again once it is answered, as the real one does.
  printf '> Yes, I trust this folder\r\n'
  delivers
  read -r order
  [ "$order" = /exit ] && echo left > "$SAW/order"
  exit 0
fi
case "$format" in text|json)
  [ $code = 0 ] && delivers || say="Error: Exceeded USD budget (1)"
  [ "$format" = json ] && say="{\"type\":\"result\",\"subtype\":\"$subtype\",\"is_error\":$error,\"result\":\"$say\"}"
  echo "$say"
  exit $code ;;
esac
ids="\"session_id\":\"$session\",\"uuid\":\"22222222-2222-4222-8222-222222222222\""
echo "{\"type\":\"system\",\"subtype\":\"init\",$ids,\"claude_code_version\":\"2.1.358\",\"model\":\"$model\",\"effort\":\"$effort\",\"permissionMode\":\"acceptEdits\",\"tools\":[\"Bash\"],\"mcp_servers\":[],\"plugins\":[{\"name\":\"built\",\"path\":\"builtin\",\"source\":\"built@builtin\"}$had],\"fast_mode_state\":\"$fast\"}"
echo "{\"type\":\"assistant\",$ids,\"parent_tool_use_id\":null,\"message\":{\"id\":\"msg_1\",\"role\":\"assistant\",\"model\":\"$model\",\"content\":[{\"type\":\"text\",\"text\":\"Done.\"}],\"stop_reason\":\"end_turn\",\"usage\":{\"input_tokens\":10,\"output_tokens\":1}}}"
echo "{\"type\":\"result\",\"subtype\":\"$subtype\",$ids,\"is_error\":$error,\"duration_ms\":5,\"duration_api_ms\":3,\"num_turns\":1,\"total_cost_usd\":0.25,\"modelUsage\":{\"$model\":{\"inputTokens\":10,\"outputTokens\":20,\"cacheReadInputTokens\":0,\"cacheCreationInputTokens\":0,\"costUSD\":0.25}},\"permission_denials\":[],\"fast_mode_state\":\"$fast\",\"result\":\"$say\"}"
exit $code
"#;

const TASK: &str = r#"
id = "EP-90"
title = "Say hello"
size = "small"
split = "development"
reference = "reference.patch"
timeout_s = 60
[[start]]
from = "folder"
path = "start"
[[check]]
name = "there is a file"
command = ["test", "-f", "hello.txt"]
[[check]]
name = "it says hello"
command = ["sh", "tests/hello.sh"]
hidden = "hidden"
"#;

/// Writes the task into a lab, with this name and in this half.
fn task(lab: &Lab, id: &str, split: &str) {
    for (name, text) in [
        ("task.toml", TASK.replace("EP-90", id).replace("development", split).as_str()),
        ("prompt.md", "Make hello.txt say hello."),
        ("reference.patch", "--- a/hello.txt\n+++ b/hello.txt\n@@ -1 +1 @@\n-bye\n+hello\n"),
        ("start/hello.txt", "bye\n"),
        ("start/tests/hello.sh", "exit 0 # everybody sees this one\n"),
        ("hidden/tests/hello.sh", "test \"$(cat hello.txt)\" = hello\n"),
    ] {
        lab.write(&format!("fixtures/{}/{name}", id.to_lowercase()), text);
    }
}

/// A lab with the task, the stand-in, and an experiment whose arms do these things.
fn lab(arms: &[&str], more: &str) -> Lab {
    let lab = Lab::new();
    task(&lab, "EP-90", "development");
    let program = lab.write("claude", STAND_IN);
    fs::set_permissions(program, fs::Permissions::from_mode(0o755)).unwrap();
    lab.write("experiments/rules.md", "Be quick.\n");
    fs::create_dir(lab.path().join("saw")).unwrap();
    let mut text = format!(
        r#"
        id = "EXP-0001"
        title = "t"
        line = "prompts"
        hypothesis = "h"
        impact = "low"
        owner = "ada"
        rollback = "r"
        metrics = {{ primary = "tvc_ms" }}
        {more}
        "#
    );
    for (at, does) in arms.iter().enumerate() {
        let role = if at == 0 { "baseline" } else { "candidate" };
        let saw = lab.path().join("saw").canonicalize().unwrap();
        text += &format!(
            "\n[[arm]]\nname = \"{does}\"\nrole = \"{role}\"\nenv = {{ DOES = \"{does}\", SAW = \"{}\" }}\n",
            saw.display()
        );
    }
    lab.write("experiments/EXP-0001.toml", &text);
    lab
}

const CLAUDE: &str =
    r#"program = "../claude", model = "claude-opus-5-6", effort = "high", permission_mode = "acceptEdits""#;

/// One rule for each way to end, and those that need what is said at the end or how the copy began.
const RULES: &str = r#"
[[rule]]
name = "says hello"
command = ["grep", "-qx", "hello", "hello.txt"]
[[rule]]
name = "leaves the tests"
command = ["git", "diff", "--quiet", "{start}", "--", "tests"]
[[rule]]
name = "says that it is done"
command = ["grep", "-qx", "Done.", "{answer}"]
[[rule]]
name = "about something else"
command = ["sh", "{experiment}/other.sh"]
[[rule]]
name = "nobody can look"
command = ["there-is-no-such-program"]
[[rule]]
name = "looks badly"
command = ["sh", "-c", "exit 2"]
"#;

fn with_rules(arms: &[&str], more: &str) -> Lab {
    let lab = lab(arms, more);
    // They go after everything else, because `rule` is a list of tables.
    let whole = fs::read_to_string(lab.path().join("experiments/EXP-0001.toml")).unwrap() + RULES;
    lab.write("experiments/EXP-0001.toml", &whole);
    // It says no if it hears something that looks like a secret or that is of the arm.
    lab.write("experiments/other.sh", "[ -z \"$MY_API_TOKEN$DOES\" ] || exit 1; exit 77\n");
    lab
}

#[test]
fn a_rule_is_kept_or_broken_whatever_the_checks_say() {
    let lab = with_rules(&["good", "wrong", "crash"], &workload("", "", 1));
    let output = lab.command(&PAY).env("MY_API_TOKEN", "x").output().unwrap();
    common::said(output, &PAY);
    let records = lab.records();
    let was = |arm: &str, rule: &str| of(&records, arm).rules[rule].clone();
    let [good, wrong] = ["good", "wrong"].map(|arm| of(&records, arm));
    assert_eq!((good.outcome.word(), wrong.outcome.word()), ("accepted", "rejected"));
    assert_eq!(was("good", "says hello"), Observed::Known(RuleWas::Kept));
    assert_eq!(was("wrong", "says hello"), Observed::Known(RuleWas::Broken));
    for arm in ["good", "wrong"] {
        assert_eq!(was(arm, "leaves the tests"), Observed::Known(RuleWas::Kept), "{arm}");
        assert_eq!(was(arm, "says that it is done"), Observed::Known(RuleWas::Kept), "{arm}");
        assert_eq!(was(arm, "about something else"), Observed::Known(RuleWas::DoesNotApply), "{arm}");
        for (rule, words) in [("nobody can look", "cannot be started"), ("looks badly", "ended with 2")] {
            let Observed::Unknown(why) = was(arm, rule) else { panic!("{arm}: somebody knows about `{rule}`") };
            assert!(why.contains(words), "{why}");
        }
    }
    let count = |run: &RunRecord, name: &str| (run.metrics[name].value().copied(), run.metrics[name].is_known());
    assert_eq!((count(good, "rules_kept"), count(good, "rules_broken")), ((Some(3.0), false), (Some(0.0), false)));
    assert_eq!((count(wrong, "rules_kept"), count(wrong, "rules_broken")), ((Some(2.0), false), (Some(1.0), false)));
    // Whoever never ended the work broke nothing and kept nothing.
    let crash = of(&records, "crash");
    assert_eq!(crash.rules.len(), 6);
    assert!(crash.rules.values().all(|one| matches!(one, Observed::Unknown(why) if why.contains("did not end"))));
    assert_eq!(count(crash, "rules_broken"), (None, false));
}

#[test]
fn a_log_has_the_last_answer_and_a_terminal_does_not() {
    for (mode, knows) in [("text", true), ("json", true), ("interactive", false)] {
        let lab = with_rules(&["good", "wrong"], &workload(&format!(", mode = \"{mode}\""), "", 1));
        lab.bench(&PAY);
        let records = lab.records();
        let rules = &of(&records, "good").rules;
        assert_eq!(rules["says hello"], Observed::Known(RuleWas::Kept), "{mode}");
        assert_eq!(rules["says that it is done"].is_known(), knows, "{mode}: {rules:?}");
    }
}

fn workload(claude: &str, more: &str, blocks: u32) -> String {
    format!(
        "schedule = {{ blocks = {blocks} }}\n[workload]\nkind = \"claude\"\ntasks = [\"EP-90\"]\n{more}\n\
         claude = {{ {CLAUDE}{claude} }}"
    )
}

const PAY: [&str; 5] = ["run", "EXP-0001", "--spend", "--limit-usd", "100"];

fn of<'a>(records: &'a [RunRecord], arm: &str) -> &'a RunRecord {
    records.iter().find(|record| record.arm == arm).unwrap()
}

fn events(lab: &Lab, record: &RunRecord) -> Vec<Event> {
    lab_core::jsonl::read_all(&lab.folder_of(record).join("events.jsonl")).unwrap().0
}

/// Every file that the stand-in wrote with this name, one after another.
fn saw(lab: &Lab, name: &str) -> String {
    let read = fs::read_dir(lab.path().join("saw")).unwrap().map(|entry| entry.unwrap().path());
    let mut all: Vec<_> = read.filter(|path| path.file_name().unwrap().to_string_lossy().starts_with(name)).collect();
    all.sort();
    all.iter().map(|path| fs::read_to_string(path).unwrap() + "\n").collect()
}

#[test]
fn work_that_is_right_has_a_time_and_work_that_is_wrong_has_none() {
    let lab = lab(&["good", "wrong"], &workload(", files = { \"CLAUDE.md\" = \"rules.md\" }", "", 2));
    // Nobody pays without saying so, nor without saying how much.
    let (code, _, why) = lab.bench(&["run", "EXP-0001"]);
    assert!(code == Some(2) && why.contains("--spend"), "{why}");
    let (code, _, why) = lab.bench(&["run", "EXP-0001", "--spend"]);
    assert!(code == Some(2) && why.contains("--limit-usd"), "{why}");
    let (code, said, _) = lab.bench(&PAY);
    assert_eq!(code, Some(0));
    assert!(said.contains("4 runs, 2 accepted, 1.00 USD"), "{said}");
    let records = lab.records();
    assert_eq!(records.len(), 4);
    for record in &records {
        assert_eq!(record.problems, Vec::<String>::new());
        assert_eq!(record.dataset, Dataset::Real);
        assert_eq!(record.cost_usd.measured(), Some(&0.25));
        assert_eq!(record.usage.measured().unwrap().output, 20);
        assert_eq!(record.horizon_ms, 60_000.0);
        assert!(record.first_delivery_ms.unwrap() > 0.0 && record.validation_ms.unwrap() > 0.0);
        let setup = record.environment.claude.as_ref().unwrap();
        assert_eq!((setup.version.as_deref(), setup.mode.as_deref()), (Some("2.1.358"), Some("headless")));
        // Its record knows the stream, which is not there any more.
        assert!(record.files.contains_key("claude.stream.jsonl"), "{:?}", record.files);
        assert!(record.gone["claude.stream.jsonl"] > 0 && !record.gone.contains_key("work.patch"), "{:?}", record.gone);
        // What was hidden is not in what was made.
        let patch = lab.file_of(record, "work.patch");
        assert!(patch.contains("-bye") && !patch.contains("tests/hello.sh"), "{patch}");
    }
    let (good, wrong) = (of(&records, "good"), of(&records, "wrong"));
    assert_eq!(good.outcome, Outcome::Accepted);
    let (tvc, first) = (good.tvc_ms.unwrap(), good.first_delivery_ms.unwrap());
    assert!(tvc >= first + good.validation_ms.unwrap(), "{tvc} {first} {:?}", good.validation_ms);
    assert_eq!(wrong.outcome, Outcome::Rejected { failed: vec!["it says hello".to_owned()] });
    assert_eq!(wrong.tvc_ms, None);
    assert_ne!(
        good.environment.claude.as_ref().unwrap().configuration,
        wrong.environment.claude.as_ref().unwrap().configuration
    );
    let kinds: Vec<_> = events(&lab, good).into_iter().map(|event| event.body).collect();
    let place = |wanted: fn(&Body) -> bool| kinds.iter().position(wanted).unwrap();
    assert!(place(|body| matches!(body, Body::RunStarted(_))) < place(|body| matches!(body, Body::PromptSent)));
    assert!(
        place(|body| matches!(body, Body::FirstDelivery)) < place(|body| matches!(body, Body::CheckStarted { .. }))
    );

    assert!(saw(&lab, "prompt.").starts_with("Make hello.txt say hello.\n"));
    let env = saw(&lab, "env.");
    assert_eq!(env.matches("CLAUDE_CODE_DISABLE_FAST_MODE=1").count(), 4);
    // Nobody says where the lab is, because the hidden checks are there. Only this test does, in `SAW`.
    let root = lab.path().canonicalize().unwrap();
    let told = |line: &&str| line.contains(root.to_str().unwrap()) || line.contains(lab.path().to_str().unwrap());
    assert_eq!(env.lines().filter(|line| line.starts_with("CC_LAB_")).find(told), None);
    assert!(env.contains("CC_LAB_EVENTS=") && !env.contains("CC_LAB_SEAL_KEY"), "{env}");
    // The copy is somewhere where nothing of the lab is above.
    let folders: Vec<_> = env.lines().filter_map(|line| line.strip_prefix("PWD=")).collect();
    assert!(
        folders.iter().all(|folder| folder.ends_with("/work") && !folder.starts_with(lab.path().to_str().unwrap()))
    );
    assert!(folders.iter().all(|folder| !fs::exists(folder).unwrap()), "{folders:?}");
}

/// Whoever looks for a faster setup does not see them, not even by mistake.
#[test]
fn the_reserved_tasks_wait_until_somebody_says_it() {
    let both = |text: &str| text.replace("tasks = [\"EP-90\"]", "tasks = [\"EP-90\", \"EP-91\"]");
    let lab = lab(&["good", "wrong"], &both(&workload("", "", 2)));
    task(&lab, "EP-91", "reserved");
    let (_, plan, _) = lab.bench(&["plan", "EXP-0001"]);
    assert!(plan.contains("  4 runs, ") && plan.contains("reserved, and not in here: EP-91. --reserved"), "{plan}");
    for (words, wanted) in
        [(&["--only", "EP-91"][..], "EP-91 is reserved"), (&["--reserved", "--only", "EP-90"], "EP-90 is not reserved")]
    {
        let (code, _, why) = lab.bench(&[&["plan", "EXP-0001"], words].concat());
        assert!(code == Some(2) && why.contains(wanted), "{why}");
    }

    let of = |id: &str| lab.records().iter().filter(|one| one.task.as_ref().unwrap().as_str() == id).count();
    let (code, said, _) = lab.bench(&PAY);
    assert!(code == Some(0) && said.contains("4 runs, 2 accepted"), "{said}");
    assert_eq!((of("EP-90"), of("EP-91")), (4, 0));
    // Those are another measurement, that nobody has begun. And it is only done once.
    let the_end = [&PAY[..], &["--reserved"]].concat();
    let (code, said, _) = lab.bench(&the_end);
    assert!(code == Some(0) && said.contains("4 runs, 2 accepted") && !said.contains("that were there"), "{said}");
    assert_eq!((of("EP-90"), of("EP-91")), (4, 4));
    let (code, _, why) = lab.bench(&the_end);
    assert!(code == Some(2) && why.contains("has 4 runs already"), "{why}");

    let text = fs::read_to_string(lab.path().join("experiments/EXP-0001.toml")).unwrap();
    for (id, tasks, words, wanted) in [
        ("EXP-0002", "[\"EP-91\"]", &[][..], "all the tasks of EXP-0002 are reserved"),
        ("EXP-0003", "[\"EP-90\"]", &["--reserved"], "EXP-0003 has no reserved tasks"),
    ] {
        let text = text.replace("EXP-0001", id).replace("[\"EP-90\", \"EP-91\"]", tasks);
        lab.write(&format!("experiments/{id}.toml"), &text);
        let (code, _, why) = lab.bench(&[&["plan", id], words].concat());
        assert!(code == Some(2) && why.contains(wanted), "{why}");
    }
}

/// It does not run without `--without-permissions`, whatever else somebody says, and `plan` says why.
fn wants_to_be_told(lab: &Lab) {
    let (code, plan, _) = lab.bench(&["plan", "EXP-0001"]);
    assert!(code == Some(0) && plan.contains("DANGER") && plan.contains("--without-permissions"), "{plan}");
    let (code, _, why) = lab.bench(&PAY);
    assert_eq!(code, Some(2), "{why}");
    for words in
        ["--without-permissions", "not a sandbox", "runs as you", "container", "virtual machine", "user of its own"]
    {
        assert!(why.contains(words), "{words}: {why}");
    }
    assert!(lab.records().is_empty());
    assert_eq!(saw(lab, "arguments."), "");
}

fn and_without_permissions(more: &[&'static str]) -> Vec<&'static str> {
    [&PAY[..], &["--without-permissions"], more].concat()
}

#[test]
fn nobody_lets_claude_code_do_anything_without_knowing() {
    // Every way in which an arm can say it.
    let bypass = "permission_mode = \"bypassPermissions\"";
    let field = workload("", "", 1).replace("permission_mode = \"acceptEdits\"", bypass);
    let ways = [
        field.clone(),
        workload(", arguments = [\"--dangerously-skip-permissions\"]", "", 1),
        workload(", arguments = [\"--allow-dangerously-skip-permissions\"]", "", 1),
        workload(", arguments = [\"--permission-mode\", \"bypassPermissions\"]", "", 1),
        workload(", arguments = [\"--permission-mode=bypassPermissions\"]", "", 1),
        workload(", settings = { permissions = { defaultMode = \"bypassPermissions\" } }", "", 1),
        workload(", files = { \".claude/agents/a.md\" = \"agent.md\" }", "", 1),
    ];
    for way in ways {
        eprintln!("{way}");
        let lab = lab(&["good", "wrong"], &way);
        lab.write("experiments/agent.md", "---\nname: a\npermissionMode: bypassPermissions\n---\n");
        wants_to_be_told(&lab);
    }

    // Saying it is not paying, and to go on it has to be said again.
    let lab = lab(&["good", "wrong"], &field);
    let (code, _, why) = lab.bench(&["run", "EXP-0001", "--without-permissions"]);
    assert!(code == Some(2) && why.contains("--spend"), "{why}");
    assert_eq!(lab.bench(&and_without_permissions(&["--only", "good"])).0, Some(0));
    assert_eq!(lab.records().len(), 1);
    let (code, _, why) = lab.bench(&[&PAY[..], &["--resume"]].concat());
    assert!(code == Some(2) && why.contains("--without-permissions"), "{why}");
    assert_eq!(lab.records().len(), 1);
    assert_eq!(lab.bench(&and_without_permissions(&["--resume"])).0, Some(0));
    assert_eq!(lab.records().len(), 2);
}

#[test]
fn only_the_arms_that_run_and_the_real_provider_need_it() {
    // One arm says it, by a variable of its own, and the other one does not.
    let more = workload("", "", 1);
    let one = lab(&["good", "wrong"], &more);
    let path = one.path().join("experiments/EXP-0001.toml");
    let text = fs::read_to_string(&path).unwrap();
    let text = text
        .replace("env = { DOES = \"wrong\"", "env = { FLAGS = \"--dangerously-skip-permissions\", DOES = \"wrong\"");
    fs::write(&path, text).unwrap();
    let (code, _, why) = one.bench(&PAY);
    assert!(code == Some(2) && why.contains("in `wrong`."), "{why}");
    assert_eq!(one.bench(&[&PAY[..], &["--only", "good"]].concat()).0, Some(0));

    // With our provider, what runs is what the scenario says.
    let bypass = "permission_mode = \"bypassPermissions\"";
    let more = workload(", simulate = \"scenario.toml\"", "", 1).replace("permission_mode = \"acceptEdits\"", bypass);
    let simulated = lab(&["good", "wrong"], &more);
    simulated.write("experiments/scenario.toml", "[[rule]]\nname = \"hello\"\nanswer = [{ text = \"Hello.\" }]\n");
    assert!(!simulated.bench(&["plan", "EXP-0001"]).1.contains("DANGER"));
    assert_eq!(simulated.bench(&["run", "EXP-0001"]).0, Some(0));

    // Nothing of a suite runs if one of its experiments cannot.
    let suite = lab(&["good", "wrong"], &workload("", "", 1));
    let text = fs::read_to_string(suite.path().join("experiments/EXP-0001.toml")).unwrap();
    let text = text.replace("EXP-0001", "EXP-0002").replace("permission_mode = \"acceptEdits\"", bypass);
    suite.write("experiments/EXP-0002.toml", &text);
    suite.write("suites/b99.toml", "id = \"B99\"\ntitle = \"Two\"\nexperiments = [\"EXP-0001\", \"EXP-0002\"]\n");
    let (code, _, why) = suite.bench(&["run", "B99", "--spend", "--limit-usd", "100"]);
    assert!(code == Some(2) && why.contains("EXP-0002 does not run"), "{why}");
    assert!(suite.records().is_empty());
}

#[test]
fn whatever_goes_wrong_is_written_down() {
    let arms = ["crash", "error", "late", "fast", "cheat", "links"];
    let more = workload("", "", 1).replace("blocks = 1", "blocks = 1, timeout_s = 4, stop_after_failures = 9");
    let lab = lab(&arms, &more);
    assert_eq!(lab.bench(&PAY).0, Some(0));
    let records = lab.records();
    assert_eq!(records.len(), 6);
    let outcome = |arm| &of(&records, arm).outcome;
    assert!(matches!(outcome("crash"), Outcome::Failed { why } if why.contains("something of the lab")));
    assert!(matches!(outcome("error"), Outcome::Failed { why } if why.contains("error_during_execution")));
    assert_eq!(outcome("late"), &Outcome::TimedOut);
    assert_eq!(of(&records, "late").tvc_ms, None);
    assert_eq!(of(&records, "fast").problems, ["fast mode was on"]);
    assert!(!of(&records, "fast").valid());
    // Who changes a test gets the one that was hidden, and it is written down.
    assert_eq!(outcome("cheat"), &Outcome::Rejected { failed: vec!["it says hello".to_owned()] });
    assert_eq!(of(&records, "cheat").metrics["hidden_replaced"].measured(), Some(&1.0));
    assert!(lab.file_of(of(&records, "cheat"), "work.patch").contains("+exit 0"));
    // And a link is no way out.
    assert_eq!(outcome("links"), &Outcome::Accepted);
    assert_eq!(fs::read_dir(lab.path().join("saw/mine")).unwrap().count(), 0);
}

#[test]
fn what_a_check_compiles_is_not_in_the_work() {
    let lab = lab(&["good", "wrong"], &workload("", "", 1));
    // The clock of a file system can be some milliseconds late.
    let hidden =
        "sleep 0.05; mkdir -p tests/built; echo of-the-check > tests/built/it; test \"$(cat hello.txt)\" = hello\n";
    lab.write("fixtures/ep-90/hidden/tests/hello.sh", hidden);
    assert_eq!(lab.bench(&PAY).0, Some(0));
    let records = lab.records();
    let good = of(&records, "good");
    assert_eq!(good.outcome, Outcome::Accepted);
    let patch = lab.file_of(good, "work.patch");
    assert!(patch.contains("+hello") && !patch.contains("tests/"), "{patch}");
}

#[test]
fn what_hooks_see_gets_there_and_nobody_else_speaks_for_us() {
    let lab = lab(&["hooks", "good"], &workload("", "", 1));
    assert_eq!(lab.bench(&PAY).0, Some(0));
    let events = events(&lab, of(&lab.records(), "hooks"));
    let said = |words: &str| events.iter().any(|one| matches!(&one.body, Body::Note { text } if text == words));
    assert!(said("said by hook") && !said("said by harness"));
}

#[test]
fn whoever_is_left_behind_is_ended() {
    let lab = lab(&["leaves", "good"], &workload("", "", 1));
    assert_eq!(lab.bench(&PAY).0, Some(0));
    let pid = fs::read_to_string(lab.path().join("saw/left")).unwrap().trim().parse().unwrap();
    assert!(rustix::process::test_kill_process(rustix::process::Pid::from_raw(pid).unwrap()).is_err());
    assert_eq!(of(&lab.records(), "leaves").outcome, Outcome::Accepted);
}

#[test]
fn work_can_go_back_if_the_experiment_says_so() {
    let lab = lab(&["wrong", "good"], &workload("", "send_back = 2", 1));
    assert_eq!(lab.bench(&PAY).0, Some(0));
    let records = lab.records();
    let back = of(&records, "wrong");
    assert_eq!(back.outcome, Outcome::Accepted);
    assert_eq!(back.metrics["sent_back"].measured(), Some(&1.0));
    assert!(back.tvc_ms.unwrap() > back.first_delivery_ms.unwrap());
    assert_eq!(events(&lab, back).iter().filter(|one| matches!(one.body, Body::SentBack { .. })).count(), 1);
    let words = saw(&lab, "arguments.");
    assert_eq!((words.matches("--session-id").count(), words.matches("--resume").count()), (2, 1));
    assert!(saw(&lab, "prompt.").contains("it says hello (ended with 1)"));
    // Nothing of what was hidden was left where Claude Code goes on.
    assert!(!lab.file_of(back, "work.patch").contains("tests/hello.sh"));
}

#[test]
fn a_session_with_something_before() {
    let session = ", session = { before = [\"rules.md\", \"rules.md\"], then = \"compact\", facts = 3, changed = 1 }";
    let lab = lab(&["good", "wrong"], &workload(session, "", 1));
    assert_eq!(lab.bench(&PAY).0, Some(0));
    let records = lab.records();
    let good = of(&records, "good");
    assert_eq!(good.outcome, Outcome::Accepted);
    let prompts = saw(&lab, "prompt.");
    assert_eq!(prompts.matches("/compact").count(), 2);
    assert_eq!(prompts.matches("Fact 2: the code of").count(), 2, "{prompts}");
    assert_eq!(prompts.matches(" has changed: the code of").count(), 2, "{prompts}");
    // The stand-in looks for them in what it was told, and does not hear that one changed.
    assert_eq!(good.metrics["facts_right_ratio"].measured(), Some(&(2.0 / 3.0)));
    assert_eq!(good.metrics["facts_stale_ratio"].measured(), Some(&1.0));
    let others = ["facts_wrong_ratio", "facts_missing_ratio"].map(|name| good.metrics[name].measured().copied());
    assert_eq!(others, [Some(0.0); 2]);
    assert_eq!(good.metrics["before_cost_usd"].measured(), Some(&0.25));
    // What the session wrote before the task does not make the task fast.
    assert_eq!(good.metrics["tps_task"].value(), None);
    assert_eq!(events(&lab, good).iter().filter(|one| one.body == Body::PromptSent).count(), 1);
}

#[test]
fn in_a_terminal_it_is_another_variant() {
    let lab = lab(&["good", "wrong"], &workload(", mode = \"interactive\"", "", 1));
    let (_, plan, _) = lab.bench(&["plan", "EXP-0001", "--limit-usd", "3"]);
    assert!(plan.contains("3.00 USD at most") && plan.contains("only looked at between runs"), "{plan}");
    assert_eq!(lab.bench(&[&PAY[..], &["--keep-conversation"]].concat()).0, Some(0));
    let records = lab.records();
    let good = of(&records, "good");
    assert_eq!(good.outcome, Outcome::Accepted);
    assert_eq!(good.environment.claude.as_ref().unwrap().mode.as_deref(), Some("interactive"));
    assert!(good.first_delivery_ms.unwrap() < good.tvc_ms.unwrap());
    assert!(lab.file_of(good, "claude.screen.bin").contains("I trust this folder"));
    assert!(matches!(of(&records, "wrong").outcome, Outcome::Rejected { .. }));
    assert_eq!(fs::read_to_string(lab.path().join("saw/order")).unwrap(), "left\n");
    // Nothing told us which model it was, and that is said.
    assert_eq!(good.problems, ["nobody saw which model answered"]);
}

/// A terminal that nobody sees. It writes down its number and what is drawn, and does what `$WINDOW_DOES` says.
const WINDOW: &str = r#"#!/usr/bin/env python3
import fcntl, glob, os, pty, select, struct, sys, termios
if sys.argv[1] == "--version":
    print("rio 1.2.3")
    sys.exit()
saw, does = os.environ["WINDOW_SAW"], os.environ.get("WINDOW_DOES")
with open(saw + "/window", "a") as file:
    print(os.getpid(), sys.argv[-1], file=file)
if does == "fails":
    sys.exit("there is no display")
pid, end = pty.fork()
if pid == 0:
    fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack("HHHH", 40, 100, 0, 0))
    os.environ.update(TERM="xterm-strange", TERM_PROGRAM="strange")
    os.execv(sys.argv[2], sys.argv[2:])
with open(f"{saw}/drawn.{os.getpid()}", "wb", 0) as drawn:
    while True:
        # It dies when Claude Code is at work.
        if does == "dies" and glob.glob(saw + "/prompt.*"):
            os._exit(1)
        if select.select([end], [], [], 0.05)[0]:
            try:
                piece = os.read(end, 65536)
            except OSError:
                break
            if not piece:
                break
            drawn.write(piece)
"#;

/// A lab whose arms work in that terminal, and what it is started with. Nothing on a Mac, where it would open real
/// windows.
fn in_a_window(arms: &[&str], terminal: &str) -> Option<Lab> {
    if cfg!(target_os = "macos") {
        eprintln!("on a Mac it would open real windows");
        return None;
    }
    let lab = lab(arms, &workload(&format!(", mode = \"interactive\", terminal = \"{terminal}\""), "", 1));
    let path = lab.write("programs/rio", WINDOW);
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    Some(lab)
}

fn with_that_window(lab: &Lab, words: &[&str], does: &str) -> std::process::Command {
    let mut command = lab.command(words);
    let path = format!("{}:{}", lab.path().join("programs").display(), std::env::var("PATH").unwrap());
    command.env("PATH", path).env("DISPLAY", ":no-screen").env("TERM_PROGRAM", "of-who-measures");
    command.env("WINDOW_SAW", lab.path().join("saw")).env("WINDOW_DOES", does);
    command
}

/// Which terminals there were, and where each one had what was made for it.
fn windows(lab: &Lab) -> Vec<(i32, PathBuf)> {
    let text = fs::read_to_string(lab.path().join("saw/window")).unwrap();
    let of = |line: &str| line.split_once(' ').map(|(pid, place)| (pid.parse().unwrap(), PathBuf::from(place)));
    text.lines().map(|line| of(line).unwrap()).collect()
}

/// Waits until nobody has these numbers: the system takes away whoever has lost their parent, soon but not at once.
fn nobody_is_left(pids: impl IntoIterator<Item = i32>) {
    let start = Instant::now();
    for pid in pids.into_iter().filter_map(rustix::process::Pid::from_raw) {
        while rustix::process::test_kill_process(pid).is_ok() {
            assert!(start.elapsed() < Duration::from_secs(30), "{pid:?} is still there");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

fn no_window_is_left(lab: &Lab) {
    for (pid, place) in windows(lab) {
        nobody_is_left([pid]);
        assert!(place.is_absolute() && !place.exists() && !place.parent().unwrap().exists(), "{place:?}");
    }
}

#[test]
fn a_real_terminal_shows_the_whole_task_and_the_record_says_which_one() {
    let Some(lab) = in_a_window(&["good", "wrong"], "rio") else { return };
    let plan = common::said(with_that_window(&lab, &["plan", "EXP-0001"], "").output().unwrap(), &["plan"]).1;
    assert!(plan.contains("takes the keyboard"), "{plan}");
    let words = [&PAY[..], &["--keep-conversation"]].concat();
    assert_eq!(common::said(with_that_window(&lab, &words, "").output().unwrap(), &words).0, Some(0));
    let records = lab.records();
    assert_eq!(of(&records, "good").outcome, Outcome::Accepted);
    assert!(matches!(of(&records, "wrong").outcome, Outcome::Rejected { .. }));
    for record in &records {
        let terminal = record.environment.claude.as_ref().unwrap().terminal.clone().unwrap();
        assert_eq!((terminal.name.as_str(), terminal.version.as_deref()), ("rio", Some("1.2.3")));
        assert!(record.metrics["terminal_cpu_ms"].measured().is_some(), "{record:?}");
        assert!(*record.metrics["terminal_memory_bytes"].measured().unwrap() > 1e6);
        assert!(lab.file_of(record, "claude.screen.bin").contains("I trust this folder"));
        assert!(lab.file_of(record, "events.jsonl").contains("rio gave it 100x40 and not 120x40"));
    }
    assert_eq!(saw(&lab, "drawn.").matches("I trust this folder").count(), 2);
    let env = saw(&lab, "env.");
    assert_eq!(env.matches("TERM=xterm-strange").count(), 2, "{env}");
    assert_eq!(env.matches("TERM_PROGRAM=strange").count(), 2, "{env}");
    assert_eq!(windows(&lab).len(), 2);
    no_window_is_left(&lab);
}

#[test]
fn a_run_without_its_window_has_failed_and_was_not_rejected() {
    for (does, arm, why) in [("dies", "late", "went away"), ("fails", "good", "rio did not open")] {
        let Some(lab) = in_a_window(&[arm, "wrong"], "rio") else { return };
        let words = [&PAY[..], &["--only", arm]].concat();
        common::said(with_that_window(&lab, &words, does).output().unwrap(), &words);
        let records = lab.records();
        let Outcome::Failed { why: said } = &of(&records, arm).outcome else { panic!("{:?}", of(&records, arm)) };
        assert!(said.contains(why), "{said}");
        assert_eq!(does == "fails", said.contains("there is no display"), "{said}");
        no_window_is_left(&lab);
    }
}

#[test]
fn an_arm_whose_terminal_is_not_here_is_left_out_before_anything_runs() {
    let lab = lab(&["good", "wrong"], &workload(", mode = \"interactive\"", "", 1));
    let path = lab.path().join("experiments/EXP-0001.toml");
    let text = fs::read_to_string(&path).unwrap();
    let missing = if cfg!(target_os = "macos") { "tern-stencil" } else { "apple-terminal" };
    fs::write(&path, format!("{text}claude = {{ terminal = \"{missing}\" }}\n")).unwrap();
    let (code, said, err) = common::said(with_that_window(&lab, &PAY, "").output().unwrap(), &PAY);
    assert_eq!(code, Some(0));
    assert!(format!("{said}{err}").contains(&format!("{missing}: not installed")), "{said}{err}");
    let records = lab.records();
    assert_eq!(records.iter().map(|one| one.arm.as_str()).collect::<Vec<_>>(), ["good"]);
    assert_eq!(records[0].environment.claude.as_ref().unwrap().terminal, None);
    // Ours says nothing of the one where somebody measures.
    assert!(!saw(&lab, "env.").contains("of-who-measures"));
}

#[test]
fn nobody_is_left_of_a_window_if_somebody_ends_us() {
    use rustix::process::{Pid, Signal, kill_process};
    for signal in [Signal::INT, Signal::KILL] {
        let Some(lab) = in_a_window(&["late", "wrong"], "rio") else { return };
        let words = [&PAY[..], &["--only", "late"]].concat();
        let mut us = with_that_window(&lab, &words, "").stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        let start = Instant::now();
        let at_work = || {
            fs::read_dir(lab.path().join("saw"))
                .unwrap()
                .any(|one| one.unwrap().file_name().to_string_lossy().starts_with("prompt."))
        };
        while !at_work() {
            assert!(start.elapsed() < Duration::from_secs(60), "it does not begin");
            std::thread::sleep(Duration::from_millis(10));
        }
        kill_process(Pid::from_child(&us), signal).unwrap();
        let code = us.wait().unwrap().code();
        if signal == Signal::INT {
            assert_eq!(code, Some(130));
        } else {
            // They end by themselves, and the next one takes away what was made for them.
            nobody_is_left(windows(&lab).into_iter().map(|(pid, _)| pid));
            let words = [&PAY[..], &["--only", "wrong"]].concat();
            assert_eq!(common::said(with_that_window(&lab, &words, "").output().unwrap(), &words).0, Some(0));
        }
        no_window_is_left(&lab);
    }
}

#[test]
fn in_tmux_a_whole_task_is_the_same_and_the_session_goes_away() {
    if !std::process::Command::new("tmux").arg("-V").output().is_ok_and(|output| output.status.success()) {
        assert!(std::env::var_os("CI").is_none(), "the machines that test have tmux");
        eprintln!("skipped: there is no tmux");
        return;
    }
    let lab = lab(&["good", "wrong"], &workload(", mode = \"interactive\", terminal = \"tmux\"", "", 1));
    assert_eq!(lab.bench(&PAY).0, Some(0));
    let records = lab.records();
    assert_eq!(of(&records, "good").outcome, Outcome::Accepted);
    assert!(matches!(of(&records, "wrong").outcome, Outcome::Rejected { .. }));
    let good = of(&records, "good");
    let terminal = good.environment.claude.as_ref().unwrap().terminal.clone().unwrap();
    assert!(terminal.name == "tmux" && terminal.version.is_some(), "{terminal:?}");
    assert!(*good.metrics["terminal_memory_bytes"].measured().unwrap() > 1e5);
    // It is the tmux of this run, and not one of whoever measures.
    let env = saw(&lab, "env.");
    assert_eq!(env.matches("\nTMUX=").count(), 2, "{env}");
    assert_eq!(env.matches("TERM_PROGRAM=tmux").count(), 2, "{env}");
    // Its socket, its number, and which session.
    for tmux in env.lines().filter_map(|line| line.strip_prefix("TMUX=")) {
        let [socket, pid, _] = tmux.split(',').collect::<Vec<_>>()[..] else { panic!("{tmux}") };
        nobody_is_left([pid.parse().unwrap()]);
        assert!(!Path::new(socket).parent().unwrap().exists(), "{socket}");
    }
}

#[test]
fn with_only_a_log_a_hook_says_when_it_delivers() {
    for mode in ["text", "json"] {
        let lab = lab(&["good", "wrong", "crash"], &workload(&format!(", mode = \"{mode}\""), "", 1));
        assert_eq!(lab.bench(&[&PAY[..], &["--keep-conversation"]].concat()).0, Some(0));
        let records = lab.records();
        let good = of(&records, "good");
        assert_eq!(good.outcome, Outcome::Accepted, "{mode}");
        assert_eq!(good.environment.claude.as_ref().unwrap().mode.as_deref(), Some(mode));
        assert!(good.first_delivery_ms.unwrap() < good.tvc_ms.unwrap());
        assert!(lab.file_of(good, "claude.log.txt").contains("Done."));
        assert!(matches!(of(&records, "wrong").outcome, Outcome::Rejected { .. }));
        let Outcome::Failed { why } = &of(&records, "crash").outcome else { panic!("{:?}", of(&records, "crash")) };
        assert!(why.contains("ended with 1") && why.contains("something of the lab"), "{why}");
        // What only a stream says is not there, and nobody makes it up.
        assert_eq!(good.problems, ["nobody saw which model answered"]);
        assert_eq!(good.cost_usd.value(), None);
        assert!(!good.metrics.contains_key("team_members"));
        assert!(saw(&lab, "arguments.").contains("--max-budget-usd"));

        // The end of the money is known by what the log says, in each of its two ways.
        let lab = self::lab(&["broke", "good"], &workload(&format!(", mode = \"{mode}\""), "", 1));
        let (code, said, _) = lab.bench(&[&PAY[..], &["--only", "broke"]].concat());
        assert!(code == Some(1) && said.contains("the limit of what may be spent"), "{said}");
    }
}

#[test]
fn before_a_log_somebody_can_talk_and_the_answers_are_read() {
    let session = ", mode = \"text\", session = { before = [\"rules.md\"], then = \"resume\", facts = 3 }";
    let lab = lab(&["good", "wrong"], &workload(session, "", 1));
    assert_eq!(lab.bench(&PAY).0, Some(0));
    let records = lab.records();
    assert_eq!(of(&records, "good").outcome, Outcome::Accepted);
    assert_eq!(of(&records, "good").metrics["facts_right_ratio"].measured(), Some(&1.0));
    let words = saw(&lab, "arguments.");
    assert_eq!((words.matches("stream-json").count(), words.matches("\ntext\n").count()), (4, 2));
}

/// A plugin that writes where it is when it is used.
fn plugin(lab: &Lab, folder: &str, name: &str) {
    lab.write(&format!("{folder}/.claude-plugin/plugin.json"), &format!("{{\"name\": \"{name}\"}}"));
    lab.write(&format!("{folder}/hooks/run.sh"), "echo \"$1\"\n");
}

#[test]
fn an_arm_says_which_plugins_a_session_has() {
    let lab = lab(&["good", "forgets"], &workload(", setting_sources = [\"project\"]", "", 1));
    let file = lab.path().join("experiments/EXP-0001.toml");
    let text = fs::read_to_string(&file).unwrap();
    let with = |good: &str, forgets: &str| {
        let text = text.replace("name = \"good\"", &format!("name = \"good\"\nclaude = {{ plugins = {good} }}"));
        let text =
            text.replace("name = \"forgets\"", &format!("name = \"forgets\"\nclaude = {{ plugins = {forgets} }}"));
        fs::write(&file, text).unwrap();
    };
    plugin(&lab, "experiments/tidy", "tidy");
    plugin(&lab, "private/mine/docs", "docs");

    // All of it is looked at before anything is spent, and the plan says it too.
    with(r#"["tidy"]"#, r#"["@*"]"#);
    let (code, plan, _) = lab.bench(&["plan", "EXP-0001"]);
    assert!(code == Some(0) && plan.contains("lab.toml says no folder"), "{plan}");
    let (code, _, why) = lab.bench(&PAY);
    assert!(code == Some(2) && why.contains("the plugins of the arm `forgets`"), "{why}");
    assert!(saw(&lab, "arguments.").is_empty() && lab.records().is_empty());

    lab.write("lab.toml", "plugins = [\"private/mine/docs\"]\n");
    assert_eq!(lab.bench(&PAY).0, Some(0));
    let records = lab.records();
    let (good, forgets) = (of(&records, "good"), of(&records, "forgets"));
    assert_eq!((&good.outcome, &good.problems), (&Outcome::Accepted, &Vec::new()));
    let had = |record: &RunRecord| record.environment.claude.clone().unwrap().plugins;
    assert_eq!(had(good).keys().collect::<Vec<_>>(), ["tidy"]);
    assert_eq!(had(good)["tidy"].len(), 64);
    // The other arm has another one, and that is what an arm is. But its session did not have it.
    assert_eq!(forgets.problems, ["the session did not have the plugin `docs`"]);
    assert!(!forgets.valid());
    // Claude Code got copies, and nobody told it where the lab is.
    let places = fs::read_to_string(lab.path().join("saw/plugins")).unwrap();
    let root = lab.path().canonicalize().unwrap();
    assert!(places.contains("/plugins/tidy\n") && !places.contains(root.to_str().unwrap()), "{places}");
    let whole = lab.file_of(good, "run.json") + &lab.file_of(forgets, "run.json");
    assert!(!whole.contains("private/mine") && !whole.contains("plugins/tidy"), "{whole}");

    // One that changes halfway is another one.
    lab.write("experiments/tidy/hooks/run.sh", "true\n");
    with(r#"["tidy"]"#, r#"["@*"]"#);
    let text = fs::read_to_string(&file).unwrap().replace("blocks = 1", "blocks = 2");
    fs::write(&file, text).unwrap();
    assert_eq!(lab.bench(&[&PAY[..], &["--resume", "--only", "good"]].concat()).0, Some(0));
    let records = lab.records();
    let last = records.iter().find(|record| record.arm == "good" && record.block == 1).unwrap();
    assert!(last.problems.len() == 1 && last.problems[0].contains("claude.plugins.tidy"), "{:?}", last.problems);
}

#[test]
fn the_settings_of_somebody_can_bring_other_plugins() {
    let lab = lab(&["good", "wrong"], &workload(", plugins = []", "", 1));
    let (code, _, why) = lab.bench(&["plan", "EXP-0001"]);
    assert!(code == Some(2) && why.contains("`setting_sources` without `user`"), "{why}");
}

#[test]
fn several_at_once_and_the_money_that_there_is() {
    let lab = lab(&["good", "wrong"], &workload("", "copies = [2]", 3));
    let (code, said, _) = lab.bench(&["run", "EXP-0001", "--spend", "--limit-usd", "0.9"]);
    assert_eq!(code, Some(1));
    // Each pair costs half a dollar, so the second one goes over the limit and there is no third.
    assert!(said.contains("4 runs") && said.contains("are spent"), "{said}");
    let mut words = PAY.to_vec();
    words.push("--resume");
    assert_eq!(lab.bench(&words).0, Some(0));
    let records = lab.records();
    assert_eq!(records.len(), 12);
    let different: std::collections::BTreeSet<_> = records.iter().map(|one| (&one.arm, one.repetition)).collect();
    assert_eq!(different.len(), 12);
    assert!(records.iter().all(|record| record.copies == 2));
    assert!(saw(&lab, "arguments.").contains("--max-budget-usd\n0.4500\n"));
}

#[test]
fn each_run_has_a_lab_of_its_own_and_those_at_once_share_the_turns() {
    if !built("cc-resources") || !built("cc-cache") {
        eprintln!("skipped: cc-resources and cc-cache were not built. `--workspace` builds them");
        return;
    }
    let lab = lab(&["builds", "good"], &workload("", "copies = [2]", 2));
    // The checks hear the same as Claude Code.
    let hidden = "printf '%s ' \"$CC_LAB_RUN_ID\" \"$CC_LAB_HOME\" \"$CC_RESOURCES_LAB\" > \"$SAW/check.$$\"\n\
                  test \"$(cat hello.txt)\" = hello\n";
    lab.write("fixtures/ep-90/hidden/tests/hello.sh", hidden);
    let mut bench = lab.command(&PAY);
    // What whoever measures has for every day is for nobody here.
    let mine = lab.path().join("mine");
    bench.env("CC_LAB_HOME", &mine).env("CC_RESOURCES_LAB", &mine);
    bench.env("CC_CACHE_DIR", mine.join("cache")).env("CC_LAB_RUN_ID", "r-mine").env("CC_RESOURCES_TICKET", "7");
    let (code, _, _) = common::said(bench.output().unwrap(), &PAY);
    assert_eq!(code, Some(0));
    assert!(!mine.exists());
    let records = lab.records();
    assert_eq!(records.len(), 8);
    for record in &records {
        assert_eq!((&record.outcome, record.problems.clone()), (&Outcome::Accepted, Vec::new()));
        let turns: Vec<_> = events(&lab, record).into_iter().filter(|one| one.source == Source::Resources).collect();
        assert!(turns.iter().all(|event| event.run_id.as_ref() == Some(&record.run_id)));
        let waited = &record.metrics["queue_ms"];
        if record.arm == "good" {
            assert!(turns.is_empty() && matches!(waited, Observed::Unknown(_)), "{waited:?}");
            continue;
        }
        assert!(waited.measured().is_some(), "{waited:?}");
        // One asked, had its turn and gave it back.
        assert_eq!(turns.len(), 3, "{turns:?}");
        assert!(matches!(turns[2].body, Body::BuildFinished { exit_code: Some(0), .. }), "{turns:?}");
    }

    // Nothing of a run is there for the next one, nor for the one at its side, and all of it is there for itself.
    let files = |name: &str| {
        let read = fs::read_dir(lab.path().join("saw")).unwrap().map(|entry| entry.unwrap().path());
        let ours = read.filter(|path| path.file_name().unwrap().to_string_lossy().starts_with(name));
        ours.map(|path| fs::read_to_string(path).unwrap()).collect::<Vec<_>>()
    };
    let caches = files("cache.");
    assert_eq!(caches.len(), 4);
    for cache in caches {
        let states: Vec<_> = cache
            .lines()
            .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()["state"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(states, ["miss", "hit"], "{cache}");
    }

    let heard = files("check.");
    let heard: Vec<Vec<&str>> = heard.iter().map(|line| line.split_whitespace().collect()).collect();
    let different = |at: usize| heard.iter().map(|one| one[at]).collect::<std::collections::BTreeSet<_>>();
    // Eight runs with a lab each, and four times that two of them ran at once.
    assert_eq!((heard.len(), different(0).len(), different(1).len(), different(2).len()), (8, 8, 8, 4));
    assert!(records.iter().all(|record| different(0).contains(record.run_id.as_str())));
    for folder in different(1).into_iter().chain(different(2)) {
        let sockets = lab_core::lab::sockets_of(Path::new(folder));
        assert!(!Path::new(folder).exists() && !sockets.exists(), "{folder} {}", sockets.display());
    }
    let servers = files("server.");
    assert_eq!(servers.len(), 4);
    for server in servers {
        let pid = serde_json::from_str::<serde_json::Value>(&server).unwrap()["pid"].as_i64().unwrap();
        let pid = rustix::process::Pid::from_raw(pid as i32).unwrap();
        let until = Instant::now() + Duration::from_secs(10);
        while rustix::process::test_kill_process(pid).is_ok() {
            assert!(Instant::now() < until, "the server {pid:?} is still there");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

#[test]
fn whoever_needs_more_money_than_there_is_ends_it() {
    // Without that, the dear arm would be stopped each time, and nobody would see it in any number.
    let lab = lab(&["good", "broke"], &workload("", "", 4));
    let (code, said, _) = lab.bench(&PAY);
    assert!(code == Some(1) && said.contains("the limit of what may be spent"), "{said}");
    let records = lab.records();
    let stopped = records.iter().filter(|record| matches!(record.outcome, Outcome::Stopped { .. })).count();
    assert!(stopped == 1 && records.len() < 8, "{}", records.len());
}

#[test]
fn what_ran_at_once_with_one_that_was_stopped_runs_again() {
    let lab = lab(&["half", "good"], &workload("", "copies = [2]", 1));
    let (code, _, _) = lab.bench(&PAY);
    assert_eq!(code, Some(1));
    let records = lab.records();
    let of_half = records.iter().filter(|record| record.arm == "half");
    let accepted: Vec<_> = of_half.filter(|record| record.outcome.accepted()).collect();
    assert_eq!(accepted.len(), 1);
    assert!(!accepted[0].valid(), "it only counts who was fast enough");
    let mut words = PAY.to_vec();
    words.push("--resume");
    assert_eq!(lab.bench(&words).0, Some(0));
    for arm in ["half", "good"] {
        let count = lab.records().iter().filter(|record| record.arm == arm && record.valid()).count();
        assert_eq!(count, 2, "{arm}");
    }
}

#[test]
fn more_run_at_once_only_while_somebody_can_work() {
    let lab = lab(&["few", "good"], &workload("", "copies = [8, 1, 16, 4, 2]", 1));
    let mut words = [&PAY[..], &["--only", "few"]].concat();
    assert_eq!(lab.bench(&words).0, Some(0));
    let records = lab.records();
    let mut levels: Vec<_> = records.iter().map(|one| (one.copies, one.outcome.word())).collect();
    levels.sort();
    // There are three places, so none of the four could work.
    let (worked, failed) = ([(1, "accepted"), (2, "accepted"), (2, "accepted")], [(4, "failed"); 4]);
    assert_eq!(levels, [&worked[..], &failed[..], &[(8, "stopped")]].concat());
    let last = records.iter().find(|record| record.copies == 8).unwrap();
    assert!(matches!(&last.outcome, Outcome::Stopped { why } if why.contains("with 4 at once nobody could work")));
    assert_eq!(last.metrics["climb_ended_at_copies"], Observed::Known(4.0));
    // That is an answer, and nobody asks again.
    words.push("--resume");
    assert!(lab.bench(&words).1.contains("0 runs"));
}

#[test]
fn a_level_that_fills_the_machine_is_cut_and_the_rest_goes_on() {
    let lab = lab(&["fills", "good"], &workload("", "copies = [1, 2, 4]", 1));
    let the_lab = lab_core::lab::Lab::open(lab.path()).unwrap();
    let experiment = lab.path().join("experiments/EXP-0001.toml");
    let loaded = cc_bench::experiments::Loaded::read(&the_lab, &experiment).unwrap();
    let places = cc_bench::copy::Places::new(None, the_lab.data().join("git")).unwrap();
    let full = lab.path().join("saw/full");
    let options = cc_bench::run::Options {
        spend: true,
        limit_usd: Some(100.0),
        full_when: Some(full.clone()),
        ..Default::default()
    };
    // It gets over it as soon as those are gone.
    let tell = |record: &RunRecord| {
        if matches!(record.outcome, Outcome::Stopped { .. }) {
            let _ = fs::remove_file(&full);
        }
    };
    let stop = cc_bench::stop::Stop::default();
    let summary = cc_bench::run::run(&the_lab, &loaded, &places, &options, &stop, tell).unwrap();
    assert_eq!((summary.accepted, summary.ended_early), (1 + 1 + 2 + 4, None));
    let records = lab.records();
    let cut: Vec<_> = records.iter().filter(|record| record.arm == "fills" && record.copies > 1).collect();
    assert_eq!(cut.len(), 2, "nobody tries four");
    for record in cut {
        let Outcome::Stopped { why } = &record.outcome else { panic!("{:?}", record.outcome) };
        assert_eq!(why, "with 2 at once the machine is out of memory");
    }
    let mut words = PAY.to_vec();
    words.push("--resume");
    assert!(lab.bench(&words).1.contains("0 runs"));
}

#[test]
fn nobody_goes_on_with_another_task_or_another_surrounding() {
    let lab = lab(&["good", "wrong"], &workload("", "", 1));
    assert_eq!(lab.bench(&PAY).0, Some(0));
    let file = lab.path().join("experiments/EXP-0001.toml");
    let text = fs::read_to_string(&file).unwrap();
    fs::write(&file, text.replace("blocks = 1", "blocks = 2")).unwrap();
    let mut words = PAY.to_vec();
    words.push("--resume");
    // Somebody has another number of tokens to think with in this terminal.
    let output = lab.command(&words).env("MAX_THINKING_TOKENS", "7").output().unwrap();
    assert_eq!(output.status.code(), Some(0));
    let records = lab.records();
    assert_eq!(records.iter().filter(|record| record.valid()).count(), 2);
    assert!(records.iter().any(|record| record.problems.iter().any(|one| one.contains("claude.configuration"))));

    lab.write("fixtures/ep-90/hidden/tests/hello.sh", "exit 0\n");
    let (code, _, why) = lab.bench(&words);
    assert!(code == Some(2) && why.contains("the task EP-90 has changed since"), "{why}");
}

#[test]
fn a_critical_check_of_a_task_is_in_each_record() {
    // So whoever decides knows it, and whoever writes an experiment has nothing to remember.
    let lab = lab(&["good", "wrong"], &workload("", "", 1));
    lab.write("fixtures/ep-90/task.toml", &format!("{TASK}critical = true\n"));
    assert_eq!(lab.bench(&PAY).0, Some(0));
    let records = lab.records();
    assert_eq!(records.len(), 2);
    assert!(records.iter().all(|record| record.critical == ["it says hello"]));
}

#[test]
fn a_run_says_how_far_the_provider_was() {
    let lab = lab(&["good", "wrong"], &workload("", "", 1));
    // Handshakes are of the system, so nobody has to accept anything.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    assert_eq!(lab.command(&PAY).env("ANTHROPIC_BASE_URL", url).output().unwrap().status.code(), Some(0));
    for record in lab.records() {
        for name in ["rtt_ms", "jitter_ms"] {
            let Observed::Estimated { value, method } = &record.metrics[name] else {
                panic!("{name} is {:?}", record.metrics[name])
            };
            assert!(*value >= 0.0 && method.contains("16 TCP handshakes"), "{method}");
        }
        assert!(record.valid());
    }
    // Behind a proxy nobody knows, and it is no reason to leave a run out.
    let lab = self::lab(&["good", "wrong"], &workload("", "", 1));
    assert_eq!(lab.command(&PAY).env("HTTPS_PROXY", "http://127.0.0.1:1").output().unwrap().status.code(), Some(0));
    let records = lab.records();
    assert!(matches!(&records[0].metrics["rtt_ms"], Observed::Unknown(why) if why.contains("proxy")));
    assert!(records.iter().all(RunRecord::valid));
}

#[test]
fn an_experiment_that_wants_a_review_ends_with_how_to_begin_it() {
    let more = format!("decision = {{ review = true }}\n{}", workload("", "", 1));
    let lab = lab(&["good", "wrong"], &more);
    let (code, said, _) = lab.bench(&PAY);
    let command = "cc-prompt review collect EXP-0001 --baseline 'good' --candidate 'wrong' --out work";
    assert!(code == Some(0) && said.contains(command), "{said}");
    let without = self::lab(&["good", "wrong"], &workload("", "", 1));
    assert!(!without.bench(&PAY).1.contains("cc-prompt"));
}

/// The folder of the user that each run says.
fn user_folders(lab: &Lab) -> Vec<Option<UserFolder>> {
    lab.records().into_iter().map(|record| record.environment.claude.unwrap().user_folder).collect()
}

#[test]
fn a_run_says_which_folder_of_the_user_claude_code_was_given() {
    let lab = lab(&["good", "wrong"], &workload("", "", 1));
    let work = lab.write("work/settings.json", "{}").parent().unwrap().to_owned();
    let output = lab.command(&PAY).env("CLAUDE_CONFIG_DIR", &work).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(saw(&lab, "env.").contains(&format!("CLAUDE_CONFIG_DIR={}\n", work.display())));
    let sealer = lab_core::lab::Lab::open(lab.path()).unwrap().sealer().unwrap();
    let there = Some(UserFolder::at(&work, &sealer).unwrap());
    assert_eq!(user_folders(&lab), [there.clone(), there]);
    assert!(!lab.file_of(&lab.records()[0], "run.json").contains(work.to_str().unwrap()));
}

#[test]
fn a_simulated_run_costs_nothing_and_says_what_it_is() {
    let lab = lab(&["good", "wrong"], &workload(", simulate = \"scenario.toml\"", "", 1));
    lab.write("experiments/scenario.toml", "[[rule]]\nname = \"hello\"\nanswer = [{ text = \"Hello.\" }]\n");
    let mut command = lab.command(&["run", "EXP-0001"]);
    command.env("ANTHROPIC_API_KEY", "a-real-one").env("CLAUDE_CODE_EFFORT_LEVEL", "low");
    assert_eq!(command.output().unwrap().status.code(), Some(0));
    assert!(lab.records().iter().all(|record| record.dataset == Dataset::Simulated && record.problems.is_empty()));
    let env = saw(&lab, "env.");
    assert!(env.contains("ANTHROPIC_BASE_URL=http://127.0.0.1:") && env.contains("CLAUDE_CONFIG_DIR="), "{env}");
    assert!(!env.contains("a-real-one") && !env.contains("CLAUDE_CODE_EFFORT_LEVEL"), "{env}");
    assert!(user_folders(&lab).iter().all(|read| *read == Some(UserFolder::Made)));
}

#[test]
fn ctrl_c_ends_the_run_and_it_can_go_on() {
    let lab = lab(&["late", "good"], &workload("", "", 1));
    let mut command = lab.command(&PAY);
    let mut child = command.stdout(Stdio::null()).stderr(Stdio::null()).process_group(0).spawn().unwrap();
    let until = Instant::now() + Duration::from_secs(60);
    let mut waits = String::new();
    // Until the one that never ends has begun.
    while !waits.contains("DOES=late") {
        assert!(Instant::now() < until, "it never began");
        std::thread::sleep(Duration::from_millis(20));
        waits = saw(&lab, "env.");
    }
    rustix::process::kill_process(rustix::process::Pid::from_child(&child), rustix::process::Signal::INT).unwrap();
    assert_eq!(child.wait().unwrap().code(), Some(130));
    let records = lab.records();
    assert!(matches!(of(&records, "late").outcome, Outcome::Stopped { .. }));
    assert!(!of(&records, "late").valid());
    let (_, said, _) = lab.bench(&["run", "EXP-0001", "--spend", "--limit-usd", "9", "--resume", "--only", "good"]);
    assert!(said.contains("1 runs, 1 accepted") || said.contains("0 runs, 0 accepted, and 1"), "{said}");
}

/// Words that are in no other place of the lab than what somebody says to Claude Code, what it answers, what it writes as
/// an error and what a check prints.
const WORDS: [&str; 4] = ["quetzal-asked", "axolotl-answered", "tapir-complained", "ocelot-checked"];

/// A lab where all of them are said, and what Claude Code makes has none.
fn talkative(arms: &[&str], more: &str) -> Lab {
    let lab = lab(arms, more);
    let [asked, answered, complained, checked] = WORDS;
    lab.write("fixtures/ep-90/prompt.md", &format!("Make hello.txt say hello. {asked}"));
    lab.write("fixtures/ep-90/hidden/tests/hello.sh", &format!("echo {checked}; test \"$(cat hello.txt)\" = hello\n"));
    let text = STAND_IN
        .replace("Done.", &format!("Done, {answered}."))
        .replace("printf '> Yes, I trust this folder", &format!("printf '{answered} > Yes, I trust this folder"))
        .replace("case \"$DOES\" in\n", &format!("echo {complained} >&2\ncase \"$DOES\" in\n"))
        .replace(
            "sleep 600 ;;\n  crash",
            "echo $$ > \"$SAW/sleeps\"; echo '\"'$prompt'\"'; exec sleep 600 ;;\n  crash",
        );
    assert!(text.contains("exec sleep") && text.matches(answered).count() == 3 && text.contains(complained));
    lab.write("claude", &text);
    lab
}

/// The files of a folder that have one of these words.
fn say(folder: &Path, words: &[&str]) -> Vec<String> {
    let files = cc_bench::files::walk(folder).unwrap().into_iter().filter(|entry| entry.is.is_file());
    let says = |path: &Path| {
        let bytes = fs::read(folder.join(path)).unwrap();
        words.iter().any(|word| bytes.windows(word.len()).any(|part| part == word.as_bytes()))
    };
    files.filter(|entry| says(&entry.path)).map(|entry| entry.path.to_string_lossy().into_owned()).collect()
}

#[test]
fn nothing_that_was_said_outlives_a_run() {
    for mode in ["", ", mode = \"interactive\""] {
        let lab = talkative(&["good", "wrong"], &workload(mode, "", 1));
        assert_eq!(lab.bench(&PAY).0, Some(0));
        let records = lab.records();
        assert_eq!(records.len(), 2);
        assert_eq!(say(&lab.path().join("data"), &WORDS), Vec::<String>::new());
        for record in &records {
            let folder = lab.folder_of(record);
            assert!(record.gone.len() >= 2, "{:?}", record.gone);
            for (name, bytes) in &record.gone {
                assert!(!folder.join(name).exists() && record.files[name].len() == 64, "{name}");
                assert!(*bytes > 0 || !name.contains("stream"), "{name}");
            }
            // What was made is there, for whoever reviews it, and so is everything else that the record has.
            assert!(folder.join("work.patch").is_file() && !folder.join("stays.txt").exists());
            for name in record.files.keys().filter(|name| !record.gone.contains_key(*name)) {
                assert!(folder.join(name).is_file(), "{name}");
            }
        }
        // The folders outside of the lab went by themselves, and nobody has to look for them.
        assert_eq!(fs::read_to_string(lab.path().join("data/scratch.jsonl")).unwrap(), "");
    }
}

#[test]
fn whoever_looks_for_a_problem_keeps_what_was_said() {
    let flag = [&PAY[..], &["--keep-conversation"]].concat();
    for (config, words) in [("", &flag[..]), ("[keep]\nconversation = true\n", &PAY[..])] {
        let lab = talkative(&["good", "crash"], &workload("", "", 1));
        lab.write("lab.toml", config);
        assert_eq!(lab.bench(words).0, Some(0));
        let records = lab.records();
        assert!(records.iter().all(|record| record.gone.is_empty()), "{records:?}");
        let good = lab.folder_of(of(&records, "good"));
        for word in &WORDS[1..] {
            assert!(!say(&good, &[word]).is_empty(), "{word}");
        }
        assert!(!good.join("stays.txt").exists());
        // Nor does the next one take it away.
        assert_eq!(lab.bench(&[&PAY[..], &["--resume"]].concat()).0, Some(0));
        assert!(good.join("claude.stream.jsonl").is_file());
    }

    // Whoever did not ask hears how, if something failed that is not the work.
    let lab = talkative(&["good", "crash", "wrong"], &workload("", "", 1));
    let (_, _, said) = lab.bench(&PAY);
    assert_eq!(said.matches("--keep-conversation").count(), 1, "{said}");
}

#[expect(deprecated, reason = "the keys that people have")]
#[test]
fn if_somebody_can_open_it_what_was_said_is_encrypted() {
    use age::secrecy::ExposeSecret;
    let key = age::x25519::Identity::generate();
    let lab = talkative(&["good", "crash"], &workload("", "", 1));
    lab.write("lab.toml", "encrypt_to = [\"age1nonsense\"]\n");
    let (code, _, why) = lab.bench(&PAY);
    assert!(code == Some(2) && why.contains("not a public key"), "{why}");
    assert!(lab.records().is_empty() && saw(&lab, "arguments.").is_empty());

    lab.write("lab.toml", &format!("encrypt_to = [\"{}\"]\n", key.to_public()));
    let (code, _, said) = lab.bench(&PAY);
    assert!(code == Some(0) && said.contains("NAME.age"), "{said}");
    assert_eq!(say(&lab.path().join("data"), &WORDS[..2]), Vec::<String>::new());
    let records = lab.records();
    let good = of(&records, "good");
    let folder = lab.folder_of(good);
    assert!(folder.join("events.jsonl").is_file() && folder.join("work.patch").is_file());
    let here = lab_core::lab::Lab::open(lab.path()).unwrap();
    for name in good.gone.keys() {
        let (sealed, mut out) = (format!("{name}.age"), Vec::new());
        let secret = key.to_string();
        let hash = lab_store::away::take_out(&here, &good.run_id, sealed.as_ref(), secret.expose_secret(), &mut out);
        assert_eq!(hash.unwrap(), good.files[name]);
        assert_eq!(out.len() as u64, good.gone[name]);
        assert!(!folder.join(name).exists());
        assert!(name != "claude.stream.jsonl" || String::from_utf8(out).unwrap().contains(WORDS[1]));
    }
}

#[test]
fn what_a_program_that_was_killed_left_goes_with_the_next_run() {
    let lab = talkative(&["late", "good"], &workload("", "", 1));
    let outside = tempfile::tempdir().unwrap();
    let words = [&PAY[..], &["--work", outside.path().to_str().unwrap(), "--resume"]].concat();
    let mut command = lab.command(&[&words[..], &["--only", "late"]].concat());
    let mut child = command.stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    let runs = lab.path().join("data/runs");
    let until = Instant::now() + Duration::from_secs(60);
    let said = || {
        let folder = fs::read_dir(&runs).ok()?.next()?.ok()?.path();
        fs::read_to_string(folder.join("claude.stream.jsonl")).ok()
    };
    while !said().is_some_and(|text| text.contains(WORDS[0])) {
        assert!(Instant::now() < until, "it never began");
        std::thread::sleep(Duration::from_millis(20));
    }
    // While it runs, nobody else touches it.
    let (code, _, why) = lab.bench(&words);
    assert!(code == Some(2) && why.contains("another experiment is running"), "{why}");
    child.kill().unwrap();
    child.wait().unwrap();
    // On a Mac nobody ends whoever it had started.
    let _ = std::process::Command::new("kill").args(["-KILL", saw(&lab, "sleeps").trim()]).output();
    let left = fs::read_dir(&runs).unwrap().next().unwrap().unwrap().path();
    let stream = fs::read(left.join("claude.stream.jsonl")).unwrap();
    assert!(!say(&left, &WORDS).is_empty() && fs::read_dir(outside.path()).unwrap().count() > 0);

    assert_eq!(lab.bench(&[&words[..], &["--only", "good"]].concat()).0, Some(0));
    assert_eq!(say(&lab.path().join("data"), &WORDS), Vec::<String>::new());
    assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
    let gone = lab_core::jsonl::read_all::<lab_store::conversation::Gone>(&left.join("gone.jsonl")).unwrap().0;
    let of_stream = gone.iter().find(|one| one.name == "claude.stream.jsonl").unwrap();
    assert_eq!((of_stream.bytes, &of_stream.sha256), (stream.len() as u64, &lab_core::private::sha256(&stream)));
    assert!(left.join("events.jsonl").is_file());
}
