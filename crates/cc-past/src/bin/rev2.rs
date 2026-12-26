//! For whoever reviews: what `src/time` says of every session of a folder, of the days of a zone, and how long it takes.
#![allow(clippy::unwrap_used, reason = "only for the review")]

use cc_past::model::{Agent, Call, Event, Launch, MAIN, Ms, Sender, Session, What};
use cc_past::read::Past;
use cc_past::time::{Period, Stretch, Work, at_once, background, day, path, times, tools};
use jiff::tz::TimeZone;
use serde_json::json;
use std::path::Path;
use std::time::Instant;

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    match words[0].as_str() {
        "paths" => paths(&words[1]),
        "days" => words[2..].iter().for_each(|zone| days(zone, words[1].parse().unwrap())),
        "dates" => words[1..].iter().for_each(|text| dates(text)),
        "speed" => speed(),
        _ => panic!("paths, days, dates or speed"),
    }
}

fn paths(folder: &str) {
    let past = Past::open(Path::new(folder)).unwrap();
    for found in past.sessions() {
        let session = past.read(found);
        let Some(times) = times(&session) else {
            println!("{}", json!({"session": session.id, "nothing": true}));
            continue;
        };
        let begun = |one: &Stretch| one.begun.map(|one| format!("{one:?}"));
        let stretches: Vec<Vec<_>> = times
            .stretches
            .iter()
            .map(|all| all.iter().map(|one| json!([one.span.0, one.span.1, begun(one), one.going])).collect())
            .collect();
        let pieces: Vec<_> = path(&session, &times)
            .iter()
            .map(|one| json!([session.agents[one.agent].id, one.span.0, one.span.1]))
            .collect();
        let once = at_once(&times);
        let left: Vec<_> = (0..session.agents.len()).map(|agent| background(&session, &times, agent)).collect();
        println!(
            "{}",
            json!({
                "session": session.id, "whole": times.whole, "work": times.work.spans(), "total": times.work.total(),
                "stretches": stretches, "rounds": times.rounds, "path": pieces,
                "agents": session.agents.iter().map(|one| one.id.clone()).collect::<Vec<_>>(),
                "at_once": {"most": once.most, "ms": once.ms}, "tools": tools(&session), "background": left,
            })
        );
    }
}

/// From when until when each day of a year goes, as `--since` and `--until` take it, and the day of both ends.
fn days(name: &str, year: i16) {
    let Ok(zone) = TimeZone::get(name) else {
        println!("{name}\tnobody");
        return;
    };
    let far: Ms = 1 << 60;
    let all = Work::of(vec![(0, far)]);
    let mut date = jiff::civil::date(year, 1, 1);
    while date.year() == year {
        let text = date.to_string();
        let from = far - Period::new(Some(&text), None, &zone).unwrap().worked(&all);
        let until = Period::new(None, Some(&text), &zone).unwrap().worked(&all);
        println!("{name}\t{text}\t{from}\t{until}\t{}\t{}", day(from, &zone), day(until.saturating_sub(1), &zone));
        date = date.tomorrow().unwrap();
    }
}

fn dates(text: &str) {
    let zone = TimeZone::get("America/New_York").unwrap();
    let far: Ms = 1 << 60;
    let all = Work::of(vec![(0, far)]);
    let say = |at: Ms| cc_past::json::Utc(at).to_string();
    let since = Period::new(Some(text), None, &zone).map(|one| say(far - one.worked(&all)));
    let until = Period::new(None, Some(text), &zone).map(|one| say(one.worked(&all)));
    println!("{text:?}: since {since:?}, until {until:?}");
}

fn event(at: Ms, what: What) -> Event {
    Event { at, what }
}

const MORE: What = What::Work { more: true };
const OVER: What = What::Work { more: false };

fn one(id: &str, launch: Option<(usize, usize)>, events: Vec<Event>, calls: Vec<(Ms, Option<Ms>)>) -> Agent {
    let call = |(at, done): (Ms, Option<Ms>)| Call { tool: "Agent".into(), at, done, failed: false };
    Agent {
        id: id.to_owned(),
        parent: launch.map(|_| MAIN.to_owned()),
        launch: launch.map(|(agent, call)| Launch { agent, call }),
        events,
        calls: calls.into_iter().map(call).collect(),
        ..Agent::default()
    }
}

fn measure(what: &str, agents: Vec<Agent>) {
    let session = Session { id: "5f3c2a1b".to_owned(), agents, ..Session::default() };
    let begin = Instant::now();
    let times = times(&session).unwrap();
    let first = begin.elapsed();
    let pieces = path(&session, &times);
    let second = begin.elapsed();
    let once = at_once(&times);
    let left = (0..session.agents.len()).filter(|agent| background(&session, &times, *agent) == Some(true)).count();
    let third = begin.elapsed();
    let sum: Ms = pieces.iter().map(|one| one.span.1 - one.span.0).sum();
    let all: usize = times.stretches.iter().map(Vec::len).sum();
    println!(
        "{what}: {} agents, {all} stretches: times {first:?}, path {:?} ({} pieces), the rest {:?}; adds up {}, most {}, {left} in the background",
        session.agents.len(),
        second - first,
        pieces.len(),
        third - second,
        sum == times.work.total(),
        once.most,
    );
}

/// Numbers that look random and are always the same.
struct Dice(u64);
impl Dice {
    fn next(&mut self, most: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % most
    }
}

fn speed() {
    let message = |sender| What::Message(sender);
    // 5,000 agents in the background, each one asked 60 times. The main one gets a notice of each.
    let (many, again) = (5_000_u64, 60_u64);
    let mut main = vec![event(0, message(Sender::Person))];
    let mut calls = Vec::new();
    let mut agents = Vec::new();
    for n in 0..many {
        main.push(event(10 * n, MORE));
        calls.push((10 * n, Some(10 * n + 1)));
        let events = (0..again)
            .flat_map(|k| {
                let at = 10 * n + k * 1_000_000;
                [event(at + 2, message(Sender::Agent)), event(at + 400_000 + n * 37 % 5_000, OVER)]
            })
            .collect();
        agents.push(one(&format!("a{n}"), Some((0, usize::try_from(n).unwrap())), events, Vec::new()));
    }
    for k in 0..again * 100 {
        main.extend([event(400_000 + k * 10_000, message(Sender::Notice)), event(400_000 + k * 10_000 + 900, OVER)]);
    }
    agents.insert(0, one(MAIN, None, main, calls));
    measure("many in the background, asked again and again", agents);

    // The main one waits in front for 100,000 agents, one after another.
    let many = 100_000_u64;
    let main = std::iter::once(event(0, message(Sender::Person)))
        .chain((0..many).flat_map(|n| [event(100 * n + 10, MORE), event(100 * n + 90, MORE)]))
        .collect();
    let calls = (0..many).map(|n| (100 * n + 10, Some(100 * n + 90))).collect();
    let mut agents = vec![one(MAIN, None, main, calls)];
    for n in 0..many {
        let events = vec![event(100 * n + 12, message(Sender::Agent)), event(100 * n + 88, OVER)];
        agents.push(one(&format!("a{n}"), Some((0, usize::try_from(n).unwrap())), events, Vec::new()));
    }
    measure("in front, one after another", agents);

    // 20,000 one inside of another, and at the bottom one that nobody knows why it wakes up.
    let (deep, turns) = (20_000_usize, 100_000_u64);
    let end = 10 * turns + 5;
    let mut agents: Vec<Agent> = (0..deep)
        .map(|n| {
            let launch = (n > 0).then(|| (n - 1, 0));
            let begun = if n == 0 { Sender::Person } else { Sender::Agent };
            let id = if n == 0 { MAIN.to_owned() } else { format!("a{n}") };
            one(&id, launch, vec![event(0, message(begun)), event(end, OVER)], vec![(0, Some(end))])
        })
        .collect();
    let last =
        (0..turns).flat_map(|n| [event(10 * n + 5_000, message(Sender::Peer)), event(10 * n + 5_003, OVER)]).collect();
    agents.push(one("last", Some((deep - 1, 0)), last, Vec::new()));
    measure("one inside of another", agents);

    // Anything: 3,000 agents with 100 stretches, each launched by any other one, and with clocks that go back.
    let mut dice = Dice(88_172_645_463_325_252);
    let agents = (0..3_000_usize)
        .map(|n| {
            let mut at = dice.next(1_000_000);
            let mut events = Vec::new();
            for _ in 0..100 {
                let sender = [Sender::Person, Sender::Agent, Sender::Notice, Sender::Peer]
                    [usize::try_from(dice.next(4)).unwrap()];
                events.push(event(at, message(sender)));
                at = (at + dice.next(20_000)).saturating_sub(dice.next(5_000));
                events.push(event(at, if dice.next(3) == 0 { MORE } else { OVER }));
                at += dice.next(3_000);
            }
            let calls = (0..5)
                .map(|_| {
                    let at = dice.next(2_000_000);
                    (at, (dice.next(5) > 0).then(|| at + dice.next(2_000_000)))
                })
                .collect();
            let launch = (n > 0).then(|| {
                let agent = usize::try_from(dice.next(3_000)).unwrap();
                (agent, usize::try_from(dice.next(5)).unwrap())
            });
            let id = if n == 0 { MAIN.to_owned() } else { format!("a{n}") };
            one(&id, launch, events, calls)
        })
        .collect();
    measure("anything", agents);

    // At the end of time.
    let far = Ms::MAX;
    let agents = vec![
        one(
            MAIN,
            None,
            vec![
                event(0, message(Sender::Person)),
                event(far, OVER),
                event(far, message(Sender::Notice)),
                event(3, MORE),
            ],
            vec![(far, Some(0)), (0, Some(far)), (far, Some(far)), (far - 1, None)],
        ),
        one("a", Some((0, 1)), vec![event(far - 5, message(Sender::Agent)), event(far, MORE)], Vec::new()),
        one("b", Some((0, 0)), vec![event(far, message(Sender::Agent)), event(far, MORE)], Vec::new()),
        one("c", Some((0, 2)), vec![event(far, MORE), event(0, message(Sender::Peer)), event(far, OVER)], Vec::new()),
    ];
    measure("at the end of time", agents);
}
