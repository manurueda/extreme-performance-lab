//! The small rules, one by one: what a line counts for when it is not as most of them are, and which one goes first.

mod common;

use common::*;
use serde_json::{Value, json};

/// What `show` says of one session with these lines.
fn shown(lines: &[Value]) -> Value {
    let world = World::new();
    world.session(SHOP, FIRST, lines);
    world.one(&["show", FIRST])
}

#[test]
fn the_first_text_of_a_message_says_what_it_is() {
    let rounds = |texts: [&str; 2]| {
        let content = texts.map(|text| json!({ "type": "text", "text": text }));
        let more = json!({ "promptSource": "typed", "message": { "role": "user", "content": content } });
        shown(&[person(0.0, "go"), says(5.0, "msg_1"), line("user", 10.0, more)])["rounds"].clone()
    };
    let stopped = "[Request interrupted by user]";
    assert_eq!([rounds(["more", stopped]), rounds([stopped, "more"])], [2, 1]);
}

#[test]
fn half_an_object_with_an_end_of_line_is_broken_and_without_it_is_not() {
    let world = World::new();
    let whole = text(&[person(0.0, "go"), says(5.0, "msg_1")]);
    for (half, broken) in [("{\"type\":\"assistant\",\n", 1), ("{\"type\":\"assistant\",", 0)] {
        world.write(&format!("home/.claude/projects/{SHOP}/{FIRST}.jsonl"), format!("{whole}{half}"));
        assert_eq!(world.one(&["list"])["broken_lines"], broken, "{half:?}");
    }
}

#[test]
fn an_answer_is_one_request_with_what_its_last_line_says_from_when_its_first_one_came() {
    // It has no name of its own, so each line with tokens is one.
    let nameless = |seconds: f64| {
        let mut line = says(seconds, "msg_1");
        line["message"]["id"] = Value::Null;
        line
    };
    assert_eq!(shown(&[person(0.0, "go"), nameless(5.0), nameless(6.0)])["requests"], 2);
    // From one day to the next one, and in another model.
    let world = World::new();
    let midnight = 14.0 * 3600.0;
    let last = with_model(says(midnight + 5.0, "msg_1"), "claude-haiku-9");
    world.session(SHOP, FIRST, &[person(midnight - 10.0, "go"), says(midnight - 5.0, "msg_1"), last]);
    let keys = |by: &str| world.json(&["cost", "--by", by]).iter().map(|one| one["key"].clone()).collect::<Vec<_>>();
    assert_eq!((keys("day"), keys("model")), (vec![json!("2026-12-01")], vec![json!("claude-haiku-9")]));
}

#[test]
fn the_use_of_a_tool_is_one_in_however_many_lines_it_is() {
    let again = with(uses(6.0, "msg_1", "Bash", "toolu_1"), json!({ "uuid": "other" }));
    let one = shown(&[person(0.0, "go"), uses(5.0, "msg_1", "Bash", "toolu_1"), again, result(8.0, "toolu_1")]);
    assert_eq!(pick(&one["by_tool"][0], &["calls", "unfinished", "total_ms"]), [1, 0, 3000]);
}

#[test]
fn whoever_launched_an_agent_waits_for_it_with_any_tool() {
    let world = World::new();
    let main =
        [person(0.0, "go"), uses(5.0, "msg_1", "Skill", "toolu_s"), result(40.0, "toolu_s"), says(41.0, "msg_2")];
    world.session(SHOP, FIRST, &main);
    // Both end at once, and then the first one has the wait.
    for (id, call) in [("a1", "toolu_s"), ("b2", "toolu_none")] {
        let lines = [task(5.0, "x"), says(40.0, &format!("msg_{id}"))];
        world.agent(FIRST, id, Some(about("Explore", "look", call)), &lines);
    }
    let one = world.one(&["show", FIRST]);
    let waited: Vec<_> = one["by_agent"].as_array().unwrap().iter().map(|agent| agent["path_ms"].clone()).collect();
    assert_eq!(waited, [6000, 35_000, 0]);
    // The longest wait is the first one that a person reads.
    let text = world.say(&["show", FIRST]);
    let table = text.split("Who the end waited for").nth(1).unwrap();
    assert!(table.find("a1").unwrap() < table.find("main").unwrap(), "{table}");
}

#[test]
fn a_tool_that_never_ends_has_no_time() {
    let world = World::new();
    world.session(SHOP, FIRST, &[person(0.0, "go"), uses(5.0, "msg_1", "Bash", "toolu_1")]);
    let text = world.say(&["show", FIRST]);
    let row = text.lines().find(|line| line.trim_start().starts_with("Bash")).unwrap();
    assert_eq!(row.split_whitespace().collect::<Vec<_>>(), ["Bash", "1", "0", "1", "unknown", "unknown", "unknown"]);
}

#[test]
fn a_round_has_what_comes_behind_its_message_and_ends_after_it_begins() {
    // The clock goes back between the message and its answer.
    let one = shown(&[person(0.0, "go"), says(5.0, "msg_1"), person(100.0, "more"), says(50.0, "msg_2")]);
    let requests: Vec<_> = one["by_round"].as_array().unwrap().iter().map(|round| round["requests"].clone()).collect();
    assert_eq!(requests, [1, 1]);
    let one = shown(&[person(0.0, "go"), says(5.0, "msg_1"), person(100.0, "more")]);
    assert_eq!(pick(&one["by_round"][1], &["started", "ended"]), [at(100.0), at(100.0)]);
}

#[test]
fn an_agent_that_never_did_anything_does_not_make_the_session_longer() {
    let world = World::new();
    world.session(SHOP, FIRST, &[person(0.0, "go"), says(5.0, "msg_1")]);
    world.agent(FIRST, "a1", None, &[task(50.0, "look")]);
    let one = world.one(&["show", FIRST]);
    assert_eq!(pick(&one, &["ended", "elapsed_ms", "agents"]), [json!(at(5.0)), json!(5000), json!(1)]);
}

#[test]
fn the_session_that_began_last_goes_first_and_one_without_an_answer_has_its_day() {
    let world = World::new();
    world.session(SHOP, FIRST, &[person(0.0, "go"), says(1000.0, "msg_1")]);
    world.session(SHOP, SECOND, &[person(10.0, "go")]);
    let list = |more: &[&str]| {
        let all = world.json(&[&["list"], more].concat());
        all.iter().map(|one| one["session"].clone()).collect::<Vec<_>>()
    };
    assert_eq!(list(&[]), [SECOND, FIRST]);
    assert_eq!(list(&["--since", "2026-12-01", "--until", "2026-12-01"]), [SECOND, FIRST]);
    assert!(list(&["--since", "2026-12-02"]).is_empty());
}

#[test]
fn of_two_that_cost_the_same_the_one_with_more_tokens_goes_first() {
    let world = World::new();
    let large = answer(6.0, "msg_2", [5000, 1, 0, 0, 0], json!({ "type": "text", "text": "x" }));
    let lines = [person(0.0, "go"), with_model(says(5.0, "msg_1"), "acme-one"), with_model(large, "acme-two")];
    world.session(SHOP, FIRST, &lines);
    let keys: Vec<_> = world.json(&["cost", "--by", "model"]).iter().map(|one| one["key"].clone()).collect();
    assert_eq!(keys, ["acme-two", "acme-one"]);
}

#[test]
fn what_is_not_a_file_is_not_opened_and_of_its_session_nothing_is_said() {
    let world = World::new();
    world.session(SHOP, SECOND, &[person(0.0, "go"), says(5.0, "msg_1")]);
    // Whoever opens it waits until somebody writes in it, and nobody does.
    let pipe = world.projects().join(SHOP).join(format!("{FIRST}.jsonl"));
    assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
    let (out, err) = both(&world.run(&["list", "--json"]));
    assert!(out.lines().count() == 1 && err.contains("cannot be read"), "{out}{err}");
    let output = world.run(&["show", FIRST, "--json"]);
    assert_eq!((output.status.code(), both(&output).0.as_str()), (Some(2), ""));
}
