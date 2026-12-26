//! The program from the outside: what it answers, how it ends, what it never says and what it never touches.

mod common;

use common::{
    BACKGROUND, FOREGROUND, NESTED, PRICES, Place, SAID, TOKENS, USD, at, background, foreground, nested, tells,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs::Permissions;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::SystemTime;

/// The three invented sessions, and one more of an agent alone that has everything that a file can have.
fn everything() -> Place {
    let place = Place::new();
    foreground(&place);
    background(&place);
    nested(&place);
    let mut alone = place.session("garden", "4d0e4c1d-0004-4000-8000-000000000004");
    alone.noise(0.0).person(5000.0).calls(5010.0, "g1", "Bash", "call-1").fails(5012.0, "call-1");
    alone.calls(5013.0, "g2", "mcp__browser__screenshot", "call-2").stops(5020.0).peer(5100.0).says(5110.0, "g3");
    alone.uses("claude-mystery-1", TOKENS).says(5120.0, "g4").noise(5130.0);
    alone.raw(&format!("{{\"type\":\"user\",\"{SAID}\n")).raw(&format!("{{\"type\":\"assistant\",\"{SAID}"));
    place
}

/// Every command, on those sessions. The last one writes a page.
fn commands(page: &str) -> [Vec<&str>; 5] {
    [
        vec!["list"],
        vec!["show", "4d"],
        vec!["cost", "--by", "agent"],
        vec!["compare", &FOREGROUND[..4], NESTED],
        vec!["page", "3e", "--out", page],
    ]
}

fn said(output: &Output) -> (String, String) {
    let text = |bytes: &[u8]| String::from_utf8(bytes.to_vec()).unwrap();
    (text(&output.stdout), text(&output.stderr))
}

/// It could not answer, and it only says why.
fn refuses(output: &Output, why: &str) {
    let (out, problem) = said(output);
    assert_eq!((output.status.code(), out.as_str()), (Some(2), ""), "{problem}");
    assert_eq!(problem, format!("cc-past: {why}\n"));
}

#[test]
fn one_session_goes_from_the_files_to_an_answer() {
    let place = Place::new();
    foreground(&place);
    let answer = place.json(&["list"]);
    let [one] = answer.as_slice() else { panic!("there is one session, and not {}", answer.len()) };
    let expected = json!({
        "session": FOREGROUND, "project": "shop",
        "started": "2026-12-01T10:00:00.000Z", "ended": "2026-12-01T10:01:20.000Z",
        "elapsed_ms": 80_000, "working_ms": 80_000, "waiting_ms": 0,
        "rounds": 1, "agents": 2, "requests": 4,
        "tokens": {"input": 40, "output": 400, "cache_read": 4_000, "cache_write_5m": 800, "cache_write_1h": 200},
        "no_price": [], "broken_lines": 0, "unread_files": 0,
    });
    for (field, value) in expected.as_object().unwrap() {
        assert_eq!(&one[field], value, "{field}");
    }
    for field in ["cost_usd", "cost_known_usd"] {
        assert!((one[field].as_f64().unwrap() - 4.0 * USD).abs() < 1e-9, "{field}: {}", one[field]);
    }

    // The other two that everybody uses, with what each one of them has.
    background(&place);
    nested(&place);
    let answer = place.json(&["list"]);
    for (id, long, requests) in [(BACKGROUND, 110_000, 6), (NESTED, 100_000, 6)] {
        let one = answer.iter().find(|one| one["session"] == id).unwrap();
        for (field, value) in [("elapsed_ms", long), ("working_ms", long), ("rounds", 1), ("requests", requests)] {
            assert_eq!(one[field], value, "{field} of {id}");
        }
    }
}

/// Every command says the same of a session, and what each part of it has adds up to the whole.
#[test]
fn all_the_numbers_of_a_session_agree() {
    let place = Place::new();
    foreground(&place);
    background(&place);
    nested(&place);
    // By hand, in seconds: whom the end was waiting for, and for how long 0, 1, 2… agents worked at once.
    let sessions = [
        (FOREGROUND, vec![("main", 0, 10), ("b1b1b1", 10, 70), ("main", 70, 80)], vec![0, 20, 30, 30]),
        (BACKGROUND, vec![("main", 0, 10), ("b2b2b2", 10, 100), ("main", 100, 110)], vec![0, 75, 33, 2]),
        (
            NESTED,
            vec![("main", 0, 10), ("c3c3c3", 10, 20), ("e3e3e3", 20, 80), ("c3c3c3", 80, 90), ("main", 90, 100)],
            vec![0, 20, 20, 20, 40],
        ),
    ];
    let number = |one: &Value| one.as_u64().unwrap();
    let dollars = |some: &[Value]| some.iter().map(|one| one["cost_usd"].as_f64().unwrap()).sum::<f64>();
    let same = |a: f64, b: f64| (a - b).abs() < 1e-9;
    let list = place.json(&["list"]);
    for (id, path, at_once) in sessions {
        let shown = &place.json(&["show", id])[0];
        let listed = list.iter().find(|one| one["session"] == id).unwrap();
        for (field, value) in listed.as_object().unwrap() {
            assert_eq!(&shown[field], value, "{field} of {id}");
        }
        let whole = |field: &str| number(&shown[field]);
        assert_eq!(whole("elapsed_ms"), whole("working_ms") + whole("waiting_ms"), "{id}");

        let pieces = path.iter().map(|(agent, from, until)| {
            json!({"agent": agent, "started": at(f64::from(*from)).to_string(), "ms": (until - from) * 1000})
        });
        assert_eq!(shown["path"], json!(pieces.collect::<Vec<_>>()), "{id}");
        let ms: BTreeMap<String, i32> =
            at_once.iter().enumerate().map(|(agents, seconds)| (agents.to_string(), seconds * 1000)).collect();
        assert_eq!(shown["at_once"], json!({"most": at_once.len() - 1, "ms": ms}), "{id}");
        assert_eq!(shown["most_at_once"], json!(at_once.len() - 1), "{id}");

        let (rounds, agents) = (shown["by_round"].as_array().unwrap(), shown["by_agent"].as_array().unwrap());
        let sum = |some: &[Value], field: &str| some.iter().map(|one| number(&one[field])).sum::<u64>();
        assert_eq!((rounds.len(), agents.len()), (number(&shown["rounds"]) as usize, whole("agents") as usize + 1));
        for field in ["working_ms", "waiting_ms", "requests"] {
            assert_eq!(sum(rounds, field), whole(field), "{field} of the rounds of {id}");
        }
        assert_eq!(sum(agents, "requests"), whole("requests"), "{id}");
        // What each one put into the path is all the work, and nobody has more of it than it worked.
        assert_eq!(sum(agents, "path_ms"), whole("working_ms"), "{id}");
        assert!(agents.iter().all(|one| number(&one["path_ms"]) <= number(&one["working_ms"])), "{id}");
        assert_eq!(sum(agents, "tools"), sum(shown["by_tool"].as_array().unwrap(), "calls"), "{id}");
        assert!(same(dollars(rounds), dollars(std::slice::from_ref(shown))), "{id}");
        assert!(same(dollars(agents), dollars(std::slice::from_ref(shown))), "{id}");
        for (field, all) in shown["tokens"].as_object().unwrap() {
            assert_eq!(agents.iter().map(|one| number(&one["tokens"][field])).sum::<u64>(), number(all), "{field}");
        }
    }

    for (by, expected) in [
        ("day", json!({"2026-12-01": 16})),
        ("project", json!({"shop": 10, "weather": 6})),
        ("model", json!({"claude-opus-5-6": 16})),
        ("agent", json!({"main": 8, "general-purpose": 4, "Explore": 3, "shop-tester": 1})),
    ] {
        let groups = place.json(&["cost", "--by", by]);
        let requests: BTreeMap<&str, &Value> =
            groups.iter().map(|one| (one["key"].as_str().unwrap(), &one["requests"])).collect();
        assert_eq!(json!(requests), expected, "{by}");
        assert!(same(dollars(&groups), dollars(&list)) && same(dollars(&list), 16.0 * USD), "{by}");
        for (field, one) in ["input", "output", "cache_read", "cache_write_5m", "cache_write_1h"].iter().zip(TOKENS) {
            let all: u64 = groups.iter().map(|group| number(&group["tokens"][field])).sum();
            assert_eq!(all, 16 * one, "{field} by {by}");
        }
    }

    let compared = &place.json(&["compare", FOREGROUND, NESTED])[0];
    let one = |id: &str| list.iter().find(|one| one["session"] == id).unwrap();
    assert_eq!((&compared["a"], &compared["b"]), (one(FOREGROUND), one(NESTED)));
    let difference = &compared["difference"];
    assert_eq!((&difference["elapsed_ms"], &difference["requests"]), (&json!(20_000), &json!(2)));
}

#[test]
fn nothing_that_was_said_gets_out_of_anything() {
    let place = everything();
    // What nobody may read is there to be read. If a path got out as a name, or only a bit of it, we would see it.
    let file = std::fs::read_to_string(place.project("shop").join(format!("{FOREGROUND}.jsonl"))).unwrap();
    assert!(file.matches(SAID).count() > 20);
    let line: Value = serde_json::from_str(file.lines().find(|line| line.contains("cwd")).unwrap()).unwrap();
    assert!(cc_past::read::clean(line["cwd"].as_str().unwrap()).contains(SAID));
    assert!((0..=SAID.len() - 5).all(|at| tells(&SAID[at..at + 5])));
    let page = place.home().join("page.html");
    for command in commands(page.to_str().unwrap()) {
        for more in [&[][..], &["--json"], &["--no-names"], &["--json", "--no-names"]] {
            // `run` looks into both outputs.
            let output = place.run(&[&command[..], more].concat());
            assert_eq!(output.status.code(), Some(0), "{command:?} {more:?}: {}", said(&output).1);
            if command[0] == "page" {
                assert!(!tells(&std::fs::read_to_string(&page).unwrap()), "{more:?}");
            }
        }
    }
}

#[test]
fn every_command_understands_where_the_prices_and_how() {
    let place = everything();
    let (from, prices, page) = (place.projects(), place.prices(), place.home().join("page.html"));
    let every = ["--from", from.to_str().unwrap(), "--prices", prices.to_str().unwrap(), "--json"];
    for command in commands(page.to_str().unwrap()) {
        // Before the name of the command, and after it.
        for words in [[&every[..], &command[..]].concat(), [&command[..], &every[..]].concat()] {
            let output = place.run_with(&words, &[]);
            let (out, problem) = said(&output);
            assert_eq!((output.status.code(), problem.as_str()), (Some(0), ""), "{words:?}");
            assert!(out.lines().all(|line| serde_json::from_str::<Value>(line).unwrap().is_object()), "{out}");
        }
    }
    // The folder of Claude Code itself is as good, and so is that of one project.
    for (folder, sessions) in [(place.path(), 4), (place.projects(), 4), (place.project("shop"), 2)] {
        assert_eq!(place.json(&["list", "--from", folder.to_str().unwrap()]).len(), sessions);
    }
}

#[test]
fn without_any_option_it_is_this_computer_with_its_clock_and_its_lab() {
    let place = Place::new();
    // At three in the morning in UTC, and here it is still the day before.
    place.session("shop", FOREGROUND).person(-25_200.0).says(-25_190.0, "e1");
    let (own, lab) = (place.home().join(".claude"), place.path().join("lab"));
    std::fs::create_dir_all(&own).unwrap();
    std::fs::rename(place.projects(), own.join("projects")).unwrap();
    std::fs::create_dir_all(&lab).unwrap();
    std::fs::write(lab.join("lab.toml"), "").unwrap();
    std::fs::write(lab.join("prices.toml"), PRICES).unwrap();
    let ask = |words: &[&str]| -> Vec<Value> {
        let output = place.run_with(words, &[("TZ", OsStr::new("CST6")), ("CC_LAB_HOME", lab.as_os_str())]);
        let (out, problem) = said(&output);
        assert_eq!(output.status.code(), Some(0), "{problem}");
        out.lines().map(|line| serde_json::from_str(line).unwrap()).collect()
    };
    for (words, field, value) in [
        (&["list", "--json"][..], "session", FOREGROUND),
        (&["list", "--until", "2026-11-30", "--json"], "session", FOREGROUND),
        (&["cost", "--by", "day", "--json"], "key", "2026-11-30"),
    ] {
        let answer = ask(words);
        let [one] = answer.as_slice() else { panic!("{words:?} answers with {} lines", answer.len()) };
        assert_eq!(one[field], value, "{words:?}");
        assert!((one["cost_usd"].as_f64().unwrap() - USD).abs() < 1e-9, "{words:?}: {one}");
    }
    assert!(ask(&["list", "--since", "2026-12-01", "--json"]).is_empty());
}

#[test]
fn it_ends_with_what_the_others_do() {
    let place = everything();
    for words in [&["--help"][..], &["--version"], &["show", "--help"]] {
        let output = place.run(words);
        let (out, problem) = said(&output);
        assert_eq!((output.status.code(), out.is_empty(), problem.as_str()), (Some(0), false, ""), "{words:?}");
    }
    for words in [&[][..], &["tell"], &["show"], &["list", "--limit", "0"], &["page", "4d"], &["cost", "--by", "hour"]]
    {
        let output = place.run(words);
        let (out, problem) = said(&output);
        assert_eq!((output.status.code(), out.as_str(), problem.is_empty()), (Some(2), "", false), "{words:?}");
    }
    refuses(&place.run(&["show", "9999"]), "no session begins with `9999`: `cc-past list` says them");
    refuses(&place.run(&["show", "the slow test"]), "that is not the beginning of an id");
    refuses(&place.run(&["list", "--since", "yesterday"]), "--since wants a day, such as 2026-12-01");
    refuses(&place.run(&["cost", "--until", "2026-13-01"]), "--until wants a day, such as 2026-12-01");

    // That there is nothing to say is an answer, and then the standard output is empty.
    let (new, empty) = (Place::new(), Place::new());
    empty.session("shop", "5a").noise(0.0);
    let nothing = "there are no sessions of Claude Code here yet. --from says another folder";
    for (place, words, why) in [
        (&new, &["list"][..], nothing),
        (&empty, &["cost", "--json"], nothing),
        (&place, &["list", "--project", "atlas"], "none of the 4 sessions is like that"),
        (&place, &["cost", "--since", "2026-12-02", "--json"], "none of the 4 sessions is like that"),
    ] {
        let output = place.run(words);
        assert_eq!(output.status.code(), Some(0), "{words:?}");
        assert_eq!(said(&output), (String::new(), format!("cc-past: {why}\n")), "{words:?}");
    }
    refuses(&empty.run(&["show", "5a"]), "nobody said or did anything in session 5a");

    // Without --from it is the folder of Claude Code, and a new computer has none.
    let output = new.run_with(&["list"], &[]);
    assert_eq!((output.status.code(), said(&output).1), (Some(0), format!("cc-past: {nothing}\n")));
    let nobody = new.run_with(&["list"], &[("HOME", OsStr::new(""))]);
    refuses(&nobody, "nobody says where the home is: set HOME, or use --from");

    // Whoever reads can go before the end.
    let mut command = Command::new(env!("CARGO_BIN_EXE_cc-past"));
    command.arg("list").arg("--json").arg("--from").arg(place.projects()).arg("--prices").arg(place.prices());
    let mut child = command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    drop(child.stdout.take());
    let output = child.wait_with_output().unwrap();
    assert_eq!((output.status.code(), said(&output).1), (Some(0), String::new()));
}

/// Somebody shows the answer to others. The same word is in every place where a person can put a name: the project, the file
/// of a session, an agent and its id, its type, its effort, a tool and a model.
#[test]
fn without_names_no_command_says_one() {
    let place = Place::new();
    let id = "5f0e4c1d-0005-4000-8000-000000000005";
    let mut main = place.session("acme-shop", id);
    main.uses("acme-model-1", TOKENS).person(0.0);
    main.calls(10.0, "k1", "mcp__acme__send", "call-1").calls(10.0, "k1", "Agent", "call-2");
    main.result(12.0, "call-1").result(40.0, "call-2").says(50.0, "k2");
    let about = |call: &str| {
        let mut about = common::about("Ask acme for the invoices", "acme-tester", call);
        about["effort"] = json!("acme-hard");
        Some(about)
    };
    let mut agent = place.agent("acme-shop", id, "acmefixer-0a1b2c3d", about("call-2"));
    agent.order(10.0).calls(20.0, "k3", "acme_tool", "call-3").result(30.0, "call-3").says(40.0, "k4");
    // What cannot be read is said outside of the answer, and that is seen too.
    place.agent("acme-shop", id, "acmeclosed-0a1b2c3d", about("call-4"));
    let closed = place.project("acme-shop").join(id).join("subagents/agent-acmeclosed-0a1b2c3d.jsonl");
    std::fs::set_permissions(closed, Permissions::from_mode(0o000)).unwrap();
    for (one, from) in [("acme-before", 100.0), ("acme-after", 200.0)] {
        place.session("acme-shop", one).person(from).says(from + 10.0, one);
    }

    let page = place.home().join("page.html");
    let of = |words: &[&str]| {
        let output = place.run(words);
        assert_eq!(output.status.code(), Some(0), "{words:?}: {}", said(&output).1);
        let (out, aside) = said(&output);
        let written = std::fs::read_to_string(&page).unwrap_or_default();
        let _ = std::fs::remove_file(&page);
        format!("{out}{written}{aside}")
    };
    let out = page.to_str().unwrap();
    for command in [
        &["list"][..],
        &["show", "5f"],
        &["cost", "--by", "day"],
        &["cost", "--by", "project"],
        &["cost", "--by", "model"],
        &["cost", "--by", "agent"],
        &["compare", "5f", "acme-b"],
        &["page", "5f", "--out", out],
    ] {
        for more in [&[][..], &["--json"]] {
            let words = [command, more].concat();
            assert!(of(&words).contains("acme"), "{words:?} has names if nobody says anything");
            let without = of(&[&words[..], &["--no-names"]].concat());
            assert!(!without.contains("acme"), "{words:?}: {without}");
            assert!(without.contains("an agent of session 5f0e4c1d cannot be read"), "{words:?}: {without}");
        }
    }
    refuses(&place.run(&["show", "a", "--no-names"]), "2 sessions begin with `a`");
}

/// All that there is below a folder: what it has, when it changed, and who may touch it.
fn all_of(folder: &Path) -> BTreeMap<PathBuf, (Vec<u8>, SystemTime, u32, u64)> {
    let (mut all, mut folders) = (BTreeMap::new(), vec![folder.to_owned()]);
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            let about = std::fs::symlink_metadata(&path).unwrap();
            let bytes = if about.is_file() { std::fs::read(&path).unwrap() } else { Vec::new() };
            if about.is_dir() {
                folders.push(path.clone());
            }
            all.insert(path, (bytes, about.modified().unwrap(), about.permissions().mode(), about.ino()));
        }
    }
    all
}

#[test]
fn it_only_reads() {
    let place = everything();
    // It is the folder of Claude Code, and nobody says it.
    symlink(place.projects(), place.home().join("projects")).unwrap();
    let variables = [("CLAUDE_CONFIG_DIR", place.home().into_os_string())];
    let variables = variables.each_ref().map(|(name, value)| (*name, value.as_os_str()));
    let page = place.path().join("page.html");
    std::fs::write(&page, "").unwrap();
    let before = all_of(&place.path());
    for command in commands(page.to_str().unwrap()) {
        for more in [&[][..], &["--json", "--no-names"]] {
            let output = place.run_with(&[&command[..], more].concat(), &variables);
            assert_eq!(output.status.code(), Some(0), "{command:?}: {}", said(&output).1);
        }
    }
    let mut after = all_of(&place.path());
    assert_ne!(after[&page], before[&page]);
    after.insert(page.clone(), before[&page].clone());
    assert_eq!(after, before);
}

#[test]
fn the_page_is_written_whole_or_not_at_all_and_never_among_the_sessions() {
    let place = everything();
    let (home, sessions) = (place.home(), place.project("shop"));
    let page = home.join("shop.html");
    std::fs::write(&page, "an old page").unwrap();
    let write = |session: &str, out: &Path| place.run(&["page", session, "--out", out.to_str().unwrap()]);

    // What was there stays until there is something better.
    refuses(&write("9999", &page), "no session begins with `9999`: `cc-past list` says them");
    assert_eq!(std::fs::read_to_string(&page).unwrap(), "an old page");
    let output = write("1f", &page);
    let (out, problem) = said(&output);
    assert_eq!((output.status.code(), problem.as_str()), (Some(0), ""));
    assert!(out.starts_with("the page is written: ") && out.ends_with(" see --no-names\n"), "{out}");
    let text = std::fs::read_to_string(&page).unwrap();
    assert!(text.to_lowercase().starts_with("<!doctype html>"), "{text}");
    let written = place.json(&["page", "1f", "--out", page.to_str().unwrap()]);
    assert_eq!(written, [json!({"session": FOREGROUND, "bytes": text.len()})]);
    // Nothing else is left there, and a path without a folder is in this one.
    assert_eq!(std::fs::read_dir(&home).unwrap().count(), 1);
    assert_eq!(place.run(&["page", "1f", "--out", "here.html", "--no-names"]).status.code(), Some(0));
    assert!(home.join("here.html").is_file());

    // A folder is not made for it, and nothing goes among the sessions, however somebody says it.
    let cannot = |why: &str| format!("the file of --out cannot be written: {why}");
    refuses(&write("1f", &home.join("new/shop.html")), &cannot("no such file or directory"));
    refuses(&write("1f", &home), &cannot("it is a folder"));
    let before = all_of(&place.projects());
    symlink(&sessions, home.join("link")).unwrap();
    std::fs::create_dir_all(home.join(".claude/projects")).unwrap();
    for out in [
        sessions.join("page.html"),
        sessions.join(format!("{FOREGROUND}.jsonl")),
        home.join("../projects/page.html"),
        home.join("link/page.html"),
        // That of Claude Code, even if the sessions are somewhere else.
        home.join(".claude/page.html"),
    ] {
        refuses(&write("1f", &out), "--out is in a folder of Claude Code, and nothing is written there");
    }
    assert_eq!(all_of(&place.projects()), before);
    assert_eq!(std::fs::read_dir(home.join(".claude")).unwrap().count(), 1);
}

#[test]
fn an_error_never_repeats_a_path() {
    let place = everything();
    // `run` makes sure of it, for the name of this folder is what nobody may read.
    let folder = place.path();
    let there = |name: &str| folder.join(name).to_str().unwrap().to_owned();
    std::fs::write(there("lab.toml"), format!("site = '{SAID}' and '{SAID}'")).unwrap();
    let (nothing, file) = (there("nothing"), there("prices.toml"));
    refuses(&place.run(&["list", "--from", &nothing]), "the folder of --from is not there");
    refuses(&place.run(&["list", "--from", &file]), "the folder of --from cannot be read: not a directory");
    let cannot = |why: &str| format!("the file of --prices cannot be used: {why}");
    refuses(&place.run(&["list", "--prices", &nothing]), &cannot("no such file or directory"));
    refuses(&place.run(&["list", "--prices", &folder.to_string_lossy()]), &cannot("it is a folder"));
    refuses(&place.run(&["list", "--prices", &there("lab.toml")]), &cannot("line 1 is not TOML"));
    refuses(&place.run(&["show", &file]), "that is not the beginning of an id");
    let from = place.projects();
    let from = from.to_str().unwrap();
    refuses(
        &place.run_with(&["list", "--from", from, "--lab", &there("")], &[]),
        "the `lab.toml` of the lab cannot be used",
    );
    for words in [
        &["list", &file][..],
        &["list", "--limit", &file],
        &[&format!("--limit={file}")],
        &[&file],
        &["show", "a", &file],
    ] {
        let output = place.run(words);
        assert_eq!(output.status.code(), Some(2));
        assert!(said(&output).1.starts_with("error: "), "{}", said(&output).1);
    }
}

#[test]
fn nothing_here_starts_a_program_or_asks_the_network() {
    let (mut folders, mut files) = (vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("src")], 0);
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            files += 1;
            let text = std::fs::read_to_string(&path).unwrap();
            let code: Vec<&str> = text.lines().filter(|line| !line.trim_start().starts_with("//")).collect();
            for word in
                ["Command::", "process::Command", "std::net", "TcpStream", "UnixStream", "tokio", "reqwest", "hyper"]
            {
                assert!(!code.iter().any(|line| line.contains(word)), "{word} in {}", path.display());
            }
        }
    }
    assert!(files >= 10);
}
