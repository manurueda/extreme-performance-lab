//! What the program answers about sessions that are made up here, where every number can be worked out by hand.

mod common;

use common::*;
use serde_json::{Value, json};

fn ids(all: &[Value]) -> Vec<&str> {
    all.iter().map(|one| one["session"].as_str().unwrap()).collect()
}

fn close(value: &Value, dollars: f64) {
    let value = value.as_f64().unwrap_or_else(|| panic!("{value} is not {dollars}"));
    assert!((value - dollars).abs() < 1e-9, "{value} is not {dollars}");
}

#[test]
fn a_session_says_what_it_took_and_what_it_cost() {
    let world = World::new();
    shop(&world);
    let one = world.one(&["list"]);
    assert_eq!(one["session"], FIRST);
    assert_eq!(one["project"], "shop");
    assert_eq!(one["started"], "2026-12-01T10:00:00.000Z");
    assert_eq!(one["ended"], "2026-12-01T10:03:30.000Z");
    let names = ["elapsed_ms", "working_ms", "waiting_ms", "rounds", "agents", "requests", "broken_lines"];
    assert_eq!(pick(&one, &names), [210_000, 100_000, 110_000, 2, 3, 9, 0]);
    let tokens = json!({ "input": 180, "output": 208, "cache_read": 3000, "cache_write_5m": 40, "cache_write_1h": 50 });
    assert_eq!(one["tokens"], tokens);
    close(&one["cost_usd"], 0.005_984);
    close(&one["cost_known_usd"], 0.005_984);
    assert_eq!(one["no_price"], json!([]));
}

#[test]
fn a_session_is_shown_round_by_round_and_agent_by_agent() {
    let world = World::new();
    shop(&world);
    let one = world.one(&["show", "5f3c"]);
    assert_eq!(pick(&one, &["session", "working_ms", "requests"]), [json!(FIRST), json!(100_000), json!(9)]);

    let rounds = one["by_round"].as_array().unwrap();
    let names = ["n", "started", "ended", "working_ms", "requests"];
    let first = [json!(1), json!(at(0.0)), json!(at(200.0)), json!(90_000), json!(8)];
    let second = [json!(2), json!(at(200.0)), json!(at(210.0)), json!(10_000), json!(1)];
    assert_eq!([pick(&rounds[0], &names), pick(&rounds[1], &names)], [first, second]);
    close(&rounds[0]["cost_usd"], 0.005_924);
    close(&rounds[1]["cost_usd"], 0.000_06);

    let agents = one["by_agent"].as_array().unwrap();
    let names = ["agent", "name", "type", "parent", "effort", "started", "ended"];
    let who: Vec<_> = agents.iter().map(|agent| pick(agent, &names)).collect();
    let said = |values: Value| values.as_array().unwrap().clone();
    assert_eq!(
        who,
        [
            said(json!(["main", null, "main", null, "medium", at(0.0), at(210.0)])),
            said(json!(["a1", "Look for the slow test", "general-purpose", "main", "medium", at(10.0), at(40.0)])),
            said(json!(["b2", "Read the old notes", "Explore", "main", "medium", at(10.0), at(70.0)])),
            said(json!(["c3", "Count the tests", "Explore", "b2", "medium", at(20.0), at(50.0)])),
        ]
    );
    let names = ["stretches", "working_ms", "requests", "tools"];
    let did: Vec<_> = agents.iter().map(|agent| pick(agent, &names)).collect();
    assert_eq!(
        did,
        [
            said(json!([2, 100_000, 4, 3])),
            said(json!([1, 30_000, 2, 1])),
            said(json!([1, 60_000, 2, 1])),
            said(json!([1, 30_000, 1, 0])),
        ]
    );
    assert_eq!(agents[2]["models"], json!(["claude-haiku-9"]));
    close(&agents[2]["cost_usd"], 0.000_024);
    assert_eq!(agents[1]["tokens"]["input"], 20);
}

#[test]
fn the_time_of_the_tools_goes_from_the_use_to_the_result() {
    let world = World::new();
    shop(&world);
    world.agent(FIRST, "d4", None, &[task(20.0, "more"), uses(21.0, "msg_d1", "Bash", "toolu_never")]);
    let one = world.one(&["show", FIRST]);
    let names = ["tool", "calls", "failed", "unfinished", "total_ms", "longest_ms"];
    let tools: Vec<_> = one["by_tool"].as_array().unwrap().iter().map(|tool| pick(tool, &names)).collect();
    let said = |values: Value| values.as_array().unwrap().clone();
    assert_eq!(
        tools,
        [said(json!(["Agent", 3, 0, 0, 125_000, 60_000])), said(json!(["Bash", 3, 1, 1, 18_000, 10_000]))]
    );
}

#[test]
fn it_says_how_many_worked_at_once_and_who_the_end_waited_for() {
    let world = World::new();
    shop(&world);
    let one = world.one(&["show", FIRST]);
    assert_eq!(one["at_once"]["most"], 4);
    assert_eq!(one["at_once"]["ms"], json!({ "0": 110_000, "1": 40_000, "2": 20_000, "3": 20_000, "4": 20_000 }));
    let path: Vec<_> =
        one["path"].as_array().unwrap().iter().map(|piece| pick(piece, &["agent", "started", "ms"])).collect();
    let piece = |agent: &str, from: f64, ms: u64| vec![json!(agent), json!(at(from)), json!(ms)];
    assert_eq!(
        path,
        [
            piece("main", 0.0, 10_000),
            piece("b2", 10.0, 10_000),
            piece("c3", 20.0, 30_000),
            piece("b2", 50.0, 20_000),
            piece("main", 70.0, 20_000),
            piece("main", 200.0, 10_000),
        ]
    );
}

#[test]
fn who_works_behind_the_main_one_is_waited_for_only_when_it_has_nothing_to_do() {
    let world = World::new();
    let main = [
        person(0.0, "look at both"),
        uses(5.0, "msg_1", "Agent", "toolu_a"),
        result(6.0, "toolu_a"),
        uses(7.0, "msg_2", "Agent", "toolu_b"),
        result(8.0, "toolu_b"),
        uses(10.0, "msg_3", "Bash", "toolu_x"),
        result(20.0, "toolu_x"),
        says(25.0, "msg_4"),
        notice(40.0),
        says(45.0, "msg_5"),
        notice(60.0),
        says(70.0, "msg_6"),
    ];
    world.session(SHOP, FIRST, &main);
    world.agent(FIRST, "a1", Some(about("Explore", "one", "toolu_a")), &[task(5.0, "x"), says(40.0, "msg_a")]);
    world.agent(FIRST, "b2", Some(about("Explore", "two", "toolu_b")), &[task(7.0, "x"), says(60.0, "msg_b")]);
    let one = world.one(&["show", FIRST]);
    // A notice begins a stretch and not a round.
    assert_eq!(pick(&one, &["rounds", "working_ms", "waiting_ms"]), [1, 70_000, 0]);
    assert_eq!(one["by_agent"][0]["stretches"], 3);
    assert_eq!(one["by_agent"][0]["working_ms"], 40_000);
    let path: Vec<_> = one["path"].as_array().unwrap().iter().map(|piece| pick(piece, &["agent", "ms"])).collect();
    let piece = |agent: &str, ms: u64| vec![json!(agent), json!(ms)];
    assert_eq!(
        path,
        [piece("main", 25_000), piece("b2", 15_000), piece("main", 5000), piece("b2", 15_000), piece("main", 10_000)]
    );
}

#[test]
fn of_all_those_who_work_for_the_main_one_the_last_to_end_has_the_wait() {
    let world = World::new();
    let main = [
        person(0.0, "look at both"),
        uses(5.0, "msg_1", "Agent", "toolu_a"),
        result(6.0, "toolu_a"),
        uses(10.0, "msg_2", "Agent", "toolu_b"),
        result(50.0, "toolu_b"),
        says(55.0, "msg_3"),
        notice(90.0),
        says(95.0, "msg_4"),
    ];
    world.session(SHOP, FIRST, &main);
    world.agent(FIRST, "a1", Some(about("Explore", "one", "toolu_a")), &[task(5.0, "x"), says(90.0, "msg_a")]);
    world.agent(FIRST, "b2", Some(about("Explore", "two", "toolu_b")), &[task(10.0, "x"), says(50.0, "msg_b")]);
    let one = world.one(&["show", FIRST]);
    let path: Vec<_> = one["path"].as_array().unwrap().iter().map(|piece| pick(piece, &["agent", "ms"])).collect();
    let piece = |agent: &str, ms: u64| vec![json!(agent), json!(ms)];
    // It has called the second one, that ends before the first one. The end waits for that.
    assert_eq!(
        path,
        [piece("main", 10_000), piece("a1", 40_000), piece("main", 5000), piece("a1", 35_000), piece("main", 5000)]
    );
}

#[test]
fn an_agent_is_waited_for_if_whoever_launched_it_does_not_let_it_go_on_behind() {
    // The main one launches it at 10, and a slow tool too if there is `another`. It has the answers at once, and works 5
    // seconds more. This is who the end waited for, and for how many seconds.
    let path = |behind: Value, another: bool, answered: f64, ended: f64| {
        let world = World::new();
        let mut launch = uses(10.0, "msg_1", "Agent", "toolu_a");
        launch["message"]["content"][0]["input"] = json!({ "prompt": "look", "run_in_background": behind });
        let mut answers = result(answered, "toolu_a");
        let mut lines = vec![person(0.0, "go"), launch];
        if another {
            lines.push(uses(10.0, "msg_1", "WebFetch", "toolu_x"));
            let more = result(answered, "toolu_x")["message"]["content"][0].clone();
            answers["message"]["content"].as_array_mut().unwrap().push(more);
        }
        lines.extend([answers, says(answered + 5.0, "msg_2")]);
        world.session(SHOP, FIRST, &lines);
        world.agent(FIRST, "a1", Some(about("Explore", "x", "toolu_a")), &[task(10.0, "x"), says(ended, "msg_a")]);
        let one = world.one(&["show", FIRST]);
        let piece = |piece: &Value| (piece["agent"].as_str().unwrap().to_owned(), piece["ms"].as_u64().unwrap());
        one["path"].as_array().unwrap().iter().map(piece).collect::<Vec<_>>()
    };
    let all = |pieces: &[(&str, u64)]| pieces.iter().map(|&(who, ms)| (who.to_owned(), ms)).collect::<Vec<_>>();
    // It goes on behind and ends before the slow tool, for which the main one waits.
    assert_eq!(path(json!(true), true, 46.0, 26.0), all(&[("main", 51_000)]));
    assert_eq!(path(json!(true), false, 10.1, 60.0), all(&[("main", 15_100), ("a1", 44_900)]));
    // The person sent it behind when the main one had waited for a minute. Whether anybody says that it waits or not, it did.
    let later = [("main", 10_000), ("a1", 60_000), ("main", 5000), ("a1", 234_000)];
    assert_eq!(path(json!(false), false, 70.0, 309.0), all(&later));
    assert_eq!(path(json!(null), false, 70.0, 309.0), all(&later));
    assert_eq!(
        path(json!(false), true, 20.0, 100.0),
        all(&[("main", 10_000), ("a1", 10_000), ("main", 5000), ("a1", 75_000)])
    );
    // Nobody says it, and it goes on for longer after an answer that came at once, or that a slow tool may have held back.
    assert_eq!(path(json!(null), false, 10.1, 60.0), all(&[("main", 15_100), ("a1", 44_900)]));
    assert_eq!(path(json!(null), true, 20.0, 100.0), all(&[("main", 25_000), ("a1", 75_000)]));
}

#[test]
fn a_message_in_the_middle_does_not_end_a_wait_and_an_answer_that_never_comes_does() {
    let world = World::new();
    let main = [
        person(0.0, "look"),
        uses(10.0, "msg_1", "Agent", "toolu_a"),
        with(person(50.0, "and hurry"), json!({ "promptSource": "queued" })),
        result(100.0, "toolu_a"),
        uses(110.0, "msg_2", "Agent", "toolu_b"),
        person(150.0, "stop that"),
        uses(160.0, "msg_3", "Agent", "toolu_c"),
        result(161.0, "toolu_c"),
        uses(165.0, "msg_4", "Bash", "toolu_x"),
        result(190.0, "toolu_x"),
    ];
    world.session(SHOP, FIRST, &main);
    let agent = |id: &str, call: &str, from: f64, to: f64| {
        let lines = [task(from, "x"), says(to, &format!("msg_{id}"))];
        world.agent(FIRST, id, Some(about("Explore", "one", call)), &lines);
    };
    agent("a1", "toolu_a", 10.0, 100.0);
    agent("b2", "toolu_b", 110.0, 150.0);
    agent("c3", "toolu_c", 160.0, 200.0);
    let one = world.one(&["show", FIRST]);
    let path: Vec<_> = one["path"].as_array().unwrap().iter().map(|piece| pick(piece, &["agent", "ms"])).collect();
    let piece = |agent: &str, ms: u64| vec![json!(agent), json!(ms)];
    // The main one ended its first stretch when it launched the first one, and its second one when it launched the second.
    assert_eq!(
        path,
        [
            piece("main", 10_000),
            piece("a1", 90_000),
            piece("main", 10_000),
            piece("b2", 40_000),
            piece("main", 40_000),
            piece("c3", 10_000)
        ]
    );
}

#[test]
fn only_what_is_for_an_agent_begins_a_stretch() {
    let words = |text: &str| json!({ "role": "user", "content": text });
    let listed = |text: &str| json!({ "role": "user", "content": [{ "type": "text", "text": text }] });
    // Each one comes at second 100, with an answer at 110. If it begins nothing, the stretch goes on from 0 to 110.
    let nothing = [
        ("what the program writes", json!({ "isMeta": true, "message": words("a reminder") })),
        ("a summary", json!({ "isCompactSummary": true, "promptSource": "typed", "message": words("before") })),
        ("a command", json!({ "message": words("<command-name>/model</command-name>") })),
        ("what a command prints", json!({ "message": words("<local-command-stdout>ok</local-command-stdout>") })),
        ("what a command warns", json!({ "message": words("<local-command-caveat>x</local-command-caveat>") })),
        ("what is typed by the program", json!({ "isMeta": true, "promptSource": "typed", "message": words("x") })),
        (
            "a notice of the program",
            json!({ "isMeta": true, "promptSource": "system", "origin": { "kind": "task-notification" }, "message": words("x") }),
        ),
        ("who interrupts", json!({ "promptSource": "typed", "message": listed("[Request interrupted by user]") })),
        ("another kind of line", json!({ "type": "attachment", "message": words("a file") })),
        (
            "a command of a person",
            json!({ "origin": { "kind": "human" }, "message": words("<command-name>/model</command-name>") }),
        ),
        (
            "what it warns",
            json!({ "origin": { "kind": "human" }, "message": words("<local-command-caveat>x</local-command-caveat>") }),
        ),
        (
            "what it prints",
            json!({ "origin": { "kind": "human" }, "message": words("<bash-stdout>a file</bash-stdout>") }),
        ),
        ("what says nothing of itself", json!({ "message": words("more") })),
    ];
    for (what, more) in nothing {
        let world = World::new();
        let lines = [person(0.0, "go"), says(10.0, "msg_1"), line("user", 100.0, more), says(110.0, "msg_2")];
        world.session(SHOP, FIRST, &lines);
        let one = world.one(&["show", FIRST]);
        assert_eq!(pick(&one, &["rounds", "working_ms"]), [1, 110_000], "{what}");
        assert_eq!(one["by_agent"][0]["stretches"], 1, "{what}");
    }
    let something = [
        ("what is typed", 2, json!({ "promptSource": "typed", "message": words("more") })),
        ("what waited in the queue", 2, json!({ "promptSource": "queued", "message": listed("more") })),
        ("what a program asks", 2, json!({ "promptSource": "sdk", "message": words("more") })),
        (
            "what a person says in a way that is not written",
            2,
            json!({ "origin": { "kind": "human" }, "message": words("x") }),
        ),
        ("what comes from a place that nobody knows", 1, json!({ "promptSource": "timer", "message": words("more") })),
        ("what was proposed", 2, json!({ "promptSource": "suggestion_accepted", "message": words("more") })),
        (
            "a command for Claude",
            2,
            json!({ "origin": { "kind": "human" }, "message": words("<command-message>tidy</command-message>") }),
        ),
        ("another session", 1, json!({ "isMeta": true, "origin": { "kind": "peer" }, "message": words("hello") })),
        (
            "what somebody typed in another session",
            1,
            json!({ "promptSource": "typed", "origin": { "kind": "peer" }, "message": words("hello") }),
        ),
        (
            "a notice",
            1,
            json!({ "promptSource": "system", "origin": { "kind": "task-notification" }, "message": words("done") }),
        ),
    ];
    // By hand, and what it printed after that.
    let by_hand = |more: &[Value]| {
        let world = World::new();
        let before = [person(0.0, "go"), says(10.0, "msg_1"), uses(11.0, "msg_1", "Bash", "toolu_1")];
        let command = [line("user", 100.0, json!({ "message": words("<bash-input>ls</bash-input>") }))];
        let printed = [line("user", 101.0, json!({ "message": words("<bash-stdout>a file</bash-stdout>") }))];
        world.session(SHOP, FIRST, &[&before[..], &command, &printed, more].concat());
        let one = world.one(&["show", FIRST]);
        [one["rounds"].clone(), one["working_ms"].clone(), one["by_agent"][0]["stretches"].clone()]
    };
    assert_eq!(by_hand(&[says(110.0, "msg_2")]), [2, 21_000, 2]);
    assert_eq!(by_hand(&[]), [1, 11_000, 1], "nobody answered");
    assert_eq!(by_hand(&[person(105.0, "more"), says(110.0, "msg_2")]), [2, 16_000, 2]);
    assert_eq!(by_hand(&[result(105.0, "toolu_1"), says(110.0, "msg_2")]), [1, 110_000, 1], "in the middle");
    for (what, rounds, more) in something {
        let world = World::new();
        let lines = [person(0.0, "go"), says(10.0, "msg_1"), line("user", 100.0, more), says(110.0, "msg_2")];
        world.session(SHOP, FIRST, &lines);
        let one = world.one(&["show", FIRST]);
        assert_eq!(pick(&one, &["rounds", "working_ms"]), [rounds, 20_000], "{what}");
        assert_eq!(one["by_agent"][0]["stretches"], 2, "{what}");
    }
}

#[test]
fn a_subagent_has_messages_of_its_own() {
    let words = |text: &str| json!({ "role": "user", "content": text });
    let listed = |text: &str| json!({ "role": "user", "content": [{ "type": "text", "text": text }] });
    let all = [
        ("what somebody says to it later", 2, json!({ "isMeta": true, "message": words("go on") })),
        ("the same, in a list", 2, json!({ "isMeta": true, "message": listed("go on") })),
        ("another agent", 2, json!({ "origin": { "kind": "peer" }, "message": words("hello") })),
        ("what is typed for it", 2, json!({ "promptSource": "typed", "message": words("more") })),
        (
            "a notice",
            2,
            json!({ "promptSource": "system", "origin": { "kind": "task-notification" }, "message": words("done") }),
        ),
        ("a text of nobody", 1, json!({ "message": words("a reminder") })),
        ("that an answer was cut", 1, json!({ "isMeta": true, "turnCompanion": true, "message": words("again") })),
        ("what a skill says", 1, json!({ "isMeta": true, "sourceToolUseID": "toolu_1", "message": listed("tidy up") })),
        ("a command", 1, json!({ "isMeta": true, "message": words("<command-name>/model</command-name>") })),
        ("a summary", 1, json!({ "isCompactSummary": true, "isMeta": true, "message": words("before") })),
        ("who interrupts", 1, json!({ "isMeta": true, "message": listed("[Request interrupted by user]") })),
        ("nothing", 1, json!({ "isMeta": true, "message": { "role": "user", "content": [] } })),
    ];
    for (what, stretches, more) in all {
        let world = World::new();
        world.session(SHOP, FIRST, &[person(0.0, "go"), says(1.0, "msg_1")]);
        let lines = [task(0.0, "look"), says(10.0, "msg_a"), line("user", 100.0, more), says(110.0, "msg_b")];
        world.agent(FIRST, "a1", None, &lines);
        let one = world.one(&["show", FIRST]);
        let working = if stretches == 2 { 20_000 } else { 110_000 };
        assert_eq!(pick(&one["by_agent"][1], &["stretches", "working_ms"]), [stretches, working], "{what}");
        assert_eq!(one["rounds"], 1, "{what}");
    }
}

/// What came while an agent was at work. It has the time when somebody said it.
fn queued(seconds: f64, mode: &str, more: Value) -> Value {
    let mut one = json!({ "type": "queued_command", "prompt": "more", "commandMode": mode });
    merge(&mut one, more);
    line("attachment", seconds, json!({ "attachment": one }))
}

#[test]
fn what_a_person_says_while_claude_works_begins_a_round() {
    let world = World::new();
    let shown = |middle: &[Value]| {
        let before = [person(0.0, "go"), uses(5.0, "msg_1", "Bash", "toolu_1"), result(20.0, "toolu_1")];
        world.session(SHOP, FIRST, &[&before[..], middle, &[says(25.0, "msg_2")]].concat());
        let one = world.one(&["show", FIRST]);
        // Whatever comes, it works all the time.
        assert_eq!(pick(&one, &["working_ms", "elapsed_ms", "requests"]), [25_000, 25_000, 2], "{middle:?}");
        let rounds = one["by_round"].as_array().unwrap();
        let rounds: Vec<_> = rounds.iter().map(|round| json!(pick(round, &["working_ms", "requests"]))).collect();
        (rounds, one["by_agent"][0]["stretches"].clone())
    };
    let more = queued(8.0, "prompt", json!({}));
    let two = (vec![json!([8000, 1]), json!([17_000, 1])], json!(2));
    assert_eq!(shown(std::slice::from_ref(&more)), two);
    assert_eq!(shown(&[more.clone(), more]), two, "the same line twice");
    assert_eq!(shown(&[queued(8.0, "prompt", json!({ "origin": { "kind": "human" } }))]), two);
    // After the last thing that it did.
    assert_eq!(shown(&[queued(21.0, "prompt", json!({}))]), (vec![json!([21_000, 1]), json!([4000, 1])], json!(2)));
    // Of somebody else, and what is for nobody.
    let one = |stretches: u64| (vec![json!([25_000, 2])], json!(stretches));
    assert_eq!(shown(&[queued(8.0, "task-notification", json!({}))]), one(2));
    assert_eq!(shown(&[queued(8.0, "prompt", json!({ "origin": { "kind": "peer" } }))]), one(2));
    assert_eq!(shown(&[queued(8.0, "bash", json!({}))]), one(1));
    assert_eq!(shown(&[queued(8.0, "prompt", json!({ "type": "a file" }))]), one(1));
}

#[test]
fn what_is_known_of_each_agent_comes_from_whoever_says_it() {
    let world = World::new();
    let effort = |line: Value, effort: Value| with(line, json!({ "effort": effort }));
    let main = [
        person(0.0, "go"),
        uses(5.0, "msg_1", "Task", "toolu_z"),
        result(60.0, "toolu_z"),
        effort(says(61.0, "msg_2"), json!("high")),
    ];
    world.session(SHOP, FIRST, &main);
    // The lines say the effort better than the file next to them.
    let first = [
        task(5.0, "x"),
        effort(uses(10.0, "msg_z1", "Agent", "toolu_a"), json!("max")),
        result(50.0, "toolu_a"),
        effort(says(60.0, "msg_z2"), json!("low")),
    ];
    world.agent(FIRST, "z1", Some(about("Explore", "the first one", "toolu_z")), &first);
    // It does not say who launched it, and the lines of that one do. Nobody says what for.
    let second = json!({ "agentType": "Plan", "toolUseId": "toolu_a", "spawnDepth": 2, "effort": "max" });
    world.agent(FIRST, "a2", Some(second), &[task(10.0, "x"), effort(says(50.0, "msg_a"), Value::Null)]);
    // It is not of the main one, and nobody says of whom. An answer that it has copied is not its own.
    let copied = with_model(says(61.0, "msg_2"), "claude-haiku-9");
    let third = [task(20.0, "x"), says(30.0, "msg_b"), with(copied, json!({ "timestamp": at(30.0), "uuid": "other" }))];
    world.agent(FIRST, "b3", Some(json!({ "description": "lost", "spawnDepth": 3 })), &third);
    let one = world.one(&["show", FIRST]);
    let names = [
        "agent",
        "name",
        "type",
        "parent",
        "effort",
        "models",
        "started",
        "ended",
        "stretches",
        "working_ms",
        "path_ms",
        "requests",
        "tools",
    ];
    let agents: Vec<_> = one["by_agent"].as_array().unwrap().iter().map(|agent| json!(pick(agent, &names))).collect();
    let opus = json!(["claude-opus-5-6"]);
    assert_eq!(
        agents,
        [
            json!(["main", null, "main", null, "high", opus, at(0.0), at(61.0), 1, 61_000, 6000, 2, 1]),
            json!(["z1", "the first one", "Explore", "main", "low", opus, at(5.0), at(60.0), 1, 55_000, 15_000, 2, 1]),
            json!(["a2", null, "Plan", "z1", "max", opus, at(10.0), at(50.0), 1, 40_000, 40_000, 1, 0]),
            json!(["b3", "lost", null, null, "medium", opus, at(20.0), at(30.0), 1, 10_000, 0, 1, 0]),
        ]
    );
}

#[test]
fn a_tool_that_launches_agents_is_known_by_its_name() {
    for tool in ["Agent", "Task"] {
        let world = World::new();
        let main =
            [person(0.0, "go"), uses(5.0, "msg_1", tool, "toolu_1"), result(50.0, "toolu_1"), says(51.0, "msg_2")];
        world.session(SHOP, FIRST, &main);
        // This one does not say which use of a tool launched it.
        world.agent(FIRST, "a1", Some(json!({ "description": "look" })), &[task(5.0, "x"), says(50.0, "msg_a")]);
        let one = world.one(&["show", FIRST]);
        assert_eq!((&one["by_agent"][0]["path_ms"], &one["by_agent"][1]["path_ms"]), (&json!(6000), &json!(45_000)));
    }
}

#[test]
fn a_message_that_starts_nothing_is_a_round_and_not_a_stretch() {
    let world = World::new();
    let stopped = json!({ "message": { "role": "user", "content": [{ "type": "text", "text": "[Request interrupted by user]" }] } });
    let lines = [
        person(0.0, "go"),
        says(10.0, "msg_1"),
        person(50.0, "no"),
        line("user", 51.0, stopped),
        person(60.0, "that other thing"),
        says(70.0, "msg_2"),
    ];
    world.session(SHOP, FIRST, &lines);
    let one = world.one(&["show", FIRST]);
    assert_eq!(pick(&one, &["rounds", "working_ms", "elapsed_ms"]), [3, 20_000, 70_000]);
    assert_eq!(one["by_agent"][0]["stretches"], 2);
    let worked: Vec<_> = one["by_round"].as_array().unwrap().iter().map(|round| &round["working_ms"]).collect();
    assert_eq!(worked, [10_000, 0, 10_000]);
}

#[test]
fn a_subagent_that_gets_another_message_works_again() {
    let world = World::new();
    world.session(SHOP, FIRST, &[person(0.0, "go"), says(10.0, "msg_1")]);
    let again = with(task(3600.0, "and that"), json!({ "isMeta": true, "origin": { "kind": "peer" } }));
    let later = with(task(7200.0, "one more"), json!({ "isMeta": true }));
    let lines = [task(5.0, "x"), says(20.0, "msg_a"), again, says(3610.0, "msg_b"), later, says(7205.0, "msg_c")];
    world.agent(FIRST, "a1", None, &lines);
    let one = world.one(&["show", FIRST]);
    assert_eq!(pick(&one, &["elapsed_ms", "working_ms"]), [7_205_000, 35_000]);
    assert_eq!(pick(&one["by_agent"][1], &["stretches", "working_ms"]), [3, 30_000]);
    // Nobody says who launched it, and that is not the same as the main one.
    assert_eq!(pick(&one["by_agent"][1], &["name", "type", "parent"]), [Value::Null, Value::Null, Value::Null]);
}

#[test]
fn an_answer_in_many_lines_and_files_is_one_request() {
    let world = World::new();
    let text = json!({ "type": "text", "text": "x" });
    let error = with_model(says(30.0, "msg_error"), "<synthetic>");
    let lines = [
        person(0.0, "go"),
        answer(5.0, "msg_1", [1, 1, 0, 0, 0], text.clone()),
        answer(6.0, "msg_1", [10, 20, 0, 0, 0], text),
        with(error, json!({ "isApiErrorMessage": true })),
    ];
    world.session(SHOP, FIRST, &lines);
    world.agent(FIRST, "a1", None, &[task(5.0, "x"), says(6.0, "msg_1"), says(9.0, "msg_2")]);
    let one = world.one(&["show", FIRST]);
    assert_eq!(pick(&one, &["requests", "working_ms"]), [2, 30_000]);
    // If the lines do not say the same, the last one counts.
    assert_eq!(pick(&one["tokens"], &["input", "output"]), [20, 21]);
    assert_eq!(pick(&one["by_agent"][1], &["requests"]), [1]);
    assert_eq!(one["no_price"], json!([]));
}

#[test]
fn a_subagent_that_begins_with_a_copy_of_the_main_one_has_not_done_that() {
    let world = World::new();
    let before = [
        person(0.0, "go"),
        uses(1.0, "msg_1", "Bash", "toolu_1"),
        result(4.0, "toolu_1"),
        uses(10.0, "msg_2", "Agent", "toolu_a"),
    ];
    let after = [result(40.0, "toolu_a"), says(41.0, "msg_3")];
    world.session(SHOP, FIRST, &[&before[..], &after].concat());
    let copy = before.map(|line| with(line, json!({ "isSidechain": true, "agentId": "a1" })));
    let own =
        [task(10.0, "look"), uses(12.0, "msg_a", "Read", "toolu_y"), result(13.0, "toolu_y"), says(39.0, "msg_b")];
    world.agent(FIRST, "a1", Some(about("fork", "look", "toolu_a")), &[&copy[..], &own].concat());
    let one = world.one(&["show", FIRST]);
    let agent = &one["by_agent"][1];
    assert_eq!(
        pick(agent, &["started", "stretches", "working_ms", "requests", "tools"]),
        [json!(at(10.0)), json!(1), json!(29_000), json!(2), json!(1)]
    );
    let tools: Vec<_> = one["by_tool"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| pick(tool, &["tool", "calls", "unfinished", "total_ms"]))
        .collect();
    let tool = |name: &str, ms: u64| vec![json!(name), json!(1), json!(0), json!(ms)];
    assert_eq!(tools, [tool("Agent", 30_000), tool("Bash", 3000), tool("Read", 1000)]);
}

#[test]
fn an_agent_that_is_a_copy_of_whoever_launched_it_is_born_with_the_answer_to_that() {
    let world = World::new();
    let agents = [uses(10.0, "msg_2", "Agent", "toolu_a"), uses(20.0, "msg_b", "Agent", "toolu_b")];
    let [first, second] = agents.clone().map(|line| with(line, json!({ "uuid": "copy", "isSidechain": true })));
    // Its task is in the same line as what the tool said there.
    let born = |seconds: f64, call: &str| {
        let result = json!({ "type": "tool_result", "tool_use_id": call, "content": "it has begun" });
        let task = json!({ "type": "text", "text": "<fork-boilerplate>you are a copy</fork-boilerplate> look" });
        line("user", seconds, json!({ "message": { "role": "user", "content": [result, task] } }))
    };
    let [launch, again] = agents;
    world.session(SHOP, FIRST, &[person(0.0, "go"), launch, result(10.1, "toolu_a"), says(11.0, "msg_3")]);
    let lines =
        [first, born(10.0, "toolu_a"), says(12.0, "msg_a"), again, result(20.1, "toolu_b"), says(40.0, "msg_c")];
    world.agent(FIRST, "a1", Some(about("fork", "look", "toolu_a")), &lines);
    let lines = [second, born(20.0, "toolu_b"), uses(22.0, "msg_d", "Read", "toolu_y"), result(23.0, "toolu_y")];
    world.agent(FIRST, "a2", Some(about("fork", "look more", "toolu_b")), &lines);
    let one = world.one(&["show", FIRST]);
    let names = ["agent", "started", "stretches", "working_ms", "requests", "tools"];
    let agents: Vec<_> = one["by_agent"].as_array().unwrap().iter().map(|agent| json!(pick(agent, &names))).collect();
    assert_eq!(
        agents,
        [
            json!(["main", at(0.0), 1, 11_000, 2, 1]),
            json!(["a1", at(10.0), 1, 30_000, 3, 1]),
            json!(["a2", at(20.0), 1, 3000, 1, 1]),
        ]
    );
    let whole = pick(&one, &["requests", "untimed_requests", "working_ms", "waiting_ms"]);
    assert_eq!(whole, [6, 0, 40_000, 0]);
    let tools: Vec<_> = one["by_tool"].as_array().unwrap().iter().map(|tool| pick(tool, &["tool", "calls"])).collect();
    assert_eq!(tools, [[json!("Read"), json!(1)], [json!("Agent"), json!(2)]]);
}

#[test]
fn a_subagent_that_begins_with_a_copy_of_another_one_has_not_done_that() {
    let world = World::new();
    let main = [
        person(0.0, "go"),
        uses(1.0, "msg_1", "Agent", "toolu_b"),
        result(13.0, "toolu_b"),
        uses(14.0, "msg_2", "Agent", "toolu_a"),
        result(41.0, "toolu_a"),
        says(42.0, "msg_3"),
    ];
    world.session(SHOP, FIRST, &main);
    let one = [task(2.0, "x"), uses(6.0, "msg_b", "Bash", "toolu_1"), result(10.0, "toolu_1"), says(12.0, "msg_c")];
    let more = [task(20.0, "y"), uses(22.0, "msg_d", "Bash", "toolu_2"), result(32.0, "toolu_2"), says(40.0, "msg_e")];
    // The one that was launched first is the last one by its name.
    world.agent(FIRST, "b2", Some(about("Explore", "one", "toolu_b")), &one);
    world.agent(FIRST, "a1", Some(about("Explore", "two", "toolu_a")), &[&one[..], &more].concat());
    let show = world.one(&["show", FIRST]);
    let names = ["agent", "started", "stretches", "working_ms", "requests", "tools"];
    let agents: Vec<_> =
        show["by_agent"].as_array().unwrap()[1..].iter().map(|agent| json!(pick(agent, &names))).collect();
    assert_eq!(agents, [json!(["b2", at(2.0), 1, 10_000, 2, 1]), json!(["a1", at(20.0), 1, 20_000, 2, 1])]);
    let bash = show["by_tool"].as_array().unwrap().iter().find(|tool| tool["tool"] == "Bash").unwrap();
    assert_eq!(pick(bash, &["calls", "unfinished", "total_ms"]), [2, 0, 14_000]);
}

#[test]
fn the_same_line_twice_in_a_file_is_one() {
    let world = World::new();
    let lines = [person(0.0, "go"), uses(1.0, "msg_1", "Bash", "toolu_1"), result(4.0, "toolu_1"), says(5.0, "msg_2")];
    world.session(SHOP, FIRST, &[&lines[..], &lines].concat());
    let one = world.one(&["show", FIRST]);
    assert_eq!(pick(&one, &["rounds", "working_ms", "requests"]), [1, 5000, 2]);
    assert_eq!(pick(&one["by_tool"][0], &["calls", "total_ms"]), [1, 3000]);
}

#[test]
fn an_agent_whose_last_line_is_late_was_waited_for() {
    // The clock goes a bit back between the end of the agent and the answer to whoever called it.
    for end in [610.0, 610.001, 615.0] {
        let world = World::new();
        let main = [
            person(0.0, "go"),
            uses(10.0, "msg_1", "Agent", "toolu_a"),
            result(610.0, "toolu_a"),
            says(612.0, "msg_2"),
        ];
        world.session(SHOP, FIRST, &main);
        world.agent(FIRST, "a1", Some(about("Explore", "look", "toolu_a")), &[task(10.0, "x"), says(end, "msg_a")]);
        let one = world.one(&["show", FIRST]);
        assert_eq!(
            one["by_agent"][1]["path_ms"].as_u64().unwrap() / 1000,
            if end > 612.0 { 603 } else { 600 },
            "{end}"
        );
    }
}

#[test]
fn what_is_written_in_the_cache_is_for_five_minutes_if_nobody_says_more() {
    let world = World::new();
    let mut plain = says(5.0, "msg_1");
    plain["message"]["usage"] = json!({ "input_tokens": 1, "output_tokens": 2, "cache_creation_input_tokens": 700 });
    world.session(SHOP, FIRST, &[person(0.0, "go"), plain]);
    let one = world.one(&["list"]);
    let tokens = json!({ "input": 1, "output": 2, "cache_read": 0, "cache_write_5m": 700, "cache_write_1h": 0 });
    assert_eq!(one["tokens"], tokens);
    // If the parts do not add up to the whole, what is missing is for five minutes, and nothing that a part says is lost.
    for (whole, parts, written) in [(100, [30, 20], [80, 20]), (10, [30, 20], [30, 20])] {
        let mut odd = answer(5.0, "msg_1", [1, 2, 0, parts[0], parts[1]], json!({ "type": "text", "text": "x" }));
        odd["message"]["usage"]["cache_creation_input_tokens"] = json!(whole);
        world.session(SHOP, FIRST, &[person(0.0, "go"), odd]);
        assert_eq!(pick(&world.one(&["list"])["tokens"], &["cache_write_5m", "cache_write_1h"]), written);
    }
}

#[test]
fn a_clock_that_goes_back_takes_no_time_away() {
    let world = World::new();
    // Three seconds back between two lines, and then a whole hour between two rounds.
    let lines = [
        person(3600.0, "go"),
        uses(3605.0, "msg_1", "Bash", "toolu_1"),
        result(3602.0, "toolu_1"),
        says(3610.0, "msg_2"),
        person(20.0, "more"),
        says(50.0, "msg_3"),
    ];
    world.session(SHOP, FIRST, &lines);
    let one = world.one(&["show", FIRST]);
    assert_eq!(pick(&one, &["elapsed_ms", "working_ms", "waiting_ms"]), [3_590_000, 40_000, 3_550_000]);
    assert_eq!(pick(&one["by_tool"][0], &["total_ms", "longest_ms", "unfinished"]), [0, 0, 0]);
    let sum = |list: &str, name: &str| -> u64 {
        one[list].as_array().unwrap().iter().map(|part| part[name].as_u64().unwrap()).sum()
    };
    assert_eq!((sum("path", "ms"), sum("by_round", "working_ms"), sum("by_round", "requests")), (40_000, 40_000, 3));
}

#[test]
fn a_broken_line_is_counted_and_a_half_one_is_not() {
    let world = World::new();
    let whole = text(&[person(0.0, "go"), says(10.0, "msg_1")]);
    let last = says(20.0, "msg_2").to_string();
    let half = &last[..last.len() / 2];
    let file = format!("{whole}{{\"type\":\"assistant\", oh\n[1, 2]\n\n{half}");
    world.write(&format!("home/.claude/projects/{SHOP}/{FIRST}.jsonl"), &file);
    world.agent(FIRST, "a1", None, &[]);
    world.write(&format!("home/.claude/projects/{SHOP}/{FIRST}/subagents/agent-a1.jsonl"), "no\n");
    let one = world.one(&["list"]);
    assert_eq!(pick(&one, &["broken_lines", "requests", "working_ms"]), [3, 1, 10_000]);
    for arguments in [&["list"][..], &["show", FIRST], &["compare", FIRST, FIRST]] {
        assert!(world.say(arguments).contains("broken, and what they said"), "{arguments:?}");
    }
    // The same half is broken if somebody has gone on behind it. And whole, it counts also without the end of the line.
    let broken = format!("{whole}{half}\n");
    world.write(&format!("home/.claude/projects/{SHOP}/{FIRST}.jsonl"), &broken);
    assert_eq!(pick(&world.one(&["list"]), &["broken_lines", "requests"]), [2, 1]);
    world.write(&format!("home/.claude/projects/{SHOP}/{FIRST}.jsonl"), format!("{whole}{last}"));
    assert_eq!(pick(&world.one(&["list"]), &["broken_lines", "requests"]), [1, 2]);
}

#[test]
fn what_nobody_knows_yet_in_a_line_breaks_nothing() {
    let world = World::new();
    let lines = [
        json!({ "type": "summary", "summary": "x", "leafUuid": "y" }),
        json!({ "type": 7, "timestamp": 5, "message": "words", "origin": [1], "cwd": null }),
        json!({ "no": "type" }),
        with(person(0.0, "go"), json!({ "origin": "human", "isMeta": null, "more": { "deep": [[[]]] } })),
        line("system", 1.0, json!({ "message": ["a"], "subtype": "compact_boundary" })),
        with(says(10.0, "msg_1"), json!({ "effort": { "level": 3 } })),
        line("assistant", 12.0, json!({ "message": { "id": 3, "model": null, "content": 5, "usage": "none" } })),
        line("user", 13.0, json!({ "message": { "content": [null, 3, { "type": ["tool_result"] }] } })),
    ];
    world.session(SHOP, FIRST, &lines);
    let one = world.one(&["list"]);
    assert_eq!(pick(&one, &["broken_lines", "rounds", "working_ms"]), [0, 1, 12_000]);
    assert_eq!(one["tokens"]["input"], 10);
}

#[test]
fn a_file_that_cannot_be_read_is_said_and_the_others_are_read() {
    use std::os::unix::fs::PermissionsExt;
    let world = World::new();
    shop(&world);
    let closed = world.session(SHOP, SECOND, &[person(0.0, "go"), says(5.0, "msg_9")]);
    let shut = |path: &std::path::Path| std::fs::set_permissions(path, PermissionsExt::from_mode(0o000)).unwrap();
    shut(&closed);
    if std::fs::read(&closed).is_ok() {
        eprintln!("whoever runs this can read everything, so there is nothing to see");
        return;
    }
    let output = world.run(&["list", "--json"]);
    let (out, err) = both(&output);
    assert_eq!((output.status.code(), out.lines().count()), (Some(0), 1), "{err}");
    assert!(err.contains(SECOND) && err.contains("denied"), "{err}");
    // The one of an agent: the rest of its session is there.
    shut(&world.projects().join(SHOP).join(FIRST).join("subagents/agent-a1.jsonl"));
    let prices = world.path("prices.toml");
    let output = world.run(&["show", FIRST, "--json", "--prices", prices.to_str().unwrap()]);
    let (out, err) = both(&output);
    assert!(err.contains(FIRST) && err.contains("denied"), "{err}");
    let one: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(
        pick(&one, &["requests", "working_ms", "unread_files", "cost_usd"]),
        [json!(7), json!(100_000), json!(1), json!(null)]
    );
    // It is of one of the rounds, and nobody knows of which.
    assert_eq!(one["by_round"][0]["cost_usd"], json!(null));
    for text in [err, out] {
        assert!(!text.contains("home") && !text.contains(".claude"), "{text}");
    }
    // And that of a whole project.
    let project = world.session("-home-ana-tea", "other", &[person(0.0, "go")]).parent().unwrap().to_owned();
    shut(&project);
    let err = both(&world.run(&["list"])).1;
    std::fs::set_permissions(&project, PermissionsExt::from_mode(0o700)).unwrap();
    assert!(err.contains("the folder of a project cannot be read"), "{err}");
}

#[test]
fn what_a_file_that_is_not_there_would_say_is_unknown() {
    let world = World::new();
    shop(&world);
    std::fs::remove_file(world.projects().join(SHOP).join(format!("{FIRST}.jsonl"))).unwrap();
    let one = world.one(&["show", FIRST]);
    let unknown = pick(&one, &["elapsed_ms", "working_ms", "waiting_ms", "rounds", "cost_usd"]);
    assert_eq!((unknown, &one["unread_files"]), (vec![Value::Null; 5], &json!(1)));
    // Of the others all is known, and of the main one nothing.
    assert_eq!(pick(&one, &["agents", "requests"]), [3, 5]);
    close(&one["cost_known_usd"], 0.000_204);
    assert_eq!(pick(&one["by_agent"][0], &["working_ms", "cost_usd"]), vec![Value::Null; 2]);
    assert_eq!(one["by_agent"][1]["working_ms"], 30_000);
    // Without the time of the session there is nothing to share out.
    assert_eq!((&one["by_agent"][1]["path_ms"], &one["path"]), (&Value::Null, &json!([])));
    let text = world.say(&["list"]);
    assert!(text.contains("unknown") && text.contains("at least $0.0002") && text.contains("1 file"), "{text}");
    assert!(both(&world.run(&["list"])).1.contains("only the agents are left"));
    // The money that is missing is of its project, and of no other type of agent. It can be of any day and of any model.
    world.session(
        "-home-ana-tea",
        SECOND,
        &[with(person(0.0, "go"), json!({ "cwd": "/home/ana/tea" })), says(5.0, "msg_9")],
    );
    for (by, whole) in
        [("project", &["tea"][..]), ("agent", &["general-purpose", "Explore"]), ("day", &[]), ("model", &[])]
    {
        let groups = world.json(&["cost", "--by", by]);
        let known = groups.iter().filter(|one| !one["cost_usd"].is_null());
        let known: Vec<&str> = known.map(|one| one["key"].as_str().unwrap()).collect();
        assert_eq!(known, whole, "{by}: {groups:#?}");
        let text = columns(&world.say(&["cost", "--by", by]));
        let all = text.lines().find(|line| line.starts_with("all |")).unwrap();
        assert!(all.ends_with("| at least $0.0003") && text.contains("Without 1 file"), "{text}");
    }
}

/// A session and another one that goes on with it a day later, with a copy of its lines.
fn resumed(world: &World) {
    let old = [person(0.0, "go"), uses(5.0, "msg_1", "Bash", "toolu_1"), result(8.0, "toolu_1"), says(10.0, "msg_2")];
    world.session(SHOP, FIRST, &old);
    let copy = old.iter().map(|line| with(line.clone(), json!({ "sessionId": SECOND })));
    let day = 86_400.0;
    let new = [person(day, "go on"), says(day + 20.0, "msg_3")].map(|line| with(line, json!({ "sessionId": SECOND })));
    world.session(SHOP, SECOND, &copy.chain(new).collect::<Vec<_>>());
}

#[test]
fn what_is_in_two_sessions_is_added_up_once() {
    let world = World::new();
    resumed(&world);
    let list = world.json(&["list"]);
    assert_eq!(ids(&list), [SECOND, FIRST]);
    assert_eq!(pick(&list[0], &["requests", "rounds"]), [3, 2]);
    assert_eq!(pick(&list[1], &["requests", "rounds"]), [2, 1]);
    let one = world.one(&["cost", "--by", "project"]);
    assert_eq!(
        pick(&one, &["by", "key", "sessions", "requests"]),
        [json!("project"), json!("shop"), json!(2), json!(3)]
    );
    close(&one["cost_usd"], 0.000_18);
    let days = world.json(&["cost", "--by", "day"]);
    let said: Vec<_> = days.iter().map(|day| pick(day, &["key", "sessions", "requests"])).collect();
    // What was paid on the first day was paid in the first session.
    assert_eq!(said, [vec![json!("2026-12-01"), json!(1), json!(2)], vec![json!("2026-12-02"), json!(1), json!(1)],]);
    // If only one of them is asked for, all that is in it is there, as in the list.
    for arguments in [["--limit", "1"], ["--since", "2026-12-02"]] {
        let listed = world.one(&[&["list"][..], &arguments].concat());
        assert_eq!(pick(&listed, &["session", "requests"]), [json!(SECOND), json!(3)]);
    }
    assert_eq!(world.one(&["cost", "--by", "model", "--limit", "1"])["requests"], 3);
    assert_eq!(world.one(&["cost", "--by", "model", "--since", "2026-12-02"])["requests"], 1);
}

#[test]
fn a_session_that_goes_on_with_another_one_is_as_new_as_what_is_new_in_it() {
    let world = World::new();
    resumed(&world);
    // It begins after the first one and before somebody went on with that.
    world.session(SHOP, "between", &[person(600.0, "go"), says(700.0, "msg_b")]);
    assert_eq!(ids(&world.json(&["list"])), [SECOND, "between", FIRST]);
    assert_eq!(ids(&world.json(&["list", "--limit", "1"])), [SECOND]);
}

#[test]
fn money_is_added_up_by_what_somebody_asks() {
    let world = World::new();
    shop(&world);
    let elsewhere = json!({ "cwd": "/srv/ana/tea" });
    let lines = [person(90_000.0, "go"), says(90_010.0, "msg_t1")].map(|line| with(line, elsewhere.clone()));
    world.session("-srv-ana-tea", SECOND, &lines);
    let by = |what: &str| -> Vec<(String, u64, u64)> {
        let key = |one: &Value| {
            let number = |name: &str| one[name].as_u64().unwrap();
            assert_eq!(one["by"], what);
            (one["key"].as_str().unwrap().to_owned(), number("sessions"), number("requests"))
        };
        world.json(&["cost", "--by", what]).iter().map(key).collect()
    };
    let said = |key: &str, sessions, requests| (key.to_owned(), sessions, requests);
    assert_eq!(by("day"), [said("2026-12-01", 1, 9), said("2026-12-02", 1, 1)]);
    // The dearest goes first.
    assert_eq!(by("project"), [said("shop", 1, 9), said("tea", 1, 1)]);
    assert_eq!(by("model"), [said("claude-opus-5-6", 2, 8), said("claude-haiku-9", 1, 2)]);
    assert_eq!(by("agent"), [said("main", 2, 5), said("general-purpose", 1, 2), said("Explore", 1, 3)]);
    let models = world.json(&["cost", "--by", "model"]);
    close(&models[1]["cost_usd"], 0.000_024);
    assert_eq!(models[1]["tokens"]["input"], 20);
}

#[test]
fn sessions_are_chosen_by_project_by_day_and_by_how_many() {
    let world = World::new();
    let day = 86_400.0;
    let make = |name: &str, folder: &str, id: &str, from: f64, to: f64| {
        let lines = [
            person(from, "go"),
            says(from + 60.0, &format!("{id}-1")),
            person(to, "go"),
            says(to + 60.0, &format!("{id}-2")),
        ];
        world.session(folder, id, &lines.map(|line| with(line, json!({ "cwd": name }))));
    };
    make("/home/ana/shop", SHOP, "old", 0.0, 600.0);
    make("/home/ana/tea", "-home-ana-tea", "long", day, 3.0 * day);
    make("/home/ana/shop", SHOP, "new", 4.0 * day, 4.0 * day + 600.0);
    let list = |arguments: &[&str]| -> Vec<String> {
        ids(&world.json(&[&["list"], arguments].concat())).into_iter().map(str::to_owned).collect()
    };
    assert_eq!(list(&[]), ["new", "long", "old"]);
    assert_eq!(list(&["--limit", "2"]), ["new", "long"]);
    assert_eq!(list(&["--project", "SHO"]), ["new", "old"]);
    assert_eq!(list(&["--project", "shop", "--limit", "1"]), ["new"]);
    // The first and the last day are inside.
    assert_eq!(list(&["--since", "2026-12-05"]), ["new"]);
    assert_eq!(list(&["--until", "2026-12-01"]), ["old"]);
    assert_eq!(list(&["--since", "2026-12-01", "--until", "2026-12-02"]), ["long", "old"]);
    // Nobody worked in it on the third, and somebody did on the fourth.
    assert_eq!(list(&["--since", "2026-12-03", "--until", "2026-12-03"]), [""; 0]);
    assert_eq!(list(&["--since", "2026-12-04", "--until", "2026-12-04"]), ["long"]);
    assert_eq!(list(&["--since", "2026-12-01T10:05:00Z", "--until", "2026-12-01T12:00:00Z"]), ["old"]);
    assert_eq!(list(&["--since", "2026-12-05", "--until", "9999-12-31"]), ["new"]);
    // Money only counts on the days that were asked for.
    let cost = |arguments: &[&str]| -> Vec<(String, u64)> {
        let all = world.json(&[&["cost", "--by", "day"], arguments].concat());
        all.iter().map(|one| (one["key"].as_str().unwrap().to_owned(), one["requests"].as_u64().unwrap())).collect()
    };
    assert_eq!(cost(&["--since", "2026-12-04"]), [("2026-12-04".to_owned(), 1), ("2026-12-05".to_owned(), 2)]);
    assert_eq!(cost(&["--project", "tea", "--until", "2026-12-02"]), [("2026-12-02".to_owned(), 1)]);
    assert_eq!(cost(&["--limit", "1"]), [("2026-12-05".to_owned(), 2)]);
}

#[test]
fn a_day_when_something_was_asked_is_one_of_the_session() {
    let world = World::new();
    let day = 86_400.0;
    // Of the first day nobody knows how long it took, and of the second one somebody does.
    world.session(SHOP, FIRST, &[says(5.0, "msg_1"), says(9.0, "msg_2"), person(day, "go"), says(day + 5.0, "msg_3")]);
    let first = ["--since", "2026-12-01", "--until", "2026-12-01"];
    assert_eq!(ids(&world.json(&[&["list"][..], &first].concat())), [FIRST]);
    let cost = world.one(&[&["cost", "--by", "day"][..], &first].concat());
    assert_eq!(pick(&cost, &["key", "requests"]), [json!("2026-12-01"), json!(2)]);
    assert!(world.json(&["list", "--since", "2026-12-03"]).is_empty());
    // One of which nobody knows any time is of the days of what is written in it.
    world.session(SHOP, SECOND, &[says(3.0 * day, "msg_4"), says(3.0 * day + 5.0, "msg_5")]);
    assert_eq!(ids(&world.json(&["list", "--since", "2026-12-03"])), [SECOND]);
    assert_eq!(ids(&world.json(&["list", "--until", "2026-12-03"])), [FIRST]);
}

#[test]
fn if_nobody_knows_the_zone_the_days_are_those_of_utc_and_that_is_said() {
    let world = World::new();
    shop(&world);
    let output = world.command(&["list"]).env("TZ", "Mars/Phobos").output().unwrap();
    let (out, err) = both(&output);
    assert!(output.status.success() && out.contains("2026-12-01 10:00") && err.contains("UTC"), "{out}{err}");
    assert!(!both(&world.run(&["list"])).1.contains("UTC"));
}

#[test]
fn a_day_is_the_one_of_this_computer() {
    let world = World::new();
    // Half past two in the morning, in UTC. In New York it is still the day before.
    world.session(SHOP, FIRST, &[person(-27_000.0, "go"), says(-26_990.0, "msg_1")]);
    let ask = |zone: &str, arguments: &[&str]| -> String {
        let output = world.command(arguments).env("TZ", zone).output().unwrap();
        both(&output).0
    };
    let key = |zone: &str| -> Value {
        serde_json::from_str::<Value>(&ask(zone, &["cost", "--by", "day", "--json"])).unwrap()["key"].clone()
    };
    assert_eq!((key("UTC"), key("America/New_York")), (json!("2026-12-01"), json!("2026-11-30")));
    let until = ["list", "--json", "--until", "2026-11-30"];
    assert_eq!((ask("UTC", &until).lines().count(), ask("America/New_York", &until).lines().count()), (0, 1));
    assert!(ask("America/New_York", &["list"]).contains("2026-11-30 21:30"));
}

#[test]
fn a_model_without_a_price_has_no_cost_and_is_said() {
    let world = World::new();
    let lines = [person(0.0, "go"), says(5.0, "msg_1"), with_model(says(6.0, "msg_2"), "claude-new-1")];
    world.session(SHOP, FIRST, &lines);
    let one = world.one(&["list"]);
    assert_eq!((&one["cost_usd"], &one["no_price"]), (&Value::Null, &json!(["claude-new-1"])));
    close(&one["cost_known_usd"], 0.000_06);
    let text = world.say(&["list"]);
    assert!(text.contains("at least $0.0001") && text.contains("No price for: claude-new-1"), "{text}");
    for arguments in [&["show", FIRST][..], &["compare", FIRST, FIRST], &["cost", "--by", "day"]] {
        assert!(world.say(arguments).contains("No price for: claude-new-1"), "{arguments:?}");
    }
    let show = world.one(&["show", FIRST]);
    assert_eq!((&show["by_agent"][0]["cost_usd"], &show["by_round"][0]["cost_usd"]), (&Value::Null, &Value::Null));
    let difference = world.one(&["compare", FIRST, FIRST])["difference"].clone();
    assert_eq!((&difference["cost_usd"], &difference["cost_known_usd"]), (&Value::Null, &json!(0.0)));
}

#[test]
fn prices_come_from_the_lab_if_nobody_says_others() {
    let world = World::new();
    world.session(SHOP, FIRST, &[person(0.0, "go"), says(5.0, "msg_1")]);
    let ask = |arguments: &[&str]| {
        let output = world.run(&[&["list", "--json"], arguments].concat());
        let (out, err) = both(&output);
        (output.status.code(), serde_json::from_str::<Value>(&out).unwrap_or_default()["cost_usd"].clone(), err)
    };
    let (code, cost, err) = ask(&[]);
    assert_eq!((code, cost), (Some(0), Value::Null));
    assert!(err.contains("prices.toml") && err.contains("--prices"), "{err}");
    world.write("lab/prices.toml", PRICES);
    close(&ask(&[]).1, 0.000_06);
    world.write("another lab/lab.toml", "");
    world.write("another lab/prices.toml", PRICES.replace("4.0", "400"));
    close(&ask(&["--lab", world.path("another lab").to_str().unwrap()]).1, 0.004_02);
    let other = world.write("other.toml", PRICES.replace("4.0", "40"));
    close(&ask(&["--prices", other.to_str().unwrap()]).1, 0.000_42);
    // A price that is wrong is worse than none.
    for wrong in ["[m]\ninput = 1\n", &PRICES.replace("input = 4.0", "input = -4.0"), "what = \"was said\"\n", "[m"] {
        let file = world.write("wrong.toml", wrong);
        let (code, _, err) = ask(&["--prices", file.to_str().unwrap()]);
        assert!(code == Some(2) && err.contains("price"), "{wrong}: {err}");
        assert!(!err.contains("was said") && !err.contains("wrong.toml"), "{err}");
    }
    assert_eq!(ask(&["--prices", "/nowhere/prices.toml"]).0, Some(2));
    let large = world.write("large.toml", format!("{PRICES}#{}", "x".repeat(1 << 20)));
    let pipe = world.path("pipe");
    assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
    for wrong in [large, pipe, world.path("lab")] {
        let (code, _, err) = ask(&["--prices", wrong.to_str().unwrap()]);
        assert!(code == Some(2) && err.contains("cannot be read"), "{err}");
    }
}

#[test]
fn the_prices_that_come_with_it_can_be_read() {
    let world = World::new();
    shop(&world);
    let ours = concat!(env!("CARGO_MANIFEST_DIR"), "/../../prices.toml");
    let output = world.run(&["list", "--json", "--prices", ours]);
    let one: Value = serde_json::from_str(&both(&output).0).unwrap();
    assert_eq!(one["no_price"], json!(["claude-haiku-9"]));
    close(&one["cost_known_usd"], 0.005_96);
}

#[test]
fn two_sessions_are_put_next_to_each_other() {
    let world = World::new();
    shop(&world);
    world.session(SHOP, SECOND, &[person(900.0, "go"), says(930.0, "msg_9")]);
    let one = world.one(&["compare", FIRST, "77"]);
    assert_eq!((&one["a"]["session"], &one["b"]["session"]), (&json!(FIRST), &json!(SECOND)));
    let names = ["elapsed_ms", "working_ms", "waiting_ms", "rounds", "agents", "requests", "broken_lines"];
    assert_eq!(pick(&one["difference"], &names), [-180_000, -70_000, -110_000, -1, -3, -8, 0]);
    let numbers = |one: &Value| {
        let mut names: Vec<String> = one.as_object().unwrap().keys().cloned().collect();
        names.sort();
        names
    };
    let words = ["session", "project", "started", "ended", "no_price"];
    let mut all = numbers(&one["a"]);
    all.retain(|name| !words.contains(&name.as_str()));
    assert_eq!(numbers(&one["difference"]), all);
    let tokens =
        json!({ "input": -170, "output": -207, "cache_read": -3000, "cache_write_5m": -40, "cache_write_1h": -50 });
    assert_eq!(one["difference"]["tokens"], tokens);
    close(&one["difference"]["cost_usd"], 0.000_06 - 0.005_984);
    assert_eq!(one["a"], world.one(&["list", "--until", "2026-12-01T10:10:00Z"]));
    let text = world.say(&["compare", FIRST, SECOND]);
    assert!(text.contains("-1m 10s") && text.contains("-$0.0059"), "{text}");
}

#[test]
fn a_session_is_found_by_how_its_name_begins() {
    let world = World::new();
    shop(&world);
    world.session(SHOP, "5f3d", &[person(0.0, "go"), says(1.0, "msg_x")]);
    world.session(SHOP, "5f3d00", &[person(0.0, "go"), says(2.0, "msg_y")]);
    let show = |id: &str| {
        let output = world.run(&["show", id, "--json"]);
        let (out, err) = both(&output);
        (output.status.code(), serde_json::from_str::<Value>(&out).unwrap_or_default()["session"].clone(), err)
    };
    assert_eq!(show("5f3c").1, FIRST);
    // The whole name is of one, though another one begins like it.
    assert_eq!(show("5f3d").1, "5f3d");
    let (code, _, err) = show("5f");
    assert!(code == Some(2) && err.contains("5f3d00") && err.contains(FIRST), "{err}");
    // One that is in two folders is one, and the file that changed last is the one that counts.
    let tea = world.session("-home-ana-tea", "5f3d00", &[person(0.0, "go"), says(3.0, "msg_z")]);
    let shop = world.projects().join(SHOP).join("5f3d00.jsonl");
    let hour = std::time::Duration::from_secs(3600);
    for (last, ms) in [(tea, 3000), (shop, 2000)] {
        let changed = last.metadata().unwrap().modified().unwrap() + hour * (4 - ms / 1000);
        std::fs::File::options().write(true).open(&last).unwrap().set_modified(changed).unwrap();
        let (code, id, err) = show("5f3d0");
        assert_eq!((code, id), (Some(0), json!("5f3d00")));
        assert!(err.contains("several folders"), "{err}");
        assert_eq!(world.one(&["show", "5f3d00"])["working_ms"], ms);
    }
    assert!(show("5f").2.contains("3 sessions"));
    for none in ["zz", ""] {
        let (code, _, err) = show(none);
        assert!(code == Some(2) && err.contains("cc-past list"), "{err}");
    }
}

#[test]
fn a_session_that_is_in_several_folders_is_said_and_paid_once() {
    let world = World::new();
    let old = [person(0.0, "go"), says(5.0, "msg_1")];
    let new = [&old[..], &[person(10.0, "more"), says(16.0, "msg_2")]].concat();
    let old = world.session(SHOP, FIRST, &old);
    world.session("-home-ana-tea", FIRST, &new);
    let before = old.metadata().unwrap().modified().unwrap() - std::time::Duration::from_secs(3600);
    std::fs::File::options().write(true).open(&old).unwrap().set_modified(before).unwrap();
    world.session(SHOP, SECOND, &[person(0.0, "go"), says(5.0, "msg_3")]);
    let said = |arguments: &[&str]| {
        let err = both(&world.run(arguments)).1;
        assert!(err.contains("1 session is in several folders"), "{err}");
        world.json(arguments).iter().map(|one| pick(one, &["requests", "sessions"])).collect::<Vec<_>>()
    };
    assert_eq!(said(&["list"]), [[json!(2), json!(null)], [json!(1), json!(null)]]);
    assert_eq!(said(&["cost", "--by", "agent"]), [[3, 2]]);
    // What is left of its agents in a third one is no copy of it.
    let agents = format!("home/.claude/projects/-home-ana-tree/{FIRST}/subagents/agent-a1.jsonl");
    world.write(&agents, text(&[task(6.0, "look"), says(8.0, "msg_a")]));
    assert_eq!(said(&["list"]).len(), 3);
}

#[test]
fn a_project_is_the_folder_where_the_session_began() {
    let world = World::new();
    let moved = with(says(5.0, "msg_1"), json!({ "cwd": "/home/ana/shop/web" }));
    let before = with(person(0.0, "go"), json!({ "cwd": "/home/ana/tea" }));
    // It goes on with one of another folder, whose lines come first, and then it moves to a folder inside.
    world.session(SHOP, FIRST, &[before, person(1.0, "go"), moved]);
    // The folder of both is the same, and they are not.
    let other = [person(0.0, "go"), says(5.0, "msg_2")].map(|line| with(line, json!({ "cwd": "/home/ana-shop" })));
    world.session(SHOP, SECOND, &other);
    world.session(
        "-odd",
        "odd",
        &[with(person(0.0, "go"), json!({ "cwd": null })), with(says(1.0, "m"), json!({ "cwd": 1 }))],
    );
    let mut all: Vec<_> = world.json(&["list"]).iter().map(|one| pick(one, &["session", "project"])).collect();
    all.sort_by_key(|one| one[0].to_string());
    let said = [json!([FIRST, "shop"]), json!([SECOND, "ana-shop"]), json!(["odd", null])];
    assert_eq!(all.iter().map(|one| json!(one)).collect::<Vec<_>>(), said);
    let keys: Vec<_> = world.json(&["cost", "--by", "project"]).iter().map(|one| one["key"].clone()).collect();
    assert_eq!(keys.iter().filter(|key| key.is_null()).count(), 1, "{keys:?}");
    assert!(world.say(&["cost", "--by", "project"]).contains("unknown"));
}

#[test]
fn sessions_are_looked_for_where_claude_code_leaves_them() {
    let world = World::new();
    shop(&world);
    let count = |command: &mut std::process::Command| {
        let output = command.output().unwrap();
        (output.status.code(), both(&output).0.lines().count())
    };
    assert_eq!(count(&mut world.command(&["list", "--json"])), (Some(0), 1));
    // Its folder, the one above, and that of one project are all good.
    for folder in [world.projects(), world.path("home/.claude"), world.projects().join(SHOP)] {
        let from = folder.to_str().unwrap();
        let mut command = world.command(&["list", "--json", "--from", from]);
        assert_eq!(count(command.env("HOME", "/nowhere")), (Some(0), 1), "{from}");
    }
    let mut command = world.command(&["list", "--json"]);
    command.env("HOME", "/nowhere").env("CLAUDE_CONFIG_DIR", world.path("home/.claude"));
    assert_eq!(count(&mut command), (Some(0), 1));
    // Whoever has just arrived has no sessions yet, and that is no mistake. A folder that somebody says has to be there.
    for (arguments, code) in [(&["list"][..], 0), (&["cost", "--by", "day"], 0), (&["list", "--from", "/nowhere"], 2)] {
        let output = world.command(arguments).env("HOME", "/nowhere").output().unwrap();
        let (out, err) = both(&output);
        assert_eq!((output.status.code(), out.as_str()), (Some(code), ""), "{arguments:?}: {err}");
        assert!(err.contains("--from") && !err.contains("nowhere") && !err.contains("like that"), "{err}");
    }
    let empty = world.path("empty");
    std::fs::create_dir(&empty).unwrap();
    assert_eq!(count(&mut world.command(&["list", "--json", "--from", empty.to_str().unwrap()])), (Some(0), 0));
}

#[test]
fn a_session_where_nothing_happened_is_none() {
    let world = World::new();
    shop(&world);
    world.session(SHOP, "empty", &[]);
    world.session(SHOP, "titled", &[json!({ "type": "custom-title", "customTitle": "x", "sessionId": "titled" })]);
    let output = world.run(&["list", "--json"]);
    let (out, err) = both(&output);
    assert_eq!(out.lines().count(), 1);
    assert!(err.contains("2 sessions"), "{err}");
}

#[test]
fn a_request_that_nobody_asked_for_has_a_cost_and_no_time() {
    let world = World::new();
    // The lines of an older version do not say who wrote each message.
    let old = line("user", 0.0, json!({ "message": { "role": "user", "content": "go" } }));
    world.session(SHOP, FIRST, &[old, says(5.0, "msg_1"), says(9.0, "msg_2")]);
    let one = world.one(&["show", FIRST]);
    assert_eq!(pick(&one, &["requests", "untimed_requests"]), [2, 2]);
    let unknown = pick(&one, &["rounds", "elapsed_ms", "working_ms", "waiting_ms"]);
    assert_eq!((unknown, &one["by_agent"][0]["working_ms"]), (vec![Value::Null; 4], &Value::Null));
    assert_eq!(one["started"], at(5.0));
    assert!(!world.say(&["show", FIRST]).contains(" 0 ms"));
    // What nobody knows of one of them, nobody knows of the difference.
    world.session(SHOP, SECOND, &[person(0.0, "go"), says(5.0, "msg_3")]);
    let difference = world.one(&["compare", FIRST, SECOND])["difference"].clone();
    assert_eq!(pick(&difference, &["elapsed_ms", "rounds", "requests"]), [json!(null), json!(null), json!(-1)]);
    for arguments in [&["list"][..], &["show", FIRST], &["compare", FIRST, SECOND]] {
        let text = world.say(arguments);
        assert!(text.contains("unknown") && text.contains("2 requests"), "{text}");
    }
    // How long an agent of it worked is known, and that is not how long the session took.
    world.agent(FIRST, "a1", None, &[task(6.0, "look"), says(8.0, "msg_a")]);
    let one = world.one(&["show", FIRST]);
    let unknown = pick(&one, &["rounds", "elapsed_ms", "working_ms", "waiting_ms"]);
    assert_eq!((unknown, &one["at_once"]), (vec![Value::Null; 4], &json!({ "most": null, "ms": {} })));
    assert_eq!(pick(&one, &["started", "ended", "untimed_requests"]), [json!(at(5.0)), json!(at(9.0)), json!(2)]);
    assert_eq!(pick(&one["by_agent"][1], &["working_ms", "path_ms"]), [json!(2000), json!(null)]);
    // Neither are the rounds, if the first ones have no message.
    let old = line("user", 0.0, json!({ "message": { "role": "user", "content": "go" } }));
    world.session(SHOP, FIRST, &[old, says(5.0, "msg_1"), person(20.0, "more")]);
    assert_eq!(pick(&world.one(&["show", FIRST]), &["rounds", "by_round"]), [json!(null), json!([])]);
}

#[test]
fn a_name_that_no_tool_and_no_model_can_have_is_not_said() {
    let world = World::new();
    let wrong = "Bash\" command=\"cat quiet-horse";
    let lines = [person(0.0, "go"), uses(1.0, "msg_1", wrong, "toolu_1"), result(3.0, "toolu_1"), says(4.0, "msg_2")];
    world.session(SHOP, FIRST, &lines);
    let one = world.one(&["show", FIRST]);
    assert_eq!(pick(&one["by_tool"][0], &["tool", "calls", "total_ms"]), [json!("unknown"), json!(1), json!(2000)]);
    assert!(!world.say(&["show", FIRST]).contains("horse"));
    world.session(SHOP, FIRST, &[person(0.0, "go"), with_model(says(1.0, "msg_1"), "/home/ana/quiet horse")]);
    let one = world.one(&["show", FIRST]);
    assert_eq!((&one["by_agent"][0]["models"], &one["no_price"]), (&json!(["unknown"]), &json!(["unknown"])));
    let effort = with(says(1.0, "msg_1"), json!({ "effort": "as a quiet horse" }));
    world.session(SHOP, FIRST, &[person(0.0, "go"), effort]);
    let about = json!({ "agentType": "Explore", "effort": "as a quiet horse" });
    world.agent(FIRST, "a1", Some(about), &[task(0.0, "look")]);
    let one = world.one(&["show", FIRST]);
    assert_eq!([&one["by_agent"][0]["effort"], &one["by_agent"][1]["effort"]], ["unknown", "unknown"]);
    assert!(!world.say(&["cost", "--by", "model"]).contains("horse"));
}

#[test]
fn agents_in_a_folder_inside_are_there_and_what_cannot_be_read_of_them_is_said() {
    let world = World::new();
    world.session(SHOP, FIRST, &[person(0.0, "go"), says(5.0, "msg_1")]);
    let folder = format!("home/.claude/projects/{SHOP}/{FIRST}/subagents");
    world.write(&format!("{folder}/many/one/agent-a1.jsonl"), text(&[task(0.0, "x"), says(9.0, "msg_a")]));
    world.write(&format!("{folder}/many/one/agent-a1.meta.json"), "[]");
    let output = world.run(&["show", FIRST, "--json"]);
    let (out, err) = both(&output);
    let one: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(pick(&one, &["agents", "requests", "working_ms"]), [1, 2, 9000]);
    assert!(err.contains("the name of one of the agents") && !err.contains("a1"), "{err}");
}

#[test]
fn a_request_that_does_not_say_when_it_was_is_of_the_day_when_its_session_began() {
    let world = World::new();
    let day = 86_400.0;
    let lost = with(says(day + 6.0, "msg_3"), json!({ "timestamp": null }));
    let lines = [person(0.0, "go"), says(5.0, "msg_1"), person(day, "go"), says(day + 5.0, "msg_2"), lost];
    world.session(SHOP, FIRST, &lines);
    let days = world.json(&["cost", "--by", "day"]);
    let days: Vec<_> = days.iter().map(|one| pick(one, &["key", "requests"])).collect();
    assert_eq!(days, [[json!("2026-12-01"), json!(2)], [json!("2026-12-02"), json!(1)]]);
}

#[test]
fn half_an_emoji_does_not_take_a_line_away() {
    let world = World::new();
    let half = |line: Value| format!("{}\n", line.to_string().replace("HALF", "\\ud83d"));
    let lines = [person(0.0, "go HALF"), says(5.0, "msg_1")].map(half).concat();
    world.write(&format!("home/.claude/projects/{SHOP}/{FIRST}.jsonl"), lines);
    let about = half(about("Explore", "Look HALF", "toolu_a"));
    let agent = world.agent(FIRST, "a1", None, &[task(1.0, "x"), says(2.0, "msg_a")]);
    std::fs::write(agent.with_extension("meta.json"), about).unwrap();
    let one = world.one(&["show", FIRST]);
    assert_eq!(pick(&one, &["broken_lines", "rounds", "working_ms"]), [0, 1, 5000]);
    assert_eq!(one["by_agent"][1]["name"], "Look \u{fffd}");
}

#[test]
fn what_claude_code_asks_to_sum_up_is_not_counted_and_that_is_said() {
    let world = World::new();
    let summary = json!({ "isCompactSummary": true, "message": { "role": "user", "content": "before" } });
    world.session(
        SHOP,
        FIRST,
        &[person(0.0, "go"), says(5.0, "msg_1"), line("user", 6.0, summary), says(9.0, "msg_2")],
    );
    world.session(SHOP, SECOND, &[person(0.0, "go"), says(5.0, "msg_3")]);
    assert_eq!(pick(&world.one(&["show", FIRST]), &["summaries", "requests"]), [1, 2]);
    for arguments in [&["list"][..], &["show", FIRST], &["compare", SECOND, FIRST]] {
        assert!(world.say(arguments).contains("summed up 1 time."), "{arguments:?}");
    }
    assert!(!world.say(&["show", SECOND]).contains("summed up"));
    assert!(world.say(&["cost", "--by", "day"]).contains("In 1 session, what had been said was summed up."));
    assert_eq!(world.one(&["compare", SECOND, FIRST])["difference"]["summaries"], 1);
}

#[test]
fn what_is_on_another_day_is_said_with_its_day() {
    let world = World::new();
    let later = 2.0 * 86_400.0;
    world.session(SHOP, FIRST, &[person(0.0, "go"), says(5.0, "msg_1"), person(later, "nobody answers")]);
    let text = world.say(&["show", FIRST]);
    assert!(text.contains("12-01 10:00:00") && text.contains("12-03 10:00:00"), "{text}");
}

#[test]
fn subagents_of_an_older_version_are_not_counted_and_that_is_said() {
    let world = World::new();
    world.session(SHOP, FIRST, &[person(0.0, "go"), says(5.0, "msg_1")]);
    world.session(SHOP, "agent-1a2b", &[task(0.0, "go"), says(5.0, "msg_2")]);
    let output = world.run(&["list", "--json"]);
    let (out, err) = both(&output);
    assert_eq!((output.status.code(), out.lines().count()), (Some(0), 1));
    assert!(err.contains("1 subagent of an older version") && !err.contains("1a2b"), "{err}");
}

#[test]
fn a_long_name_is_cut_in_a_terminal_and_nowhere_else() {
    let world = World::new();
    shop(&world);
    let long = "ñ".repeat(1000);
    world.agent(FIRST, "a1", Some(about("Explore", &long, "toolu_a")), &[task(10.0, "x"), says(40.0, "msg_a")]);
    let text = world.say(&["show", FIRST]);
    assert!(text.contains("ñ…") && text.lines().all(|line| line.chars().count() < 200), "{text}");
    assert_eq!(world.one(&["show", FIRST])["by_agent"][1]["name"], long);
}

#[test]
fn if_nobody_reads_what_is_wrong_it_ends_all_the_same() {
    let world = World::new();
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    assert_eq!(world.command(&["show", "zz"]).stderr(writer).status().unwrap().code(), Some(2));
    // Whoever reads the answer can have enough of it.
    shop(&world);
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    assert_eq!(world.command(&["list"]).stdout(writer).status().unwrap().code(), Some(0));
}

#[test]
fn whoever_asks_wrong_is_told_and_nothing_is_answered() {
    let world = World::new();
    shop(&world);
    let wrong: [&[&str]; 7] = [
        &["list", "--since", "yesterday"],
        &["list", "--since", "2026-12-02", "--until", "2026-12-01"],
        &["list", "--limit", "0"],
        &["cost"],
        &["cost", "--by", "colour"],
        &["compare", FIRST],
        &["show"],
    ];
    for arguments in wrong {
        let output = world.run(arguments);
        let (out, err) = both(&output);
        assert!(output.status.code() == Some(2) && out.is_empty() && !err.is_empty(), "{arguments:?}: {out}{err}");
    }
}

/// What a person reads, with a bar between two columns.
fn columns(text: &str) -> String {
    let line = |line: &str| {
        let cells: Vec<&str> = line.split("  ").map(str::trim).filter(|cell| !cell.is_empty()).collect();
        cells.join(" | ") + "\n"
    };
    text.lines().map(line).collect()
}

#[test]
fn people_read_the_same_numbers_each_one_in_its_place() {
    let world = World::new();
    shop(&world);
    let has = |arguments: &[&str], tables: &[&[&str]]| {
        let text = columns(&world.say(arguments));
        for table in tables {
            let table = table.join("\n") + "\n";
            assert!(text.contains(&table), "{arguments:?}: this is not in the answer\n{table}\nand this is\n{text}");
        }
    };
    let list = [
        "session | project | began | took | Claude worked | waited for you | agents | cost",
        "5f3c0000 | shop | 2026-12-01 10:00 | 3m 30s | 1m 40s | 1m 50s | 3 | $0.0060",
    ];
    has(&["list"], &[&list]);
    let whole = [
        "took | 3m 30s",
        "Claude worked | 1m 40s",
        "waited for you | 1m 50s",
        "cost | $0.0060",
        "rounds | 2",
        "agents, besides the main one | 3",
        "requests to the model | 9",
        "tokens | 3,478",
    ];
    let rounds = [
        "round | began | Claude worked | requests | cost",
        "1 | 10:00:00 | 1m 30s | 8 | $0.0059",
        "2 | 10:03:20 | 10 s | 1 | $0.0001",
    ];
    let times = [
        "agent | what for | type | worked | the end waited for it | began | ended | stretches | tools | launched by",
        "main | main | 1m 40s | 40 s | 10:00:00 | 10:03:30 | 2 | 3",
        "a1 | Look for the slow test | general-purpose | 30 s | 0 ms | 10:00:10 | 10:00:40 | 1 | 1 | main",
        "b2 | Read the old notes | Explore | 1m 00s | 30 s | 10:00:10 | 10:01:10 | 1 | 1 | main",
        "c3 | Count the tests | Explore | 30 s | 30 s | 10:00:20 | 10:00:50 | 1 | 0 | b2",
    ];
    let spent = [
        "agent | models | effort | requests | input | output | cache read | cache written 5m | cache written 1h | cost",
        "main | claude-opus-5-6 | medium | 4 | 130 | 203 | 3,000 | 40 | 50 | $0.0058",
        "a1 | claude-opus-5-6 | medium | 2 | 20 | 2 | 0 | 0 | 0 | $0.0001",
        "b2 | claude-haiku-9 | medium | 2 | 20 | 2 | 0 | 0 | 0 | <$0.0001",
        "c3 | claude-opus-5-6 | medium | 1 | 10 | 1 | 0 | 0 | 0 | $0.0001",
    ];
    let tools = [
        "tool | calls | failed | never ended | all calls added up | at least one going on | longest",
        "Agent | 3 | 0 | 0 | 2m 05s | 1m 00s | 1m 00s",
        "Bash | 2 | 1 | 0 | 18 s | 18 s | 10 s",
    ];
    let at_once = ["agents | for | of the session", "0 | 1m 50s | 52.4%", "1 | 40 s | 19%", "2 | 20 s | 9.5%"];
    let waited = [
        "agent | what for | for | of the work",
        "main | 40 s | 40%",
        "b2 | Read the old notes | 30 s | 30%",
        "c3 | Count the tests | 30 s | 30%",
    ];
    has(&["show", FIRST], &[&whole, &rounds, &times, &spent, &tools, &at_once, &waited]);
    let first = "type of agent | sessions | requests | input | output | cache read | cache written 5m | cache written 1h | cost";
    has(
        &["cost", "--by", "agent"],
        &[
            &[first],
            &["main | 1 | 4 | 130 | 203 | 3,000 | 40 | 50 | $0.0058"],
            &["Explore | 1 | 3 | 30 | 3 | 0 | 0 | 0 | $0.0001"],
            &["all | 1 | 9 | 180 | 208 | 3,000 | 40 | 50 | $0.0060"],
        ],
    );
    world.session(
        "-home-ana-tea",
        SECOND,
        &[with(person(60.0, "go"), json!({ "cwd": "/home/ana/tea" })), says(65.0, "msg_9")],
    );
    let both = [
        "5f3c0000 | 77ab0000 | difference",
        "project | shop | tea",
        "began | 2026-12-01 10:00 | 2026-12-01 10:01",
        "took | 3m 30s | 5 s | -3m 25s",
        "Claude worked | 1m 40s | 5 s | -1m 35s",
        "waited for you | 1m 50s | 0 ms | -1m 50s",
        "cost | $0.0060 | $0.0001 | -$0.0059",
        "rounds | 2 | 1 | -1",
        "agents, besides the main one | 3 | 0 | -3",
        "requests to the model | 9 | 1 | -8",
        "tokens: input | 180 | 10 | -170",
        "tokens: output | 208 | 1 | -207",
        "tokens: cache read | 3,000 | 0 | -3,000",
        "tokens: cache written 5m | 40 | 0 | -40",
        "tokens: cache written 1h | 50 | 0 | -50",
        "broken lines | 0 | 0 | 0",
    ];
    has(&["compare", FIRST, SECOND], &[&both]);
}
