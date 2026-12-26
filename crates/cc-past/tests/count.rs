//! From the facts to the numbers. In most of these, a session is written like this: `M0 W10 A20` is a message at
//! 0 seconds, a line of the agent at 10 and the result of a tool at 20.

mod common;

use cc_past::answer::{By, Compared, Cost, Days, Group, Row, Shown, ToolRow};
use cc_past::count::{self, Prices, Spent};
use cc_past::example::{self, DAY, HAIKU, NEXT, OPUS, RESUMED, SESSION};
use cc_past::facts::{Agent, Call, Mark, Moment, Parent, Request, Session, Span, Tokens, What, union};
use cc_past::problem::Problem;
use common::same;
use jiff::civil::date;
use jiff::tz::TimeZone;

fn prices() -> Prices {
    Prices::parse(example::PRICES).unwrap()
}

/// Seconds, as somebody writes them, from the first moment of the example.
fn at(seconds: &str) -> Moment {
    example::at((seconds.parse::<f64>().unwrap() * 1_000.0).round() as i64)
}

/// `P` is a message of the person, and `M` one of somebody else.
fn marks(text: &str) -> Vec<Mark> {
    let mark = |word: &str| {
        let (what, seconds) = word.split_at(1);
        let what = match what {
            "P" => What::Message { person: true },
            "M" => What::Message { person: false },
            "W" => What::Wrote,
            "A" => What::Answered,
            _ => panic!("{word}"),
        };
        Mark { at: at(seconds), what }
    };
    text.split_whitespace().map(mark).collect()
}

/// `t1:Bash:5-9` is a call from 5 until 9, and `t1:Bash:5-` is one that did not end.
fn calls(text: &str) -> Vec<Call> {
    let call = |word: &str| {
        let [id, tool, when] = word.split(':').collect::<Vec<_>>().try_into().unwrap();
        let (from, to) = when.split_once('-').unwrap();
        let ended = (!to.is_empty()).then(|| at(to));
        Call { id: id.to_owned(), tool: tool.into(), at: at(from), ended, failed: false }
    };
    text.split_whitespace().map(call).collect()
}

fn asked(id: &str, seconds: &str, model: &str, input: i64) -> Request {
    let tokens = Tokens { input, ..Tokens::default() };
    Request { id: id.to_owned(), at: at(seconds), model: model.into(), tokens }
}

fn main_one(text: &str) -> Agent {
    Agent { marks: marks(text), ..Agent::default() }
}

/// An agent, who launched it and with which call. Empty: nobody says it.
fn agent(id: &str, parent: &str, by: &str, text: &str) -> Agent {
    let said = |text: &str| (!text.is_empty()).then(|| text.to_owned());
    let parent = match parent {
        "" => Parent::Nobody,
        "main" => Parent::Main,
        id => Parent::Agent(id.to_owned()),
    };
    Agent { id: Some(id.to_owned()), parent, launched_by: said(by), marks: marks(text), ..Agent::default() }
}

fn session(id: &str, agents: Vec<Agent>) -> Session {
    Session { id: id.to_owned(), project: None, agents, broken_lines: 0, unread_files: 0 }
}

fn shown(agents: Vec<Agent>) -> Shown {
    count::show(&session("s", agents), &prices())
}

fn spans(all: &[(&str, &str)]) -> Vec<Span> {
    all.iter().map(|(from, to)| Span::new(at(from), at(to))).collect()
}

fn groups(by: By, all: &[&Session], days: Days, zone: &TimeZone) -> Vec<Group> {
    count::cost(by, all.iter().map(|&one| Spent::of(one.clone())).collect(), days, &prices(), zone)
}

fn since(day: i8) -> Days {
    Days { since: Some(date(2026, 12, day)), until: None }
}

fn until(day: i8) -> Days {
    Days { since: None, until: Some(date(2026, 12, day)) }
}

#[test]
fn the_example_gives_its_numbers() {
    let (first, second) = (example::session(), example::resumed());
    let shown = count::show(&first, &prices());
    same(&shown, &example::shown());
    for (got, wanted) in shown.by_agent.iter().zip(example::shown().by_agent) {
        assert_eq!(got.spans, wanted.spans, "{}", got.agent);
    }
    same(&count::show(&second, &prices()), &example::resumed_shown());
    let (a, b) = (count::row(&first, &prices()), count::row(&second, &prices()));
    assert_eq!(a, shown.row);
    same(&b, &example::resumed_row());
    same(&count::compare(a, b), &example::compared());
    for by in [By::Day, By::Project, By::Model, By::Agent] {
        // Whoever comes first does not matter.
        for all in [[&first, &second], [&second, &first]] {
            same(&groups(by, &all, Days::default(), &TimeZone::UTC), &example::costs(by));
        }
    }
}

#[test]
fn a_message_that_provokes_nothing_is_a_round_and_not_a_stretch() {
    let quiet = shown(vec![main_one("P0 P3 W10 P20")]);
    assert_eq!(quiet.by_agent[0].spans, spans(&[("3", "10")]));
    assert_eq!((quiet.row.started, quiet.row.ended), (Some(at("3")), Some(at("10"))));
    assert_eq!(quiet.row.numbers.rounds, 3);
    let rounds: Vec<_> = quiet.by_round.iter().map(|one| (one.n, one.started, one.ended, one.working_ms)).collect();
    assert_eq!(rounds, [(1, at("0"), at("3"), 0), (2, at("3"), at("20"), 7_000), (3, at("20"), at("20"), 0)]);

    // Nobody has worked: it is known when it started, and nothing more.
    let nothing = shown(vec![main_one("P5")]);
    assert_eq!((nothing.row.started, nothing.row.ended), (Some(at("5")), Some(at("5"))));
    assert_eq!((nothing.row.numbers.elapsed_ms, nothing.row.numbers.rounds), (0, 1));
    assert_eq!((nothing.at_once.most, nothing.at_once.ms.into_iter().collect::<Vec<_>>()), (0, vec![(0, 0)]));
    assert_eq!(nothing.path, []);
    assert_eq!(nothing.row.cost, Cost { cost_usd: Some(0.0), cost_known_usd: 0.0, no_price: Vec::new() });

    let empty = shown(vec![Agent::default()]);
    assert_eq!((empty.row.started, empty.row.ended, empty.by_round.len()), (None, None, 0));

    // What was done before anybody said something is of the session, and of no round.
    let before = shown(vec![main_one("M0 W10 P20 W25")]);
    assert_eq!((before.row.numbers.working_ms, before.by_round[0].working_ms), (15_000, 5_000));
}

/// The lines of an agent, its stretches and how long it worked.
type Cut = (&'static str, &'static [(&'static str, &'static str)], i64);

#[test]
fn a_message_in_the_middle_of_the_work_cuts_it() {
    let cases: [Cut; 7] = [
        ("M0 W10 A20 W25", &[("0", "25")], 25_000),
        ("M0 W10 M12 A20 W25", &[("0", "10"), ("12", "25")], 23_000),
        ("M0 M3 W10", &[("3", "10")], 7_000),
        ("M0 W20 A15 W18", &[("0", "20")], 20_000),
        ("M0 W10 M-50 W-40", &[("-50", "-40"), ("0", "10")], 20_000),
        ("W5 W9", &[], 0),
        // The clock goes back into what was already done, and each one took what it took.
        ("M0 W10 M5 W12", &[("0", "10"), ("5", "12")], 17_000),
    ];
    for (text, wanted, working_ms) in cases {
        let shown = shown(vec![main_one(text)]);
        let main = &shown.by_agent[0];
        assert_eq!((&main.spans, main.working_ms), (&spans(wanted), working_ms), "{text}");
        // In the session, what overlaps is there once.
        let once: i64 = union(main.spans.clone()).iter().map(|span| span.ms()).sum();
        assert_eq!(shown.row.numbers.working_ms, once, "{text}");
    }
    let main = Agent { calls: calls("t1:Bash:10-20"), ..main_one("M0 W10 M12 A20 W25") };
    assert_eq!(shown(vec![main]).by_tool[0].total_ms, 10_000);
}

#[test]
fn a_clock_that_goes_back_takes_nothing_away() {
    let main = Agent { calls: calls("t1:Bash:30-20 t2:Bash:20-24"), ..main_one("P40 W30 A20 A24 P10 W5 P12 W13") };
    let shown = shown(vec![main]);
    assert_eq!(shown.by_agent[0].spans, spans(&[("10", "10"), ("12", "13"), ("40", "40")]));
    let numbers = shown.row.numbers;
    assert_eq!((numbers.elapsed_ms, numbers.working_ms, numbers.waiting_ms), (30_000, 1_000, 29_000));
    // The rounds go by the clock, and not by the file.
    let rounds: Vec<_> = shown.by_round.iter().map(|one| (one.started, one.ended, one.working_ms)).collect();
    assert_eq!(rounds, [(at("10"), at("12"), 0), (at("12"), at("40"), 1_000), (at("40"), at("40"), 0)]);
    let tool = ToolRow {
        tool: "Bash".to_owned(),
        calls: 2,
        failed: 0,
        unfinished: 0,
        total_ms: 4_000,
        longest_ms: 4_000,
        busy_ms: 4_000,
    };
    assert_eq!(shown.by_tool, [tool]);
}

#[test]
fn what_is_alike_has_an_order_too() {
    let mut main = main_one("P5 W30");
    main.calls = calls("t1:B:5-15 t2:A:5-15 t3:C:5-10 t4:C:10-15 t5:D:5-25");
    let others = [("late", "M7 W8"), ("never", ""), ("soon", "M1 W9")].map(|(id, text)| agent(id, "main", "", text));
    let shown = shown([vec![main], others.to_vec()].concat());
    // The main one, whenever it started. Then the others, and those that nobody saw.
    let agents: Vec<_> = shown.by_agent.iter().map(|one| one.agent.as_str()).collect();
    assert_eq!(agents, ["main", "soon", "late", "never"]);
    // By their time, then by how many calls, and then by name.
    let tools: Vec<_> = shown.by_tool.iter().map(|one| one.tool.as_str()).collect();
    assert_eq!(tools, ["D", "C", "A", "B"]);

    // By the money that is known, then by tokens, and then by name.
    let mut one = session("s", vec![main_one("P0 W10")]);
    let models = [("r1", "zz", 5), ("r2", NEXT, 5), ("r3", "yy", 9), ("r4", OPUS, 1)];
    one.agents[0].requests = models.map(|(id, model, input)| asked(id, "1", model, input)).to_vec();
    let keys: Vec<_> = groups(By::Model, &[&one], Days::default(), &TimeZone::UTC)
        .into_iter()
        .map(|group| group.key.unwrap())
        .collect();
    assert_eq!(keys, [OPUS, "yy", NEXT, "zz"]);
}

/// Who has each piece of the time, as `main:0+5`: from when, and for how long.
#[track_caller]
fn path_is(agents: Vec<Agent>, wanted: &str) {
    let seconds = |ms: i64| ms as f64 / 1_000.0;
    let piece = |agent: &str, from: i64, ms: i64| format!("{agent}:{}+{}", seconds(from), seconds(ms));
    let shown = shown(agents);
    let got: Vec<_> = shown.path.iter().map(|one| piece(&one.agent, one.started.0 - at("0").0, one.ms)).collect();
    assert_eq!(got.join(" "), wanted);
}

#[test]
fn the_wait_is_of_the_last_one_to_finish() {
    let main = |text: &str, used: &str| Agent { calls: calls(used), ..main_one(text) };
    let (x, y) = (agent("x", "main", "tx", "M5.2 W14.8"), agent("y", "main", "ty", "M7 W24.5"));
    let both = "tx:Agent:5-15 ty:Agent:5-25";
    path_is(vec![main("M0 W5 A15 A25 W30", both), x.clone(), y.clone()], "main:0+5 y:5+20 main:25+5");
    path_is(vec![main("M0 W5 A15 M16 A25 W30", both), x.clone(), y.clone()], "main:0+5 y:5+20 main:25+5");
    path_is(vec![main("M0 W5 A15 A25 W30", "tx:Agent:5-15 t1:Bash:5-25"), x.clone()], "main:0+30");
    let slow = agent("x", "main", "tx", "M5.2 W24.8");
    path_is(vec![main("M0 W5 A9 A25 W30", "tx:Agent:5-25 t1:Bash:5-9"), slow], "main:0+5 x:5+20 main:25+5");
    let behind = agent("x", "main", "tx", "M5.2 W60");
    let asked = main("M0 W5 A5.1 A25 W30", "tx:Agent:5-5.1 t1:Bash:5-25");
    path_is(vec![asked, behind.clone()], "main:0+30 x:30+30");
    path_is(vec![main("M0 W5 A5.1 W8 M60.1 W65", "tx:Agent:5-5.1"), behind], "main:0+8 x:8+52 main:60.1+4.9");

    // Nobody says which call launched it: it is enough that it ends in there.
    let unknown = agent("x", "", "", "M5.2 W14.8");
    path_is(vec![main("M0 W5 A15 W30", "tx:Agent:5-15"), unknown], "main:0+5 x:5+10 main:15+15");
    // The agents of a workflow do not say their call. The one of the workflow ends after them, and is not work.
    let one = agent("x", "main", "", "M5.2 W14.8");
    path_is(vec![main("M0 W5 A16 W30", "t1:Workflow:5-16"), one], "main:0+5 x:5+11 main:16+14");
    // Its call is another one: nobody waited for it.
    path_is(vec![main("M0 W5 A15 W30", "tz:Agent:5-15"), x.clone()], "main:0+30");
    // The next tool is asked for, and ends, in the same moment in which the wait does: nobody waited for it before.
    let moment = main("M0 W5 A15 W15 A15 W30", "tx:Agent:5-15 t1:Bash:15-15");
    path_is(vec![moment, x.clone()], "main:0+5 x:5+10 main:15+15");
    // Both end at once: the first of them. And an agent goes before a tool.
    let twin = agent("y", "main", "ty", "M7 W14.8");
    path_is(vec![main("M0 W5 A15 W30", "tx:Agent:5-15 ty:Agent:5-15"), x, twin], "main:0+5 x:5+10 main:15+15");
    let same_time = agent("x", "main", "tx", "M5.2 W15");
    let used = "tx:Agent:5-15 t1:Bash:5-15";
    path_is(vec![main("M0 W5 A15 W30", used), same_time], "main:0+5 x:5+10 main:15+15");
}

/// Each agent, who launched it, with which call, its lines and its tools. And who has the time, by the rule of the plan
/// written in Python, that looks at every child in every piece.
type Tangle = (&'static [[&'static str; 5]], &'static str);

#[test]
fn the_wait_is_of_the_last_one_to_finish_also_far_below() {
    let tangles: [Tangle; 4] = [
        (
            &[
                [
                    "main",
                    "",
                    "",
                    "M0 W4 A15 M17 W20 A30 W33 A37 A47 W50",
                    "t1:Agent:4-15 t2:Agent:20-30 t3:Agent:33-47 t4:Agent:33-37",
                ],
                ["a", "", "", "M16 W21 A22 A30 W36 A40 M45", "t5:Agent:21-30 t6:Bash:21-22 t7:Agent:36-40"],
                ["b", "main", "t2", "M1 W6 A15 M17 W21 A23", "t8:Agent:6-15 t9:Bash:21-23"],
                [
                    "c",
                    "a",
                    "t5",
                    "M22 W28 A30 M35 W36 A47 W49 A56 A58",
                    "t10:Agent:28-30 t11:Bash:36-47 t12:Bash:49-56 t13:Bash:49-58",
                ],
                ["d", "main", "t1", "M1 W3 M7 W8 W9 A11", "t14:Agent:9-11"],
                ["e", "b", "t8", "M15 W19 A29 W34 A47 W52", "t15:Agent:19-29 t16:Bash:34-47"],
            ],
            "main:0+4 d:4+11 e:15+1 a:16+1 main:17+3 b:20+3 e:23+7 main:30+3 a:33+7 c:40+7 main:47+3 c:50+8",
        ),
        (
            &[
                [
                    "main",
                    "",
                    "",
                    "M0 W4 A15 W16 A22 A27 W33 A39 W45 A51 W56 A58",
                    "t1:Agent:4-15 t2:Bash:16-22 t3:Agent:16-27 t4:Bash:33-39 t5:Agent:45-51 t6:Bash:56-58",
                ],
                [
                    "a",
                    "",
                    "",
                    "M13 W15 M16 W18 A25 A27 M31 W32 A40 A45 W50 W53 A58",
                    "t7:Agent:18-27 t8:Agent:18-25 t9:Agent:32-40 t10:Agent:32-45 t11:Agent:53-58",
                ],
                ["b", "a", "t7", "M6 W12 W14 M15 W19 A20 W21", "t12:Agent:19-20"],
                ["c", "b", "t12", "M11 W16 A19 A20 M23 W25 A39 W43", "t13:Agent:16-20 t14:Agent:16-19 t15:Agent:25-39"],
                ["d", "b", "", "M14 W17 A24 W26 W31 A37 A45", "t16:Bash:17-24 t17:Agent:31-45 t18:Agent:31-37"],
                ["e", "b", "", "M25 W27 A31 W36 A37 A43 W49", "t19:Bash:27-31 t20:Bash:36-43 t21:Agent:36-37"],
            ],
            "main:0+4 a:4+2 b:6+7 a:13+2 main:15+1 a:16+2 b:18+1 c:19+1 b:20+1 d:21+4 e:25+2 main:27+29 a:56+2",
        ),
        // `a` says that it launched itself.
        (
            &[
                [
                    "main",
                    "",
                    "",
                    "M0 W6 A10 A19 W21 A27 W31 A34 A39 W40 A51 A54 M59 W63 A66",
                    "t1:Agent:6-19 t2:Bash:6-10 t3:Agent:21-27 t4:Agent:31-34 t5:Bash:31-39 t6:Agent:40-51 \
                     t7:Agent:40-54 t8:Bash:63-66",
                ],
                ["a", "a", "", "M14 W19 W24", ""],
                [
                    "b",
                    "gone",
                    "",
                    "M4 W10 A21 A24 W26 A34 A38 W40 A54 M58 W60 A61 W67 M71",
                    "t9:Bash:10-24 t10:Bash:10-21 t11:Agent:26-38 t12:Bash:26-34 t13:Agent:40-54 t14:Agent:60-61",
                ],
                ["c", "gone", "", "M1 W3 A8 W11 A14 M19 W22 A36", "t15:Bash:3-8 t16:Agent:11-14 t17:Agent:22-36"],
                [
                    "d",
                    "gone",
                    "",
                    "M11 W16 A17 A17 W20 A23 A25 W26 A34 W39",
                    "t18:Bash:16-17 t19:Agent:16-17 t20:Agent:20-23 t21:Bash:20-25 t22:Agent:26-34",
                ],
                [
                    "e",
                    "b",
                    "t13",
                    "M7 W12 A19 A25 M29 W31 A36 W40 A44 A54 M57 W60 A72",
                    "t23:Agent:12-25 t24:Agent:12-19 t25:Agent:31-36 t26:Agent:40-54 t27:Agent:40-44 t28:Agent:60-72",
                ],
            ],
            "main:0+6 c:6+13 main:19+2 a:21+6 main:27+4 d:31+8 main:39+1 e:40+14 e:57+1 b:58+1 main:59+7 b:66+1 e:67+5",
        ),
        (
            &[
                [
                    "main",
                    "",
                    "",
                    "M0 W1 A10 W13 M18 W19 A20 M23 W24 A32 W38",
                    "t1:Agent:1-10 t2:Agent:19-20 t3:Agent:24-32",
                ],
                [
                    "a",
                    "gone",
                    "",
                    "M20 W21 M22 W28 A41 M42 W43 W49 A56 A63",
                    "t4:Agent:28-41 t5:Agent:49-63 t6:Agent:49-56",
                ],
                ["b", "main", "t3", "M1 W2 A13 M16 W19 A20 A26", "t7:Bash:2-13 t8:Agent:19-26 t9:Agent:19-20"],
                [
                    "c",
                    "gone",
                    "",
                    "M4 W6 M8 W12 A20 W26 A39 W42 A51 M55",
                    "t10:Bash:12-20 t11:Agent:26-39 t12:Agent:42-51",
                ],
                [
                    "d",
                    "a",
                    "t4",
                    "M28 W33 A40 M44 W49 A63 W69 A82 W87 A100 W101 A102 A112 M114",
                    "t13:Bash:33-40 t14:Agent:49-63 t15:Agent:69-82 t16:Agent:87-100 t17:Bash:101-102 t18:Bash:101-112",
                ],
                ["e", "c", "t11", "M22 W28 W29 A35 A37", "t19:Bash:29-37 t20:Agent:29-35"],
            ],
            "main:0+1 c:1+9 main:10+3 c:13+5 main:18+2 c:20+3 main:23+1 b:24+8 main:32+6 e:38+1 c:39+3 a:42+21 d:63+49",
        ),
    ];
    for (agents, wanted) in tangles {
        let one = |&[id, parent, by, text, used]: &[&str; 5]| {
            let agent = if id == "main" { main_one(text) } else { agent(id, parent, by, text) };
            Agent { calls: calls(used), ..agent }
        };
        path_is(agents.iter().map(one).collect(), wanted);
    }
}

#[test]
fn work_that_follows_no_message_has_no_time_and_is_said() {
    let requests = vec![asked("r1", "5", OPUS, 1_000_000), asked("r2", "20", OPUS, 0), asked("r3", "30", OPUS, 0)];
    let shown = shown(vec![Agent { requests, ..main_one("W5 W9 P20 W30") }]);
    let numbers = shown.row.numbers;
    // The two ends of a stretch are in it.
    assert_eq!((numbers.requests, numbers.untimed_requests), (3, 1));
    assert_eq!((numbers.working_ms, shown.row.cost.cost_usd), (10_000, Some(4.0)));
    assert_eq!((shown.by_round.len(), shown.by_round[0].requests), (1, 2));

    // Long ago there was a long stretch, and after it a short one: the first is still there.
    let requests = vec![asked("r1", "40", OPUS, 0), asked("r2", "60", OPUS, 0)];
    let twice = self::shown(vec![Agent { requests, ..main_one("P0 W50 P10 W12") }]);
    assert_eq!(twice.row.numbers.untimed_requests, 1);
}

#[test]
fn a_model_without_a_price_is_unknown_and_not_zero() {
    let line = Tokens { input: 12, output: 340, cache_read: 18_000, cache_write_5m: 400, cache_write_1h: 500 };
    let mut one = session("s", vec![main_one("P0 W10")]);
    one.agents[0].requests = vec![Request { tokens: line, ..asked("r1", "1", OPUS, 0) }];
    let cost = |one: &Session, prices: &Prices| count::row(one, prices).cost;
    assert!((cost(&one, &prices()).cost_usd.unwrap() - 0.016448).abs() < 1e-12);

    // Almost the same name is another model, and one that used no tokens has no price either.
    let almost = format!("{OPUS}-20261201");
    one.agents[0].requests.extend([asked("r2", "2", NEXT, 5), asked("r3", "3", &almost, 0), asked("r4", "4", NEXT, 5)]);
    let some = cost(&one, &prices());
    assert_eq!((some.cost_usd, some.no_price), (None, vec![NEXT.to_owned(), almost.clone()]));
    assert!((some.cost_known_usd - 0.016448).abs() < 1e-12);

    let none = cost(&one, &Prices::default());
    assert_eq!((none.cost_usd, none.cost_known_usd), (None, 0.0));
    assert_eq!(none.no_price, [NEXT.to_owned(), OPUS.to_owned(), almost]);

    let shown = count::show(&one, &prices());
    assert_eq!((shown.by_round[0].cost.cost_usd, shown.by_agent[0].cost.cost_usd), (None, None));
    assert_eq!(shown.by_agent[0].models[..2], [OPUS, NEXT]);
}

#[test]
fn a_file_of_prices_is_whole_or_it_is_refused() {
    assert!(Prices::parse(example::PRICES).is_ok());
    assert!(Prices::parse(&example::PRICES.replace("4.0", "0")).is_ok());
    // What is wrong, where the example has its first line `input`, and the line that the error says.
    let wrong = [
        ("", None),
        ("input = 4.0\nxyzzy = 1", Some(3)),
        ("input = 4.0\ncache_reed = 1", Some(3)),
        ("input = -4.0", Some(2)),
        ("input = nan", Some(2)),
        ("input = inf", Some(2)),
        ("input = 1e300", Some(2)),
        ("input = \"xyzzy\"", Some(2)),
        ("input = xyzzy", Some(2)),
        ("input = 4.0\ninput = 4.0", Some(3)),
    ];
    for (said, wanted) in wrong {
        let problem = Prices::parse(&example::PRICES.replacen("input = 4.0", said, 1)).unwrap_err();
        let Problem::Prices { line } = problem else { panic!("{problem}") };
        assert!(wanted.is_none() || line == wanted, "`{said}` is in line {line:?}");
        let text = problem.to_string();
        assert!(!text.contains("xyzzy") && !text.contains("reed") && !text.contains("claude"), "{text}");
    }
    // A file without any model is one that somebody has not finished.
    for text in ["", " \n", "# xyzzy\n", "[claude-opus-5-6]\n", "input = 4.0\n", "xyzzy"] {
        assert!(matches!(Prices::parse(text), Err(Problem::Prices { .. })), "`{text}`");
    }
}

#[test]
fn what_two_sessions_share_counts_once() {
    let (first, second) = (example::session(), example::resumed());
    let requests = |all: &[&Session], days| {
        let groups = groups(By::Agent, all, days, &TimeZone::UTC);
        groups.iter().map(|group| (group.key.clone().unwrap(), group.sessions, group.requests)).collect::<Vec<_>>()
    };
    // Without the old one, what was copied is of the one that has the copy.
    assert_eq!(requests(&[&second], Days::default()), [("main".to_owned(), 1, 7)]);
    assert_eq!(requests(&[&first, &second], since(2)), [("main".to_owned(), 1, 1)]);
    assert_eq!(requests(&[&second], until(1)), [("main".to_owned(), 1, 6)]);
    assert_eq!(requests(&[&first, &second], since(3)), []);

    // It is of whoever ended before, whatever they are called. If both did at once, of the first id.
    let whose = |ended: [&str; 2]| {
        let one = |id: &str, ended: &str| {
            let requests = vec![asked("r1", "1", OPUS, 7)];
            let main = Agent { requests, ..main_one(&format!("P0 W1 W{ended}")) };
            Session { project: Some(format!("of {id}")), ..session(id, vec![main]) }
        };
        let (a, b) = (one("a", ended[0]), one("b", ended[1]));
        groups(By::Project, &[&b, &a], Days::default(), &TimeZone::UTC)[0].key.clone().unwrap()
    };
    assert_eq!([whose(["5", "9"]), whose(["9", "5"]), whose(["5", "5"])], ["of a", "of b", "of a"]);

    // One that never worked ended when it began.
    let quiet = |when: &str| {
        let one = |id: &str, text: &str, when: &str| {
            let main = Agent { requests: vec![asked("r1", when, OPUS, 7)], ..main_one(text) };
            Session { project: Some(format!("of {id}")), ..session(id, vec![main]) }
        };
        let (a, b) = (one("a", &format!("P{when}"), when), one("b", "P0 W5", "1"));
        groups(By::Project, &[&a, &b], Days::default(), &TimeZone::UTC)[0].key.clone().unwrap()
    };
    assert_eq!([quiet("8"), quiet("3")], ["of b", "of a"]);
}

#[test]
fn what_nobody_knows_has_no_name_and_is_there() {
    let mut one = session("s", vec![main_one("P0 W10"), agent("x", "", "", "M1 W2")]);
    one.agents[1].requests = vec![asked("r1", "1", HAIKU, 3)];
    for by in [By::Project, By::Agent] {
        let groups = groups(by, &[&one], Days::default(), &TimeZone::UTC);
        assert_eq!((groups.len(), &groups[0].key, groups[0].requests), (1, &None, 1), "{by:?}");
    }
}

#[test]
fn a_day_is_the_one_of_the_time_zone() {
    let new_york = TimeZone::posix("EST5EDT,M3.2.0,M11.1.0").unwrap();
    // The example begins on day 1 at 10:00 by UTC. This is of day 2 at 04:30, and there it is still day 1.
    let late = (18 * 3_600 + 1_800).to_string();
    let mut one = session("s", vec![main_one(&format!("P{late} W{late}"))]);
    one.agents[0].requests = vec![asked("r1", &late, OPUS, 1)];
    let days = |zone: &TimeZone, days| groups(By::Day, &[&one], days, zone).pop().and_then(|group| group.key);
    assert_eq!(days(&TimeZone::UTC, Days::default()).as_deref(), Some("2026-12-02"));
    assert_eq!(days(&new_york, Days::default()).as_deref(), Some("2026-12-01"));
    assert_eq!((days(&TimeZone::UTC, until(1)), days(&new_york, since(2))), (None, None));
    assert!(count::on(&one, since(2), &TimeZone::UTC) && !count::on(&one, until(1), &TimeZone::UTC));
    assert!(count::on(&one, until(1), &new_york) && !count::on(&one, since(2), &new_york));

    // It began one day and went on another.
    let (first, second) = (example::session(), example::resumed());
    let on = |one: &Session, days| count::on(one, days, &TimeZone::UTC);
    assert!(on(&second, since(2)) && on(&second, until(1)) && !on(&second, since(3)));
    assert!(!on(&first, since(2)) && on(&first, until(1)));
    assert!(!on(&first, Days { since: None, until: Some(date(2026, 11, 30)) }));

    // It worked for three days without a pause: also on the one in the middle.
    let long = session("s", vec![main_one(&format!("P0 W{}", 2 * DAY / 1_000))]);
    assert!(on(&long, Days { since: Some(date(2026, 12, 2)), until: Some(date(2026, 12, 2)) }));

    // Without work and without requests, when it started.
    let quiet = session("s", vec![main_one("P0")]);
    assert!(on(&quiet, until(1)) && !on(&quiet, since(2)));
    let empty = session("s", vec![Agent::default()]);
    assert!(on(&empty, Days::default()) && !on(&empty, since(1)));
}

#[test]
fn the_difference_is_b_less_a() {
    let (a, b) = (example::shown().row, example::resumed_row());
    let Compared { a: first, b: second, difference } = count::compare(a.clone(), b.clone());
    assert_eq!((first.session.as_str(), second.session.as_str()), (SESSION, RESUMED));
    same(&difference, &example::compared().difference);

    let with = |row: &Row, many: i64| {
        let mut row = row.clone();
        (row.numbers.broken_lines, row.numbers.unread_files, row.numbers.untimed_requests) = (many, 2 * many, 3 * many);
        row
    };
    let numbers = count::compare(with(&a, 1), with(&a, 5)).difference.numbers;
    assert_eq!((numbers.broken_lines, numbers.unread_files, numbers.untimed_requests), (4, 8, 12));

    // One is missing, whichever it is. Of what is known there is a difference.
    let back = count::compare(b, a.clone()).difference;
    assert_eq!(back.cost_usd, None);
    assert!((back.cost_known_usd - 0.19699).abs() < 1e-9);
    assert_eq!(count::compare(a.clone(), a).difference.cost_usd, Some(0.0));
}

#[test]
fn strange_times_do_not_break_it() {
    // The first and the last moment that a line can say, thousands of times: more than a number can hold.
    let (first, last) = (Moment(-377_705_023_201_000), Moment(253_402_207_200_999));
    let call = |n: usize| Call { id: n.to_string(), tool: "Bash".into(), at: first, ended: Some(last), failed: true };
    let mark = |at, what| Mark { at, what };
    let main = Agent {
        marks: vec![mark(first, What::Message { person: true }), mark(last, What::Wrote)],
        calls: (0..20_000).map(call).collect(),
        ..Agent::default()
    };
    let one = session("s", vec![main]);
    let shown = count::show(&one, &prices());
    assert_eq!(shown.row.numbers.elapsed_ms, last.0 - first.0);
    assert_eq!((shown.by_tool[0].total_ms, shown.by_tool[0].longest_ms), (i64::MAX, last.0 - first.0));
    assert!(count::on(&one, since(1), &TimeZone::UTC));

    // Stretches that take no time, and agents one below another.
    let quick = "M1 W1 ".repeat(5_000);
    let below = |n: usize| {
        let parent = if n == 0 { "main".to_owned() } else { format!("a{}", n - 1) };
        agent(&format!("a{n}"), &parent, "", &format!("M{n} W{}", n + 1))
    };
    let agents = [main_one(&quick)].into_iter().chain((0..2_000).map(below)).collect();
    let shown = self::shown(agents);
    assert_eq!((shown.by_agent[0].spans.len(), shown.by_agent[0].working_ms), (5_000, 0));
    assert_eq!((shown.path.len(), shown.row.numbers.working_ms), (2_000, 2_000_000));
}
