//! What there can be in the files and in the folders that is not as one would like.

mod common;

use common::*;
use serde_json::{Value, json};

fn row<'a>(one: &'a Value, list: &str, name: &str, is: &str) -> &'a Value {
    one[list].as_array().unwrap().iter().find(|row| row[name] == is).unwrap_or_else(|| panic!("no {is} in {one}"))
}

#[test]
fn half_an_emoji_loses_no_line() {
    let world = World::new();
    // Whoever cut the text cut the emoji too, and JSON can write its half.
    let cut = |line: Value| line.to_string().replace("CUT", "\\ud83d");
    let answered = answer(10.0, "msg_1", FEW, json!({ "type": "text", "text": "CUT" }));
    let lines = [cut(person(0.0, "goCUT")), cut(answered), cut(person(20.0, "CUTgo")), cut(says(50.0, "msg_2"))];
    world.write(&format!("home/.claude/projects/{SHOP}/{FIRST}.jsonl"), lines.join("\n"));
    let about = cut(about("Explore", "Look at theCUT", "toolu_a"));
    world.agent(FIRST, "a1", None, &[task(5.0, "x"), says(9.0, "msg_a")]);
    world.write(&format!("home/.claude/projects/{SHOP}/{FIRST}/subagents/agent-a1.meta.json"), about);
    let one = world.one(&["show", FIRST]);
    let numbers = ["broken_lines", "rounds", "requests", "working_ms"].map(|name| one[name].as_u64().unwrap());
    assert_eq!(numbers, [0, 2, 3, 40_000]);
    assert_eq!(one["by_agent"][1]["name"], "Look at the\u{fffd}");
}

#[test]
fn what_an_agent_copied_is_not_what_it_did() {
    let world = World::new();
    let main = [
        person(0.0, "go"),
        uses(5.0, "msg_1", "Bash", "toolu_1"),
        result(25.0, "toolu_1"),
        uses(30.0, "msg_2", "Agent", "toolu_a"),
        result(60.0, "toolu_a"),
        says(65.0, "msg_3"),
    ];
    world.session(SHOP, FIRST, &main);
    let named = |line: Value, name: &str| with(line, json!({ "uuid": name }));
    let copy = main[..3].iter().map(|line| with(line.clone(), json!({ "isSidechain": true, "agentId": "a1" })));
    let own = [
        named(with(task(30.0, "go on"), json!({ "isMeta": true })), "own-1"),
        named(uses(40.0, "msg_a1", "Bash", "toolu_2"), "own-2"),
        named(result(45.0, "toolu_2"), "own-3"),
        named(says(60.0, "msg_a2"), "own-4"),
    ];
    let about = about("fork", "Go on with it", "toolu_a");
    world.agent(FIRST, "a1", Some(about), &copy.chain(own).collect::<Vec<_>>());
    let one = world.one(&["show", FIRST]);
    let bash = row(&one, "by_tool", "tool", "Bash");
    assert_eq!((&bash["calls"], &bash["total_ms"]), (&json!(2), &json!(25_000)));
    let fork = row(&one, "by_agent", "agent", "a1");
    let said = ["started", "working_ms", "stretches", "requests", "tools"].map(|name| fork[name].clone());
    assert_eq!(said, [json!(at(30.0)), json!(30_000), json!(1), json!(2), json!(1)]);
    assert_eq!(one["requests"], 5);
}

/// The first lines of a fork that an agent launches: the answer of that one, and the results of its calls with the task.
fn born(asked: &Value, calls: &[&str], at_second: f64) -> [Value; 2] {
    let results = calls.iter().map(|call| json!({ "type": "tool_result", "tool_use_id": call, "content": "a fork" }));
    let blocks: Vec<_> = results.chain([json!({ "type": "text", "text": "you are a fork" })]).collect();
    let task = line("user", at_second, json!({ "uuid": "born", "message": { "role": "user", "content": blocks } }));
    [with(asked.clone(), json!({ "uuid": "another name" })), task]
}

#[test]
fn a_fork_begins_with_the_results_of_whoever_launched_it() {
    let world = World::new();
    let mut asked = answer(10.0, "msg_1", FEW, call("Agent", "toolu_a"));
    let calls = ["toolu_a", "toolu_b", "toolu_c"];
    asked["message"]["content"] = json!(calls.map(|id| call("Agent", id)));
    // The first one is waited for, and the others work behind.
    let main = [
        person(0.0, "go"),
        asked.clone(),
        result(10.1, "toolu_b"),
        result(10.2, "toolu_c"),
        result(40.0, "toolu_a"),
        says(42.0, "msg_2"),
        notice(50.0),
        says(51.0, "msg_3"),
        notice(60.0),
        says(65.0, "msg_4"),
    ];
    world.session(SHOP, FIRST, &main);
    for (id, call, end) in [("a1", "toolu_a", 40.0), ("b2", "toolu_b", 50.0), ("c3", "toolu_c", 60.0)] {
        let (tool, begun) = (format!("toolu_{id}"), format!("msg_{id}"));
        let own = [uses(20.0, &begun, "Bash", &tool), result(25.0, &tool), says(end, &format!("{begun}-end"))];
        let lines = [&born(&asked, &calls, 10.05)[..], &own].concat();
        world.agent(FIRST, id, Some(about("fork", id, call)), &lines);
    }
    let one = world.one(&["show", FIRST]);
    let session = ["working_ms", "waiting_ms", "requests", "untimed_requests"].map(|name| one[name].clone());
    assert_eq!(session, [65_000, 0, 10, 0]);
    let calls = ["Agent", "Bash"].map(|tool| row(&one, "by_tool", "tool", tool)["calls"].clone());
    assert_eq!(calls, [3, 3]);
    for (id, working) in [("a1", 29_950), ("b2", 39_950), ("c3", 49_950)] {
        let fork = row(&one, "by_agent", "agent", id);
        let said = ["stretches", "working_ms", "requests", "tools"].map(|name| fork[name].clone());
        assert_eq!(said, [1, working, 2, 1], "{id}");
    }
    let path = one["path"].as_array().unwrap().iter().map(|piece| format!("{} {}", piece["agent"], piece["ms"]));
    let said = "main 10050, a1 29950, main 2000, c3 8000, main 1000, c3 9000, main 5000";
    assert_eq!(path.collect::<Vec<_>>().join(", ").replace('"', ""), said);
}

#[test]
fn a_fork_of_another_agent_leaves_it_what_it_did() {
    let world = World::new();
    let launch = uses(10.0, "msg_1", "Agent", "toolu_a");
    world.session(SHOP, FIRST, &[person(0.0, "go"), launch, result(200.0, "toolu_a"), says(205.0, "msg_2")]);
    let named = |lines: Vec<Value>, who: &str| -> Vec<Value> {
        let name = |(number, line)| with(line, json!({ "uuid": format!("{who}-{number}") }));
        lines.into_iter().enumerate().map(name).collect()
    };
    let asked = uses(100.0, "msg_b3", "Agent", "toolu_f");
    let before =
        [task(10.0, "x"), uses(20.0, "msg_b1", "Bash", "toolu_1"), result(40.0, "toolu_1"), says(60.0, "msg_b2")];
    let after = [asked.clone(), result(180.0, "toolu_f"), says(200.0, "msg_b4")];
    let parent = named([&before[..], &after].concat(), "b1");
    world.agent(FIRST, "b1", Some(about("general-purpose", "the parent", "toolu_a")), &parent);
    // Its file goes before that of the one that launched it, and begins with all that this one had done until then.
    let own = [uses(120.0, "msg_a1", "Bash", "toolu_2"), result(130.0, "toolu_2"), says(180.0, "msg_a2")];
    let own = named([&born(&asked, &["toolu_f"], 100.05)[..], &own].concat(), "a9");
    let fork = with(about("fork", "the fork", "toolu_f"), json!({ "parentAgentId": "b1", "spawnDepth": 2 }));
    world.agent(FIRST, "a9", Some(fork), &[&parent[..4], &own].concat());
    let one = world.one(&["show", FIRST]);
    let did = |id: &str| {
        let agent = row(&one, "by_agent", "agent", id);
        ["parent", "stretches", "working_ms", "requests", "tools"].map(|name| agent[name].clone())
    };
    assert_eq!(did("b1"), [json!("main"), json!(1), json!(190_000), json!(4), json!(2)]);
    assert_eq!(did("a9"), [json!("b1"), json!(1), json!(79_950), json!(2), json!(1)]);
    let bash = row(&one, "by_tool", "tool", "Bash");
    assert_eq!((&bash["calls"], &bash["total_ms"]), (&json!(2), &json!(30_000)));
    let cost = world.json(&["cost", "--by", "agent"]);
    let mut cost: Vec<_> = cost.iter().map(|one| format!("{} {}", one["key"], one["requests"])).collect();
    cost.sort();
    assert_eq!(cost, ["\"fork\" 2", "\"general-purpose\" 4", "\"main\" 2"]);
}

#[test]
fn a_fork_of_a_fork_has_only_what_it_did() {
    let world = World::new();
    let of_main = [person(0.0, "go"), uses(5.0, "msg_1", "Bash", "toolu_1"), result(15.0, "toolu_1")];
    let rest = [uses(20.0, "msg_2", "Agent", "toolu_a"), result(90.0, "toolu_a"), says(95.0, "msg_3")];
    world.session(SHOP, FIRST, &[&of_main[..], &rest].concat());
    let first = [task(21.0, "x"), uses(30.0, "msg_a1", "Bash", "toolu_2"), result(35.0, "toolu_2")];
    let first = [&of_main[..], &first].concat();
    let ends = [uses(40.0, "msg_a2", "Agent", "toolu_b"), result(80.0, "toolu_b"), says(90.0, "msg_a3")];
    world.agent(FIRST, "a1", Some(about("fork", "one", "toolu_a")), &[&first[..], &ends].concat());
    let second =
        [task(41.0, "x"), uses(50.0, "msg_b1", "Bash", "toolu_3"), result(60.0, "toolu_3"), says(80.0, "msg_b2")];
    let about = with(about("fork", "two", "toolu_b"), json!({ "parentAgentId": "a1", "spawnDepth": 2 }));
    world.agent(FIRST, "b2", Some(about), &[&first[..], &second].concat());
    let one = world.one(&["show", FIRST]);
    let did = |id: &str| {
        let agent = row(&one, "by_agent", "agent", id);
        ["working_ms", "requests", "tools"].map(|name| agent[name].clone())
    };
    assert_eq!([did("main"), did("a1"), did("b2")], [[95_000, 3, 2], [69_000, 3, 2], [39_000, 2, 1]]);
}

#[test]
fn who_launched_an_agent_is_known_from_any_of_the_files() {
    let world = World::new();
    world.session(SHOP, FIRST, &[person(0.0, "go"), uses(1.0, "msg_1", "Agent", "toolu_a"), says(90.0, "msg_2")]);
    let lines = |id: &str| [task(2.0, "x"), says(20.0, &format!("msg_{id}"))];
    let first = [task(2.0, "x"), uses(3.0, "msg_a1", "Agent", "toolu_b"), says(20.0, "msg_a2")];
    world.agent(FIRST, "a1", Some(json!({ "toolUseId": "toolu_a" })), &first);
    // It does not say its parent, and the one that called it is there.
    world.agent(FIRST, "b2", Some(json!({ "toolUseId": "toolu_b", "spawnDepth": 2 })), &lines("b2"));
    // Nobody has seen its call. At the first level it can only be of the main one, and deeper it can be of any.
    world.agent(FIRST, "c3", Some(json!({ "spawnDepth": 1 })), &lines("c3"));
    world.agent(FIRST, "d4", Some(json!({ "description": "x" })), &lines("d4"));
    world.agent(FIRST, "e5", Some(json!({ "spawnDepth": 2 })), &lines("e5"));
    // It says one that is not there.
    world.agent(FIRST, "f6", Some(json!({ "parentAgentId": "gone", "spawnDepth": 2 })), &lines("f6"));
    let one = world.one(&["show", FIRST]);
    let parent = |id: &str| row(&one, "by_agent", "agent", id)["parent"].clone();
    let parents = ["a1", "b2", "c3", "d4", "e5", "f6"].map(parent);
    assert_eq!(parents, [json!("main"), json!("a1"), json!("main"), json!("main"), Value::Null, json!("gone")]);
    // And without names nobody sees one that somebody could have given.
    let hidden = world.one(&["show", FIRST, "--no-names"]);
    assert_eq!(row(&hidden, "by_agent", "agent", "a1")["name"], "agent 1");
    assert!(!hidden.to_string().contains("gone"), "{hidden}");
}

#[test]
fn only_what_is_for_a_subagent_begins_a_stretch_of_it() {
    let words = |text: &str| json!({ "role": "user", "content": text });
    let asks = [
        ("something later", 2, json!({ "isMeta": true, "message": words("and that") })),
        ("another agent", 2, json!({ "origin": { "kind": "peer" }, "message": words("hello") })),
        (
            "a notice",
            2,
            json!({ "promptSource": "system", "origin": { "kind": "task-notification" }, "message": words("done") }),
        ),
        ("what somebody types to it", 2, json!({ "promptSource": "typed", "message": words("more") })),
        ("words that nobody says whose they are", 1, json!({ "message": words("hm") })),
        ("a command", 1, json!({ "isMeta": true, "message": words("<command-name>/x</command-name>") })),
        ("nothing", 1, json!({ "isMeta": true, "message": { "role": "user", "content": [{ "type": "image" }] } })),
    ];
    for (what, stretches, more) in asks {
        let world = World::new();
        world.session(SHOP, FIRST, &[person(0.0, "go"), says(200.0, "msg_1")]);
        let lines = [task(0.0, "x"), says(10.0, "msg_a"), line("user", 100.0, more), says(110.0, "msg_b")];
        world.agent(FIRST, "a1", None, &lines);
        let one = world.one(&["show", FIRST]);
        assert_eq!(one["by_agent"][1]["stretches"], stretches, "{what}");
        assert_eq!(one["rounds"], 1, "{what}");
    }
    // Its first line can be an image before the words, and a command that it was born with is what it was asked.
    let world = World::new();
    world.session(SHOP, FIRST, &[person(0.0, "go"), says(200.0, "msg_1")]);
    let born = line("user", 0.0, json!({ "message": words("<command-name>/review</command-name>") }));
    world.agent(FIRST, "a1", None, &[born, says(10.0, "msg_a")]);
    assert_eq!(world.one(&["show", FIRST])["by_agent"][1]["working_ms"], 10_000);
}

#[test]
fn agents_that_are_not_read_are_said() {
    let world = World::new();
    shop(&world);
    let folder = format!("home/.claude/projects/{SHOP}");
    world.write(&format!("{folder}/agent-0a.jsonl"), text(&[task(0.0, "x"), says(5.0, "msg_old")]));
    for (from, files) in [(world.projects(), "1 file"), (world.projects().join(SHOP), "1 file")] {
        let output = world.run(&["list", "--json", "--from", from.to_str().unwrap()]);
        let (out, err) = both(&output);
        assert_eq!((output.status.code(), out.lines().count()), (Some(0), 1), "{err}");
        assert!(err.contains(files) && err.contains("older version"), "{err}");
    }
    // A folder inside of the one of the agents has more of them.
    let deep = format!("{folder}/{FIRST}/subagents/one/two/agent-e9.jsonl");
    world.write(&deep, text(&[task(0.0, "x"), says(5.0, "msg_deep")]));
    let one = world.one(&["show", FIRST]);
    assert_eq!((&one["agents"], &row(&one, "by_agent", "agent", "e9")["requests"]), (&json!(4), &json!(1)));
}

#[test]
fn a_session_in_two_folders_is_one_and_the_last_one_is_shown() {
    let world = World::new();
    let old = world.session(SHOP, FIRST, &[person(0.0, "go"), says(5.0, "msg_1")]);
    world.session("-home-ana-tea", FIRST, &[person(0.0, "go"), says(5.0, "msg_1"), says(9.0, "msg_2")]);
    let before = std::time::SystemTime::now() - std::time::Duration::from_secs(1000);
    std::fs::File::options().append(true).open(&old).unwrap().set_modified(before).unwrap();
    for name in [FIRST, "5f3c"] {
        let output = world.run(&["show", name, "--json"]);
        let (out, err) = both(&output);
        assert_eq!(output.status.code(), Some(0), "{err}");
        assert!(err.contains("several folders"), "{err}");
        assert_eq!(serde_json::from_str::<Value>(&out).unwrap()["requests"], 2);
    }
    // Added up, what is in both counts once.
    assert_eq!(world.one(&["cost", "--by", "model"])["requests"], 2);
}

#[test]
fn a_project_is_known_from_inside_of_its_folder() {
    let world = World::new();
    let copied = with(person(0.0, "go"), json!({ "cwd": SHOP_IS }));
    let own = [person(9.0, "go on"), says(10.0, "msg_1")].map(|line| with(line, json!({ "cwd": "/home/ana/tea" })));
    world.session("-home-ana-tea", FIRST, &[&[copied][..], &own].concat());
    let folder = world.projects().join("-home-ana-tea");
    let output = world.command(&["list", "--json", "--from", "."]).current_dir(folder).output().unwrap();
    let one: Value = serde_json::from_str(&both(&output).0).unwrap();
    assert_eq!(one["project"], "tea");
}

#[test]
fn a_session_of_which_only_the_agents_are_left_is_there() {
    let world = World::new();
    world.agent(FIRST, "a1", None, &[task(0.0, "x"), says(5.0, "msg_a")]);
    let output = world.run(&["list", "--json"]);
    let (out, err) = both(&output);
    let one: Value = serde_json::from_str(&out).unwrap();
    assert_eq!((&one["agents"], &one["requests"], &one["project"]), (&json!(1), &json!(1), &json!("shop")));
    assert!(err.contains("only the agents are left"), "{err}");
}

#[test]
fn what_cost_does_not_know_of_broken_lines_is_said() {
    let world = World::new();
    let file = format!("{}no\nno\n", text(&[person(0.0, "go"), says(5.0, "msg_1")]));
    world.write(&format!("home/.claude/projects/{SHOP}/{FIRST}.jsonl"), file);
    let said = "2 lines were broken";
    assert!(world.say(&["cost", "--by", "day"]).contains(said) && world.say(&["list"]).contains(said));
    assert!(both(&world.run(&["cost", "--by", "day", "--json"])).1.contains(said));
    // Those of a session that nobody asked about are of no interest.
    assert!(!both(&world.run(&["cost", "--by", "day", "--json", "--project", "tea"])).1.contains(said));
}

#[test]
fn many_problems_are_said_in_a_few_lines() {
    let world = World::new();
    shop(&world);
    for number in 0..13 {
        std::fs::create_dir_all(world.projects().join(SHOP).join(format!("gone-{number}/subagents"))).unwrap();
    }
    let output = world.run(&["list", "--json"]);
    let err = both(&output).1;
    assert_eq!(err.matches("only the agents are left").count(), 10, "{err}");
    assert!(err.contains("and 3 more problems like these"), "{err}");
}

#[test]
fn whoever_stops_reading_is_no_problem() {
    use std::io::Read;
    use std::process::Stdio;
    let world = World::new();
    for number in 0..2000 {
        world.session(SHOP, &format!("{number:08x}-many"), &[person(0.0, "go"), says(5.0, &format!("msg_{number}"))]);
    }
    let mut command = world.command(&["list", "--json"]);
    let mut program = command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    program.stdout.take().unwrap().read_exact(&mut [0; 10]).unwrap();
    let output = program.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(0));
    assert!(!both(&output).1.contains("roken"), "{output:?}");
}
