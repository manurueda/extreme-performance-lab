//! The answers of `list`, `show`, `cost` and `compare`: what is in them, which sessions they are about, and how the first,
//! the third and the last one are read in a terminal.

mod common;

use cc_past::answer::{Asked, Costs, Listing, compare, costs, list};
use cc_past::json::{By, Compared, Cost, Group, Listed, Utc};
use cc_past::model::{Tokens, Unread, Which};
use cc_past::money::Prices;
use cc_past::read::Past;
use cc_past::say::{Priced, Voice};
use cc_past::text;
use cc_past::time::Period;
use cc_report::{Doc, Style};
use common::{FOREGROUND, NESTED, Place, SAID, TOKENS, USD, Writer, about, foreground, nested, shown};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde_json::{Value, json};
use std::fs::{Permissions, set_permissions};
use std::io::ErrorKind;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// One that goes on with [`FOREGROUND`] the day after.
const RESUMED: &str = "5e0e4c1d-0005-4000-8000-000000000005";
/// How many seconds there are in a day.
const DAY: f64 = 86_400.0;

/// The answer, when it is only one object.
fn only(all: Vec<Value>) -> Value {
    let [one]: [Value; 1] = all.try_into().expect("the answer is one object");
    one
}

/// The ids of what a list says, in its order.
fn ids(all: &[Value]) -> Vec<&str> {
    all.iter().map(|one| one["session"].as_str().unwrap()).collect()
}

/// A session that goes on with another one of the same project: it begins with the same lines, and in them there is only
/// another session.
fn resumed(place: &Place, project: &str, old: &str, new: &str) -> Writer {
    let lines = std::fs::read_to_string(place.project(project).join(format!("{old}.jsonl"))).unwrap();
    let session = |id: &str| format!("\"sessionId\":\"{id}\"");
    let lines = lines.replace(&session(old), &session(new));
    assert!(lines.contains(&session(new)));
    let mut writer = place.session(project, new);
    writer.raw(&lines);
    writer
}

fn same(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-12
}

/// What it prints when somebody reads it.
fn words(place: &Place, words: &[&str]) -> String {
    let output = place.run(words);
    assert_eq!(output.status.code(), Some(0), "{words:?}: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap()
}

fn voice() -> Voice {
    Voice { names: true, zone: TimeZone::UTC, letters: 8, prices: Priced::Lab }
}

/// How an answer is read in a terminal. The first line of `expected` is empty, to see all of it here as it is.
fn reads(answer: &Doc, expected: &str) {
    let written = answer.write(Style::Terminal);
    assert_eq!(written, expected[1..], "\n{written}");
}

fn when(moment: &str) -> Utc {
    Utc(moment.parse::<Timestamp>().unwrap().as_millisecond().try_into().unwrap())
}

fn whole(usd: f64) -> Cost {
    Cost { cost_usd: Some(usd), cost_known_usd: usd, ..Cost::default() }
}

/// Without the price of the model of the agents that look for things.
fn part(usd: f64) -> Cost {
    Cost { cost_known_usd: usd, no_price: vec!["claude-haiku-5-5".to_owned()], ..Cost::default() }
}

/// A session of the drawings, with how long it was and how much of that was work.
fn drawn(
    id: &str,
    project: &str,
    began: &str,
    [elapsed_ms, working_ms]: [u64; 2],
    some: [usize; 2],
    cost: Cost,
) -> Listed {
    let started = when(began);
    Listed {
        session: format!("{id}-7c1d-4e0a-9b1e-2d3c4b5a6f70"),
        project: Some(project.to_owned()),
        started,
        ended: Utc(started.0 + elapsed_ms),
        elapsed_ms,
        working_ms,
        waiting_ms: elapsed_ms - working_ms,
        rounds: some[0],
        agents: some[1],
        cost,
        ..Listed::default()
    }
}

/// The two that the drawings compare, and a third one with all that can be missing.
fn three() -> [Listed; 3] {
    let tokens = |[input, output, cache_read, cache_write_5m, cache_write_1h]: [u64; 5]| Tokens {
        input,
        output,
        cache_read,
        cache_write_5m,
        cache_write_1h,
    };
    [
        Listed {
            most_at_once: 5,
            requests: 165,
            tokens: tokens([4_739, 82_743, 15_634_872, 541_279, 295_222]),
            ..drawn("71f5d9b6", "shop", "2026-11-27T15:40:10Z", [1_784_000, 1_072_000], [4, 9], whole(9.666))
        },
        Listed {
            most_at_once: 5,
            requests: 381,
            tokens: tokens([12_094, 190_115, 54_897_335, 1_522_598, 432_573]),
            ..drawn("5f3c2a1b", "shop", "2026-12-01T11:41:12Z", [7_383_000, 2_348_000], [4, 10], whole(24.324))
        },
        Listed {
            most_at_once: 16,
            requests: 2_949,
            tokens: tokens([91_574, 1_452_347, 271_609_474, 13_487_268, 422_717]),
            broken_lines: 3,
            ..drawn("c41d09e7", "shop", "2026-12-03T09:04:31Z", [21_886_000, 13_290_000], [20, 150], part(115.27))
        },
    ]
}

#[test]
fn the_newest_goes_first() {
    let place = Place::new();
    // Neither the ids nor the files are in that order, and two of them are at the same time.
    for (id, from) in [("3c", 200.0), ("9e", 50.0), ("2b", 100.0), ("9d", 50.0), ("1a", 300.0)] {
        place.session("shop", id).person(from).says(from + 10.0, id);
    }
    // It begins when the one that it goes on with did, and ends after all of them.
    resumed(&place, "shop", "2b", "0d").person(400.0).says(410.0, "more");
    let order = ["1a", "3c", "0d", "2b", "9d", "9e"];
    assert_eq!(ids(&place.json(&["list"])), order);
    assert_eq!(ids(&place.json(&["list", "--limit", "3"])), order[..3]);
    let text = words(&place, &["list"]);
    assert_eq!(text.lines().skip(1).map_while(|line| line.split_whitespace().next()).collect::<Vec<_>>(), order);
}

#[test]
fn a_list_in_a_terminal() {
    // As it was drawn, with nothing missing.
    let [shop, last, long] = three();
    let sessions = vec![
        drawn("5fa09b13", "weather", "2026-12-02T16:05:00Z", [2_393_000, 406_000], [5, 0], whole(3.53)),
        last.clone(),
        drawn("e92b7741", "garden-planner", "2026-11-30T18:21:00Z", [829_400, 422_900], [2, 3], whole(1.73)),
        drawn("3ac8150d", "weather", "2026-11-28T10:02:00Z", [19_140_000, 4_620_000], [9, 41], whole(37.48)),
        shop,
        drawn("d0043ee8", "invoices-to-pdf", "2026-11-25T12:15:00Z", [88_000, 88_000], [1, 0], whole(0.5725)),
    ];
    let mut answer = Listing { sessions, there: 223, working_ms: 8_957_000, cost: whole(77.3), ..Listing::default() };
    reads(
        &text::list::doc(&answer, &voice()),
        "
session   project          began             elapsed  working  waiting  rounds  agents     cost
5fa09b13  weather          2026-12-02 16:05  39m 53s   6m 46s  33m 07s       5       0    $3.53
5f3c2a1b  shop             2026-12-01 11:41   2h 03m  39m 08s   1h 24m       4      10   $24.32
e92b7741  garden-planner   2026-11-30 18:21  13m 49s   7m 03s   6m 47s       2       3    $1.73
3ac8150d  weather          2026-11-28 10:02   5h 19m   1h 17m   4h 02m       9      41   $37.48
71f5d9b6  shop             2026-11-27 15:40  29m 44s  17m 52s  11m 52s       4       9    $9.67
d0043ee8  invoices-to-pdf  2026-11-25 12:15   1m 28s   1m 28s     0 ms       1       0  $0.5725

- 6 sessions: 2h 29m of work, $77.30
",
    );
    // A limit says what it left out, and a total that is not the sum of the column says why.
    answer.sessions.truncate(3);
    (answer.older, answer.shared, answer.partly) = (214, true, true);
    let text = text::list::doc(&answer, &voice()).write(Style::Terminal);
    let below = "
- 3 sessions: 2h 29m of work, $77.30. And 214 older ones: --limit 217 shows them all
- less than the column: what two sessions share, or do at once, counts once
- only of those days: above, each session is whole
";
    assert!(text.ends_with(below), "{text}");

    // Whatever is missing is said below.
    let garden = drawn("b7e40c52", "garden-planner", "2026-12-03T17:32:00Z", [1_835_600, 814_400], [3, 6], whole(8.99));
    let why = ErrorKind::PermissionDenied;
    let file =
        Unread { session: format!("08d6e3fa{}", &garden.session[8..]), what: Which::Agent("a90c1f".into()), why };
    let unread = Listed {
        unread: vec![file.clone()],
        ..drawn("08d6e3fa", "shop", "2026-12-02T09:48:00Z", [5_587_000, 2_202_000], [6, 23], whole(24.37))
    };
    let mut answer = Listing {
        sessions: vec![garden, long, answer.sessions.remove(0), unread, last],
        working_ms: 19_080_000,
        cost: part(176.49),
        unread: vec![file],
        ..Listing::default()
    };
    reads(
        &text::list::doc(&answer, &voice()),
        "
session   project         began             elapsed  working  waiting  rounds  agents      cost
b7e40c52  garden-planner  2026-12-03 17:32  30m 36s  13m 34s  17m 01s       3       6     $8.99
c41d09e7  shop            2026-12-03 09:04   6h 05m   3h 42m   2h 23m      20     150  $115.27+
5fa09b13  weather         2026-12-02 16:05  39m 53s   6m 46s  33m 07s       5       0     $3.53
08d6e3fa  shop            2026-12-02 09:48   1h 33m  36m 42s  56m 25s       6      23   $24.37+
5f3c2a1b  shop            2026-12-01 11:41   2h 03m  39m 08s   1h 24m       4      10    $24.32

- 5 sessions: 5h 18m of work, $176.49+
- +: at least that much
- claude-haiku-5-5 has no price: see --prices
- 08d6e3fa: 1 file cannot be read, and what it says is not counted
- c41d09e7: 3 broken lines, not counted
",
    );
    // A name does not push the numbers out of the terminal.
    answer.sessions[0].project = Some("the-shop-of-somebody-who-likes-long-names".to_owned());
    let text = text::list::doc(&answer, &voice()).write(Style::Terminal);
    assert!(text.contains("  the-shop-of-somebody-who-like…  2026-12-03 17:32  "), "{text}");
}

#[test]
fn the_total_of_a_list_counts_everything_once() {
    let place = Place::new();
    foreground(&place);
    let below = |more: &[&str]| {
        let text = words(&place, &[&["list"][..], more].concat());
        text.split_once("\n\n").unwrap().1.to_owned()
    };
    let less = "- less than the column: what two sessions share, or do at once, counts once\n";
    let days = "- only of those days: above, each session is whole\n";
    // One alone is the sum of its column, and nobody has to explain anything.
    assert_eq!(below(&[]), "- 1 session: 1m 20s of work, $0.0146\n");
    // One from 0 to 80 and one from 0 to 100 at the same time.
    nested(&place);
    assert_eq!(below(&[]), format!("- 2 sessions: 1m 40s of work, $0.0364\n{less}"));
    // Two that share something. What the first one has is there once, however few of them are shown.
    resumed(&place, "shop", FOREGROUND, RESUMED).person(DAY).says(DAY + 10.0, "r1");
    assert_eq!(below(&["--project", "shop"]), format!("- 2 sessions: 1m 30s of work, $0.0182\n{less}"));
    let older = "And 1 older one: --limit 2 shows them all";
    let one = ["--project", "shop", "--limit", "1"];
    assert_eq!(below(&one), format!("- 1 session: 1m 30s of work, $0.0036. {older}\n{less}"));
    // Of a day, the session is whole above and the total has only that day.
    assert_eq!(below(&["--since", "2026-12-02"]), format!("- 1 session: 10 s of work, $0.0036\n{days}"));
    let both = ["--since", "2026-12-01T10:01"];
    assert_eq!(below(&both), format!("- 3 sessions: 50 s of work, $0.0255\n{less}{days}"));

    // In a terminal there are 20, and it says how to see the others.
    let place = Place::new();
    for at in 0..22 {
        let from = f64::from(at) * 100.0;
        place.session("shop", &format!("{at:02}")).person(from).says(from + 1.0, &format!("q{at}"));
    }
    let text = words(&place, &["list"]);
    assert_eq!(text.lines().count(), 1 + 20 + 1 + 1);
    let total = "\n\n- 20 sessions: 20 s of work, $0.0728. And 2 older ones: --limit 22 shows them all\n";
    assert!(text.ends_with(total), "{text}");
    assert_eq!(place.json(&["list"]).len(), 22);
}

#[test]
fn each_filter_leaves_what_it_says() {
    let place = Place::new();
    for (id, project, from) in [("a1", "shop-api", 0.0), ("b1", "Shop", DAY), ("c1", "garden", 2.0 * DAY)] {
        place.session(project, id).person(from).says(from + 10.0, id);
    }
    // Without a folder nobody knows of which project it is.
    place.session("shop", "d1").line(json!({
        "type": "assistant", "timestamp": "2026-11-20T10:00:00.000Z",
        "message": {"id": "d1", "model": "claude-opus-5-6", "content": [], "usage": {"input_tokens": 1, "output_tokens": 1}},
    }));
    let (api, shop, garden) = (Some("shop-api"), Some("Shop"), Some("garden"));
    for (filter, left) in [
        (&[][..], &[garden, shop, api, None][..]),
        (&["--project", "shop"], &[shop, api]),
        (&["--project", "SHOP"], &[shop, api]),
        (&["--project", "api"], &[api]),
        (&["--project", "atlas"], &[]),
        (&["--since", "2026-12-02"], &[garden, shop]),
        (&["--until", "2026-12-02"], &[shop, api, None]),
        (&["--since", "2026-12-02", "--until", "2026-12-02"], &[shop]),
        (&["--since", "2026-12-03", "--until", "2026-12-01"], &[]),
        (&["--since", "2026-12-02T10:00"], &[garden, shop]),
        (&["--until", "2026-12-02T10:00"], &[api, None]),
        (&["--limit", "1"], &[garden]),
        (&["--limit", "3"], &[garden, shop, api]),
        (&["--limit", "9"], &[garden, shop, api, None]),
        (&["--project", "shop", "--limit", "1"], &[shop]),
        (&["--project", "shop", "--until", "2026-12-01", "--limit", "1"], &[api]),
    ] {
        let sessions = place.json(&[&["list"][..], filter].concat());
        assert_eq!(sessions.iter().map(|one| one["project"].as_str()).collect::<Vec<_>>(), left, "list {filter:?}");
        // They cost the same, or nearly nothing, so among them the order is that of their names.
        let mut left = left.to_vec();
        left.sort_by_key(|name| (name.is_none(), *name));
        let groups = place.json(&[&["cost", "--by", "project"][..], filter].concat());
        assert_eq!(groups.iter().map(|one| one["key"].as_str()).collect::<Vec<_>>(), left, "cost {filter:?}");
    }
}

#[test]
fn a_session_that_was_resumed_today_is_of_today() {
    for (old, new) in [("6a", "6b"), ("6b", "6a")] {
        let place = Place::new();
        place.session("shop", old).person(0.0).says(10.0, "t1").person(20.0).says(30.0, "t2");
        resumed(&place, "shop", old, new).person(DAY).says(DAY + 10.0, "t3");
        let listed = |filter: &[&str]| {
            let all = place.json(&[&["list"][..], filter].concat());
            ids(&all).into_iter().map(str::to_owned).collect::<Vec<_>>()
        };
        assert_eq!(listed(&[]), [new, old]);
        assert_eq!(listed(&["--since", "2026-12-02"]), [new]);
        // What it has of the day before is only a copy.
        assert_eq!(listed(&["--until", "2026-12-01"]), [old]);
        assert_eq!(listed(&["--since", "2026-12-01"]), [new, old]);

        // One that did something else that day too was there.
        resumed(&place, "shop", old, "6c").person(3_600.0).says(3_610.0, "t4").person(DAY).says(DAY + 20.0, "t5");
        assert_eq!(listed(&["--until", "2026-12-01"]), ["6c", old]);
        // Even if the model was not asked for it.
        resumed(&place, "shop", old, "6d").person(7_200.0).uses("<synthetic>", [0; 5]).says(7_210.0, "error");
        assert_eq!(listed(&["--until", "2026-12-01"]), ["6c", "6d", old]);
        // And one that did nothing of its own is there only if nobody asks for days.
        resumed(&place, "shop", old, "6e");
        assert_eq!(listed(&["--until", "2026-12-01"]).len(), 3);
        assert_eq!(listed(&[]).len(), 5);
    }
}

#[test]
fn with_days_the_total_is_of_those_days() {
    let place = Place::new();
    foreground(&place);
    nested(&place);
    resumed(&place, "shop", FOREGROUND, RESUMED).person(90_000.0).says(90_010.0, "r1");
    // Midnight is 50,400 seconds after the moment 0, in the middle of this one.
    place.session("garden", "4d").person(50_000.0).says(50_010.0, "m1").says(51_000.0, "m2");
    let past = Past::open(&place.projects()).unwrap();
    let prices = Prices::read(&place.prices()).unwrap();
    let zone = TimeZone::UTC;
    for (since, until, sessions, requests, working_ms) in [
        (None, None, 4, 13, 1_110_000),
        (None, Some("2026-12-01"), 3, 11, 500_000),
        (Some("2026-12-02"), None, 2, 2, 610_000),
        (Some("2026-12-02"), Some("2026-12-02"), 2, 2, 610_000),
        (Some("2026-12-01T10:00"), Some("2026-12-01T10:01"), 2, 4, 60_000),
        (Some("2026-12-03"), None, 0, 0, 0),
    ] {
        let period = Period::new(since, until, &zone).unwrap();
        for (project, limit) in [(None, None), (Some("shop"), None), (None, Some(1)), (Some("o"), Some(2))] {
            let asked = Asked { project: project.map(str::to_owned), period, limit };
            let one = list(&past, &asked, &prices);
            for by in [By::Day, By::Project, By::Model, By::Agent] {
                let other = costs(&past, &asked, by, &prices, &zone);
                let what = format!("{since:?} {until:?} {project:?} {limit:?} {by:?}");
                assert_eq!(one.sessions, other.sessions, "{what}");
                assert_eq!(one.cost, other.all.cost, "{what}");
                assert_eq!(other.groups.iter().map(|one| one.requests).sum::<usize>(), other.all.requests, "{what}");
                let usd: f64 = other.groups.iter().map(|one| one.cost.cost_known_usd).sum();
                assert!(same(usd, one.cost.cost_known_usd), "{what}");
                assert!(same(usd, other.all.requests as f64 * USD), "{what}");
                assert_eq!(other.all.tokens.output, 100 * other.all.requests as u64, "{what}");
                if (project, limit) == (None, None) {
                    let all = (one.sessions.len(), other.all.requests, one.working_ms);
                    assert_eq!(all, (sessions, requests, working_ms), "{what}");
                }
            }
        }
    }
    // Both say it with the same words.
    let days = ["--since", "2026-12-02"];
    let [list, cost] = ["list", "cost"].map(|command| words(&place, &[&[command][..], &days].concat()));
    assert!(list.contains("\n- 2 sessions: 10m 10s of work, $0.0073\n"), "{list}");
    assert!(cost.lines().any(|line| line.starts_with("all ") && line.ends_with("  $0.0073")), "{cost}");
}

/// The numbers of a row, by the names of its fields.
fn numbers(one: &Value, fields: &[&str]) -> Vec<u64> {
    fields.iter().map(|field| one[field].as_u64().unwrap_or_else(|| panic!("there is no {field} in {one}"))).collect()
}

#[test]
fn each_round_and_each_agent_have_their_own_numbers() {
    let place = Place::new();
    let mut main = place.session("shop", "7a");
    main.person(0.0).calls(10.0, "b1", "Agent", "call-a").calls(10.0, "b1", "Agent", "call-b");
    main.result(10.5, "call-a").result(10.5, "call-b").says(12.0, "b2");
    main.notice(40.0).says(45.0, "b3").notice(100.0).says(110.0, "b4");
    main.person(200.0).uses("claude-sonnet-5-6", TOKENS).says(230.0, "b5");
    let agent = |id, name, call| place.agent("shop", "7a", id, Some(about(name, "general-purpose", call)));
    let mut first = agent("a2", "Read how the cart adds up", "call-a");
    first.order(10.0).says(40.0, "b6").message(205.0).says(220.0, "b7");
    agent("b2", "Run the whole suite again", "call-b").order(10.0).says(100.0, "b8");
    // One that has not done anything yet, and nobody says anything of it.
    place.agent("shop", "7a", "c2", None).line(json!({"type": "mode", "mode": SAID}));

    let shown = only(place.json(&["show", "7a"]));
    let fields = ["elapsed_ms", "working_ms", "waiting_ms", "rounds", "agents", "requests"];
    assert_eq!(numbers(&shown, &fields), [230_000, 140_000, 90_000, 2, 3, 8]);
    let rounds = shown["by_round"].as_array().unwrap();
    let fields = ["n", "working_ms", "waiting_ms", "requests"];
    let said: Vec<Vec<u64>> = rounds.iter().map(|one| numbers(one, &fields)).collect();
    assert_eq!(said, [[1, 110_000, 90_000, 6], [2, 30_000, 0, 2]]);
    let from_until = |one: &Value| [one["started"].clone(), one["ended"].clone()];
    let at = |seconds: f64| json!(common::at(seconds));
    assert_eq!(from_until(&rounds[0]), [at(0.0), at(200.0)]);
    assert_eq!(from_until(&rounds[1]), [at(200.0), at(230.0)]);
    let usd = |one: &Value| one["cost_usd"].as_f64().unwrap();
    assert!(same(usd(&rounds[0]), 6.0 * USD) && same(usd(&rounds[1]), 1.5 * USD), "{rounds:?}");

    let agents = shown["by_agent"].as_array().unwrap();
    let fields = ["number", "stretches", "working_ms", "requests", "tools"];
    let said: Vec<Vec<u64>> = agents.iter().map(|one| numbers(one, &fields)).collect();
    assert_eq!(said, [[0, 4, 57_000, 5, 2], [1, 2, 45_000, 2, 0], [2, 1, 90_000, 1, 0], [3, 0, 0, 0, 0]]);
    let who = |one: &Value| ["agent", "type", "parent", "name", "effort"].map(|field| one[field].clone());
    assert_eq!(who(&agents[0]), [json!("main"), json!("main"), Value::Null, Value::Null, json!("medium")]);
    let name = "Read how the cart adds up";
    assert_eq!(who(&agents[1]), ["a2", "general-purpose", "main", name, "medium"].map(Value::from));
    assert_eq!(who(&agents[3]), [json!("c2"), Value::Null, Value::Null, Value::Null, Value::Null]);
    assert_eq!(from_until(&agents[0]), [at(0.0), at(230.0)]);
    assert_eq!(from_until(&agents[1]), [at(10.0), at(220.0)]);
    assert_eq!(from_until(&agents[3]), [Value::Null, Value::Null]);
    assert_eq!(agents[0]["models"], json!(["claude-opus-5-6", "claude-sonnet-5-6"]));
    assert_eq!(agents[3]["models"], json!([]));
    assert!(same(usd(&agents[0]), 4.5 * USD) && same(usd(&agents[1]), 2.0 * USD) && usd(&agents[3]) == 0.0);
    // What each one has of the path is what its pieces have.
    for one in agents {
        let pieces = shown["path"].as_array().unwrap().iter().filter(|piece| piece["agent"] == one["agent"]);
        assert_eq!(one["path_ms"], json!(pieces.map(|piece| piece["ms"].as_u64().unwrap()).sum::<u64>()));
    }

    // Nobody waits before the first work, nor after the last one.
    place.session("shop", "7b").person(0.0).person(5.0).says(10.0, "w1").person(100.0);
    let shown = only(place.json(&["show", "7b"]));
    assert_eq!(numbers(&shown, &["elapsed_ms", "working_ms", "waiting_ms", "rounds"]), [5_000, 5_000, 0, 3]);
    let fields = ["working_ms", "waiting_ms", "requests"];
    let rounds: Vec<Vec<u64>> = shown["by_round"].as_array().unwrap().iter().map(|one| numbers(one, &fields)).collect();
    assert_eq!(rounds, [[0, 0, 0], [5_000, 0, 1], [0, 0, 0]]);

    // What was done before anybody asked is of the session and of no round.
    place.session("shop", "7c").says(0.0, "w2").says(10.0, "w3").person(20.0).says(30.0, "w4");
    let shown = only(place.json(&["show", "7c"]));
    assert_eq!(numbers(&shown, &["working_ms", "waiting_ms", "requests"]), [20_000, 10_000, 3]);
    assert_eq!(numbers(&shown["by_round"][0], &fields), [10_000, 0, 1]);
}

#[test]
fn a_request_is_of_the_round_where_it_is_written_whatever_the_clock_says() {
    let place = Place::new();
    // Each letter is a message of the person or an answer, with its second, in the order of the file.
    for (id, lines, expected) in [
        // The clock goes back: an hour in the middle of the first round, half a minute between two, and a moment.
        ("8a", "P3600 A5 A30 P600 A620 P7200 A7210", vec![2, 1, 1]),
        ("8b", "P0 A60 P30 A50", vec![1, 1]),
        ("8c", "P0.3 A0 A5 A10", vec![3]),
        // The person wrote at 15, and the agent read it when it had ended.
        ("8d", "P0 A10 A20 P15 A30", vec![2, 1]),
    ] {
        let mut main = place.session("shop", id);
        for (n, line) in lines.split(' ').enumerate() {
            let at = line[1..].parse().unwrap();
            if line.starts_with('P') {
                main.person(at)
            } else {
                main.says(at, &format!("{id}-{n}"))
            };
        }
        let shown = only(place.json(&["show", id]));
        let rounds = shown["by_round"].as_array().unwrap();
        let requests: Vec<u64> = rounds.iter().map(|one| one["requests"].as_u64().unwrap()).collect();
        assert_eq!(requests, expected, "{lines}");
        for (round, many) in rounds.iter().zip(expected) {
            assert!(same(round["cost_usd"].as_f64().unwrap(), many as f64 * USD), "{lines}: {round}");
        }
    }
}

/// What a field may be, as somebody asked for it.
#[derive(Debug, Clone, Copy)]
enum Is {
    Text,
    /// A text, or `null` if nobody knows.
    TextOrNull,
    Moment,
    MomentOrNull,
    /// A whole number, and not less than zero.
    Whole,
    /// A whole number, that can be less than zero.
    Signed,
    Number,
    NumberOrNull,
    Texts,
    Tokens,
    SignedTokens,
}

const LISTED: &[(&str, Is)] = &[
    ("session", Is::Text),
    ("project", Is::TextOrNull),
    ("started", Is::Moment),
    ("ended", Is::Moment),
    ("elapsed_ms", Is::Whole),
    ("working_ms", Is::Whole),
    ("waiting_ms", Is::Whole),
    ("rounds", Is::Whole),
    ("agents", Is::Whole),
    ("requests", Is::Whole),
    ("tokens", Is::Tokens),
    ("cost_usd", Is::NumberOrNull),
    ("cost_known_usd", Is::Number),
    ("no_price", Is::Texts),
    ("broken_lines", Is::Whole),
];
const BY_ROUND: &[(&str, Is)] = &[
    ("n", Is::Whole),
    ("started", Is::Moment),
    ("ended", Is::Moment),
    ("working_ms", Is::Whole),
    ("requests", Is::Whole),
    ("cost_usd", Is::NumberOrNull),
];
const BY_AGENT: &[(&str, Is)] = &[
    ("agent", Is::Text),
    ("name", Is::TextOrNull),
    ("type", Is::TextOrNull),
    ("parent", Is::TextOrNull),
    ("effort", Is::TextOrNull),
    ("models", Is::Texts),
    ("started", Is::MomentOrNull),
    ("ended", Is::MomentOrNull),
    ("stretches", Is::Whole),
    ("working_ms", Is::Whole),
    ("requests", Is::Whole),
    ("tokens", Is::Tokens),
    ("cost_usd", Is::NumberOrNull),
    ("tools", Is::Whole),
];
const BY_TOOL: &[(&str, Is)] = &[
    ("tool", Is::Text),
    ("calls", Is::Whole),
    ("failed", Is::Whole),
    ("unfinished", Is::Whole),
    ("total_ms", Is::Whole),
    ("longest_ms", Is::Whole),
];
const PATH: &[(&str, Is)] = &[("agent", Is::Text), ("started", Is::Moment), ("ms", Is::Whole)];
const GROUP: &[(&str, Is)] = &[
    ("by", Is::Text),
    ("key", Is::TextOrNull),
    ("sessions", Is::Whole),
    ("requests", Is::Whole),
    ("tokens", Is::Tokens),
    ("cost_usd", Is::NumberOrNull),
    ("cost_known_usd", Is::Number),
    ("no_price", Is::Texts),
];
const DIFFERENCE: &[(&str, Is)] = &[
    ("elapsed_ms", Is::Signed),
    ("working_ms", Is::Signed),
    ("waiting_ms", Is::Signed),
    ("rounds", Is::Signed),
    ("agents", Is::Signed),
    ("requests", Is::Signed),
    ("tokens", Is::SignedTokens),
    ("cost_usd", Is::NumberOrNull),
    ("cost_known_usd", Is::Number),
    ("broken_lines", Is::Signed),
];

/// Whether a text is a moment as `2026-12-01T10:00:00.000Z`.
fn is_a_moment(text: &str) -> bool {
    let like = "0000-00-00T00:00:00.000Z";
    text.len() == like.len()
        && text
            .bytes()
            .zip(like.bytes())
            .all(|(one, like)| if like == b'0' { one.is_ascii_digit() } else { one == like })
}

/// Makes sure that an object has these fields, and that each one is what it has to be.
fn has(one: &Value, fields: &[(&str, Is)]) {
    for (field, is) in fields {
        let value = one.get(field).unwrap_or_else(|| panic!("there is no {field} in {one}"));
        let tokens = |right: fn(&Value) -> bool| {
            let kinds = ["input", "output", "cache_read", "cache_write_5m", "cache_write_1h"];
            kinds.iter().all(|kind| right(&value[kind]))
        };
        let right = match is {
            Is::Text => value.is_string(),
            Is::TextOrNull => value.is_string() || value.is_null(),
            Is::Moment => value.as_str().is_some_and(is_a_moment),
            Is::MomentOrNull => value.is_null() || value.as_str().is_some_and(is_a_moment),
            Is::Whole => value.is_u64(),
            Is::Signed => value.is_i64(),
            Is::Number => value.is_number(),
            Is::NumberOrNull => value.is_number() || value.is_null(),
            Is::Texts => value.as_array().is_some_and(|all| all.iter().all(Value::is_string)),
            Is::Tokens => tokens(Value::is_u64),
            Is::SignedTokens => tokens(Value::is_i64),
        };
        assert!(right, "{field} is not {is:?}: {value}");
    }
}

/// What `show` has to say of a session.
fn has_all_of_a_session(shown: &Value) {
    has(shown, LISTED);
    for (part, fields) in [("by_round", BY_ROUND), ("by_agent", BY_AGENT), ("by_tool", BY_TOOL), ("path", PATH)] {
        shown[part].as_array().unwrap_or_else(|| panic!("there is no {part}")).iter().for_each(|one| has(one, fields));
    }
    has(&shown["at_once"], &[("most", Is::Whole)]);
    let ms = shown["at_once"]["ms"].as_object().unwrap();
    assert!(ms.iter().all(|(many, ms)| many.parse::<usize>().is_ok() && ms.is_u64()), "{ms:?}");
}

#[test]
fn every_field_that_was_asked_for_is_there() {
    let place = Place::new();
    foreground(&place);
    let mut other = place.session("garden", "4d");
    other.person(50.0).uses("claude-mystery-1", TOKENS).says(60.0, "m1").raw("{\"type\"\n").person(70.0);
    place.agent("garden", "4d", "d4", None).line(json!({"type": "mode"}));

    let sessions = place.json(&["list"]);
    sessions.iter().for_each(|one| has(one, LISTED));
    // The main agent is not one of them.
    let count = |one: &Value| (one["agents"].as_u64(), one["broken_lines"].as_u64());
    assert_eq!(sessions.iter().map(count).collect::<Vec<_>>(), [(Some(1), Some(1)), (Some(2), Some(0))]);
    for (id, agents) in [(FOREGROUND, 3), ("4d", 2)] {
        let one = only(place.json(&["show", id]));
        has_all_of_a_session(&one);
        assert_eq!(one["by_agent"].as_array().unwrap().len(), agents);
    }
    // The whole of a session of which everything is known.
    let invented = serde_json::to_value(shown()).unwrap();
    has_all_of_a_session(&invented);
    for (part, how_many) in [("by_round", 2), ("by_agent", 5), ("by_tool", 4), ("path", 8)] {
        assert_eq!(invented[part].as_array().unwrap().len(), how_many, "{part}");
    }
    assert_eq!(invented["at_once"], json!({"most": 3, "ms": {"0": 800_000, "1": 100_000, "2": 140_000, "3": 20_000}}));

    for by in ["day", "project", "model", "agent"] {
        let groups = place.json(&["cost", "--by", by]);
        assert!(!groups.is_empty());
        groups.iter().for_each(|one| {
            has(one, GROUP);
            assert_eq!(one["by"], by);
        });
    }
    // Without saying how, it is by day.
    assert_eq!(place.json(&["cost"]), place.json(&["cost", "--by", "day"]));

    let both = only(place.json(&["compare", FOREGROUND, "4d"]));
    has(&both["a"], LISTED);
    has(&both["b"], LISTED);
    has(&both["difference"], DIFFERENCE);
    assert_eq!((&both["a"]["session"], &both["b"]["session"]), (&json!(FOREGROUND), &json!("4d")));
}

#[test]
fn the_difference_is_the_second_less_the_first() {
    let place = Place::new();
    foreground(&place);
    nested(&place);
    place.session("shop", "4d").person(0.0).says(3_000.0, "m1").raw("{\"type\"\n").person(9_000.0).says(9_001.0, "m2");
    // Every number of the two, whatever it is called, and nothing else.
    let numbers = |one: &Value| one.as_object().unwrap().iter().filter(|(_, value)| value.is_number()).count();
    for (a, b) in [(FOREGROUND, NESTED), (NESTED, FOREGROUND), (FOREGROUND, "4d"), ("4d", "4d")] {
        let both = only(place.json(&["compare", a, b]));
        let (a, b, difference) = (&both["a"], &both["b"], &both["difference"]);
        assert_eq!(numbers(difference), numbers(a));
        assert_eq!(difference["tokens"].as_object().unwrap().len(), 5);
        for (from, of) in [(difference, [a, b]), (&difference["tokens"], [&a["tokens"], &b["tokens"]])] {
            for (field, value) in from.as_object().unwrap().iter().filter(|(_, value)| value.is_number()) {
                let [a, b] = of.map(|one| one[field].as_f64().unwrap());
                assert!(same(value.as_f64().unwrap(), b - a), "{field}: {value} is not {b} - {a}");
            }
        }
    }

    // What nobody knows of one of them is not known of the difference, though there is a number for what was read.
    let [shop, last, long] = three();
    let file = Unread { session: last.session.clone(), what: Which::Main, why: ErrorKind::PermissionDenied };
    let unread = Listed { unread: vec![file], ..last.clone() };
    for (a, b, usd, files) in [
        (&shop, &last, Some(14.658), 0),
        (&last, &long, None, 0),
        (&long, &long, None, 0),
        (&shop, &unread, None, 1),
        (&unread, &shop, None, -1),
        (&unread, &unread, None, 0),
    ] {
        let Compared { difference, .. } = compare(a.clone(), b.clone());
        assert_eq!((difference.cost_usd.is_some(), difference.unread_files), (usd.is_some(), files));
        assert!(usd.is_none_or(|usd| same(difference.cost_usd.unwrap(), usd)));
        assert!(same(difference.cost_known_usd, b.cost.cost_known_usd - a.cost.cost_known_usd));
    }
    // And a number that makes no sense stops nobody.
    let huge = Listed { broken_lines: u64::MAX, ..Listed::default() };
    assert_eq!(compare(huge.clone(), Listed::default()).difference.broken_lines, -i64::MAX);
    assert_eq!(compare(Listed::default(), huge).difference.broken_lines, i64::MAX);
}

#[test]
fn two_sessions_side_by_side_in_a_terminal() {
    let [shop, last, long] = three();
    reads(
        &text::compare::doc(&compare(shop.clone(), last.clone()), &voice()),
        "
71f5d9b6 and 5f3c2a1b
=====================
- 71f5d9b6: shop, 2026-11-27 15:40
- 5f3c2a1b: shop, 2026-12-01 11:41

what                     71f5d9b6    5f3c2a1b   difference
elapsed                   29m 44s      2h 03m      +1h 33m
working                   17m 52s     39m 08s     +21m 16s
waiting                   11m 52s      1h 24m      +1h 12m
rounds                          4           4         same
agents                          9          10           +1
most at once                    5           5         same
requests                      165         381         +216
input tokens                4,739      12,094       +7,355
output tokens              82,743     190,115     +107,372
read from the cache    15,634,872  54,897,335  +39,262,463
written to it, for 5m     541,279   1,522,598     +981,319
written to it, for 1h     295,222     432,573     +137,351
cost                        $9.67      $24.32      +$14.66

- they did different work: this says where time and money went, and not which way is better
",
    );
    reads(
        &text::compare::doc(&compare(last.clone(), long), &voice()),
        "
5f3c2a1b and c41d09e7
=====================
- 5f3c2a1b: shop, 2026-12-01 11:41
- c41d09e7: shop, 2026-12-03 09:04

what                     5f3c2a1b     c41d09e7    difference
elapsed                    2h 03m       6h 05m       +4h 02m
working                   39m 08s       3h 42m       +3h 02m
waiting                    1h 24m       2h 23m      +59m 21s
rounds                          4           20           +16
agents                         10          150          +140
most at once                    5           16           +11
requests                      381        2,949        +2,568
input tokens               12,094       91,574       +79,480
output tokens             190,115    1,452,347    +1,262,232
read from the cache    54,897,335  271,609,474  +216,712,139
written to it, for 5m   1,522,598   13,487,268   +11,964,670
written to it, for 1h     432,573      422,717        -9,856
cost                       $24.32     $115.27+       unknown

- they did different work: this says where time and money went, and not which way is better
- +: at least that much
- claude-haiku-5-5 has no price: see --prices
- c41d09e7: 3 broken lines, not counted
",
    );

    // Without a file of one of them, what it cost is not whole, and neither is the difference. If nothing is known of it, no
    // number has a `+` and nobody explains one.
    let row = |text: &str| text.lines().find(|line| line.starts_with("cost ")).unwrap().to_owned();
    let file = Unread { session: last.session.clone(), what: Which::Main, why: ErrorKind::PermissionDenied };
    let unread = Listed { unread: vec![file], ..last.clone() };
    let text = text::compare::doc(&compare(unread, shop.clone()), &voice()).write(Style::Terminal);
    assert!(row(&text).ends_with("  $24.32+       $9.67      unknown"), "{text}");
    assert!(text.contains("\n- +: at least that much\n"), "{text}");
    let nothing = Listed { cost: part(0.0), ..last.clone() };
    let text = text::compare::doc(&compare(nothing, shop), &voice()).write(Style::Terminal);
    assert!(row(&text).ends_with("  unknown       $9.67      unknown"), "{text}");
    assert!(!text.contains("at least"), "{text}");

    // One beside itself did the same, and what it lacks is said once.
    let twice = Listed { broken_lines: 2, ..last };
    let text = text::compare::doc(&compare(twice.clone(), twice), &voice()).write(Style::Terminal);
    assert_eq!(text.matches("  same\n").count(), 13, "{text}");
    assert!(text.ends_with("  same\n\n- 2 broken lines, not counted\n"), "{text}");
}

/// What the drawings add up.
fn group(by: By, key: Option<&str>, [sessions, requests]: [usize; 2], [read, written]: [u64; 2], cost: Cost) -> Group {
    let tokens = Tokens { cache_read: read, output: written, ..Tokens::default() };
    Group { by, key: key.map(str::to_owned), sessions, requests, tokens, cost, unread: Vec::new() }
}

#[test]
fn costs_in_a_terminal() {
    let answer = |groups: Vec<Group>| {
        let all = group(By::Day, None, [5, 1_337], [150_892_577, 675_216], whole(73.77));
        Costs { groups, all, sessions: Vec::new(), there: 223, unread: Vec::new() }
    };
    let day = |day, [requests, read, written]: [u64; 3], usd| {
        group(By::Day, Some(day), [1, requests as usize], [read, written], whole(usd))
    };
    reads(
        &text::cost::doc(
            &answer(vec![
                day("2026-12-01", [381, 56_864_600, 190_115], 24.32),
                day("2026-11-30", [46, 2_822_277, 20_271], 1.73),
                day("2026-11-28", [736, 74_298_309, 375_475], 37.48),
                day("2026-11-27", [165, 16_476_112, 82_743], 9.67),
                day("2026-11-25", [9, 431_279, 6_612], 0.5725),
            ]),
            &voice(),
        ),
        "
day         sessions  requests  tokens read  tokens written     cost
2026-12-01         1       381   56,864,600         190,115   $24.32
2026-11-30         1        46    2,822,277          20,271    $1.73
2026-11-28         1       736   74,298,309         375,475   $37.48
2026-11-27         1       165   16,476,112          82,743    $9.67
2026-11-25         1         9      431,279           6,612  $0.5725
all                5     1,337  150,892,577         675,216   $73.77
",
    );
    let kind = |kind, some, tokens, usd| group(By::Agent, kind, some, tokens, whole(usd));
    let mut agents = answer(vec![
        kind(Some("general-purpose"), [4, 669], [55_206_952, 342_196], 30.78),
        kind(Some("main"), [5, 302], [64_379_601, 151_842], 25.37),
        kind(None, [1, 55], [9_500_326, 29_393], 3.96),
    ]);
    agents.all.by = By::Agent;
    reads(
        &text::cost::doc(&agents, &voice()),
        "
type of agent    sessions  requests  tokens read  tokens written    cost
general-purpose         4       669   55,206,952         342,196  $30.78
main                    5       302   64,379,601         151,842  $25.37
unknown                 1        55    9,500,326          29,393   $3.96
all                     5     1,337  150,892,577         675,216  $73.77
",
    );

    // What is missing goes below, and in each row that lacks something.
    let [_, last, long] = three();
    let file = Unread { session: last.session.clone(), what: Which::Agent("a90c1f".into()), why: ErrorKind::NotFound };
    let model =
        |model, some, tokens, cost| Group { unread: vec![file.clone()], ..group(By::Model, model, some, tokens, cost) };
    let answer = Costs {
        groups: vec![
            model(Some("claude-opus-5-6"), [5, 2_522], [294_598_208, 1_234_220], whole(145.51)),
            model(Some("claude-sonnet-5-6"), [4, 1_210], [100_730_650, 605_229], whole(30.98)),
            group(By::Model, Some("claude-haiku-5-5"), [1, 230], [18_909_719, 113_499], part(0.0)),
        ],
        all: model(None, [5, 3_962], [414_238_577, 1_952_948], part(176.49)),
        sessions: vec![long, Listed { unread: vec![file.clone()], ..last }],
        there: 223,
        unread: vec![file.clone()],
    };
    reads(
        &text::cost::doc(&answer, &voice()),
        "
model              sessions  requests  tokens read  tokens written      cost
claude-opus-5-6           5     2,522  294,598,208       1,234,220  $145.51+
claude-sonnet-5-6         4     1,210  100,730,650         605,229   $30.98+
claude-haiku-5-5          1       230   18,909,719         113,499   unknown
all                       5     3,962  414,238,577       1,952,948  $176.49+

- +: at least that much
- claude-haiku-5-5 has no price: see --prices
- 5f3c2a1b: 1 file cannot be read, and what it says is not counted
- c41d09e7: 3 broken lines, not counted
",
    );

    // With a session where the model was never asked, there is an answer too.
    let place = Place::new();
    place.session("shop", "7a").person(0.0);
    let text = words(&place, &["cost", "--by", "project"]);
    assert_eq!(
        text,
        "project  sessions  requests  tokens read  tokens written   cost\nall             0         0            0               0  $0.00\n"
    );
    assert!(place.json(&["cost", "--by", "project"]).is_empty());
}

#[test]
fn what_cannot_be_read_is_in_every_answer() {
    let place = Place::new();
    let closed = |path: &Path| set_permissions(path, Permissions::from_mode(0o000)).unwrap();
    // The first one lacks the lines of an agent, and the second one only the name of one.
    place
        .session("shop", "6a")
        .person(0.0)
        .calls(10.0, "u1", "Agent", "call-a")
        .result(50.0, "call-a")
        .says(60.0, "u2");
    place.agent("shop", "6a", "x1", Some(about("Look", "Explore", "call-a"))).order(10.0).says(40.0, "u3");
    closed(&place.project("shop").join("6a/subagents/agent-x1.jsonl"));
    place.session("garden", "6b").person(100.0).says(110.0, "u4");
    place.agent("garden", "6b", "y1", Some(about("Look", "Plan", "call-b"))).order(101.0).says(105.0, "u5");
    closed(&place.project("garden").join("6b/subagents/agent-y1.meta.json"));
    place.session("weather", "6c").person(200.0).says(210.0, "u6");
    place.agent("weather", "6c", "z1", Some(about("Look", "Explore", "call-c"))).order(201.0).says(205.0, "u7");

    let sessions = place.json(&["list"]);
    let said = |one: &Value| (one["unread_files"].as_u64().unwrap(), one["agents"].as_u64().unwrap());
    assert_eq!(ids(&sessions), ["6c", "6b", "6a"]);
    assert_eq!(sessions.iter().map(said).collect::<Vec<_>>(), [(0, 1), (1, 1), (1, 1)]);
    // No price is missing, so there is a number for what was read, and beside it how many files were not.
    assert!(sessions.iter().all(|one| same(one["cost_usd"].as_f64().unwrap(), 2.0 * USD)));
    let shown = only(place.json(&["show", "6a"]));
    assert_eq!((said(&shown), &shown["by_agent"][1]["unread"]), ((1, 1), &json!(true)));
    let agent = &shown["by_agent"][1];
    assert_eq!(
        (&agent["cost_usd"], &agent["cost_known_usd"], &agent["no_price"]),
        (&Value::Null, &json!(0.0), &json!([]))
    );
    assert!(same(shown["by_agent"][0]["cost_usd"].as_f64().unwrap(), 2.0 * USD));
    let both = only(place.json(&["compare", "6c", "6a"]));
    assert_eq!((said(&both["b"]).0, &both["difference"]["unread_files"]), (1, &json!(1)));
    assert_eq!(both["difference"]["cost_usd"], Value::Null);

    // Of a group, those of the sessions that are in it, and those of an agent of that type.
    let groups = |by: &str| {
        let all = place.json(&["cost", "--by", by]);
        let each =
            all.iter().map(|one| (one["key"].as_str().map(str::to_owned), one["unread_files"].as_u64().unwrap()));
        let mut each: Vec<_> = each.collect();
        each.sort();
        each
    };
    let key = |key: &str| Some(key.to_owned());
    assert_eq!(groups("day"), [(key("2026-12-01"), 2)]);
    assert_eq!(groups("project"), [(key("garden"), 1), (key("shop"), 1), (key("weather"), 0)]);
    assert_eq!(groups("agent"), [(None, 1), (key("Explore"), 1), (key("main"), 2)]);

    let output = place.run(&["list"]);
    let (text, aside) = (String::from_utf8(output.stdout).unwrap(), String::from_utf8(output.stderr).unwrap());
    let line = |start: &str| text.lines().find(|line| line.starts_with(start)).unwrap();
    assert!(line("6a ").ends_with("  $0.0073+") && line("6b ").ends_with("  $0.0073"), "{text}");
    let below = "$0.0218+\n- +: at least that much\n- 6a: 1 file cannot be read, and what it says is not counted\n";
    assert!(text.ends_with(below), "{text}");
    for file in ["agent x1 of session 6a", "the name of agent y1 of session 6b"] {
        assert!(aside.contains(&format!("cc-past: {file} cannot be read: permission denied\n")), "{aside}");
    }
    let text = words(&place, &["cost", "--by", "agent"]);
    let line = |start: &str| text.lines().find(|line| line.starts_with(start)).unwrap();
    assert!(line("Explore ").ends_with("  $0.0036+") && line("all ").ends_with("  $0.0218+"), "{text}");
    assert!(text.ends_with(&below["$0.0218+\n".len()..]), "{text}");
}

#[test]
fn a_session_that_cannot_be_read_at_all_leaves_no_total_whole() {
    let place = Place::new();
    place.session("shop", "6a").person(0.0).says(10.0, "u1");
    place.session("garden", "6b").person(100.0).says(110.0, "u2");
    set_permissions(place.project("garden").join("6b.jsonl"), Permissions::from_mode(0o000)).unwrap();
    // Nobody can tell its project or its days, so it is said with any filter.
    for filter in [&[][..], &["--project", "shop"], &["--until", "2026-12-01"], &["--limit", "1"]] {
        let aside = |command: &str| {
            let output = place.run(&[&[command][..], filter].concat());
            let said = String::from_utf8(output.stderr).unwrap();
            assert_eq!(said, "cc-past: session 6b cannot be read: permission denied\n", "{command} {filter:?}");
            String::from_utf8(output.stdout).unwrap()
        };
        let why = "\n- +: at least that much\n- 6b: 1 file cannot be read, and what it says is not counted\n";
        let list = aside("list");
        assert!(list.lines().nth(1).unwrap().ends_with("  $0.0036"), "{list}");
        assert!(list.ends_with(&format!("\n- 1 session: 10 s of work, $0.0036+{why}")), "{list}");
        let cost = aside("cost");
        assert!(cost.lines().nth(1).unwrap().ends_with("  $0.0036"), "{cost}");
        assert!(cost.contains("  $0.0036+\n") && cost.ends_with(why), "{cost}");
        assert_eq!(ids(&place.json(&[&["list"][..], filter].concat())), ["6a"]);
    }

    // There was an agent, and that is all that is known. It is not free.
    let place = Place::new();
    place.session("shop", "6c").person(0.0).says(10.0, "u3");
    place.agent("shop", "6c", "x1", None).order(5.0);
    set_permissions(place.project("shop").join("6c.jsonl"), Permissions::from_mode(0o000)).unwrap();
    let one = only(place.json(&["list"]));
    assert_eq!((&one["unread_files"], &one["agents"], &one["requests"]), (&json!(1), &json!(1), &json!(0)));
    assert_eq!((&one["cost_usd"], &one["cost_known_usd"]), (&Value::Null, &json!(0.0)));
    let text = String::from_utf8(place.run(&["list"]).stdout).unwrap();
    assert!(text.lines().nth(1).unwrap().ends_with("  unknown") && text.contains(", of unknown cost\n"), "{text}");
}
