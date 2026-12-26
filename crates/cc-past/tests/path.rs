//! Whom the end of a session was waiting for.

mod common;
mod events;

use cc_past::model::{Agent, Call, Event, Launch, MAIN, Ms, Sender, Session, What};
use cc_past::time::{Piece, Work, background, path, times};
use common::{BACKGROUND, FOREGROUND, NESTED, Place, START};
use events::{S, agent, anything, calling, lead, ms, session};
use proptest::prelude::*;
use std::cmp::Reverse;

/// The path, in seconds: `main 0-10, a 10-40`.
fn waited(session: &Session) -> String {
    let seconds = |at: Ms| at as f64 / 1000.0;
    let say = |piece: &Piece| {
        let (from, until) = piece.span;
        format!("{} {}-{}", session.agents[piece.agent].id, seconds(from), seconds(until))
    };
    let pieces: Vec<String> = path(session, &times(session).unwrap()).iter().map(say).collect();
    pieces.join(", ")
}

/// Whether nobody waited for each agent.
fn left(session: &Session) -> Vec<Option<bool>> {
    let times = times(session).unwrap();
    (0..session.agents.len()).map(|agent| background(session, &times, agent)).collect()
}

/// What is true of every path: it is all the work, in order and with nothing twice, and each piece is work of its agent.
fn whole(session: &Session) {
    let Some(times) = times(session) else { return };
    let path = path(session, &times);
    assert!(path.iter().all(|piece| piece.span.0 < piece.span.1), "{path:?}");
    assert!(path.windows(2).all(|two| two[0].span.1 <= two[1].span.0), "{path:?}");
    assert!(path.windows(2).all(|two| two[0].agent != two[1].agent || two[0].span.1 < two[1].span.0), "{path:?}");
    assert_eq!(Work::of(path.iter().map(|piece| piece.span).collect()).spans(), times.work.spans());
    assert_eq!(path.iter().map(|piece| piece.span.1 - piece.span.0).sum::<Ms>(), times.work.total());
    let own: Vec<Work> = times.stretches.iter().map(|all| Work::of(all.iter().map(|one| one.span).collect())).collect();
    for Piece { agent, span: (from, until) } in path {
        assert_eq!(own[agent].between(from, until), until - from, "agent {agent} did not work all of that");
    }
}

#[test]
fn while_it_waits_for_several_the_time_is_of_the_last_one() {
    let main = || calling(lead("P0 T10 T10 T40 T70 A80"), &[(10.0, 40.0), (10.0, 70.0)]);
    let a = || agent("a", MAIN, (0, 0), "O10 A40");
    let both = session(vec![main(), a(), agent("b", MAIN, (0, 1), "O10 A70")]);
    assert_eq!(waited(&both), "main 0-10, b 10-70, main 70-80");
    assert_eq!(left(&both), [None, Some(false), Some(false)]);
    // One began when the other one ended.
    let later = session(vec![main(), a(), agent("b", MAIN, (0, 1), "O40 A70")]);
    assert_eq!(waited(&later), "main 0-10, a 10-40, b 40-70, main 70-80");
    // They ended at once: it is of the first one, and not of both.
    let same = calling(lead("P0 T10 T10 T40 T40 A80"), &[(10.0, 40.0), (10.0, 40.0)]);
    let same = session(vec![same, a(), agent("b", MAIN, (0, 1), "O10 A40")]);
    assert_eq!(waited(&same), "main 0-10, a 10-40, main 40-80");
}

#[test]
fn the_same_goes_for_the_agents_of_an_agent() {
    let main = calling(lead("P0 T10 T90 A100"), &[(10.0, 90.0)]);
    let x = calling(agent("x", MAIN, (0, 0), "O10 T20 T20 T60 T80 A90"), &[(20.0, 60.0), (20.0, 80.0)]);
    let y = agent("y", "x", (1, 0), "O20 A60");
    let z = agent("z", "x", (1, 1), "O20 A80");
    let session = session(vec![main, x, y, z]);
    assert_eq!(waited(&session), "main 0-10, x 10-20, z 20-80, x 80-90, main 90-100");
    assert_eq!(left(&session), [None, Some(false), Some(false), Some(false)]);
}

#[test]
fn in_the_background_the_end_waits_for_the_last_one_to_tell() {
    let calls = [(10.0, 10.5), (10.0, 10.5)];
    let main = calling(lead("P0 T10 T10 T10.5 T10.5 A12 N40 A45 N100 A110"), &calls);
    let two = session(vec![main, agent("a", MAIN, (0, 0), "O10 A40"), agent("b", MAIN, (0, 1), "O10 A100")]);
    // Neither the first one nor what the main agent did when it told.
    assert_eq!(waited(&two), "main 0-10, b 10-100, main 100-110");
    assert_eq!(left(&two), [None, Some(true), Some(true)]);

    // One tells, and what the main agent does then goes on until the other one tells.
    let main = calling(lead("P0 T10 T10.2 T11 T11.2 A12 N100 T299 N300 A400"), &[(10.0, 10.2), (11.0, 11.2)]);
    let two = session(vec![main, agent("b", MAIN, (0, 0), "O10 A100"), agent("w", MAIN, (0, 1), "O11 A300")]);
    assert_eq!(waited(&two), "main 0-10, b 10-100, main 100-299, w 299-300, main 300-400");

    // Nobody waited for the one that goes on after the main agent has ended, and the session ends with it.
    let main = calling(lead("P0 T10 T10.2 A60"), &[(10.0, 10.2)]);
    let after = session(vec![main, agent("a", MAIN, (0, 0), "O10 A80")]);
    assert_eq!(waited(&after), "main 0-10, a 10-80");

    // It told while the main agent did something else, and that was read when it ended.
    let main = calling(lead("P0 T10 T10.2 A60 N40 A70"), &[(10.0, 10.2)]);
    let busy = session(vec![main, agent("a", MAIN, (0, 0), "O10 A40")]);
    assert_eq!(waited(&busy), "main 0-70");

    // What told was a command and not an agent.
    let command = session(vec![lead("P0 T10 T10.2 A12 N100 A110")]);
    assert_eq!(waited(&command), "main 0-12, main 100-110");
}

#[test]
fn an_agent_that_is_asked_again_is_in_the_path_again() {
    let main = calling(lead("P0 T10 T10.2 A12 N50 A60 P200 T205 T205.2 A210 N260 A270"), &[(10.0, 10.2)]);
    let session = session(vec![main, agent("a", MAIN, (0, 0), "O10 A50 O205 A260")]);
    // From 60 to 200 nobody worked, so it is of nobody.
    assert_eq!(waited(&session), "main 0-10, a 10-50, main 50-60, main 200-205, a 205-260, main 260-270");
}

#[test]
fn a_notice_in_the_middle_of_its_work_changes_nothing() {
    let main = calling(lead("P0 T10 T10.2 A12 P20 T49 N50 A90"), &[(10.0, 10.2)]);
    let session = session(vec![main, agent("a", MAIN, (0, 0), "O10 A50")]);
    assert_eq!(waited(&session), "main 0-10, a 10-20, main 20-49, a 49-50, main 50-90");
}

#[test]
fn without_knowing_who_launched_it_nobody_waited_for_it() {
    let main = calling(lead("P0 T10 T70 A80"), &[(10.0, 70.0)]);
    // Nothing beside its file.
    let nobody = Agent { parent: None, launch: None, ..agent("a", MAIN, (0, 0), "O10 A70") };
    let session = events::session(vec![main.clone(), nobody]);
    assert_eq!(waited(&session), "main 0-80");
    assert_eq!(left(&session), [None, None]);
    // Whoever launched it has no file, so it is as if the main agent had.
    let gone = Agent { launch: None, ..agent("a", "gone", (0, 0), "O10 A90") };
    let session = events::session(vec![main.clone(), gone]);
    assert_eq!(waited(&session), "main 0-10, a 10-90");
    assert_eq!(left(&session), [None, None]);
    // And it is the main agent whom it tells that it has ended.
    let told = calling(lead("P0 T10 T10.1 A12 N90 A100"), &[(10.0, 10.1)]);
    let gone = Agent { launch: None, ..agent("a", "gone", (0, 0), "O10 A90") };
    let session = events::session(vec![told, gone, agent("b", MAIN, (0, 0), "O11 A95")]);
    assert_eq!(waited(&session), "main 0-10, a 10-90, main 90-100");
    // The call has no result, or it did nothing yet: nobody can say whether somebody was waiting.
    let mut cut = main;
    cut.calls[0].done = None;
    let session = events::session(vec![cut, agent("a", MAIN, (0, 0), "O10 A90"), agent("b", MAIN, (0, 0), "O10")]);
    assert_eq!(waited(&session), "main 0-10, a 10-90");
    assert_eq!(left(&session), [None, None, None]);
}

#[test]
fn a_fork_is_waited_for_as_any_other() {
    let main = calling(lead("P0 T10 T10.1 A12 N95 A105"), &[(10.0, 10.1)]);
    let session = session(vec![main, agent("f", MAIN, (0, 0), "O10.1 A95")]);
    assert_eq!(waited(&session), "main 0-10.1, f 10.1-95, main 95-105");
}

#[test]
fn a_result_says_until_when_somebody_waited() {
    // The files of two agents may not agree on a moment, but not by more than a second.
    let main = |done| calling(lead("P0 T10 T70 A80"), &[(10.0, done)]);
    let late = session(vec![main(70.0), agent("a", MAIN, (0, 0), "O9.5 A70.4")]);
    assert_eq!((waited(&late), left(&late)[1]), ("main 0-9.5, a 9.5-70.4, main 70.4-80".to_owned(), Some(false)));

    // It began in front and somebody sent it to the background: until then the main agent did nothing but wait.
    let main = calling(lead("P0 T10 T30 A100"), &[(10.0, 30.0)]);
    let sent = session(vec![main, agent("a", MAIN, (0, 0), "O10 A90")]);
    assert_eq!((waited(&sent), left(&sent)[1]), ("main 0-10, a 10-30, main 30-100".to_owned(), Some(true)));

    // One in the background that ends at once. The main agent went on, and was not waiting.
    let main = calling(lead("P0 T10 T10.1 A60"), &[(10.0, 10.1)]);
    let short = session(vec![main, agent("a", MAIN, (0, 0), "O10 A10.9")]);
    assert_eq!((waited(&short), left(&short)[1]), ("main 0-60".to_owned(), Some(true)));
}

#[test]
fn whoever_launched_an_agent_was_needed_before_it() {
    // The person writes while the main agent waits, so its work is cut just after the call, and the agent began a bit later.
    // Another one was at work all the time, and the end did not wait for it.
    let calls = [(5.0, 5.1), (10.0, 70.0)];
    let main = calling(lead("P0 T5 T5.1 T10 P30 T70 A80"), &calls);
    let other = agent("a", MAIN, (0, 0), "O5 A75");
    let session = events::session(vec![main, other, agent("b", MAIN, (0, 1), "O10.05 A70")]);
    assert_eq!(waited(&session), "main 0-10, a 10-10.05, b 10.05-70, main 70-80");

    // It got a notice before it did anything.
    let main = calling(lead("P0 T5 T5.1 T10 T10.1 A12 N70 A80"), &[(5.0, 5.1), (10.0, 10.1)]);
    let other = agent("a", MAIN, (0, 0), "O5 A75");
    let session = events::session(vec![main, other, agent("b", MAIN, (0, 1), "O10 N10.05 A70")]);
    assert_eq!(waited(&session), "main 0-10.05, b 10.05-70, main 70-80");
}

#[test]
fn a_message_that_was_waiting_begins_when_the_work_before_ends() {
    let main = |events| calling(lead(events), &[(5.0, 5.1)]);
    let other = || agent("a", MAIN, (0, 0), "O5 A25");
    // The person wrote at 8. The other one was still at work at 20, and nobody waited for it.
    assert_eq!(waited(&session(vec![main("P0 T5 T5.1 A20 P8 A40"), other()])), "main 0-40");
    // It was written before the answer ended and got its hour after: nobody reads an answer and writes in less than a second.
    let soon = session(vec![main("P0 T5 T5.1 A20 P20.3 A40"), other()]);
    assert_eq!(waited(&soon), "main 0-20, a 20-20.3, main 20.3-40");
    // The person took their time, and meanwhile there was only the other one.
    let slow = session(vec![main("P0 T5 T5.1 A20 P24 A40"), other()]);
    assert_eq!(waited(&slow), "main 0-5, a 5-24, main 24-40");
}

#[test]
fn what_makes_no_sense_adds_up_too() {
    let call = &[(10.0, 60.0)][..];
    // Two that launched each other, and one that launched itself.
    let one = |id, launch| calling(agent(id, "a", launch, "O10 T20 A50 N55 A70"), call);
    whole(&session(vec![lead("P0 A5"), one("a", (2, 0)), one("b", (1, 0)), one("c", (3, 0))]));
    // Everybody at once, and with the same id.
    let same = || agent("a", MAIN, (0, 0), "O10 A60");
    whole(&session(vec![calling(lead("P10 A60"), call), same(), same(), same()]));
    // The result came before the call, and the agent worked before both.
    let main = calling(lead("P0 T40 T20 A80"), &[(40.0, 20.0)]);
    whole(&session(vec![main, agent("a", MAIN, (0, 0), "O10 A60")]));
    // The clock of one goes back an hour in the middle, twice, and that of the other one does not.
    let main = calling(lead("P7200 T7210 T3700 A3710 N3720 A3730 P100 A7300"), &[(7210.0, 3700.0)]);
    whole(&session(vec![main, agent("a", MAIN, (0, 0), "O7210 A3690 O3000 A9000 O50 A60")]));
    // The call and the one that called are not there.
    whole(&session(vec![lead("P0 A5"), agent("a", MAIN, (0, 7), "O1 A9"), agent("b", MAIN, (9, 0), "O2 A8")]));
}

#[test]
fn a_message_goes_back_to_whoever_sent_it() {
    // The main agent asked for more half a second after the first answer. Another one was at work until later.
    let calls = [(5.0, 5.1), (5.0, 5.1)];
    let main = calling(lead("P0 T5 T5.1 T20.5 A40 N60 A70"), &calls);
    let asked = agent("a", MAIN, (0, 0), "O5 A20 O20.5 A60");
    let session = events::session(vec![main, asked, agent("b", MAIN, (0, 1), "O5 A65")]);
    assert_eq!(waited(&session), "main 0-20.5, a 20.5-60, main 60-70");

    // Another session wrote to an agent that the main one was waiting for, and that had nothing to do.
    let main = calling(lead("P0 T5 T5.1 T10 T70 A80 N90 A100"), &[(5.0, 5.1), (10.0, 70.0)]);
    let front = agent("a", MAIN, (0, 1), "O10 A30 X40 A70");
    let session = events::session(vec![main, agent("b", MAIN, (0, 0), "O5 A95"), front]);
    assert_eq!(waited(&session), "main 0-10, a 10-30, main 30-40, a 40-70, main 70-80, b 80-90, main 90-100");
}

/// The invented files say the same as the invented facts.
#[test]
fn from_the_files_it_is_the_same() {
    let place = Place::new();
    common::foreground(&place);
    common::background(&place);
    common::nested(&place);
    let past = cc_past::read::Past::open(&place.projects()).unwrap();
    for (id, expected) in [
        (FOREGROUND, "main 0-10, b1b1b1 10-70, main 70-80"),
        (BACKGROUND, "main 0-10, b2b2b2 10-100, main 100-110"),
        (NESTED, "main 0-10, c3c3c3 10-20, e3e3e3 20-80, c3c3c3 80-90, main 90-100"),
    ] {
        let mut session = past.read(past.sessions().iter().find(|one| one.id == id).unwrap());
        for agent in &mut session.agents {
            agent.events.iter_mut().for_each(|event| event.at -= START);
            for call in &mut agent.calls {
                (call.at, call.done) = (call.at - START, call.done.map(|done| done - START));
            }
        }
        assert_eq!(waited(&session), expected);
    }
}

#[test]
fn hundreds_of_thousands_of_stretches_are_no_problem() {
    let event = |at, what| Event { at, what };
    let (order, notice) = (What::Message(Sender::Agent), What::Message(Sender::Notice));
    let (more, over) = (What::Work { more: true }, What::Work { more: false });
    let with = |mut one: Agent, events: Vec<Event>| {
        one.events = events;
        one
    };

    // Two that wake each other, again and again.
    let turns = 100_000;
    let main = (0..turns).flat_map(|n| [event(4 * n, notice), event(4 * n + 1, over)]).collect();
    let other = (0..turns).flat_map(|n| [event(4 * n + 1, order), event(4 * n + 4, over)]).collect();
    let main = with(calling(lead(""), &[(0.0, 0.001)]), main);
    let two = session(vec![main, with(agent("a", MAIN, (0, 0), ""), other)]);
    whole(&two);
    assert_eq!(path(&two, &times(&two).unwrap()).len(), 2 * turns as usize);

    // All of them at the same moment, and none takes any time.
    let still = |at| (0..turns).flat_map(move |_| [event(at, notice), event(at, more)]);
    let main = still(5).chain([event(5, notice), event(9, over)]).collect();
    let main = with(calling(lead(""), &[(0.0, 0.005)]), main);
    whole(&session(vec![main, with(agent("a", MAIN, (0, 0), ""), still(5).collect())]));

    // Each one waits for the next one all the time, and at the bottom there are two that wake each other. From the first
    // one, somebody would go down through all of them every time.
    let (deep, turns) = (2_000, 20_000);
    let end = 4 * turns + 9;
    let mut agents: Vec<Agent> = (0..deep)
        .map(|place: usize| {
            let one = agent(&format!("a{place}"), MAIN, (place.saturating_sub(1), 0), "");
            with(calling(one, &[(0.0, end as f64)]), vec![event(0, order), event(end * S, over)])
        })
        .collect();
    agents[0].launch = None;
    let peer = What::Message(Sender::Peer);
    let last = (0..turns).flat_map(|n| [event((4 * n + 2) * S, notice), event((4 * n + 3) * S, over)]).collect();
    let other = (0..turns).flat_map(|n| [event(4 * n * S, peer), event((4 * n + 1) * S, over)]).collect();
    agents.push(with(calling(agent("last", MAIN, (deep - 1, 0), ""), &[(0.0, 0.1)]), last));
    agents.push(with(agent("other", MAIN, (deep, 0), ""), other));
    whole(&session(agents));
}

/// What an agent does. Before each of these it works for a while.
#[derive(Debug, Clone)]
enum Step {
    /// Launches these at once and waits for all of them. The person may write meanwhile, if it is the main agent.
    Wait(Vec<Vec<(Ms, Step)>>, bool),
    /// Launches one and goes on.
    Leave(Vec<(Ms, Step)>),
    /// Launches one, waits for so long and goes on, and the other one works for this much more.
    Send(Ms, Ms),
    /// Asks more of one that had ended.
    Again,
    /// Ends its turn, until one that it left tells that it has ended.
    Rest,
    /// Ends its turn, if it is the main agent, and there is already another message of the person. Its hour is before that or
    /// just after.
    Next(bool),
}

fn steps() -> impl Strategy<Value = Vec<(Ms, Step)>> {
    let long = || 100..20_000_u64;
    let step = prop_oneof![
        Just(Step::Again),
        Just(Step::Rest),
        any::<bool>().prop_map(Step::Next),
        (1_500..9_000_u64, 1_500..9_000_u64).prop_map(|(wait, more)| Step::Send(wait, more)),
    ];
    let step = step.prop_recursive(3, 24, 3, move |inner| {
        let steps = prop::collection::vec((long(), inner), 0..4);
        let several = (prop::collection::vec(steps.clone(), 1..4), any::<bool>());
        prop_oneof![several.prop_map(|(all, writes)| Step::Wait(all, writes)), steps.prop_map(Step::Leave)]
    });
    prop::collection::vec((long(), step), 0..6)
}

/// Plays a session in which it is known whom everybody waited for, because whoever waits says so.
#[derive(Default)]
struct Play {
    agents: Vec<Agent>,
    /// When each turn ended.
    ends: Vec<Ms>,
}

/// An agent that ended: when, which one, and all that was needed for it since the session began.
type Ended = (Ms, usize, Vec<Piece>);

impl Play {
    fn put(&mut self, who: usize, at: Ms, what: What) {
        self.agents[who].events.push(Event { at, what });
    }

    fn work(&mut self, who: usize, at: &mut Ms, needed: &mut Vec<Piece>, long: Ms) {
        needed.push(Piece { agent: who, span: (*at, *at + long) });
        *at += long;
        self.put(who, *at, What::Work { more: true });
    }

    fn rest(&mut self, who: usize, at: Ms) {
        self.put(who, at, What::Work { more: false });
        self.ends.push(at);
    }

    /// Calls another one, that is born just after.
    fn launch(&mut self, who: usize, at: Ms, needed: &[Piece], steps: &[(Ms, Step)]) -> (Launch, Ended) {
        let launch = Launch { agent: who, call: self.agents[who].calls.len() };
        self.agents[who].calls.push(Call { tool: "Agent".into(), at, done: None, failed: false });
        let (id, parent) = (format!("a{}", self.agents.len()), self.agents[who].id.clone());
        self.agents.push(Agent { id, parent: Some(parent), launch: Some(launch), ..Agent::default() });
        (launch, self.play(self.agents.len() - 1, at + 10, needed.to_vec(), Sender::Agent, steps))
    }

    fn result(&mut self, launch: Launch, at: Ms) {
        self.agents[launch.agent].calls[launch.call].done = Some(at);
        self.put(launch.agent, at, What::Work { more: true });
    }

    /// The first one of those that it left tells that it has ended. If there are none, that is all.
    fn told(&mut self, who: usize, at: &mut Ms, needed: &mut Vec<Piece>, left: &mut Vec<Ended>) -> Option<usize> {
        left.sort_by_key(|one| Reverse(one.0));
        let (end, other, its) = left.pop()?;
        self.put(who, end + 5, What::Message(Sender::Notice));
        // If it was doing something else, it reads it later.
        if end + 5 > *at {
            (*at, *needed) = (end + 5, its);
        }
        Some(other)
    }

    /// An agent gets a message and does all of this. It does not end before those that it left.
    fn play(&mut self, who: usize, at: Ms, needed: Vec<Piece>, from: Sender, steps: &[(Ms, Step)]) -> Ended {
        let (mut at, mut needed) = (at, needed);
        let (mut left, mut free) = (Vec::new(), Vec::new());
        self.put(who, at, What::Message(from));
        for (long, step) in steps {
            self.work(who, &mut at, &mut needed, *long);
            match step {
                Step::Wait(some, writes) => {
                    let mut all: Vec<(Launch, Ended)> =
                        some.iter().map(|steps| self.launch(who, at, &needed, steps)).collect();
                    all.sort_by_key(|(_, one)| one.0);
                    if *writes && who == 0 {
                        self.put(who, at + (all[0].1.0 - at) / 2, What::Message(Sender::Person));
                    }
                    for (launch, (end, ..)) in &all {
                        self.result(*launch, end + 5);
                    }
                    let (_, (end, _, its)) = all.pop().unwrap();
                    (at, needed) = (end + 5, its);
                    needed.push(Piece { agent: who, span: (end, end + 5) });
                }
                Step::Leave(steps) => {
                    let (launch, one) = self.launch(who, at, &needed, steps);
                    self.result(launch, at + 20);
                    needed.push(Piece { agent: who, span: (at, at + 20) });
                    at += 20;
                    left.push(one);
                }
                Step::Send(wait, more) => {
                    let (launch, one) = self.launch(who, at, &needed, &[(wait + more, Step::Rest)]);
                    at += 10 + wait;
                    self.result(launch, at);
                    let until = |piece: &Piece| Piece { span: (piece.span.0, piece.span.1.min(at)), ..*piece };
                    needed = one.2.iter().filter(|piece| piece.span.0 < at).map(until).collect();
                    left.push(one);
                }
                Step::Again => {
                    if let Some(other) = free.pop() {
                        left.push(self.play(other, at, needed.clone(), Sender::Agent, &[]));
                    }
                }
                Step::Rest => {
                    if !left.is_empty() {
                        self.rest(who, at);
                        free.extend(self.told(who, &mut at, &mut needed, &mut left));
                    }
                }
                Step::Next(after) => {
                    if who == 0 {
                        self.rest(who, at);
                        let later = std::env::var("NEXT").ok().and_then(|ms| ms.parse().ok()).unwrap_or(300);
                        let wrote = if *after { at + later } else { at - 50 };
                        self.put(who, wrote, What::Message(Sender::Person));
                        at = at.max(wrote);
                    }
                }
            }
        }
        loop {
            self.work(who, &mut at, &mut needed, 100);
            self.rest(who, at);
            if self.told(who, &mut at, &mut needed, &mut left).is_none() {
                return (at, who, needed);
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { max_global_rejects: 100_000, ..ProptestConfig::with_cases(2_000) })]

    #[test]
    fn the_path_has_no_holes_and_nothing_twice(session in anything()) {
        whole(&session);
    }

    #[test]
    fn whoever_was_needed_is_in_the_path(rounds in prop::collection::vec(steps(), 1..3)) {
        let mut play = Play { agents: vec![lead("")], ..Play::default() };
        let (mut at, mut needed) = (0, Vec::new());
        for steps in &rounds {
            (at, _, needed) = play.play(0, at, needed, Sender::Person, steps);
            at += 10 * S;
        }
        // If two end nearly at once, nobody can tell which one it was.
        play.ends.sort_unstable();
        prop_assume!(play.ends.windows(2).all(|two| two[1] - two[0] > ms(0.05)));
        let session = session(play.agents);
        whole(&session);
        let path = path(&session, &times(&session).unwrap());
        for Piece { agent, span } in needed {
            let own = path.iter().filter(|piece| piece.agent == agent);
            let there: Ms = own.map(|piece| piece.span.1.min(span.1).saturating_sub(piece.span.0.max(span.0))).sum();
            prop_assert_eq!(there, span.1 - span.0, "agent {} was needed in {:?}, and the path is {:?}", agent, span, path);
        }
    }
}
