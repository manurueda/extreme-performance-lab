//! When each agent worked, what the tools took, how many worked at once, and the days.

mod common;
mod events;

use cc_past::json::ByTool;
use cc_past::model::{MAIN, Ms, Sender, Session};
use cc_past::read::Past;
use cc_past::time::{Period, Span, Times, Work, at_once, day, times, tools};
use common::{Place, START};
use events::{S, agent, anything, call, calling, lead, ms, session};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use proptest::prelude::*;

fn of(session: &Session) -> Times {
    times(session).unwrap()
}

/// The stretches of an agent, in seconds.
fn spans(times: &Times, agent: usize) -> Vec<(f64, f64)> {
    times.stretches[agent].iter().map(|one| seconds(one.span)).collect()
}

fn seconds(span: Span) -> (f64, f64) {
    (span.0 as f64 / 1000.0, span.1 as f64 / 1000.0)
}

/// Those of a session with nobody but the main agent.
fn alone(events: &str) -> Vec<(f64, f64)> {
    spans(&of(&session(vec![lead(events)])), 0)
}

#[test]
fn a_stretch_goes_from_a_message_to_the_last_thing_that_it_did() {
    // Until the last line before the next message, and not until the message.
    assert_eq!(alone("P0 A3 T5 T9 A10 P100 A107"), [(0.0, 10.0), (100.0, 107.0)]);
    // A result that ends it is as good as an answer.
    assert_eq!(alone("P0 T5 T9 P20 A21"), [(0.0, 9.0), (20.0, 21.0)]);
    let times = of(&session(vec![lead("P0 T5 T9 N20 A21")]));
    let [one, two] = times.stretches[0].as_slice() else { panic!("there are two") };
    assert_eq!((one.begun, one.going), (Some(Sender::Person), true));
    assert_eq!((two.begun, two.going), (Some(Sender::Notice), false));
}

#[test]
fn whoever_sends_it_a_message_begins_a_stretch_and_a_reminder_does_not() {
    for (letter, sender) in [("P", Sender::Person), ("O", Sender::Agent), ("N", Sender::Notice), ("X", Sender::Peer)] {
        let times = of(&session(vec![lead(&format!("P0 A5 {letter}50 A60"))]));
        assert_eq!(spans(&times, 0), [(0.0, 5.0), (50.0, 60.0)], "{letter}");
        assert_eq!(times.stretches[0][1].begun, Some(sender));
    }
    // That the person stops it begins nothing. It ends what was going on, and the last line of that is still its end.
    let stopped = of(&session(vec![lead("P0 T5 S30 P90 A95")]));
    assert_eq!(spans(&stopped, 0), [(0.0, 5.0), (90.0, 95.0)]);
    assert!(!stopped.stretches[0][0].going);

    // From the files: all that counts for nothing is there, between one thing and the next.
    let place = Place::new();
    let mut writer = place.session("shop", "5f3c2a1b");
    writer.noise(1.0).person(10.0).noise(11.0).says(15.0, "r1").noise(500.0).stops(600.0).noise(700.0);
    writer.peer(1000.0).says(1004.0, "r2").noise(2000.0);
    let past = Past::open(&place.projects()).unwrap();
    let times = of(&past.read(&past.sessions()[0]));
    let moved = |span: &Span| (span.0 - START, span.1 - START);
    let all: Vec<Span> = times.stretches[0].iter().map(|one| moved(&one.span)).collect();
    assert_eq!(all, [(10 * S, 15 * S), (1000 * S, 1004 * S)]);
}

#[test]
fn a_message_that_leads_to_nothing_is_no_stretch() {
    assert_eq!(alone("P0 A5 P50 N60"), [(0.0, 5.0)]);
    // Of two in a row, the second one is what it answers to.
    assert_eq!(alone("P0 P7 A9"), [(7.0, 9.0)]);

    // Nobody answered: it is a session, and it took no time.
    let times = of(&session(vec![lead("P5 P9")]));
    assert_eq!((times.whole, times.work.total()), ((5 * S, 5 * S), 0));
    assert_eq!(times.rounds, [(5 * S, 9 * S), (9 * S, 9 * S)]);
    assert_eq!(at_once(&times).ms, [(0, 0)].into());
    assert_eq!(at_once(&times).most, 0);
    // Nobody said or did anything.
    assert_eq!(cc_past::time::times(&session(vec![lead("S5")])), None);
    assert_eq!(cc_past::time::times(&session(vec![lead("")])), None);
    assert_eq!(cc_past::time::times(&session(Vec::new())), None);
}

#[test]
fn an_agent_that_is_asked_again_has_another_stretch() {
    let main = calling(lead("P0 T10 T10.2 A12"), &[(10.0, 10.2)]);
    let session = session(vec![main, agent("a", MAIN, (0, 0), "O10 A50 O7200 A7260")]);
    let times = of(&session);
    assert_eq!(spans(&times, 1), [(10.0, 50.0), (7200.0, 7260.0)]);
    assert_eq!(times.work.total(), 110 * S);
    assert_eq!(times.whole, (0, 7260 * S));
}

#[test]
fn an_agent_has_one_stretch_at_a_time() {
    // The person wrote at 8, and it was read when the first answer ended.
    assert_eq!(alone("P0 T5 A12 P8 A20"), [(0.0, 12.0), (12.0, 20.0)]);
    // In the middle of a tool.
    assert_eq!(alone("P0 T5 P8 T30 A35"), [(0.0, 5.0), (8.0, 35.0)]);
}

#[test]
fn work_that_nobody_asked_for_is_work_too() {
    let times = of(&session(vec![lead("A3 A8 P20 A25")]));
    assert_eq!(spans(&times, 0), [(3.0, 8.0), (20.0, 25.0)]);
    assert_eq!(times.stretches[0][0].begun, None);
    // It is of no round.
    assert_eq!(times.rounds, [(20 * S, 25 * S)]);
    assert_eq!([3.0, 19.9, 20.0, 25.0, 99.0].map(|at| times.round_at(ms(at))), [None, None, Some(0), Some(0), Some(0)]);
}

#[test]
fn a_clock_that_goes_back_takes_nothing_away() {
    // An hour back between two answers of five minutes. It is not a wait of 55 minutes.
    let times = of(&session(vec![lead("P36000 A36300 P32400 A32700")]));
    assert_eq!(times.whole, (36_000 * S, 36_300 * S));
    assert_eq!(times.work.total(), 300 * S);
    assert_eq!(times.rounds, [(36_000 * S, 36_000 * S), (36_000 * S, 36_300 * S)]);
    // In the middle of one, it ends at the latest that it says.
    assert_eq!(alone("P100 A130 A90 A95"), [(100.0, 130.0)]);
    // A result before its call takes nothing, and not less than nothing.
    let backwards = calling(lead("P0 T9 T5"), &[(9.0, 5.0)]);
    let [tool] = tools(&session(vec![backwards])).try_into().unwrap();
    assert_eq!((tool.total_ms, tool.longest_ms, tool.unfinished), (0, 0, 0));
}

#[test]
fn what_overlaps_counts_once_in_the_session() {
    let main = lead("P0 T10 T10.2 A12 N40 A45");
    let session = session(vec![main, agent("a", MAIN, (0, 0), "O10 A40"), agent("b", MAIN, (0, 1), "O20 A50")]);
    let times = of(&session);
    assert_eq!(times.work.spans(), [(0, 50 * S)]);
    assert_eq!((times.whole, times.work.total()), ((0, 50 * S), 50 * S));
    let work = Work::of(vec![(10, 20), (0, 5), (15, 30), (7, 7), (40, 50)]);
    assert_eq!(work.spans(), [(0, 5), (10, 30), (40, 50)]);
    assert_eq!(work.total(), 35);
    for (from, until, inside) in
        [(0, 100, 35), (3, 12, 4), (12, 13, 1), (5, 10, 0), (30, 45, 5), (60, 90, 0), (45, 3, 0), (0, Ms::MAX, 35)]
    {
        assert_eq!(work.between(from, until), inside, "from {from} until {until}");
    }
}

#[test]
fn a_round_goes_from_a_message_of_the_person_to_the_next_one() {
    // Nobody but the person begins one. That of an answer that did not come is a round too.
    let times = of(&session(vec![lead("P0 A5 N20 A25 P40 P60 A70 X80 A90")]));
    let rounds: Vec<(f64, f64)> = times.rounds.iter().copied().map(seconds).collect();
    assert_eq!(rounds, [(0.0, 40.0), (40.0, 60.0), (60.0, 90.0)]);
    let works: Vec<Ms> = times.rounds.iter().map(|(from, until)| times.work.between(*from, *until)).collect();
    assert_eq!(works, [10 * S, 0, 20 * S]);
    // A moment on the border is of the one that begins.
    assert_eq!([0.0, 39.9, 40.0, 59.0, 60.0, 95.0].map(|at| times.round_at(ms(at)).unwrap()), [0, 0, 1, 1, 2, 2]);
    // The person writes to the main agent, and nobody else.
    let two = session(vec![lead("P0 A5"), agent("a", MAIN, (0, 0), "P1 A9")]);
    assert_eq!(of(&two).rounds, [(0, 9 * S)]);
}

#[test]
fn a_tool_takes_from_its_call_to_its_result_and_without_one_it_has_no_time() {
    let mut one = lead("P0 T1 A100");
    one.calls = vec![
        call("Bash", 1.0, Some(3.0), false),
        call("Read", 1.0, Some(1.5), false),
        call("Bash", 5.0, Some(25.0), true),
        // It did not end, so nobody can say that it failed.
        call("Bash", 30.0, None, true),
        call("Grep", 40.0, Some(40.5), false),
        call("Edit", 41.0, None, false),
        call("Glob", 42.0, None, false),
        call("Glob", 43.0, None, false),
    ];
    // Those of the other agents are in the same row, also when they were at once.
    let mut other = agent("a", MAIN, (0, 0), "O1 A9");
    other.calls = vec![call("Bash", 2.0, Some(9.0), false)];
    let row = |tool: &str, [calls, failed, unfinished]: [usize; 3], total_ms, longest_ms| {
        let tool = tool.to_owned();
        ByTool { tool, calls, failed, unfinished, total_ms, longest_ms }
    };
    assert_eq!(
        tools(&session(vec![one, other])),
        [
            row("Bash", [4, 1, 1], 29_000, 20_000),
            row("Grep", [1, 0, 0], 500, 500),
            row("Read", [1, 0, 0], 500, 500),
            row("Glob", [2, 0, 2], 0, 0),
            row("Edit", [1, 0, 1], 0, 0),
        ]
    );
    assert_eq!(tools(&session(vec![lead("P0 A5")])), []);
    // Times that make no sense do not stop anybody.
    let mut long = lead("P0 A5");
    long.calls = vec![call("Bash", 0.0, Some(f64::MAX), false); 3];
    assert_eq!(tools(&session(vec![long]))[0].total_ms, Ms::MAX);
}

#[test]
fn how_many_worked_at_once_adds_up_to_the_whole_time() {
    // The second example of the plan: the main agent is one more. Without it this would add up too.
    let main = calling(lead("P0 T10 T10.5 A12 N40 A45 N100 A110"), &[(10.0, 10.5), (10.0, 10.5)]);
    let two = vec![main, agent("a", MAIN, (0, 0), "O10 A40"), agent("b", MAIN, (0, 1), "O10 A100")];
    let answer = at_once(&of(&session(two)));
    assert_eq!(answer.ms, [(0, 0), (1, 75 * S), (2, 33 * S), (3, 2 * S)].into());
    assert_eq!(answer.most, 3);

    // One that ends when another begins is not there at the same time, and a number that nobody was is there with a zero.
    let one = lead("P0 A10 P50 A60");
    let after = vec![one, agent("a", MAIN, (0, 0), "O10 A20"), agent("b", MAIN, (0, 0), "O50 A60")];
    let answer = at_once(&of(&session(after)));
    assert_eq!((answer.most, answer.ms), (2, [(0, 30 * S), (1, 20 * S), (2, 10 * S)].into()));
    let two = vec![lead("P0 T10"), agent("a", MAIN, (0, 0), "O0 A10")];
    assert_eq!(at_once(&of(&session(two))).ms, [(0, 0), (1, 0), (2, 10 * S)].into());

    // Somebody worked, and it took no time.
    let answer = at_once(&of(&session(vec![lead("A5 P20 A20")])));
    assert_eq!((answer.most, answer.ms), (1, [(0, 15 * S), (1, 0)].into()));
}

#[test]
fn until_has_its_whole_day_inside() {
    let new_york = TimeZone::posix("EST5EDT,M3.2.0,M11.1.0").unwrap();
    // Here the clock goes from midnight to one, and in autumn from one to midnight, so the day begins twice.
    let havana = TimeZone::posix("CST5CDT,M3.2.0/0,M11.1.0/1").unwrap();
    // And here from half past eleven to half past twelve, so there is a day without its first half hour.
    let late = TimeZone::posix("TST0TDT,M3.2.0/23:30,M11.1.0/2").unwrap();
    let moment = |text: &str| text.parse::<Timestamp>().unwrap().as_millisecond() as Ms;
    for (zone, day, begins, next) in [
        (&TimeZone::UTC, "2026-12-01", "2026-12-01T00:00Z", "2026-12-02T00:00Z"),
        (&new_york, "2026-12-01", "2026-12-01T05:00Z", "2026-12-02T05:00Z"),
        // 23 hours, and 25.
        (&new_york, "2026-03-08", "2026-03-08T05:00Z", "2026-03-09T04:00Z"),
        (&new_york, "2026-11-01", "2026-11-01T04:00Z", "2026-11-02T05:00Z"),
        (&havana, "2026-03-08", "2026-03-08T05:00Z", "2026-03-09T04:00Z"),
        (&havana, "2026-11-01", "2026-11-01T04:00Z", "2026-11-02T05:00Z"),
        (&late, "2026-03-09", "2026-03-08T23:30Z", "2026-03-09T23:00Z"),
    ] {
        let period = Period::new(Some(day), Some(day), zone).unwrap();
        let (begins, next) = (moment(begins), moment(next));
        assert_eq!(
            [begins - 1, begins, next - 1, next].map(|at| period.has(at)),
            [false, true, true, false],
            "{day} in {zone:?}"
        );
        assert_eq!(period.worked(&Work::of(vec![(begins - 500, next + 500)])), next - begins);
    }

    // A moment is that moment, on this clock or on the one that it says.
    for typed in ["2026-12-01T10:00", "2026-12-01 10:00", "2026-12-01T15:00Z", "2026-12-01T10:00:00-05:00"] {
        let at = moment("2026-12-01T15:00Z");
        let until = Period::new(None, Some(typed), &new_york).unwrap();
        assert_eq!([0, at - 1, at].map(|at| until.has(at)), [true, true, false], "{typed}");
        let since = Period::new(Some(typed), None, &new_york).unwrap();
        assert_eq!([0, at - 1, at].map(|at| since.has(at)), [false, false, true], "{typed}");
    }
    // The first day of the calendar and the last one are days too, and one after the other is no failure.
    for (since, until, inside) in
        [("0001-01-01", "9999-12-31", true), ("9999-12-31", "9999-12-31", false), ("2026-12-02", "2026-12-01", false)]
    {
        let period = Period::new(Some(since), Some(until), &new_york).unwrap();
        assert_eq!(period.has(moment("2026-12-01T15:00Z")), inside, "{since} {until}");
    }
    for typed in ["", "today", "2026-13-01", "2026-02-30", "01/12/2026", "2026-12-01T25:00", " "] {
        for (since, until, option) in [(Some(typed), None, "--since"), (None, Some(typed), "--until")] {
            let problem = Period::new(since, until, &TimeZone::UTC).unwrap_err().to_string();
            assert_eq!(problem, format!("{option} wants a day, such as 2026-12-01"), "{typed}");
        }
    }
}

#[test]
fn a_session_is_of_every_day_in_which_somebody_did_something() {
    let period = |since: u64, until: u64| {
        let typed = |at: u64| Timestamp::from_millisecond(i64::try_from(at * S).unwrap()).unwrap().to_string();
        Period::new(Some(&typed(since)), Some(&typed(until)), &TimeZone::UTC).unwrap()
    };
    // From 0 to 100, from 500 to 600, and one thing at 800 that took no time.
    let times = of(&session(vec![lead("P0 A100 P500 A600 P800 A800")]));
    for (since, until, touches) in [
        (0, 1000, true),
        (50, 60, true),
        // The last line of the first one is of 100, and nobody did anything between that and 500.
        (100, 200, true),
        (101, 500, false),
        (101, 501, true),
        (601, 800, false),
        (700, 900, true),
        (801, 900, false),
    ] {
        assert_eq!(period(since, until).touches(&times), touches, "from {since} until {until}");
    }
    // Nobody answered: it is of when the person wrote.
    let nobody = of(&session(vec![lead("P5")]));
    assert_eq!(
        [(0, 6), (5, 6), (6, 9)].map(|(since, until)| period(since, until).touches(&nobody)),
        [true, true, false]
    );
}

#[test]
fn a_day_is_that_of_the_clock_of_this_computer() {
    let at = "2026-12-01T03:30:00Z".parse::<Timestamp>().unwrap().as_millisecond() as Ms;
    for (zone, expected) in [("UTC0", "2026-12-01"), ("EST5", "2026-11-30"), ("<+14>-14", "2026-12-01")] {
        assert_eq!(day(at, &TimeZone::posix(zone).unwrap()), expected, "{zone}");
    }
    assert_eq!(day(0, &TimeZone::UTC), "1970-01-01");
    assert!(day(Ms::MAX, &TimeZone::UTC).starts_with("9999-12-"));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    #[test]
    fn elapsed_is_working_and_waiting(session in anything()) {
        let Some(times) = cc_past::time::times(&session) else { return Ok(()) };
        let (elapsed, working) = (times.whole.1 - times.whole.0, times.work.total());
        prop_assert!(working <= elapsed);

        // Nobody has two stretches at once, or more work than all of them together.
        let mut sum = 0_u128;
        for all in &times.stretches {
            prop_assert!(all.iter().all(|one| one.span.0 <= one.span.1));
            prop_assert!(all.windows(2).all(|two| two[0].span.1 <= two[1].span.0));
            let own: Ms = all.iter().map(|one| one.span.1 - one.span.0).sum();
            prop_assert!(own <= working);
            sum += u128::from(own);
        }

        let answer = at_once(&times);
        prop_assert_eq!(answer.ms.values().sum::<Ms>(), elapsed);
        prop_assert_eq!(answer.ms[&0], elapsed - working);
        prop_assert!(answer.ms.keys().copied().eq(0..=answer.most));
        // Each agent is there for as long as it worked.
        prop_assert_eq!(answer.ms.iter().map(|(many, ms)| *many as u128 * u128::from(*ms)).sum::<u128>(), sum);

        // One round goes after another, and all of them have the work since the first one.
        prop_assert!(times.rounds.windows(2).all(|two| two[0].1 == two[1].0));
        prop_assert!(times.rounds.iter().all(|round| round.0 <= round.1));
        if let Some(first) = times.rounds.first() {
            let inside: Ms = times.rounds.iter().map(|(from, until)| times.work.between(*from, *until)).sum();
            prop_assert_eq!(inside, times.work.between(first.0, Ms::MAX));
        }
        for tool in tools(&session) {
            prop_assert!(tool.failed + tool.unfinished <= tool.calls && tool.longest_ms <= tool.total_ms);
        }
    }

    #[test]
    fn a_period_has_a_moment_when_it_has_its_day(
        at in 1_760_000_000_000..1_800_000_000_000_u64,
        zone in prop::sample::select(vec![
            "UTC0",
            "EST5EDT,M3.2.0,M11.1.0",
            "CST5CDT,M3.2.0/0,M11.1.0/1",
            "TST0TDT,M3.2.0/23:30,M11.1.0/2",
            "<+0545>-5:45",
        ]),
    ) {
        let zone = TimeZone::posix(zone).unwrap();
        let today = day(at, &zone);
        prop_assert!(Period::new(Some(&today), Some(&today), &zone).unwrap().has(at));
        let other = day(at + 26 * 3_600 * S, &zone);
        prop_assert!(!Period::new(Some(&other), None, &zone).unwrap().has(at));
    }
}
