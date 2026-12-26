//! What was said in a session, in every place where it can be, and every answer of the program. None of it may get out,
//! and nothing may change where Claude Code keeps it.

mod common;

use common::*;
use serde_json::{Value, json};

/// Something that somebody said. Only its place says what it is.
fn said(place: &str) -> String {
    format!("quiet-horse-{place}")
}

/// A session where everything that is not a number or a name has a secret.
fn world() -> World {
    let world = World::new();
    let call = json!({
        "type": "tool_use", "id": "toolu_a", "name": "Agent",
        "input": { "prompt": said("input"), "description": said("asked") },
    });
    let thought = json!({ "type": "thinking", "thinking": said("thinking"), "signature": said("signature") });
    let block = json!({ "type": "tool_result", "tool_use_id": "toolu_a", "content": [{ "type": "text", "text": said("result") }] });
    let secret = "/home/ana/quiet-horse-above/shop";
    let more = json!({
        "cwd": secret, "gitBranch": said("branch"), "slug": said("slug"), "requestId": said("request"),
        "toolUseResult": { "stdout": said("stdout"), "filePath": said("path") },
    });
    let lines = [
        json!({ "type": "summary", "summary": said("summary"), "leafUuid": "x" }),
        json!({ "type": "custom-title", "customTitle": said("title"), "sessionId": FIRST }),
        json!({ "type": "last-prompt", "lastPrompt": said("last"), "sessionId": FIRST }),
        with(line("queue-operation", 0.0, json!({ "content": said("queue") })), more.clone()),
        with(person(0.0, &said("prompt")), more.clone()),
        with(answer(1.0, "msg_0", FEW, thought), more.clone()),
        with(answer(2.0, "msg_1", FEW, json!({ "type": "text", "text": said("answer") })), more.clone()),
        with(answer(3.0, "msg_1", FEW, call), more.clone()),
        with(line("user", 30.0, json!({ "message": { "role": "user", "content": [block] } })), more.clone()),
        with(line("user", 31.0, json!({ "isMeta": true, "message": { "content": said("reminder") } })), more.clone()),
        with(line("attachment", 32.0, json!({ "attachment": { "content": said("attachment") } })), more.clone()),
        with(says(40.0, "msg_2"), more.clone()),
        with(uses(41.0, "msg_3", &format!("Task\" prompt=\"{}", said("tool")), "toolu_b"), more.clone()),
    ];
    let file = format!("{}{{\"broken\": \"{}\n{{\"half\": \"{}", text(&lines), said("broken"), said("half"));
    world.write(&format!("home/.claude/projects/-home-ana-quiet-horse-above-shop/{FIRST}.jsonl"), file);
    let folder = format!("home/.claude/projects/-home-ana-quiet-horse-above-shop/{FIRST}");
    let agent = [with(task(4.0, &said("task")), more.clone()), with(says(29.0, "msg_a"), more)];
    world.write(&format!("{folder}/subagents/agent-a1.jsonl"), text(&agent));
    let about =
        with(about("Explore", "Look for the slow test", "toolu_a"), json!({ "worktreePath": said("worktree") }));
    world.write(&format!("{folder}/subagents/agent-a1.meta.json"), about.to_string());
    world.write(&format!("{folder}/subagents/agent-b2.jsonl"), said("not JSON"));
    world.write(&format!("{folder}/subagents/agent-b2.meta.json"), said("not JSON"));
    world.write(&format!("{folder}/tool-results/one.txt"), said("kept"));
    world.write(
        &format!("home/.claude/projects/-home-ana-quiet-horse-above-shop/{SECOND}.jsonl"),
        text(&[person(0.0, &said("nothing"))]),
    );
    world
}

/// Every answer that it has, and what it says when something is wrong.
fn answers(world: &World, more: &[&str]) -> Vec<(String, String)> {
    let page = world.path("page.html");
    let asked: [&[&str]; 14] = [
        &["list"],
        &["list", "--json"],
        &["show", FIRST],
        &["show", FIRST, "--json"],
        &["show", SECOND],
        &["show", "nobody"],
        &["cost", "--by", "day"],
        &["cost", "--by", "project"],
        &["cost", "--by", "project", "--json"],
        &["cost", "--by", "model", "--json"],
        &["cost", "--by", "agent", "--json"],
        &["compare", FIRST, SECOND],
        &["compare", FIRST, SECOND, "--json"],
        &["page", FIRST, "--out", page.to_str().unwrap()],
    ];
    let mut all: Vec<_> = asked
        .iter()
        .map(|arguments| {
            let (out, err) = both(&world.run(&[*arguments, more].concat()));
            (arguments.join(" "), out + &err)
        })
        .collect();
    all.push(("the page".to_owned(), std::fs::read_to_string(page).unwrap()));
    all
}

#[test]
fn nothing_that_was_said_gets_out() {
    let world = world();
    for (what, text) in answers(&world, &[]) {
        for secret in ["quiet-horse", "/home/ana", "-home-ana", ".claude"] {
            assert!(!text.contains(secret), "{what}: {secret} is in\n{text}");
        }
    }
}

#[test]
fn names_are_said_and_with_no_names_they_are_numbers() {
    let world = world();
    world.write(
        &format!("home/.claude/projects/-srv-teapot/{}.jsonl", "aa"),
        text(&[
            with(person(0.0, "x"), json!({ "cwd": "/srv/teapot" })),
            uses(1.0, "msg_t", "mcp__acme__look", "toolu_t"),
        ]),
    );
    let agents = |folder: &str| format!("home/.claude/projects/-srv-teapot/aa/subagents/{folder}");
    world.write(&agents("agent-afixer-01.jsonl"), text(&[task(0.0, "x"), says(5.0, "msg_f")]));
    let about = json!({ "agentType": "acme-fixer", "description": "Mend the till" });
    world.write(&agents("agent-afixer-01.meta.json"), about.to_string());
    let below = json!({ "agentType": "Explore", "description": "Mend the till", "parentAgentId": "afixer-01" });
    world.write(&agents("agent-a2.jsonl"), text(&[task(1.0, "x"), says(2.0, "msg_g")]));
    world.write(&agents("agent-a2.meta.json"), below.to_string());
    let names = ["shop", "teapot", "Look for the slow test", "Mend the till", "acme", "fixer"];
    let mut with: Vec<_> = answers(&world, &[]);
    let mut without = answers(&world, &["--no-names"]);
    for (all, more) in [(&mut with, &[][..]), (&mut without, &["--no-names"][..])] {
        for arguments in [&["show", "aa", "--json"][..], &["show", "aa"]] {
            all.push((arguments.join(" "), both(&world.run(&[arguments, more].concat())).0));
        }
    }
    let there = |all: &[(String, String)], name: &str| all.iter().any(|(_, text)| text.contains(name));
    for name in names {
        assert!(there(&with, name), "{name} is nowhere");
        assert!(!there(&without, name), "{name} is there");
    }
    // Who was one is still one, and two are two.
    let list: Vec<Value> = world.json(&["list", "--no-names"]);
    let projects: std::collections::BTreeSet<_> = list.iter().map(|one| one["project"].as_str().unwrap()).collect();
    assert_eq!(projects.into_iter().collect::<Vec<_>>(), ["project 1", "project 2"]);
    let show = world.one(&["show", FIRST, "--no-names"]);
    assert_eq!((&show["by_agent"][0]["name"], &show["by_agent"][1]["name"]), (&Value::Null, &json!("agent 1")));
    assert_eq!((&show["by_agent"][1]["type"], &show["by_tool"][0]["tool"]), (&json!("Explore"), &json!("Agent")));
    // And who looks for one by its name still finds it.
    assert_eq!(world.json(&["list", "--no-names", "--project", "tea"]).len(), 1);
}

#[test]
fn it_only_reads() {
    let world = world();
    let before = everything(&world.path("home"));
    answers(&world, &[]);
    // Not even a page goes there, however somebody says where that is.
    let inside = world.projects().join("page.html");
    let session = world.projects().join(format!("-home-ana-quiet-horse-above-shop/{FIRST}.jsonl"));
    let link = world.path("link");
    std::os::unix::fs::symlink(world.projects(), &link).unwrap();
    for out in [inside, session, link.join("page.html"), world.path("home/.claude/projects/new/page.html")] {
        let output = world.run(&["page", FIRST, "--out", out.to_str().unwrap()]);
        assert_eq!(output.status.code(), Some(2), "{}", out.display());
        assert!(!both(&output).1.contains("quiet-horse"));
    }
    assert!(everything(&world.path("home")) == before, "something has changed in the folder of Claude Code");
}
