//! Sessions in a few letters, for the tests of time: what happened to each agent and when, without any file.
//!
//! `P0 T10 T70 A80` is a message of the person at 0 seconds, a call and a result at 10 and at 70, and the end of an answer at
//! 80. Moments are in seconds, in the order of the file, and can go back.
#![allow(dead_code, reason = "each file of tests uses a part")]

use cc_past::model::{Agent, Call, Event, Launch, MAIN, Ms, Sender, Session, What};
use proptest::prelude::*;

/// A second.
pub const S: Ms = 1_000;

/// What each letter is.
fn what(letter: char) -> What {
    match letter {
        'P' => What::Message(Sender::Person),
        // An order, or another message of an agent.
        'O' => What::Message(Sender::Agent),
        'N' => What::Message(Sender::Notice),
        'X' => What::Message(Sender::Peer),
        // A call, or its result.
        'T' => What::Work { more: true },
        'A' => What::Work { more: false },
        'S' => What::Stopped,
        _ => panic!("nobody knows what {letter} is"),
    }
}

/// The main agent.
pub fn lead(events: &str) -> Agent {
    let event = |word: &str| Event { at: ms(word[1..].parse().unwrap()), what: what(word.chars().next().unwrap()) };
    let events = events.split_whitespace().map(event).collect();
    Agent { id: MAIN.to_owned(), kind: Some(MAIN.to_owned()), events, ..Agent::default() }
}

/// Another one, that the agent `parent` launched with its call number `launch`.
pub fn agent(id: &str, parent: &str, launch: (usize, usize), events: &str) -> Agent {
    let launch = Some(Launch { agent: launch.0, call: launch.1 });
    Agent { id: id.to_owned(), kind: None, parent: Some(parent.to_owned()), launch, ..lead(events) }
}

/// The same agent, that called others: when, and when each result came.
pub fn calling(mut one: Agent, calls: &[(f64, f64)]) -> Agent {
    one.calls = calls.iter().map(|(at, done)| call("Agent", *at, Some(*done), false)).collect();
    one
}

pub fn call(tool: &str, at: f64, done: Option<f64>, failed: bool) -> Call {
    Call { tool: tool.into(), at: ms(at), done: done.map(ms), failed }
}

pub fn session(agents: Vec<Agent>) -> Session {
    Session { id: "5f3c2a1b".to_owned(), agents, ..Session::default() }
}

pub fn ms(seconds: f64) -> Ms {
    (seconds * 1000.0).round() as Ms
}

/// Any session, and most make no sense: clocks that go back, agents that launch each other, results before their calls, and
/// moments at the end of time.
pub fn anything() -> impl Strategy<Value = Session> {
    prop::collection::vec(any_agent(), 1..7).prop_map(|mut agents| {
        for (place, one) in agents.iter_mut().enumerate() {
            one.id = if place == 0 { MAIN.to_owned() } else { format!("a{place}") };
        }
        session(agents)
    })
}

fn any_agent() -> impl Strategy<Value = Agent> {
    // Few different moments, so that many things are at the same one.
    let start = prop_oneof![30 => 0..60_u64, 1 => Just(Ms::MAX / 250 - 5)];
    let events =
        prop::collection::vec((-4..=12_i64, prop::sample::select("PONXTTTAAAS".chars().collect::<Vec<_>>())), 0..12);
    let calls = prop::collection::vec((0..90_u64, prop::option::of(0..90_u64), any::<bool>()), 0..4);
    let parent = prop::option::of(0..8_usize);
    let launch = prop::option::of((0..8_usize, 0..4_usize));
    (start, events, calls, parent, launch).prop_map(|(mut at, events, calls, parent, launch)| Agent {
        parent: parent.map(|place| if place == 0 { MAIN.to_owned() } else { format!("a{place}") }),
        launch: launch.map(|(agent, call)| Launch { agent, call }),
        events: events
            .into_iter()
            .map(|(step, letter)| {
                at = at.saturating_add_signed(step);
                Event { at: at.saturating_mul(250), what: what(letter) }
            })
            .collect(),
        calls: calls
            .into_iter()
            .map(|(at, done, failed)| Call {
                tool: "Agent".into(),
                at: at * 250,
                done: done.map(|at| at * 250),
                failed,
            })
            .collect(),
        ..Agent::default()
    })
}
