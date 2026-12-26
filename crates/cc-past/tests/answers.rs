//! The answers of `list`, `show`, `cost` and `compare`: what is in them, and which sessions they are about.

mod common;

use cc_past::answer::compare;
use cc_past::json::{Compared, Cost, Listed, Utc};
use cc_past::model::{Tokens, Unread, Which};
use common::{FOREGROUND, NESTED, Place, SAID, TOKENS, USD, Writer, about, foreground, nested, shown};
use jiff::Timestamp;
use serde_json::{Value, json};
use std::io::ErrorKind;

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

fn when(moment: &str) -> Utc {
    Utc(moment.parse::<Timestamp>().unwrap().as_millisecond().try_into().unwrap())
}

fn whole(usd: f64) -> Cost {
    Cost { cost_usd: Some(usd), cost_known_usd: usd, no_price: Vec::new() }
}

/// Without the price of the model of the agents that look for things.
fn part(usd: f64) -> Cost {
    Cost { cost_usd: None, cost_known_usd: usd, no_price: vec!["claude-haiku-5-5".to_owned()] }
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
fn each_filter_leaves_what_it_says() {
    let place = Place::new();
    for (id, project, from) in [("a1", "shop-api", 0.0), ("b1", "Shop", DAY), ("c1", "garden", 2.0 * DAY)] {
        place.session(project, id).person(from).says(from + 10.0, id);
    }
    // Without a folder nobody knows of which project it is.
    place.session("shop", "d1").line(json!({
        "type": "assistant", "timestamp": "2026-11-20T10:00:00.000Z",
        "message": {"id": "d1", "model": "claude-opus-5-6", "content": [], "usage": {"input_tokens": 1}},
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
