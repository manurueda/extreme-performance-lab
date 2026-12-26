//! What a review found in the money and in the answers: what is said has to be so, and what is missing has to be said.

mod common;

use common::{Place, SAID, TOKENS, USD, Writer, about};
use serde_json::Value;
use std::fs::{Permissions, set_permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// How many seconds there are in a day.
const DAY: f64 = 86_400.0;
/// How many there are from the moment 0 to midnight.
const MIDNIGHT: f64 = 50_400.0;

/// Nobody can read this file any more.
fn close(file: &Path) {
    set_permissions(file, Permissions::from_mode(0o000)).unwrap();
}

/// What it prints when somebody reads it, and what it says aside.
fn said(place: &Place, words: &[&str]) -> (String, String) {
    let output = place.run(words);
    let [text, aside] = [output.stdout, output.stderr].map(|text| String::from_utf8(text).unwrap());
    assert_eq!(output.status.code(), Some(0), "{words:?}: {aside}");
    (text, aside)
}

/// A session of `garden` that goes on with one of `shop`: it begins with the same lines, as whoever is in the other folder
/// has them.
fn resumed(place: &Place, old: &str, new: &str) -> Writer {
    let lines = std::fs::read_to_string(place.project("shop").join(format!("{old}.jsonl"))).unwrap();
    let session = |id: &str| format!("\"sessionId\":\"{id}\"");
    let folder = |project: &str| format!("{SAID}/{project}\"");
    let lines = lines.replace(&session(old), &session(new)).replace(&folder("shop"), &folder("garden"));
    let mut writer = place.session("garden", new);
    writer.raw(&lines);
    writer
}

#[test]
fn with_days_a_total_says_what_cannot_be_read() {
    let place = Place::new();
    // The file that cannot be read has work of the second day, and the agent that can be read has none.
    let mut main = place.session("shop", "6a");
    main.person(0.0).calls(10.0, "a1", "Agent", "call-a").result(50.0, "call-a").says(60.0, "a2");
    main.person(DAY).says(DAY + 10.0, "a3");
    place.agent("shop", "6a", "x1", Some(about("Look", "Explore", "call-a"))).order(10.0).says(40.0, "a4");
    place.session("garden", "6b").person(DAY).says(DAY + 10.0, "a5");
    close(&place.project("shop").join("6a.jsonl"));
    for command in ["list", "cost"] {
        let (text, aside) = said(&place, &[command, "--since", "2026-12-02"]);
        assert_eq!(aside, "cc-past: session 6a cannot be read: permission denied\n", "{command}: {text}");
        let why = "\n- +: at least that much\n- 6a: 1 file cannot be read, and what it says is not counted\n";
        assert!(text.contains("  $0.0036+\n") || text.contains(", $0.0036+\n"), "{command}: {text}");
        assert!(text.ends_with(why), "{command}: {text}");
    }
}

#[test]
fn a_round_is_not_whole_if_a_file_cannot_be_read() {
    let place = Place::new();
    let mut main = place.session("shop", "6c");
    main.person(0.0).calls(10.0, "b1", "Agent", "call-a").result(10.5, "call-a").says(12.0, "b2").person(100.0);
    place.agent("shop", "6c", "x1", Some(about("Look", "Explore", "call-a"))).order(10.0).says(110.0, "b3");
    close(&place.project("shop").join("6c/subagents/agent-x1.jsonl"));
    let shown = place.json(&["show", "6c"]).remove(0);
    let rounds = shown["by_round"].as_array().unwrap();
    assert_eq!(rounds.len(), 2);
    for (round, known) in rounds.iter().zip([2.0 * USD, 0.0]) {
        assert!((round["cost_known_usd"].as_f64().unwrap() - known).abs() < 1e-12, "{round}");
        assert_eq!(round["cost_usd"], Value::Null, "{round}");
    }
}

#[test]
fn a_group_is_not_whole_if_some_of_it_may_be_in_a_file_that_cannot_be_read() {
    let files = |place: &Place, by: &str| {
        let groups = place.json(&["cost", "--by", by]).into_iter();
        groups.map(|one| (one["key"].to_string(), one["unread_files"].as_u64().unwrap())).collect::<Vec<_>>()
    };
    // What the agent did can be of any day and of any model.
    let place = Place::new();
    let mut main = place.session("shop", "6d");
    main.person(0.0).calls(10.0, "c1", "Agent", "call-a").result(50.0, "call-a").says(60.0, "c2");
    place.agent("shop", "6d", "x1", Some(about("Look", "Explore", "call-a"))).order(10.0).says(DAY, "c3");
    place.session("garden", "6e").person(DAY).uses("claude-sonnet-5-6", TOKENS).says(DAY + 10.0, "c4");
    close(&place.project("shop").join("6d/subagents/agent-x1.jsonl"));
    for by in ["day", "model"] {
        let all = files(&place, by);
        assert!(all.len() == 2 && all.iter().all(|(_, files)| *files == 1), "{by}: {all:?}");
    }
    // And of a session of which nothing can be read nobody knows anything.
    let place = Place::new();
    place.session("shop", "6f").person(0.0).says(10.0, "c5");
    place.session("garden", "7f").person(0.0).says(10.0, "c6");
    close(&place.project("garden").join("7f.jsonl"));
    for by in ["day", "model", "project", "agent"] {
        let all = files(&place, by);
        assert!(all.len() == 1 && all.iter().all(|(_, files)| *files == 1), "{by}: {all:?}");
    }
}

#[test]
fn a_file_that_is_no_table_of_prices_is_not_repeated() {
    let place = Place::new();
    place.session("shop", "6a").person(0.0).says(10.0, "d1");
    let file = place.path().join("other.toml");
    std::fs::write(&file, "[client-acme-lawsuit]\ninput = 120\noutput = 80\n").unwrap();
    let output = place.run(&["list", "--prices", file.to_str().unwrap()]);
    let aside = String::from_utf8(output.stderr).unwrap();
    assert!(aside.contains("line 1") && !aside.contains("acme"), "{aside}");
}

#[test]
fn a_request_is_there_in_the_day_that_cost_says() {
    let place = Place::new();
    // The clock goes back over midnight while the model answers, and the last line of another one is just at midnight.
    place.session("shop", "6a").person(MIDNIGHT + 10.0).says(MIDNIGHT - 10.0, "e1");
    place.session("garden", "6b").person(MIDNIGHT - 60.0).says(MIDNIGHT, "e2");
    let days = place.json(&["cost"]);
    assert_eq!(days.len(), 2);
    for day in days {
        let key = day["key"].as_str().unwrap();
        assert_eq!(place.json(&["cost", "--since", key, "--until", key]), std::slice::from_ref(&day));
    }
}

#[test]
fn a_row_that_is_not_whole_says_why() {
    let place = Place::new();
    let mut main = place.session("shop", "6a");
    main.person(0.0).uses("claude-mystery-1", TOKENS).says(10.0, "f1");
    main.person(DAY).uses("claude-opus-5-6", TOKENS).says(DAY + 10.0, "f2");
    // The model without a price is not of that day, but the row is of the whole session.
    let (text, _) = said(&place, &["list", "--since", "2026-12-02"]);
    assert!(text.lines().nth(1).unwrap().ends_with("  $0.0036+"), "{text}");
    assert!(text.contains(" of work, $0.0036\n"), "{text}");
    assert!(text.ends_with("\n- +: at least that much\n- claude-mystery-1 has no price: see --prices\n"), "{text}");
}

#[test]
fn a_total_has_the_time_of_what_it_pays_for() {
    let place = Place::new();
    place.session("shop", "6a").person(0.0).says(1_000.0, "g1");
    resumed(&place, "6a", "6b").person(DAY).says(DAY + 10.0, "g2");
    for (project, total) in [("shop", "16m 40s of work, $0.0036\n"), ("garden", "10 s of work, $0.0036\n")] {
        let (text, _) = said(&place, &["list", "--project", project]);
        assert!(text.contains(&format!("\n- 1 session: {total}")), "{text}");
    }
}

#[test]
fn what_is_copied_is_of_the_one_that_was_there_before() {
    let place = Place::new();
    // An agent of the old one goes on in the background after the new one has ended.
    let mut main = place.session("shop", "6b");
    main.person(0.0).calls(10.0, "h1", "Agent", "call-a").result(10.5, "call-a").says(12.0, "h2");
    place.agent("shop", "6b", "x1", Some(about("Look", "Explore", "call-a"))).order(10.0).says(5_000.0, "h3");
    resumed(&place, "6b", "6a").person(100.0).says(110.0, "h4");
    let groups = place.json(&["cost", "--by", "project"]);
    let each = groups.iter().map(|one| (one["key"].as_str().unwrap(), one["requests"].as_u64().unwrap()));
    assert_eq!(each.collect::<Vec<_>>(), [("shop", 3), ("garden", 1)]);
}

#[test]
fn a_second_price_that_nobody_knows_is_a_mistake() {
    let place = Place::new();
    place.session("shop", "6a").person(0.0).uses("claude-haiku-5-5", [0, 0, 100_001, 0, 0]).says(10.0, "i1");
    let file = place.path().join("other.toml");
    std::fs::write(&file, common::PRICES.replace("[claude-haiku-5-5.long]", "[claude-haiku-5-5.large]")).unwrap();
    // It costs 0.005, and at the price of a short one it would be 0.001.
    let output = place.run(&["list", "--json", "--prices", file.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(2), "{}", String::from_utf8_lossy(&output.stdout));
}
