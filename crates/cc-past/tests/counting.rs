//! The numbers, against others that were worked out by hand.

mod common;

use cc_past::Filter;
use cc_past::answer::{By, Cost, Money, Piece, Show, Summary, Tokens};
use cc_past::names::Numbers;
use cc_past::prices::Prices;
use common::*;
use jiff::tz::TimeZone;
use serde_json::{Value, json};

/// The path: who, from when and until when, in milliseconds.
fn path(show: &Show) -> Vec<(&str, i64, i64)> {
    let piece = |piece: &'_ Piece| (since_begin(piece.started), since_begin(piece.started) + piece.ms as i64);
    show.path.iter().map(|one| (one.agent.as_str(), piece(one).0, piece(one).1)).collect()
}

fn at_once(show: &Show) -> Vec<(u64, u64)> {
    show.at_once.ms.iter().map(|(count, ms)| (*count, *ms)).collect()
}

/// About so many dollars.
#[track_caller]
fn costs(found: Option<f64>, expected: f64) {
    assert!(found.is_some_and(|found| (found - expected).abs() < 1e-9), "{found:?} and not {expected}");
}

#[test]
fn the_end_waits_for_the_last_one_and_so_inside_of_it() {
    let folder = Folder::new();
    team(&folder, "s1");
    let show = folder.show("s1");
    let summary = &show.summary;
    assert_eq!((summary.elapsed_ms, summary.working_ms, summary.waiting_ms), (103_000, 58_000, 45_000));
    assert_eq!((summary.rounds, summary.agents, summary.requests), (2, 3, 7));
    assert_eq!(show.at_once.most, 4);
    assert_eq!(at_once(&show), [(0, 45_000), (1, 14_000), (2, 10_000), (3, 25_000), (4, 9_000)]);
    let expected = [
        ("main", 0, 6_000),
        ("b2", 6_000, 11_000),
        ("c3", 11_000, 40_000),
        ("b2", 40_000, 50_000),
        ("main", 50_000, 55_000),
        ("main", 100_000, 103_000),
    ];
    assert_eq!(path(&show), expected);
}

#[test]
fn whoever_is_in_the_background_is_waited_for_until_its_notice() {
    let folder = Folder::new();
    background(&folder, "s1");
    let show = folder.show("s1");
    let expected = [
        ("main", 0, 10_000),
        ("b2", 10_000, 60_500),
        ("main", 60_500, 70_000),
        ("b2", 70_000, 120_000),
        ("main", 121_000, 130_000),
    ];
    assert_eq!(path(&show), expected);
    assert_eq!((show.summary.elapsed_ms, show.summary.working_ms, show.summary.rounds), (130_000, 129_000, 1));
}

/// A main agent that launches A with a tool of its own next to it.
fn with_a_tool(result: Option<i64>) -> Vec<(String, i64, i64)> {
    let mut main = Lines::main("s1");
    main.person(0).uses(1_000, &[("toolu_a", "Agent"), ("toolu_1", "Bash")]).result(21_000, "toolu_a");
    if let Some(ms) = result {
        main.result(ms, "toolu_1");
    }
    main.answer(40_000);
    let mut agent = Lines::agent("s1", "a1");
    agent.errand(2_000).answer(20_000);
    let folder = Folder::with(&[&main]);
    folder.agent(&agent, &meta("Explore", "Look", "toolu_a"));
    path(&folder.show("s1")).into_iter().map(|(who, from, to)| (who.to_owned(), from, to)).collect()
}

#[test]
fn a_tool_that_ends_after_the_agents_is_what_the_end_waited_for() {
    let agent = [("main", 0, 2_000), ("a1", 2_000, 20_000), ("main", 20_000, 40_000)];
    let own =
        |all: &[(&str, i64, i64)]| all.iter().map(|(who, from, to)| (who.to_string(), *from, *to)).collect::<Vec<_>>();
    assert_eq!(with_a_tool(Some(30_000)), own(&[("main", 0, 40_000)]));
    // Until it ends nobody knows whether the agents end after it, and then they do.
    assert_eq!(with_a_tool(Some(15_000)), own(&agent));
    // It has no end, so nobody can say that it was later.
    assert_eq!(with_a_tool(None), own(&agent));
}

#[test]
fn an_agent_whose_file_is_gone_is_a_call_of_whoever_launched_it() {
    let mut main = Lines::main("s1");
    main.person(0).uses(5_000, &[("toolu_a", "Agent"), ("toolu_gone", "Agent")]);
    main.result(21_000, "toolu_a").result(40_000, "toolu_gone").answer(45_000);
    let mut a = Lines::agent("s1", "a1");
    a.errand(6_000).answer(20_000);
    let folder = Folder::with(&[&main]);
    folder.agent(&a, &meta("Explore", "Look", "toolu_a"));
    let show = folder.show("s1");
    // The end never waited for A: the other call of the main one was still open when A ended.
    assert_eq!(path(&show), [("main", 0, 45_000)]);
    // A worked all the same, and nobody else is known to have.
    assert_eq!(stretches(&show.by_agent[1]), [(6_000, 20_000)]);
    assert_eq!((show.summary.agents, at_once(&show)), (1, vec![(0, 0), (1, 31_000), (2, 14_000)]));
}

#[test]
fn a_call_that_no_file_names_is_that_of_the_agents_without_one() {
    let launch = |tool: &str, meta: Option<Value>| {
        let mut main = Lines::main("s1");
        main.person(0).uses(1_000, &[("toolu_a", tool)]).result(9_000, "toolu_a").answer(10_000);
        let mut agent = Lines::agent("s1", "a1");
        agent.errand(2_000).answer(8_000);
        let folder = Folder::with(&[&main, &agent]);
        meta.iter().for_each(|says| folder.meta(&agent, &says.to_string()));
        path(&folder.show("s1")).len()
    };
    // Three pieces: the main one, the agent, and the main one again.
    assert_eq!(launch("Agent", None), 3);
    assert_eq!(launch("Task", Some(json!({"agentType": "Explore"}))), 3);
    // A file says which call it was, whatever its name is.
    assert_eq!(launch("Launch", Some(meta("Explore", "Look", "toolu_a"))), 3);
    // Nobody launched it with this, so the main one was doing something of its own.
    assert_eq!(launch("Bash", None), 1);
    assert_eq!(launch("Agent", Some(meta("Explore", "Look", "toolu_z"))), 1);
}

#[test]
fn a_later_message_is_another_errand() {
    let mut main = Lines::main("s1");
    main.person(0).answer(1_000);
    let (mut a, mut b) = (Lines::agent("s1", "a1"), Lines::agent("s1", "b2"));
    // A ends its first errand before B, and its second one after it.
    a.errand(1_000).answer(5_000).errand(20_000).answer(50_000);
    b.errand(1_000).answer(30_000);
    let folder = Folder::with(&[&main]);
    folder.agent(&a, &meta("Explore", "Look", "toolu_a"));
    folder.agent(&b, &meta("Explore", "Look", "toolu_b"));
    let show = folder.show("s1");
    assert_eq!(path(&show), [("main", 0, 1_000), ("b2", 1_000, 20_000), ("a1", 20_000, 50_000)]);
    assert_eq!(stretches(&show.by_agent[1]), [(1_000, 5_000), (20_000, 50_000)]);
}

#[test]
fn an_agent_that_waits_for_a_notice_is_still_on_its_errand() {
    let mut main = Lines::main("s1");
    main.person(0).answer(1_000);
    let (mut a, mut b, mut c) = (Lines::agent("s1", "a1"), Lines::agent("s1", "b2"), Lines::agent("s1", "c3"));
    // A stops and C goes on for it, until the notice.
    a.errand(1_000).answer(3_000).notice(20_000).answer(40_000);
    b.errand(1_000).answer(30_000);
    c.errand(2_000).answer(19_000);
    let folder = Folder::with(&[&main]);
    folder.agent(&a, &meta("Explore", "Look", "toolu_a"));
    folder.agent(&b, &meta("Explore", "Look", "toolu_b"));
    folder.agent(&c, &meta_below("Explore", "Look", "toolu_c", "a1"));
    let expected = [
        ("main", 0, 1_000),
        ("a1", 1_000, 3_000),
        ("c3", 3_000, 19_000),
        // Below A nobody works, and B does.
        ("b2", 19_000, 20_000),
        ("a1", 20_000, 40_000),
    ];
    assert_eq!(path(&folder.show("s1")), expected);
}

#[test]
fn agents_that_say_that_they_launched_each_other_hang_from_the_main_one() {
    let mut main = Lines::main("s1");
    main.person(0).answer(1_000);
    let folder = Folder::with(&[&main]);
    for (id, parent, end) in [("a1", "b2", 6_000), ("b2", "a1", 5_000), ("c3", "c3", 3_000), ("d4", "gone", 2_000)] {
        let mut agent = Lines::agent("s1", id);
        agent.errand(1_000).uses(1_500, &[(&format!("by_{id}"), "Agent")]).answer(end);
        folder.agent(&agent, &meta_below("Explore", "Look", &format!("by_{parent}"), parent));
    }
    let show = folder.show("s1");
    // A waits for B, which says that it waits for A. Whoever is already waiting is not waited for.
    let expected = [("main", 0, 1_000), ("a1", 1_000, 1_500), ("b2", 1_500, 5_000), ("a1", 5_000, 6_000)];
    assert_eq!(path(&show), expected);
    let parents: Vec<Option<&str>> = show.by_agent.iter().map(|agent| agent.parent.as_deref()).collect();
    assert_eq!(parents, [None, Some("b2"), Some("a1"), Some("c3"), Some("gone")]);
}

#[test]
fn on_a_tie_it_is_the_one_that_began_first_and_then_the_first_id() {
    let mut main = Lines::main("s1");
    main.person(0).answer(1_000);
    let mut files = vec![main];
    for (id, begin) in [("c3", 1_000), ("b2", 2_000), ("a1", 2_000)] {
        let mut agent = Lines::agent("s1", id);
        agent.errand(begin).answer(9_000);
        files.push(agent);
    }
    let show = |files: &[Lines]| path(&Folder::with(&files.iter().collect::<Vec<_>>()).show("s1"))[1].0.to_owned();
    assert_eq!(show(&files), "c3");
    files.remove(1);
    assert_eq!(show(&files), "a1");
}

#[test]
fn a_piece_is_inside_of_one_stretch() {
    let mut main = Lines::main("s1");
    // The second message comes at the moment of the last line.
    main.person(0)
        .uses(1_000, &[("toolu_1", "Bash")])
        .result(4_000, "toolu_1")
        .answer(5_000)
        .person(5_000)
        .answer(8_000);
    let show = Folder::with(&[&main]).show("s1");
    assert_eq!(path(&show), [("main", 0, 5_000), ("main", 5_000, 8_000)]);
    assert_eq!(at_once(&show), [(0, 0), (1, 8_000)]);
}

#[test]
fn a_round_goes_from_one_message_of_the_person_to_the_next_one() {
    let folder = Folder::new();
    team(&folder, "s1");
    background(&folder, "s2");
    let prices = folder.prices(PRICES);
    let show = folder.past().show("s1", &prices).unwrap().answer;
    let rounds: Vec<(u64, i64, i64, u64, u64)> = show
        .by_round
        .iter()
        .map(|one| (one.n, since_begin(one.started), since_begin(one.ended), one.working_ms, one.requests))
        .collect();
    assert_eq!(rounds, [(1, 0, 100_000, 55_000, 6), (2, 100_000, 103_000, 3_000, 1)]);
    costs(show.by_round[0].money.cost_usd, 6.0 * 0.00834);

    // Nobody answers the last one: it takes no time, and the one before ends all the same.
    let mut main = Lines::main("s3");
    main.person(0).answer(2_000).person(9_000);
    folder.write(&main);
    let show = folder.show("s3");
    let rounds: Vec<(i64, i64, u64)> =
        show.by_round.iter().map(|one| (since_begin(one.started), since_begin(one.ended), one.working_ms)).collect();
    assert_eq!(rounds, [(0, 9_000, 2_000), (9_000, 9_000, 0)]);
    assert_eq!(folder.show("s2").by_round.len(), 1);
}

#[test]
fn each_agent_has_what_it_did() {
    let folder = Folder::new();
    team(&folder, "s1");
    let show = folder.past().show("s1", &folder.prices(PRICES)).unwrap().answer;
    let ids: Vec<&str> = show.by_agent.iter().map(|agent| agent.agent.as_str()).collect();
    assert_eq!(ids, ["main", "a1", "b2", "c3"]);
    let main = &show.by_agent[0];
    assert_eq!((main.kind.as_deref(), &main.name, &main.parent), (Some("main"), &None, &None));
    assert_eq!((main.stretches, main.working_ms, main.requests, main.tools), (2, 58_000, 3, 2));
    assert_eq!((main.started, main.ended), (Some(at(0)), Some(at(103_000))));
    assert_eq!((main.effort.as_deref(), main.models.as_slice()), (Some("high"), [OPUS.to_owned()].as_slice()));
    let c = &show.by_agent[3];
    assert_eq!((c.kind.as_deref(), c.name.as_deref()), (Some("shop-reviewer"), Some("Check the links")));
    assert_eq!((c.parent.as_deref(), c.effort.as_deref()), (Some("b2"), Some("medium")));
    assert_eq!((c.stretches, c.working_ms, c.requests, c.tools), (1, 29_000, 1, 0));
    let [input, output, cache_read, cache_write_5m, cache_write_1h] = TOKENS;
    assert_eq!(c.tokens, Tokens { input, output, cache_read, cache_write_5m, cache_write_1h });
    costs(c.money.cost_usd, 0.00834);
}

#[test]
fn a_tool_takes_from_its_call_to_its_result() {
    let mut main = Lines::main("s1");
    main.person(0).uses(1_000, &[("t1", "Read"), ("t2", "Bash"), ("t3", "Read"), ("t4", "Bash")]);
    main.results(3_000, &[("t1", false), ("t3", true)]).result(8_000, "t2");
    // The same call and the same result again, a result of nobody, and a tool whose name is cut into two lines.
    main.uses(9_000, &[("t1", "Read"), ("t5", "mcp__shop__\nfind"), ("t6", "Grep")])
        .result(10_000, "t1")
        .result(10_000, "t9");
    main.result(9_500, "t5").answer(12_000);
    let show = Folder::with(&[&main]).show("s1");
    let tools: Vec<(&str, [u64; 5])> = show
        .by_tool
        .iter()
        .map(|one| (one.tool.as_str(), [one.calls, one.failed, one.unfinished, one.total_ms, one.longest_ms]))
        .collect();
    let expected = [
        ("Bash", [2, 0, 1, 7_000, 7_000]),
        ("Read", [2, 1, 0, 4_000, 2_000]),
        ("mcp__shop__ find", [1, 0, 0, 500, 500]),
        ("Grep", [1, 0, 1, 0, 0]),
    ];
    assert_eq!(tools, expected);
    assert_eq!(show.by_agent[0].tools, 6);
}

#[test]
fn a_call_that_two_agents_have_ended_when_the_first_copy_with_a_result_says() {
    let calls = [("t1", "Bash"), ("t2", "Read"), ("t3", "Grep")];
    let mut main = Lines::main("s1");
    main.person(0).uses(1_000, &calls).result(2_000, "t2").answer(3_000);
    let (mut early, mut late) = (Lines::agent("s1", "z9"), Lines::agent("s1", "a1"));
    early.errand(500).uses(1_000, &calls).results(5_000, &[("t1", true), ("t2", true)]);
    late.errand(600).uses(1_000, &calls).result(9_000, "t1");
    let show = Folder::with(&[&main, &early, &late]).show("s1");
    let tools: Vec<(&str, [u64; 4])> = show
        .by_tool
        .iter()
        .map(|one| (one.tool.as_str(), [one.calls, one.failed, one.unfinished, one.total_ms]))
        .collect();
    // The main one knows the end of the second, and nobody that of the third.
    assert_eq!(tools, [("Bash", [1, 1, 0, 4_000]), ("Read", [1, 0, 0, 1_000]), ("Grep", [1, 0, 1, 0])]);
    let each: Vec<(&str, u64)> = show.by_agent.iter().map(|one| (one.agent.as_str(), one.tools)).collect();
    assert_eq!(each, [("main", 3), ("z9", 0), ("a1", 0)]);
}

#[test]
fn a_request_is_one_whatever_lines_and_agents_have_it() {
    let mut main = Lines::main("s1");
    main.person(0).request(1_000, "m1", OPUS, [1, 1, 0, 0, 0]).request(2_000, "m1", OPUS, [1, 50, 0, 0, 0]);
    main.request(3_000, "m2", "claude-haiku-5-5", [2, 2, 0, 0, 0]);
    let (mut early, mut late) = (Lines::agent("s1", "z9"), Lines::agent("s1", "a1"));
    early.errand(500).request(1_000, "m1", OPUS, [900; 5]).request(4_000, "m3", OPUS, [3, 3, 0, 0, 0]);
    late.errand(600).request(4_000, "m3", OPUS, [900; 5]).request(5_000, "m4", OPUS, [4, 4, 0, 0, 0]);
    // Without a name it is the line, and here each one is another.
    late.request(6_000, "m5", OPUS, [5; 5]).change_last(&json!({"message": {"model": OPUS}}));
    late.request(7_000, "m5", OPUS, [5; 5]).change_last(&json!({"message": {"model": OPUS}}));
    let show = Folder::with(&[&main, &early, &late]).show("s1");
    let each: Vec<(&str, u64, u64)> =
        show.by_agent.iter().map(|one| (one.agent.as_str(), one.requests, one.tokens.output)).collect();
    assert_eq!(each, [("main", 2, 52), ("z9", 1, 3), ("a1", 3, 4)]);
    assert_eq!((show.summary.requests, show.summary.tokens.output), (6, 59));
    assert_eq!(show.by_agent[0].models, [OPUS, "claude-haiku-5-5"]);
}

#[test]
fn a_cost_without_all_its_prices_is_not_known_and_never_a_zero() {
    let mut main = Lines::main("s1");
    main.person(0).answer(1_000).request(2_000, "m2", "model-z", [1; 5]).request(3_000, "m3", "model-b", [1; 5]);
    main.request(4_000, "m4", "model-free", [0; 5]);
    let mut silent = Lines::main("s2");
    silent.person(0).error(1_000);
    let folder = Folder::with(&[&main, &silent]);
    let prices = folder.prices(PRICES);
    let money = |id: &str| folder.past().show(id, &prices).unwrap().answer.summary.money;
    let found = money("s1");
    assert_eq!((found.cost_usd, found.no_price), (None, vec!["model-b".to_owned(), "model-z".to_owned()]));
    costs(Some(found.cost_known_usd), 0.00834);
    // Nothing was asked, and that costs nothing.
    assert_eq!(money("s2"), Money { cost_usd: Some(0.0), ..Money::default() });
}

fn all_costs(folder: &Folder, by: By, filter: &Filter, zone: &TimeZone) -> Vec<Cost> {
    let told = folder.past().cost(by, filter, &folder.prices(PRICES), zone).unwrap();
    assert_eq!(told.remarks, [""; 0]);
    told.answer
}

/// The groups: which one, how many sessions and how many requests.
fn groups(all: &[Cost]) -> Vec<(Option<&str>, u64, u64)> {
    all.iter().map(|one| (one.key.as_deref(), one.sessions, one.requests)).collect()
}

#[test]
fn a_session_that_was_taken_up_again_is_whole_in_a_list_and_counted_once() {
    let mut first = Lines::main("s1");
    first.person(0).answer(1_000).answer(2_000);
    let mut second = first.taken_up_in("s2");
    second.person(60_000).answer(61_000);
    let folder = Folder::with(&[&first, &second]);
    let list = folder.past().list(&Filter::default(), &Prices::default()).unwrap().answer;
    let seen: Vec<(&str, u64, u64)> = list.iter().map(|one| (one.session.as_str(), one.requests, one.rounds)).collect();
    assert_eq!(seen, [("s2", 3, 2), ("s1", 2, 1)]);
    let whole = all_costs(&folder, By::Project, &Filter::default(), &TimeZone::UTC);
    assert_eq!(groups(&whole), [(Some("shop"), 2, 3)]);
    costs(whole[0].money.cost_usd, 3.0 * 0.00834);
    // What the second one copied is of the first one, also when nobody asks for that one.
    let newest = Filter { limit: Some(1), ..Filter::default() };
    assert_eq!(groups(&all_costs(&folder, By::Project, &newest, &TimeZone::UTC)), [(Some("shop"), 1, 1)]);
}

#[test]
fn money_goes_to_the_day_the_project_the_model_and_the_type_of_agent() {
    let folder = Folder::new();
    team(&folder, "s1");
    let mut far = Lines::main("s2").working_in("/home/SECRET-ana/far");
    // 23:59:59.999 and midnight in Greenwich.
    far.person(0).request(50_399_999, "m1", OPUS, [1_000_000, 0, 0, 0, 0]).request(50_400_000, "m2", "other", [7; 5]);
    let mut nameless = Lines::agent("s2", "a1").working_in("/home/SECRET-ana/far");
    nameless.errand(1_000).answer(2_000);
    folder.write(&far);
    folder.write(&nameless);
    let by = |by, zone: &TimeZone| all_costs(&folder, by, &Filter::default(), zone);

    let days = by(By::Day, &TimeZone::UTC);
    assert_eq!(groups(&days), [(Some("2026-12-02"), 1, 1), (Some("2026-12-01"), 2, 9)]);
    let west = TimeZone::posix("<-05>5").unwrap();
    assert_eq!(groups(&by(By::Day, &west)), [(Some("2026-12-01"), 2, 10)]);
    let east = TimeZone::posix("<+01>-1").unwrap();
    assert_eq!(groups(&by(By::Day, &east)), [(Some("2026-12-02"), 1, 2), (Some("2026-12-01"), 2, 8)]);

    // From the one that costs most, as far as anybody knows.
    let projects = by(By::Project, &TimeZone::UTC);
    assert_eq!(groups(&projects), [(Some("far"), 1, 3), (Some("shop"), 1, 7)]);
    assert_eq!(
        (projects[0].money.cost_usd, projects[0].money.no_price.as_slice()),
        (None, ["other".to_owned()].as_slice())
    );
    costs(Some(projects[0].money.cost_known_usd), 4.00834);
    assert_eq!(groups(&by(By::Model, &TimeZone::UTC)), [(Some(OPUS), 2, 9), (Some("other"), 1, 1)]);
    // Nobody knows the type of one of them, and that goes last.
    let expected = [
        (Some("main"), 2, 5),
        (Some("Explore"), 1, 2),
        (Some("general-purpose"), 1, 1),
        (Some("shop-reviewer"), 1, 1),
        (None, 1, 1),
    ];
    assert_eq!(groups(&by(By::Agent, &TimeZone::UTC)), expected);
}

#[test]
fn a_filter_lets_through_what_worked_in_its_time() {
    let mut files = Vec::new();
    for (id, place, begin) in [("s1", "shop", 0), ("s2", "Shop-Web", 100_000), ("s3", "docs", 200_000)] {
        let mut lines = Lines::main(id).working_in(&format!("/home/SECRET-ana/{place}"));
        lines.person(begin).answer(begin + 10_000).person(begin + 50_000).answer(begin + 60_000);
        files.push(lines);
    }
    let folder = Folder::with(&files.iter().collect::<Vec<_>>());
    let list = |filter: &Filter| -> Vec<String> {
        let told = folder.past().list(filter, &Prices::default()).unwrap();
        told.answer.into_iter().map(|one| one.session).collect()
    };
    let requests = |filter: &Filter| -> u64 {
        all_costs(&folder, By::Model, filter, &TimeZone::UTC).iter().map(|one| one.requests).sum()
    };
    let time = |since: Option<i64>, until: Option<i64>| Filter {
        since: since.map(at),
        until: until.map(at),
        ..Filter::default()
    };

    assert_eq!(list(&Filter::default()), ["s3", "s2", "s1"]);
    assert_eq!(list(&Filter { limit: Some(2), ..Filter::default() }), ["s3", "s2"]);
    assert_eq!(list(&Filter { limit: Some(0), ..Filter::default() }), [""; 0]);
    let shop = Filter { project: Some("SHOP".into()), ..Filter::default() };
    assert_eq!((list(&shop), requests(&shop)), (vec!["s2".to_owned(), "s1".to_owned()], 4));
    assert_eq!(list(&Filter { limit: Some(1), ..shop }), ["s2"]);
    assert_eq!(list(&Filter { project: Some("SECRET".into()), ..Filter::default() }), [""; 0]);

    // It began before that time, and only what it asked for in it counts.
    assert_eq!(
        (list(&time(Some(55_000), Some(100_000))), requests(&time(Some(55_000), Some(100_000)))),
        (vec!["s1".to_owned()], 1)
    );
    // The end is not in it, and the beginning is.
    assert_eq!(list(&time(None, Some(100_000))), ["s1"]);
    assert_eq!((list(&time(Some(260_000), None)), requests(&time(Some(260_000), None))), (vec!["s3".to_owned()], 1));
    // It was open then, and nobody worked.
    assert_eq!(list(&time(Some(20_000), Some(40_000))), [""; 0]);
    assert_eq!(list(&time(Some(100_000), Some(90_000))), [""; 0]);
}

#[test]
fn a_cost_says_that_some_lines_are_broken() {
    let mut main = Lines::main("s1");
    main.person(0).raw("SECRET").answer(1_000);
    let folder = Folder::with(&[&main]);
    let cost = || folder.past().cost(By::Day, &Filter::default(), &Prices::default(), &TimeZone::UTC).unwrap().remarks;
    assert_eq!(cost(), ["1 line is broken, and nobody knows what it cost"]);
    main.raw("SECRET");
    folder.write(&main);
    assert_eq!(cost(), ["2 lines are broken, and nobody knows what they cost"]);
}

#[test]
fn a_comparison_says_what_the_second_one_has_more() {
    let folder = Folder::new();
    team(&folder, "s1");
    background(&folder, "s2");
    let prices = folder.prices(PRICES);
    let both = folder.past().compare("s1", "s2", &prices).unwrap().answer;
    let more = &both.difference;
    assert_eq!((more.elapsed_ms, more.working_ms, more.waiting_ms), (27_000, 71_000, -44_000));
    assert_eq!((more.rounds, more.agents, more.requests, more.tokens.output), (-1, -1, 0, 0));
    costs(more.cost_usd, 0.0);
    let back = folder.past().compare("s2", "s1", &prices).unwrap().answer.difference;
    assert_eq!((back.elapsed_ms, back.agents), (-27_000, 1));
    assert_eq!(folder.past().compare("s1", "s2", &Prices::default()).unwrap().answer.difference.cost_usd, None);
}

/// The names of the fields of an object, by the alphabet.
fn names(value: &Value) -> Vec<&str> {
    let mut names: Vec<&str> = value.as_object().unwrap().keys().map(String::as_str).collect();
    names.sort_unstable();
    names
}

#[test]
fn the_json_has_the_fields_that_were_asked_for() {
    let folder = Folder::new();
    team(&folder, "s1");
    let past = folder.past();
    let show = serde_json::to_value(past.show("s1", &folder.prices(PRICES)).unwrap().answer).unwrap();
    let summary = [
        "agents",
        "broken_lines",
        "cost_known_usd",
        "cost_usd",
        "elapsed_ms",
        "ended",
        "no_price",
        "project",
        "requests",
        "rounds",
        "session",
        "started",
        "tokens",
        "unread_files",
        "waiting_ms",
        "working_ms",
    ];
    let mut inside = summary.to_vec();
    inside.extend(["at_once", "by_agent", "by_round", "by_tool", "path"]);
    inside.sort_unstable();
    assert_eq!(names(&show), inside);
    assert_eq!(
        (&show["started"], &show["ended"]),
        (&json!("2026-12-01T10:00:00.000Z"), &json!("2026-12-01T10:01:43.000Z"))
    );
    assert_eq!(
        show["tokens"],
        json!({"input": 70, "output": 1400, "cache_read": 21000, "cache_write_5m": 2800, "cache_write_1h": 350})
    );
    assert_eq!(show["at_once"], json!({"most": 4, "ms": {"0": 45000, "1": 14000, "2": 10000, "3": 25000, "4": 9000}}));
    assert_eq!(show["path"][1], json!({"agent": "b2", "started": "2026-12-01T10:00:06.000Z", "ms": 5000}));
    let round = ["cost_known_usd", "cost_usd", "ended", "n", "no_price", "requests", "started", "working_ms"];
    assert_eq!(names(&show["by_round"][0]), round);
    let agent = [
        "agent",
        "cost_known_usd",
        "cost_usd",
        "effort",
        "ended",
        "models",
        "name",
        "no_price",
        "parent",
        "requests",
        "spans",
        "started",
        "stretches",
        "tokens",
        "tools",
        "type",
        "working_ms",
    ];
    assert_eq!(names(&show["by_agent"][0]), agent);
    assert_eq!(
        show["by_tool"][0],
        json!({"tool": "Agent", "calls": 3, "failed": 0, "unfinished": 0, "total_ms": 93000, "longest_ms": 46000})
    );

    let cost = past.cost(By::Agent, &Filter::default(), &Prices::default(), &TimeZone::UTC).unwrap().answer;
    let cost = serde_json::to_value(&cost[0]).unwrap();
    assert_eq!(names(&cost), ["by", "cost_known_usd", "cost_usd", "key", "no_price", "requests", "sessions", "tokens"]);
    assert_eq!((&cost["by"], &cost["key"], &cost["cost_usd"]), (&json!("agent"), &json!("main"), &Value::Null));
    let both = serde_json::to_value(past.compare("s1", "s1", &Prices::default()).unwrap().answer).unwrap();
    assert_eq!((names(&both), names(&both["a"])), (vec!["a", "b", "difference"], summary.to_vec()));
    let numbers: Vec<&str> = summary
        .into_iter()
        .filter(|name| !["ended", "no_price", "project", "session", "started"].contains(name))
        .collect();
    assert_eq!(names(&both["difference"]), numbers);
}

#[test]
fn a_name_has_the_same_number_in_all_of_an_answer() {
    let folder = Folder::new();
    team(&folder, "s1");
    let mut other = Lines::main("s2").working_in("/home/SECRET-ana/web");
    other.person(1).answer(1_000).uses(2_000, &[("t1", "mcp__shop__find"), ("t2", "mcp__shop__buy"), ("t3", "Bash")]);
    folder.write(&other);
    for id in ["a1", "b2", "c3", "d4"] {
        let mut agent = Lines::agent("s2", id).working_in("/home/SECRET-ana/web");
        agent.errand(10).answer(100);
        let (kind, name) = if id == "c3" { ("Explore", "Look") } else { ("shop-reviewer", "Check") };
        if id != "d4" {
            folder.agent(&agent, &meta(kind, name, id));
        } else {
            folder.write(&agent);
        }
    }
    let past = folder.past();
    let project = |one: &Summary| one.project.clone().unwrap();
    let mut list = past.list(&Filter::default(), &Prices::default()).unwrap().answer;
    Numbers::default().list(&mut list);
    assert_eq!(list.iter().map(project).collect::<Vec<_>>(), ["project 1", "project 2"]);

    let mut show = folder.show("s2");
    Numbers::default().show(&mut show);
    assert_eq!(show.summary.project.as_deref(), Some("project 1"));
    let agents: Vec<(Option<&str>, Option<&str>)> =
        show.by_agent.iter().map(|one| (one.name.as_deref(), one.kind.as_deref())).collect();
    let expected = [
        (None, Some("main")),
        (Some("agent 1"), Some("type 1")),
        (Some("agent 1"), Some("type 1")),
        (Some("agent 2"), Some("Explore")),
        (None, None),
    ];
    assert_eq!(agents, expected);
    let tools: Vec<&str> = show.by_tool.iter().map(|one| one.tool.as_str()).collect();
    assert_eq!(tools, ["Bash", "mcp tool 1", "mcp tool 2"]);

    let keys = |by| {
        let mut cost = past.cost(by, &Filter::default(), &Prices::default(), &TimeZone::UTC).unwrap().answer;
        Numbers::default().cost(&mut cost);
        cost.into_iter().map(|one| one.key).collect::<Vec<_>>()
    };
    let some = |names: &[&str]| names.iter().map(|name| Some((*name).to_owned())).collect::<Vec<_>>();
    assert_eq!(keys(By::Project), some(&["project 1", "project 2"]));
    assert_eq!(keys(By::Day), some(&["2026-12-01"]));
    assert_eq!(keys(By::Model), some(&[OPUS]));
    let types = keys(By::Agent);
    assert!(types.contains(&Some("type 1".to_owned())) && types.contains(&Some("Explore".to_owned())), "{types:?}");
    assert_eq!(types.last(), Some(&None));

    let mut both = past.compare("s1", "s2", &Prices::default()).unwrap().answer;
    Numbers::default().compare(&mut both);
    assert_eq!((project(&both.a), project(&both.b)), ("project 1".to_owned(), "project 2".to_owned()));
}
