//! Who the end waited for, from the files on: agents that are waited for, others that work behind, and both at once.

mod common;

use common::*;
use serde_json::{Value, json};

/// The path of the first session, in seconds.
fn path(world: &World) -> Vec<(String, f64)> {
    let one = world.one(&["show", FIRST]);
    let seconds = |piece: &Value| piece["ms"].as_u64().unwrap() as f64 / 1000.0;
    let piece = |piece: &Value| (piece["agent"].as_str().unwrap().to_owned(), seconds(piece));
    let path: Vec<_> = one["path"].as_array().unwrap().iter().map(piece).collect();
    // What each agent has is the same in its own line, and all of it is what the session worked.
    for agent in one["by_agent"].as_array().unwrap() {
        let of = path.iter().filter(|(name, _)| agent["agent"] == **name).map(|(_, seconds)| seconds * 1000.0);
        assert_eq!(of.sum::<f64>().round() as u64, agent["path_ms"], "{agent}");
    }
    assert_eq!(path.iter().map(|(_, seconds)| seconds * 1000.0).sum::<f64>().round() as u64, one["working_ms"]);
    path
}

fn said(all: &[(&str, f64)]) -> Vec<(String, f64)> {
    all.iter().map(|(agent, seconds)| ((*agent).to_owned(), *seconds)).collect()
}

/// An agent that works from one moment to another without a pause.
fn agent(world: &World, id: &str, call: &str, from: f64, to: f64) {
    let lines = [task(from, "x"), says(to, &format!("msg_{id}"))];
    world.agent(FIRST, id, Some(about("Explore", id, call)), &lines);
}

#[test]
fn whoever_works_behind_has_nothing_of_the_wait_for_another() {
    let world = World::new();
    let main = [
        person(0.0, "look"),
        uses(5.0, "msg_1", "Agent", "toolu_a"),
        result(5.1, "toolu_a"),
        uses(7.0, "msg_2", "Agent", "toolu_b"),
        result(7.1, "toolu_b"),
        uses(10.0, "msg_3", "Agent", "toolu_c"),
        result(250.0, "toolu_c"),
        says(260.0, "msg_4"),
        notice(300.0),
        says(305.0, "msg_5"),
        notice(400.0),
        says(410.0, "msg_6"),
    ];
    world.session(SHOP, FIRST, &main);
    agent(&world, "a1", "toolu_a", 5.0, 300.0);
    agent(&world, "b2", "toolu_b", 7.0, 400.0);
    agent(&world, "c3", "toolu_c", 10.0, 250.0);
    let path = path(&world);
    let pieces = [("main", 10.0), ("c3", 240.0), ("main", 10.0), ("b2", 40.0), ("main", 5.0), ("b2", 95.0)];
    assert_eq!(path, said(&[&pieces[..], &[("main", 10.0)]].concat()));
}

#[test]
fn an_agent_is_waited_for_until_it_answers_and_not_after() {
    let world = World::new();
    let main = |answers: f64| {
        [
            person(0.0, "look"),
            uses(10.0, "msg_1", "Agent", "toolu_a"),
            result(answers, "toolu_a"),
            says(answers + 10.0, "msg_2"),
        ]
    };
    // Its last line comes a moment after its answer.
    world.session(SHOP, FIRST, &main(70.0));
    agent(&world, "a1", "toolu_a", 10.0, 70.003);
    assert_eq!(path(&world), said(&[("main", 10.0), ("a1", 60.0), ("main", 10.0)]));
    // Somebody put it behind after two minutes.
    world.session(SHOP, FIRST, &main(130.0));
    agent(&world, "a1", "toolu_a", 10.0, 300.0);
    assert_eq!(path(&world), said(&[("main", 10.0), ("a1", 120.0), ("main", 10.0), ("a1", 160.0)]));
    // It never answered: whoever launched it was closed.
    world.session(SHOP, FIRST, &main(0.0)[..2]);
    assert_eq!(path(&world), said(&[("main", 10.0), ("a1", 290.0)]));
}

#[test]
fn the_last_one_to_end_has_the_wait_whatever_the_others_left_behind() {
    let world = World::new();
    let main = [
        person(0.0, "look"),
        answer(10.0, "msg_1", FEW, call("Agent", "toolu_a")),
        answer(10.0, "msg_1", FEW, call("Agent", "toolu_b")),
        // The answers are written when both have ended, and not in the order in which they did.
        result(70.0, "toolu_b"),
        result(70.001, "toolu_a"),
        says(120.0, "msg_2"),
    ];
    world.session(SHOP, FIRST, &main);
    let first =
        [task(10.0, "x"), uses(20.0, "msg_a1", "Agent", "toolu_c"), result(21.0, "toolu_c"), says(40.0, "msg_a2")];
    world.agent(FIRST, "a1", Some(about("Explore", "a1", "toolu_a")), &first);
    agent(&world, "b2", "toolu_b", 10.0, 69.0);
    agent(&world, "c3", "toolu_c", 20.0, 100.0);
    assert_eq!(path(&world), said(&[("main", 10.0), ("b2", 59.0), ("main", 51.0)]));
}

#[test]
fn a_call_without_an_agent_that_says_it_is_of_one_that_does_not_say_its_call() {
    let world = World::new();
    let main =
        [person(0.0, "look"), uses(10.0, "msg_1", "Agent", "toolu_a"), result(50.0, "toolu_a"), says(60.0, "msg_2")];
    world.session(SHOP, FIRST, &main);
    world.agent(FIRST, "a1", None, &[task(10.0, "x"), says(50.0, "msg_a")]);
    assert_eq!(path(&world), said(&[("main", 10.0), ("a1", 40.0), ("main", 10.0)]));
    // This one is known to be of a call that nobody has seen, and it works at the same time.
    let more = json!({ "description": "seen nowhere", "toolUseId": "toolu_z" });
    world.agent(FIRST, "b2", Some(more), &[task(10.0, "x"), says(20.0, "msg_b")]);
    assert_eq!(path(&world), said(&[("main", 10.0), ("a1", 40.0), ("main", 10.0)]));
}
