//! What a person reads, whole and word by word. Who changes it sees here what they have changed.

mod common;

use common::*;
use serde_json::json;

/// Three sessions: one that takes minutes, one that goes on the next day and has something of all that can be missing, and
/// one of which nobody knows how long it took.
fn world() -> World {
    let world = World::new();
    shop(&world);
    let tea = |line| with(line, json!({ "cwd": "/srv/ana/tea" }));
    let evening = 13.5 * 3600.0;
    let lines = [
        says(evening - 1.0, "msg_t0"),
        person(evening, "go"),
        uses(evening + 4.0, "msg_t1", "mcp__acme__look", "toolu_t1"),
        result(evening + 6.5, "toolu_t1"),
        uses(evening + 7.0, "msg_t2", "Bash", "toolu_t2"),
        person(evening + 3600.0, "go on"),
        with_model(says(evening + 3601.0, "msg_t3"), "claude-new-1"),
        with_model(says(evening + 5400.0, "msg_t4"), "claude-new-1"),
        person(evening + 7200.0, "nothing"),
    ];
    let file = format!("{}no\n", text(&lines.map(tea)));
    world.write(&format!("home/.claude/projects/-srv-ana-tea/{SECOND}.jsonl"), file);
    let agent = format!("home/.claude/projects/-srv-ana-tea/{SECOND}/subagents/agent-a7.jsonl");
    world.write(&agent, text(&[task(evening + 5000.0, "x"), says(evening + 5000.5, "msg_a7")]));
    let old = [says(-90_000.0, "msg_o1"), says(-89_000.0, "msg_o2")];
    world.session(SHOP, "0a1b2c3d-old", &old);
    world
}

fn same(name: &str, said: &str) {
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/words/{name}.txt"));
    let expected = std::fs::read_to_string(&file).unwrap_or_default();
    assert!(said == expected, "{name}.txt says something else. This is what there is now:\n{said}");
}

#[test]
fn a_list_is_read_like_this() {
    same("list", &world().say(&["list"]));
}

#[test]
fn a_session_is_read_like_this() {
    same("show", &world().say(&["show", FIRST]));
}

#[test]
fn a_session_of_two_days_where_things_are_missing_is_read_like_this() {
    same("show-missing", &world().say(&["show", SECOND]));
}

#[test]
fn a_session_without_times_is_read_like_this() {
    same("show-untimed", &world().say(&["show", "0a"]));
}

#[test]
fn a_cost_is_read_like_this() {
    let world = world();
    let all = ["day", "project", "model", "agent"].map(|by| world.say(&["cost", "--by", by]));
    same("cost", &all.join("\n"));
}

#[test]
fn two_sessions_are_read_like_this() {
    same("compare", &world().say(&["compare", FIRST, SECOND]));
}

/// A page without its style and without its marks: each cell with a bar behind.
#[test]
fn a_page_is_read_like_this() {
    let world = world();
    let out = world.path("page.html");
    world.say(&["page", SECOND, "--out", out.to_str().unwrap()]);
    let page = std::fs::read_to_string(out).unwrap();
    let page =
        page.split_once("<body>").unwrap().1.replace("</td>", " | ").replace("</th>", " | ").replace("</dt>", ": ");
    let mut words = String::new();
    for piece in page.split('<') {
        // The drawing is in another test.
        words.push_str(piece.split_once('>').map_or(piece, |(_, words)| words));
    }
    let lines = words.lines().map(str::trim_end).filter(|line| !line.is_empty()).map(|line| format!("{line}\n"));
    same("page", &lines.collect::<String>());
}
