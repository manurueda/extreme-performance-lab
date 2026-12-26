//! What requests cost: by the table of prices, each one once, and with the same sum whichever way somebody adds it up.

mod common;

use cc_past::model::{Request, Tokens};
use cc_past::money::Prices;
use common::{FOREGROUND, PRICES, Place, SAID, TOKENS, USD, Writer, about, background, foreground, nested, tells};
use serde_json::{Value, json};
use std::ffi::OsStr;
use std::path::Path;

/// A session of the garden, that goes past midnight and has something of everything.
const GARDEN: &str = "4d0e4c1d-0004-4000-8000-000000000004";
/// One that goes on with [`FOREGROUND`] the day after.
const RESUMED: &str = "5e0e4c1d-0005-4000-8000-000000000005";
/// What a request with [`TOKENS`] costs with `claude-sonnet-5-6`.
const SONNET: f64 = USD / 2.0;
/// So many in front of `claude-haiku-5-5` are one more than its first price is for.
const LONG: [u64; 5] = [1, 1, 100_000, 0, 0];
/// And what that costs: 0.5 + 2.5 + 5,000, for each million.
const HAIKU: f64 = 0.005003;
const FIELDS: [&str; 5] = ["input", "output", "cache_read", "cache_write_5m", "cache_write_1h"];

/// The answer, when it is only one object.
fn only(all: Vec<Value>) -> Value {
    let [one]: [Value; 1] = all.try_into().expect("the answer is one object");
    one
}

/// A session that goes on with another one: it begins with the same lines, and in them there is only another session. Whoever
/// goes on from another folder may find that one in them too.
fn resumed(place: &Place, old: (&str, &str), new: (&str, &str)) -> Writer {
    let lines = std::fs::read_to_string(place.project(old.0).join(format!("{}.jsonl", old.1))).unwrap();
    let session = |id: &str| format!("\"sessionId\":\"{id}\"");
    let folder = |project: &str| format!("{SAID}/{project}\"");
    let lines = lines.replace(&session(old.1), &session(new.1)).replace(&folder(old.0), &folder(new.0));
    assert!(lines.contains(&session(new.1)) && lines.contains(&folder(new.0)));
    let mut writer = place.session(new.0, new.1);
    writer.raw(&lines);
    writer
}

/// Up to what a computer loses when it adds.
fn same(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-12
}

fn known(one: &Value) -> f64 {
    one["cost_known_usd"].as_f64().unwrap()
}

fn requests(one: &Value) -> u64 {
    one["requests"].as_u64().unwrap()
}

fn tokens(one: &Value) -> [u64; 5] {
    FIELDS.map(|field| one["tokens"][field].as_u64().unwrap())
}

/// A group: its key, its sessions and its requests.
type Row<'a> = (Option<&'a str>, u64, u64);

/// All of it together: how many requests, their tokens, and what is known of their cost.
fn sum(some: &[Value]) -> (u64, [u64; 5], f64) {
    let mut all = [0; 5];
    for one in some {
        all.iter_mut().zip(tokens(one)).for_each(|(sum, one)| *sum += one);
    }
    (some.iter().map(requests).sum(), all, some.iter().map(known).sum())
}

/// A request, as whoever reads the files gives it.
fn request(id: &str, model: &str, [input, output, cache_read, cache_write_5m, cache_write_1h]: [u64; 5]) -> Request {
    let tokens = Some(Tokens { input, output, cache_read, cache_write_5m, cache_write_1h });
    Request { id: id.into(), at: 0, round: 0, model: model.into(), tokens }
}

/// Five sessions: three of an afternoon, one that goes past midnight with four models, an agent of which nobody says the type
/// and a request in the files of two agents, and one that goes on with the first one.
fn several() -> Place {
    let place = Place::new();
    foreground(&place);
    background(&place);
    nested(&place);
    let mut main = place.session("garden", GARDEN);
    main.person(50_000.0).says(50_010.0, "m1").uses("claude-sonnet-5-6", TOKENS).says(51_000.0, "m2");
    main.uses("claude-haiku-5-5", LONG).says(51_010.0, "m3").uses("claude-mystery-1", TOKENS).says(51_020.0, "m4");
    let mut agent = place.agent("garden", GARDEN, "d4d4d4", None);
    agent.order(51_005.0).says(51_015.0, "m5").uses("claude-sonnet-5-6", TOKENS).says(51_016.0, "m2");
    resumed(&place, ("shop", FOREGROUND), ("shop", RESUMED)).person(90_000.0).says(90_010.0, "r1");
    place
}

#[test]
fn by_day_project_model_and_agent_the_sum_is_the_same() {
    let place = several();
    // Each key with its sessions and its requests: with the keys mixed up, the sum would be the same.
    let ways: [(&str, &[Row]); 4] = [
        ("day", &[(Some("2026-12-02"), 2, 5), (Some("2026-12-01"), 4, 17)]),
        ("project", &[(Some("shop"), 3, 11), (Some("weather"), 1, 6), (Some("garden"), 1, 5)]),
        (
            "model",
            &[
                (Some("claude-opus-5-6"), 5, 19),
                (Some("claude-haiku-5-5"), 1, 1),
                (Some("claude-sonnet-5-6"), 1, 1),
                (Some("claude-mystery-1"), 1, 1),
            ],
        ),
        (
            "agent",
            &[
                (Some("main"), 5, 13),
                (Some("general-purpose"), 2, 4),
                (Some("Explore"), 2, 3),
                (Some("shop-tester"), 1, 1),
                (None, 1, 1),
            ],
        ),
    ];
    let whole = 19.0 * USD + SONNET + HAIKU;
    let all_tokens = [211, 2_101, 121_000, 4_200, 1_050];
    for (by, expected) in ways {
        let groups = place.json(&["cost", "--by", by]);
        let said: Vec<Row> =
            groups.iter().map(|one| (one["key"].as_str(), one["sessions"].as_u64().unwrap(), requests(one))).collect();
        assert_eq!(said, expected, "{by}");
        assert!(groups.iter().all(|one| one["by"] == by));
        let (count, read, usd) = sum(&groups);
        assert_eq!((count, read), (22, all_tokens), "{by}");
        assert!(same(usd, whole), "{by}: {usd}");
        // Of the model without a price nobody knows the cost, in whatever group it is.
        let unknown = groups.iter().filter(|one| one["cost_usd"].is_null());
        assert!(unknown.clone().all(|one| one["no_price"] == json!(["claude-mystery-1"])), "{by}");
        assert_eq!(unknown.count(), 1, "{by}");
    }

    // The sessions one by one have what was copied too: two requests of the main agent.
    let sessions = place.json(&["list"]);
    let (count, read, usd) = sum(&sessions);
    let copied = TOKENS.map(|one| 2 * one);
    assert_eq!((count, read), (24, [0, 1, 2, 3, 4].map(|at| all_tokens[at] + copied[at])));
    assert!(same(usd, whole + 2.0 * USD), "{usd}");
    // And inside of each one, its agents and its rounds have all of it.
    for session in sessions {
        let id = session["session"].as_str().unwrap();
        let shown = only(place.json(&["show", id]));
        for part in ["by_agent", "by_round"] {
            let some = shown[part].as_array().unwrap();
            assert_eq!(some.iter().map(requests).sum::<u64>(), requests(&session), "{part} of {id}");
            assert!(same(some.iter().map(known).sum(), known(&session)), "{part} of {id}");
        }
        assert_eq!(sum(shown["by_agent"].as_array().unwrap()).1, tokens(&session), "{id}");
    }
}

#[test]
fn a_request_in_several_lines_or_files_counts_once() {
    let place = Place::new();
    let mut main = place.session("shop", "7a");
    main.person(0.0).calls(1.0, "q1", "Agent", "call-a").calls(2.0, "q1", "Agent", "call-b").says(3.0, "q1");
    main.result(20.0, "call-a").result(21.0, "call-b").says(22.0, "q2");
    // The first agent repeats one of the main one, and the second one repeats one of the first.
    let agent = |id, call| place.agent("shop", "7a", id, Some(about("Look", "Explore", call)));
    agent("a1", "call-a").order(4.0).says(5.0, "q1").says(6.0, "q3");
    agent("b1", "call-b").order(7.0).says(8.0, "q3").says(9.0, "q4");

    let shown = only(place.json(&["show", "7a"]));
    assert_eq!((requests(&shown), tokens(&shown)), (4, TOKENS.map(|one| 4 * one)));
    assert!(same(known(&shown), 4.0 * USD));
    // It is of the first one that has it, in their order.
    let each: Vec<(&str, u64)> = shown["by_agent"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| (one["agent"].as_str().unwrap(), requests(one)))
        .collect();
    assert_eq!(each, [("main", 2), ("a1", 1), ("b1", 1)]);
    let groups = place.json(&["cost", "--by", "agent"]);
    let each: Vec<(&str, u64)> = groups.iter().map(|one| (one["key"].as_str().unwrap(), requests(one))).collect();
    assert_eq!(each, [("Explore", 2), ("main", 2)]);
}

#[test]
fn the_cost_is_each_token_by_its_price() {
    let place = Place::new();
    let prices = Prices::read(&place.prices()).unwrap();
    // A million of each kind, alone, costs what the table says.
    for (kind, usd) in [4.0, 20.0, 0.2, 5.0, 8.0].into_iter().enumerate() {
        let mut tokens = [0; 5];
        tokens[kind] = 1_000_000;
        let cost = prices.cost(&[request("one", "claude-opus-5-6", tokens)]);
        assert_eq!((cost.cost_usd, cost.cost_known_usd, cost.no_price.len()), (Some(usd), usd, 0), "{}", FIELDS[kind]);
    }
    // The name is that one, whole and as it is written.
    for model in ["claude-opus-5-6-20261201", "claude-opus-5", "Claude-Opus-5-6", "opus"] {
        let cost = prices.cost(&[request("one", model, TOKENS)]);
        assert_eq!((cost.cost_usd, cost.no_price), (None, vec![model.to_owned()]));
    }
    // Without any request it is free, and that is known.
    let nothing: [Request; 0] = [];
    let cost = prices.cost(&nothing);
    assert_eq!((cost.cost_usd, cost.cost_known_usd.is_sign_positive()), (Some(0.0), true));
    // Whoever writes a number that makes no sense gets a number.
    assert!(prices.cost(&[request("one", "claude-opus-5-6", [u64::MAX; 5])]).cost_known_usd.is_finite());

    foreground(&place);
    let one = only(place.json(&["list"]));
    assert!(same(one["cost_usd"].as_f64().unwrap(), 4.0 * USD) && same(known(&one), 4.0 * USD), "{one}");
}

#[test]
fn without_prices_the_lab_has_them_or_nobody_knows() {
    let place = Place::new();
    foreground(&place);
    let (from, lab) = (place.projects(), place.path().join("lab"));
    std::fs::create_dir_all(&lab).unwrap();
    std::fs::write(lab.join("lab.toml"), "").unwrap();
    let ask = |more: &[&str], lab: Option<&Path>| {
        let words = [&["list", "--from", from.to_str().unwrap()][..], more].concat();
        let lab: Vec<(&str, &OsStr)> = lab.iter().map(|lab| ("CC_LAB_HOME", lab.as_os_str())).collect();
        let output = place.run_with(&words, &lab);
        assert_eq!((output.status.code(), String::from_utf8_lossy(&output.stderr).as_ref()), (Some(0), ""));
        String::from_utf8(output.stdout).unwrap()
    };
    // Neither without a lab nor with one that has no table does anybody know.
    for lab in [None, Some(lab.as_path())] {
        let one: Value = serde_json::from_str(&ask(&["--json"], lab)).unwrap();
        assert_eq!((&one["cost_usd"], known(&one)), (&Value::Null, 0.0));
        assert_eq!(one["no_price"], json!(["claude-opus-5-6"]));
        let said = ask(&[], lab);
        assert!(said.lines().nth(1).unwrap().ends_with("  unknown") && !said.contains('$'), "{said}");
        assert!(said.contains("\n- 1 session: 1m 20s of work, of unknown cost\n- there are no prices, so"), "{said}");
    }
    let dearer = PRICES.replace("output = 20.0", "output = 40.0");
    std::fs::write(lab.join("prices.toml"), dearer).unwrap();
    let one: Value = serde_json::from_str(&ask(&["--json"], Some(&lab))).unwrap();
    assert!(same(known(&one), 4.0 * (USD + 0.002)), "{one}");
    // What somebody says goes first.
    let one: Value =
        serde_json::from_str(&ask(&["--json", "--prices", place.prices().to_str().unwrap()], Some(&lab))).unwrap();
    assert!(same(known(&one), 4.0 * USD), "{one}");
}

#[test]
fn a_long_request_has_its_own_price() {
    let place = Place::new();
    let prices = Prices::read(&place.prices()).unwrap();
    let cost = |some: &[[u64; 5]]| {
        let all: Vec<Request> = some.iter().map(|tokens| request("one", "claude-haiku-5-5", *tokens)).collect();
        prices.cost(&all).cost_usd.unwrap()
    };
    // All that is in front of the model counts, and what it writes does not.
    assert!(same(cost(&[[10_000, 500_000, 50_000, 30_000, 10_000]]), 0.257_25));
    // One more, and all of it goes at the second price.
    assert!(same(cost(&[[10_001, 500_000, 50_000, 30_000, 10_000]]), 1.286_250_5));
    // Two short ones are still short, however much there is in both, and a long one beside them is long.
    assert!(same(cost(&[[0, 0, 60_000, 0, 0], [0, 0, 60_000, 0, 0]]), 0.0012));
    assert!(same(cost(&[[0, 0, 60_000, 0, 0], [0, 0, 200_000, 0, 0]]), 0.0006 + 0.01));
    // A table without a second price is as good: for those there are no long requests.
    let long = [0, 0, 1_000_000, 0, 0];
    assert!(same(prices.cost(&[request("one", "claude-opus-5-6", long)]).cost_known_usd, 0.2));

    // And so it goes through the program.
    let mut main = place.session("shop", "7b");
    main.person(0.0).uses("claude-haiku-5-5", [0, 0, 60_000, 0, 0]).says(1.0, "h1").says(2.0, "h2");
    main.uses("claude-haiku-5-5", LONG).says(3.0, "h3");
    let one = only(place.json(&["cost", "--by", "model"]));
    assert!(same(known(&one), 0.0012 + HAIKU), "{one}");
}

#[test]
fn a_request_without_tokens_is_unknown_and_never_zero() {
    let place = Place::new();
    let prices = Prices::read(&place.prices()).unwrap();
    let whole = request("one", "claude-opus-5-6", TOKENS);
    let nobody = Request { tokens: None, ..request("two", "claude-opus-5-6", TOKENS) };
    let cost = prices.cost(&[whole, nobody]);
    assert_eq!((cost.cost_usd, cost.no_price.len(), cost.no_tokens), (None, 0, 1));
    assert!(same(cost.cost_known_usd, USD));

    // Some day the program may call them in another way.
    let usage = json!({"tokens_in": 10, "tokens_out": 100});
    let answer = json!({"message": {"id": "u2", "model": "claude-opus-5-6", "content": [], "usage": usage}});
    place.session("shop", "7e").person(0.0).says(10.0, "u1").put(20.0, "assistant", answer);
    for words in [&["list"][..], &["show", "7e"], &["cost"]] {
        let one = only(place.json(words));
        assert_eq!((&one["cost_usd"], &one["no_tokens"]), (&Value::Null, &json!(1)), "{words:?}: {one}");
        assert!(requests(&one) == 2 && same(known(&one), USD), "{words:?}: {one}");
    }
    let said = String::from_utf8(place.run(&["list"]).stdout).unwrap();
    let why = "1 request does not say its tokens, and nobody knows what it cost";
    let why = format!("\n- 1 session: 20 s of work, $0.0036+\n- +: at least that much\n- {why}\n");
    assert!(said.ends_with(&why), "{said}");
}

#[test]
fn a_model_without_a_price_is_unknown_and_never_zero() {
    let place = Place::new();
    let mut main = place.session("shop", "7c");
    main.person(0.0).says(10.0, "p1").person(20.0).uses("claude-mystery-1", TOKENS).says(30.0, "p2");
    place.session("shop", "7d").person(100.0).uses("claude-mystery-1", TOKENS).says(110.0, "p3");
    let unknown = |one: &Value, usd: f64, what: &str| {
        assert_eq!((&one["cost_usd"], &one["no_price"]), (&Value::Null, &json!(["claude-mystery-1"])), "{what}");
        assert!(same(known(one), usd), "{what}: {one}");
    };
    let [mystery, part] = place.json(&["list"]).try_into().unwrap();
    unknown(&mystery, 0.0, "a session with nothing else");
    unknown(&part, USD, "a session with something else");
    let shown = only(place.json(&["show", "7c"]));
    assert!(same(shown["by_round"][0]["cost_usd"].as_f64().unwrap(), USD));
    unknown(&shown["by_round"][1], 0.0, "a round");
    unknown(&shown["by_agent"][0], USD, "an agent");
    let day = only(place.json(&["cost"]));
    unknown(&day, USD, "a day");
    let both = only(place.json(&["compare", "7c", "7d"]));
    assert_eq!(both["difference"]["cost_usd"], Value::Null);
    assert!(same(known(&both["difference"]), -USD));

    // In a terminal, in every table and in what is below.
    let said = |words: &[&str]| String::from_utf8(place.run(words).stdout).unwrap();
    let ends = |text: &str, at: usize, end: &str| {
        let line = text.lines().nth(at).unwrap();
        assert!(line.ends_with(end), "{line:?} does not end with {end:?}");
    };
    let list = said(&["list"]);
    ends(&list, 1, "  unknown");
    ends(&list, 2, "  $0.0036+");
    ends(&list, 4, " of work, $0.0036+");
    let cost = said(&["cost", "--by", "model"]);
    ends(&cost, 1, "  $0.0036");
    ends(&cost, 2, "  unknown");
    ends(&cost, 3, "  $0.0036+");
    let compare = said(&["compare", "7c", "7d"]);
    ends(&compare, 18, "$0.0036+  unknown     unknown");
    for text in [&list, &cost, &compare] {
        assert!(text.contains("\n- +: at least that much\n- claude-mystery-1 has no price: see --prices\n"), "{text}");
        assert!(!text.contains("$0.00\n") && !text.contains("$0.00 "), "{text}");
    }
}

#[test]
fn a_request_is_of_the_day_when_it_was_made() {
    let place = Place::new();
    // Six hours before UTC, midnight is 20 hours after the moment 0. This session begins on the 1st there, and so does one of
    // its answers, though the last line of it is of the next day.
    let midnight = 72_000.0;
    let mut main = place.session("shop", "7e");
    main.person(midnight - 60.0).says(midnight - 0.001, "d1").says(midnight, "d1").says(midnight, "d2");
    main.person(midnight + 86_400.0).says(midnight + 86_401.0, "d3").says(midnight + 86_402.0, "d4");
    let (from, prices) = (place.projects(), place.prices());
    let words = ["cost", "--json", "--from", from.to_str().unwrap(), "--prices", prices.to_str().unwrap()];
    let days = |zone: &str| {
        let output = place.run_with(&words, &[("TZ", OsStr::new(zone))]);
        let text = String::from_utf8(output.stdout).unwrap();
        let groups = text.lines().map(|line| serde_json::from_str::<Value>(line).unwrap());
        groups.map(|one| (one["key"].as_str().unwrap().to_owned(), requests(&one))).collect::<Vec<_>>()
    };
    let day = |day: &str, count| (day.to_owned(), count);
    assert_eq!(days("CST6"), [day("2026-12-03", 2), day("2026-12-02", 1), day("2026-12-01", 1)]);
    assert_eq!(days("UTC"), [day("2026-12-03", 2), day("2026-12-02", 2)]);
}

#[test]
fn a_bad_table_of_prices_says_where_and_not_what() {
    let place = Place::new();
    foreground(&place);
    let file = place.path().join("other.toml");
    let refuses = |bytes: &[u8], why: &str| {
        std::fs::write(&file, bytes).unwrap();
        // `run` makes sure that nothing of what nobody may read is said.
        let output = place.run(&["list", "--prices", file.to_str().unwrap()]);
        let said = String::from_utf8(output.stderr).unwrap();
        assert_eq!(said, format!("cc-past: the file of --prices cannot be used: {why}\n"));
        assert_eq!((output.status.code(), output.stdout.as_slice()), (Some(2), &[][..]));
    };
    let good =
        "[claude-opus-5-6]\ninput = 4\noutput = 20.0\ncache_read = 0.2\ncache_write_5m = 5.0\ncache_write_1h = 8.0\n";
    let with = |from: &str, to: &str| {
        assert!(good.contains(from));
        good.replace(from, to)
    };
    refuses(with("cache_read = 0.2\n", "").as_bytes(), "`claude-opus-5-6` has no `cache_read`");
    for bad in ["-4", "nan", "inf", "-inf", "'4.0'", "true", "[4]", "{ usd = 4 }", "1e9"] {
        refuses(with("input = 4", &format!("input = {bad}")).as_bytes(), "`input` of `claude-opus-5-6` is not a price");
    }
    let long =
        "\n[claude-opus-5-6.long]\nover = 1000\ninput = 8.0\noutput = 40.0\ncache_read = 0.4\ncache_write_5m = 10.0\n";
    let who = "the price for long requests of `claude-opus-5-6`";
    refuses(format!("{good}{long}").as_bytes(), &format!("{who} has no `cache_write_1h`"));
    refuses(format!("{good}{}", long.replace("over = 1000\n", "")).as_bytes(), &format!("{who} has no `over`"));
    for bad in ["-1", "0.5", "'many'"] {
        let text = format!("{good}{}", long.replace("1000", bad));
        refuses(text.as_bytes(), &format!("`over` in {who} is not a number of tokens"));
    }
    refuses(format!("{good}long = 4.0\n").as_bytes(), &format!("{who} is not a table"));

    // It may be any other file. What is said then is where, and nothing that is written there, not even a name.
    refuses(format!("{good}\n{SAID} {SAID}\n").as_bytes(), "line 8 is not TOML");
    refuses(format!("{good}\n[claude-opus-5-6]\n{SAID} = 1\n").as_bytes(), "line 8 is not TOML");
    refuses(format!("# hello\n{SAID} = '{SAID}'\n").as_bytes(), "line 2 is not a table of prices");
    refuses(format!("\n\n[{SAID}]\n{SAID} = '{SAID}'\n").as_bytes(), "the table in line 3 has no `input`");
    refuses(format!("[{SAID}]\ninput = '{SAID}'\n").as_bytes(), "`input` of the table in line 1 is not a price");
    refuses(format!("['/home/somebody/{SAID}']\ninput = 4.0\n").as_bytes(), "the table in line 1 has no `output`");
    refuses(format!("{good}[[{SAID}]]\ninput = 4.0\n").as_bytes(), "line 7 is not a table of prices");
    refuses(&[good.as_bytes(), &[0xff, 0xfe]].concat(), "invalid data");
    refuses(&vec![b'\n'; (1 << 20) + 1], "file too large");

    // What is not needed changes nothing, and an empty table has no prices.
    let more = format!("# {SAID}\n{good}since = 2026-12-01\n{SAID} = '{SAID}'\n");
    std::fs::write(&file, more).unwrap();
    let one = only(place.json(&["list", "--prices", file.to_str().unwrap()]));
    assert!(same(one["cost_usd"].as_f64().unwrap(), 4.0 * USD), "{one}");
    std::fs::write(&file, "").unwrap();
    let said = place.run(&["list", "--prices", file.to_str().unwrap()]).stdout;
    assert!(String::from_utf8(said).unwrap().contains("- there are no prices, so nobody knows what it cost: "));

    // That of the lab has the same rules, and says which one it is.
    std::fs::write(place.path().join("prices.toml"), with("output = 20.0", "output = -1")).unwrap();
    let problem = Prices::of_the_lab(&place.path()).unwrap_err().to_string();
    assert_eq!(problem, "`prices.toml` of the lab cannot be used: `output` of `claude-opus-5-6` is not a price");
    assert!(!tells(&problem));
}

#[test]
fn what_a_resumed_session_copied_counts_once_in_a_sum() {
    // Whichever of the two goes first by its id, and whichever was written first.
    for (old, new) in [("8a", "8b"), ("8b", "8a")] {
        let place = Place::new();
        let mut first = place.session("shop", old);
        first.person(0.0).calls(5.0, "c1", "Agent", "call-a").result(50.0, "call-a").says(60.0, "c2");
        place.agent("shop", old, "a1", Some(about("Look", "Explore", "call-a"))).order(6.0).says(40.0, "c3");
        resumed(&place, ("shop", old), ("shop", new)).person(86_400.0).says(86_410.0, "c4").says(86_420.0, "c5");
        // The old one goes on too, but it still ends before.
        first.person(70.0).says(80.0, "c6");

        // Each one is shown whole, as it is there.
        let each = |id: &str| requests(&place.json(&["show", id])[0]);
        assert_eq!((each(old), each(new)), (4, 4), "{old} and {new}");
        // Together they are 6, and what they share is of the one that ended first.
        let cost = |words: &[&str]| {
            let groups = place.json(&[&["cost"], words].concat());
            groups.iter().map(|one| (one["sessions"].as_u64().unwrap(), requests(one))).collect::<Vec<_>>()
        };
        assert_eq!(cost(&["--by", "day"]), [(1, 2), (1, 4)], "{old} and {new}");
        assert_eq!(cost(&["--by", "project"]), [(2, 6)]);
        assert_eq!(cost(&["--by", "agent"]), [(2, 5), (1, 1)]);
        // And so it is whatever somebody leaves out: the new one has only what is its own.
        assert_eq!(cost(&["--by", "project", "--limit", "1"]), [(1, 2)]);
        assert_eq!(cost(&["--by", "project", "--since", "2026-12-02"]), [(1, 2)]);
        assert_eq!(cost(&["--by", "project", "--until", "2026-12-01"]), [(1, 4)]);
    }
}

#[test]
fn a_copy_in_another_project_is_of_the_same_session_with_any_filter() {
    let place = Place::new();
    place.session("shop", "8c").person(0.0).says(5.0, "e1").says(6.0, "e2");
    resumed(&place, ("shop", "8c"), ("garden", "8d")).person(100.0).says(110.0, "e3");
    let by_project = place.json(&["cost", "--by", "project"]);
    let each: Vec<(&str, u64)> = by_project.iter().map(|one| (one["key"].as_str().unwrap(), requests(one))).collect();
    assert_eq!(each, [("shop", 2), ("garden", 1)]);
    // Asking for one of them says the same as the row that it has among all.
    for one in &by_project {
        let alone = place.json(&["cost", "--by", "project", "--project", one["key"].as_str().unwrap()]);
        assert_eq!(&alone, std::slice::from_ref(one));
    }
}

#[test]
fn the_same_id_in_two_folders_is_two_sessions() {
    let place = Place::new();
    place.session("shop", "8e").person(0.0).says(5.0, "g1");
    place.session("garden", "8e").person(0.0).says(5.0, "g2");
    assert_eq!(place.json(&["list"]).len(), 2);
    let one = only(place.json(&["cost"]));
    assert_eq!((&one["sessions"], requests(&one)), (&json!(2), 2));
}

#[test]
fn the_prices_of_the_lab_can_be_read() {
    let lab = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let prices = Prices::of_the_lab(&lab).unwrap();
    assert!(!prices.is_empty());
    // Those that the examples of the documents name, and the one with two prices.
    let one = |model: &str, tokens| prices.cost(&[request("one", model, tokens)]).cost_usd;
    for model in ["claude-opus-5-6", "claude-sonnet-5-6", "claude-haiku-5-5", "claude-fable-5-2"] {
        assert!(one(model, TOKENS).is_some_and(|usd| usd > 0.0), "{model}");
    }
    let (short, long) =
        (one("claude-haiku-5-5", [0, 0, 100_000, 0, 0]), one("claude-haiku-5-5", [0, 0, 100_001, 0, 0]));
    assert!(long.unwrap() > 2.0 * short.unwrap());
    // A lab without a table knows no price, and that is no failure.
    assert!(Prices::of_the_lab(&Place::new().home()).unwrap().is_empty());
}
