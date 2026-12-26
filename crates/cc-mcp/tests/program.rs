//! The program, as somebody uses it.

mod common;

use cc_mcp::client::{Client, Options};
use common::{LIMIT, Lab, PROGRAM, start, tool};
use lab_core::clock::{Clock, ManualClock};
use lab_core::measure::Measure;
use serde_json::{Value, json};
use std::path::Path;
use std::process::{Command, Output};

/// A file like `.mcp.json` with servers for tests.
fn config(folder: &Path, servers: &[(&str, &[&str])]) -> String {
    let all: serde_json::Map<String, Value> = servers
        .iter()
        .map(|(name, args)| {
            let entry = json!({"command": PROGRAM, "args": args, "env": {"API_TOKEN": "very-hidden-value"}});
            (name.to_string(), entry)
        })
        .collect();
    let path = folder.join("servers.json");
    std::fs::write(&path, json!({"mcpServers": all}).to_string()).unwrap();
    path.to_string_lossy().into_owned()
}

fn run(args: &[&str]) -> Output {
    let done = Command::new(PROGRAM).args(args).env_remove("CC_LAB_HOME").output().unwrap();
    let all = [&done.stdout[..], &done.stderr].concat();
    assert!(!String::from_utf8_lossy(&all).contains("very-hidden"), "a secret came out: {done:?}");
    done
}

fn lines<T: serde::de::DeserializeOwned>(done: &Output) -> Vec<T> {
    let text = std::str::from_utf8(&done.stdout).unwrap();
    text.lines().map(|line| serde_json::from_str(line).unwrap_or_else(|_| panic!("{done:?}"))).collect()
}

#[test]
fn a_catalog_starts_only_what_it_may() {
    let home = tempfile::tempdir().unwrap();
    let log = home.path().join("log");
    let writes = ["test-server", "--writes-to", log.to_str().unwrap()];
    let config = config(home.path(), &[("one", &writes), ("two", &writes)]);
    let all: Vec<Value> = lines(&run(&["--json", "catalog", "--config", &config]));
    assert_eq!(all.len(), 2);
    assert_eq!((&all[0]["looked"], &all[0]["names"]), (&Value::Null, &json!(["API_TOKEN"])));
    assert!(!log.exists());

    let all: Vec<Value> = lines(&run(&["--json", "catalog", "--config", &config, "--start", "two"]));
    assert_eq!(all[0]["looked"], Value::Null);
    let two = &all[1]["looked"];
    assert_eq!(
        (&two["era"], &two["name"], &two["ending"]),
        (&json!("modern"), &json!("test-server"), &json!("by_itself"))
    );
    assert_eq!(two["tools"].as_array().unwrap().len(), 13);
    assert_eq!(two["tools"][0]["effects"]["read_only"], true);
    assert!(two["tools_tokens"].as_u64().unwrap() > 50);
    assert_eq!(std::fs::read_to_string(&log).unwrap(), "started\n");

    assert_eq!(run(&["catalog", "--config", &config, "--start", "three"]).status.code(), Some(2));
    let people = run(&["catalog", "--config", &config, "--start", "all"]);
    assert!(String::from_utf8_lossy(&people.stdout).contains("- echo: about"), "{people:?}");
}

#[test]
fn the_servers_of_the_user_are_where_the_folder_of_claude_code_is() {
    let home = tempfile::tempdir().unwrap();
    let project = home.path().join("project");
    for folder in ["project", "moved"] {
        std::fs::create_dir(home.path().join(folder)).unwrap();
    }
    for (file, name) in [(".claude.json", "near"), ("moved/.claude.json", "far")] {
        let servers = json!({ "mcpServers": { name: { "command": PROGRAM } } });
        std::fs::write(home.path().join(file), servers.to_string()).unwrap();
    }
    let names = |moved: &str| {
        let done = Command::new(PROGRAM)
            .args(["--json", "catalog", "--project"])
            .arg(&project)
            .env_remove("CC_LAB_HOME")
            .env("HOME", home.path())
            .env("CLAUDE_CONFIG_DIR", moved)
            .output()
            .unwrap();
        lines::<Value>(&done).iter().map(|one| one["name"].clone()).collect::<Vec<_>>()
    };
    let moved = home.path().join("moved");
    // One that is empty is as if it was not there.
    assert_eq!((names(""), names(moved.to_str().unwrap())), (vec![json!("near")], vec![json!("far")]));
}

#[test]
fn an_audit_finds_what_lies() {
    let home = tempfile::tempdir().unwrap();
    let config = config(home.path(), &[("good", &["test-server"]), ("bad", &["test-server", "--lies"])]);
    let audit = |start: &str| run(&["--json", "audit", "--config", &config, "--start", start]);
    let good = audit("good");
    assert_eq!(good.status.code(), Some(0), "{good:?}");
    let bad = audit("bad");
    assert_eq!(bad.status.code(), Some(1), "{bad:?}");
    let verdicts: Vec<Value> = lines(&bad);
    let bad = verdicts.iter().find(|one| one["server"] == "bad").unwrap();
    assert_eq!(bad["proposal"], "replace");
    let found = |check: &str, tool: &str| {
        bad["findings"].as_array().unwrap().iter().any(|one| one["check"] == check && one["tool"] == tool)
    };
    assert!(found("orders to the model", "echo") && found("effects", "write"), "{bad}");
}

/// What the records of a run say of each tool, and what each server needs, for a program and for people.
#[test]
fn an_audit_says_how_tools_were_used_and_what_a_server_needs() {
    let home = tempfile::tempdir().unwrap();
    let servers = json!({"mcpServers": {
        "docs": {"command": PROGRAM, "args": ["test-server", "${NOT_HERE}", "${NOR_HERE:-x}"]},
        "gone": {"command": "no-such-program-here"},
        "far": {"type": "http", "url": "https://ada:pass@example.com/mcp"},
    }});
    let config = home.path().join("servers.json");
    std::fs::write(&config, servers.to_string()).unwrap();
    let run_of = home.path().join("run");
    std::fs::create_dir(&run_of).unwrap();
    std::fs::write(run_of.join("run.json"), r#"{"dataset": "simulated"}"#).unwrap();
    let events = run_of.join("events.jsonl");
    let mut writer = lab_core::jsonl::Writer::open(&events).unwrap();
    let at = ManualClock::new().now();
    for number in 0..20u32 {
        let body = lab_core::event::Body::ToolFinished {
            tool: "mcp__docs__echo".into(),
            ok: Some(number > 1),
            duration_ms: Some(f64::from(number)),
            output: Some(lab_core::private::Sealed::size_only(2048)),
            exit_code: None,
        };
        let mut event = lab_core::Event::new(at, lab_core::event::Source::Cli, body);
        event.session_id = Some("s".into());
        event.tool_call_id = Some(format!("call-{number}").into());
        writer.write(&event).unwrap();
    }
    drop(writer);
    let (config, events) = (config.to_str().unwrap(), events.to_str().unwrap());
    let verdicts: Vec<Value> = lines(&run(&["--json", "audit", "--config", config, "--usage", events]));
    let of = |name: &str| verdicts.iter().find(|one| one["server"] == name).unwrap();
    assert_eq!(
        of("docs")["tools"],
        json!({"known": [{
            "tool": "echo", "times": 20, "failed": {"known": 2},
            "answer_bytes_p50": {"known": 2048}, "answer_bytes_max": {"known": 2048},
            "answer_tokens_p50": {"estimated": {"value": 586, "method": "one for every 3.5 bytes"}},
            "answer_tokens_max": {"estimated": {"value": 586, "method": "one for every 3.5 bytes"}},
            "took_ms_p50": {"known": 9.0}, "took_ms_p95": {"known": 18.0},
        }]})
    );
    assert_eq!(of("docs")["dataset"], "simulated");
    let needs = &of("docs")["needs"];
    assert_eq!((&needs["wants"], &needs["missing"]), (&json!(["NOT_HERE", "NOR_HERE"]), &json!(["NOT_HERE"])));
    assert_eq!(needs["there"], json!({"known": true}));
    assert!(needs["goes_to"]["unknown"].is_string());
    assert_eq!(of("gone")["needs"]["there"], json!({"known": false}));
    assert_eq!(of("far")["needs"]["goes_to"], json!({"known": "example.com"}));

    let people = run(&["audit", "--config", config, "--usage", events]);
    let people = String::from_utf8_lossy(&people.stdout);
    for line in [
        "uses in simulated runs:",
        "- echo: 20 times, failed 2, answers p50 2 KiB (~586 tokens) and at most 2 KiB (~586 tokens), took p50 9 ms and \
         p95 18 ms",
        "needs the program no-such-program-here: it is not there",
        "needs the variable NOT_HERE: it is not there",
        "goes to example.com",
    ] {
        assert!(people.contains(line), "{line:?} is not in\n{people}");
    }
    let without = run(&["audit", "--config", config]);
    assert!(String::from_utf8_lossy(&without.stdout).contains("uses: unknown, nobody gave records"), "{without:?}");
}

#[test]
fn a_load_uses_only_what_it_may() {
    let home = tempfile::tempdir().unwrap();
    let log = home.path().join("log");
    let config = config(home.path(), &[("one", &["test-server", "--writes-to", log.to_str().unwrap()])]);
    let load = |more: &[&str]| {
        run(&[&["load", "one", "--config", &config, "--calls", "20", "--at-once", "1,4"], more].concat())
    };
    let done = load(&[]);
    let measures: Vec<Measure> = lines(&done);
    let tools: std::collections::BTreeSet<&str> = measures.iter().map(|one| one.labels["tool"].as_str()).collect();
    assert_eq!(tools.into_iter().collect::<Vec<_>>(), ["ask", "count", "fails", "log", "whoami"]);
    // Two of them always fail here, and that is said.
    assert_eq!(done.status.code(), Some(1));
    let count = measures.iter().find(|one| one.labels["tool"] == "count" && one.labels["at_once"] == "4").unwrap();
    assert_eq!(count.metrics["call_ms"].samples.len(), 20);
    assert!(count.failures.is_empty() && count.metrics["calls_per_s"].samples[0] > 0.0);
    assert_eq!(measures.iter().find(|one| one.labels["tool"] == "fails").unwrap().failures["tool error"], 20);
    assert_eq!(std::fs::read_to_string(&log).unwrap(), "started\n");

    let cases = home.path().join("cases.toml");
    std::fs::write(&cases, "[[case]]\ntool = 'write'\narguments = { text = 'hello' }\n[[case]]\ntool = 'die'").unwrap();
    let done = load(&["--cases", cases.to_str().unwrap(), "--only-cases"]);
    let measures: Vec<Measure> = lines(&done);
    assert_eq!(measures.len(), 4);
    // What was asked is asked once, although the server goes.
    let lost: u64 =
        measures.iter().filter(|one| one.labels["tool"] == "die").flat_map(|one| one.failures.values()).sum();
    assert!((2..=5).contains(&lost), "{measures:?}");
    assert_eq!(std::fs::read_to_string(&log).unwrap().matches("hello").count(), 40);
}

/// What a load prints is what an audit takes, and without it each server says how to have it.
#[test]
fn an_audit_knows_what_a_load_found() {
    let home = tempfile::tempdir().unwrap();
    let config = config(home.path(), &[("one", &["test-server"]), ("two", &["test-server"])]);
    let done = run(&["load", "one", "--config", &config, "--calls", "20", "--at-once", "4,1"]);
    let file = home.path().join("load.jsonl");
    std::fs::write(&file, &done.stdout).unwrap();
    let audit =
        |more: &[&str]| run(&[more, &["audit", "--config", &config, "--load", file.to_str().unwrap()]].concat());
    let verdicts: Vec<Value> = lines(&audit(&["--json"]));
    let tools = verdicts[0]["concurrency"]["known"].as_array().unwrap();
    let of = |name: &str| tools.iter().find(|one| one["tool"] == name).unwrap();
    assert_eq!(tools.len(), 5);
    let tried = of("count")["tried"].as_array().unwrap();
    assert_eq!(tried.iter().map(|one| one["at_once"].as_u64().unwrap()).collect::<Vec<_>>(), [1, 4]);
    assert!(tried.iter().all(|one| one["calls"] == 20 && one["calls_per_s"].as_f64().unwrap() > 0.0), "{tried:?}");
    assert_eq!((&of("count")["era"], &of("count")["fails_from"]), (&json!("modern"), &json!({"known": null})));
    // It always fails, so it is not because they are several.
    assert_eq!(of("fails")["tried"][0]["failures"], json!({"tool error": 20}));
    assert!(of("fails")["fails_from"]["unknown"].is_string());
    assert!(verdicts[1]["concurrency"]["unknown"].as_str().unwrap().contains("cc-mcp load two"), "{verdicts:?}");

    let people = String::from_utf8_lossy(&audit(&[]).stdout).into_owned();
    for line in
        ["- count (modern), with 1, 4: no faster from ", "fails from none of them", "several at once: not measured"]
    {
        assert!(people.contains(line), "{line:?} is not in\n{people}");
    }
    std::fs::write(&file, "{}\n").unwrap();
    assert_eq!(audit(&[]).status.code(), Some(2));
}

/// The measure would have the name of a number of calls that there never were at once.
#[test]
fn a_load_has_as_many_calls_as_it_says_at_once() {
    let home = tempfile::tempdir().unwrap();
    let log = home.path().join("log");
    let config = config(home.path(), &[("one", &["test-server", "--writes-to", log.to_str().unwrap()])]);
    for more in [&["--at-once", "128,256"][..], &["--calls", "5", "--at-once", "1,8"], &["--at-once", "0"]] {
        let done = run(&[&["load", "one", "--config", &config], more].concat());
        assert_eq!((done.status.code(), done.stdout.len()), (Some(2), 0), "{more:?}: {done:?}");
        assert!(!log.exists(), "{more:?}");
    }
    let done = run(&["load", "one", "--config", &config, "--at-once", "128,256"]);
    assert!(String::from_utf8_lossy(&done.stderr).contains("`--calls 256`"), "{done:?}");
    let cases = home.path().join("cases.toml");
    std::fs::write(&cases, "[[case]]\ntool = 'count'").unwrap();
    let just = ["load", "one", "--config", &config, "--cases", cases.to_str().unwrap(), "--only-cases"];
    let done = run(&[&just[..], &["--calls", "8", "--at-once", "8"]].concat());
    assert_eq!((done.status.code(), lines::<Measure>(&done).len()), (Some(0), 1), "{done:?}");
}

#[test]
fn one_in_place_of_another() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path().join("code");
    std::fs::create_dir(&root).unwrap();
    std::fs::write(root.join("a.rs"), "fn one() { two() }\nfn two() {}\n").unwrap();
    let lab = home.path().join("lab");
    let code = ["--lab", lab.to_str().unwrap(), "serve", "--root", root.to_str().unwrap()];
    let servers: [(&str, &[&str]); 5] = [
        ("one", &["test-server"]),
        ("two", &["test-server", "--says-version", "1.0.1"]),
        ("next", &["test-server", "--different"]),
        ("old", &["test-server", "--era", "legacy"]),
        ("code", &code),
    ];
    let config = config(home.path(), &servers);
    let write = |name: &str, text: &str| {
        let path = home.path().join(name);
        std::fs::write(&path, text).unwrap();
        path.to_string_lossy().into_owned()
    };
    let cases = write(
        "cases.toml",
        r#"
            [[case]]
            tool = "echo"
            arguments = { text = "a" }

            [[case]]
            tool = "fails"
            arguments = { how = "protocol" }

            [[case]]
            tool = "whoami"
            change = [{ at = "/structuredContent/process", drop = true }, { at = "/content", drop = true }]
        "#,
    );
    let compare = |a: &str, b: &str, cases: &str| {
        let done = run(&["--json", "compare", a, b, "--config", &config, "--cases", cases]);
        (done.status.code(), lines::<Value>(&done).remove(0))
    };
    let (code, same) = compare("one", "two", &cases);
    assert_eq!((code, &same["verdict"]), (Some(1), &json!("not_proven")), "{same}");
    assert!(same["cases"].as_array().unwrap().iter().all(|case| case["same"] == true), "{same}");
    assert_eq!(same["untried"].as_array().unwrap().len(), 10);
    // With one of the old age, both speak the old one.
    assert_eq!(compare("one", "old", &cases).1["version"], "2025-11-25");

    let (code, next) = compare("one", "next", &cases);
    assert_eq!((code, &next["verdict"]), (Some(1), &json!("no")));
    let breaks: Vec<String> = next["differences"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|one| one["effect"] == "breaks")
        .map(|one| format!("{} {}", one["tool"].as_str().unwrap(), one["at"].as_str().unwrap()))
        .collect();
    assert_eq!(breaks, ["echo input/", "echo input/properties/text", "sleep "], "{next}");
    assert_eq!(next["cases"][0]["same"], false);

    let cases = write(
        "code.toml",
        r#"
            [[case]]
            tool = "search"
            arguments = { pattern = "fn" }

            [[case]]
            tool = "symbols"
            arguments = { name = "two" }

            [[case]]
            tool = "references"
            arguments = { name = "two" }
        "#,
    );
    let (code, yes) = compare("code", "code", &cases);
    assert_eq!((code, &yes["verdict"]), (Some(0), &json!("yes")), "{yes}");
}

#[test]
fn how_long_a_start_takes_alone_and_shared() {
    let lab = Lab::new(&[("slow", &["--slow-start", "300"], "")]);
    let config = config(lab.home.path(), &[("slow", &["test-server", "--slow-start", "300"])]);
    let args = lab.args(&["probe", "start", "slow", "--config", &config, "--repeats", "3", "--proxy"]);
    let done = run(&args.iter().map(String::as_str).collect::<Vec<_>>());
    assert_eq!(done.status.code(), Some(0), "{done:?}");
    let measures: Vec<Measure> = lines(&done);
    assert_eq!(measures.iter().map(|one| one.labels["via"].as_str()).collect::<Vec<_>>(), ["alone", "proxy"]);
    let least = |measure: &Measure| measure.metrics["start_ms"].samples.iter().copied().fold(f64::MAX, f64::min);
    assert!(least(&measures[0]) >= 300.0);
    assert!(least(&measures[1]) < least(&measures[0]), "{measures:?}");
}

#[tokio::test]
async fn our_own_server_says_which_revision_it_is_about() {
    let home = tempfile::tempdir().unwrap();
    let code = home.path().join("code");
    std::fs::create_dir(&code).unwrap();
    std::fs::write(code.join("a.rs"), "fn one() { two() }\nfn two() {}\n").unwrap();
    let lab = home.path().join("lab");
    let serve = start(&["--lab", lab.to_str().unwrap(), "serve", "--root", code.to_str().unwrap()], &[]);
    let client = Client::start(&serve, &Options::default()).await.unwrap();
    let tools = client.tools().await.unwrap().tools;
    assert!(tools.iter().all(|tool| tool.effects().read_only && tool.output_schema.is_some()));
    let ask = async |name: &str, arguments: Value| client.call(&tool(name), &arguments, LIMIT).await.unwrap();
    let found = ask("search", json!({"pattern": "two", "limit": 1})).await.structured.unwrap();
    assert_eq!((&found["total"], &found["next"], &found["found"][0]["line"]), (&json!(2), &json!(1), &json!(1)));
    let before = found["revision"]["files"].clone();
    let calls = ask("references", json!({"name": "two", "kinds": ["call"]})).await;
    assert_eq!(calls.structured.unwrap()["found"][0]["inside"], "one");
    assert!(calls.content[0]["text"].as_str().unwrap().starts_with("a.rs:1: call in one: fn one()"));

    // Nobody told it that the file has changed.
    std::fs::write(code.join("a.rs"), "fn three() {}\n").unwrap();
    let after = ask("symbols", json!({"name": "th", "prefix": true})).await.structured.unwrap();
    assert_eq!(after["found"][0]["name"], "three");
    assert_ne!(after["revision"]["files"], before);
    assert!(ask("search", json!({"pattern": "("})).await.is_error);
    assert!(ask("search", json!({})).await.is_error);
}

/// The one in Python that EP-06 has, and ours. What is wrong has to sound the same too.
#[test]
fn the_archive_in_rust_answers_as_the_original() {
    if Command::new("python3").arg("--version").output().is_err() {
        eprintln!("skipped: there is no python3");
        return;
    }
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/EP-06");
    let home = tempfile::tempdir().unwrap();
    let servers = json!({"mcpServers": {
        "python": {"command": "python3", "args": ["-I", fixture.join("start/archive/server.py")]},
        "rust": {"command": PROGRAM, "args": ["archive-server", "--records", fixture.join("source/records.jsonl")]},
    }});
    let config = home.path().join("servers.json");
    std::fs::write(&config, servers.to_string()).unwrap();
    let more = r#"
        [[case]]
        tool = "search_records"
        [[case]]
        tool = "search_records"
        arguments = { words = "PUMP", kind = "Inspection", page = 1000000 }
        [[case]]
        tool = "search_records"
        arguments = { vessel = "" }
        [[case]]
        tool = "search_records"
        arguments = { zebra = 1, apple = 2 }
        [[case]]
        tool = "search_records"
        arguments = { page_size = 26 }
        [[case]]
        tool = "search_records"
        arguments = { page = 1.0 }
        [[case]]
        tool = "search_records"
        arguments = { page = true }
        [[case]]
        tool = "search_records"
        arguments = { words = 3 }
        [[case]]
        tool = "get_record"
        arguments = { id = "LF-00000" }
        [[case]]
        tool = "get_record"
        [[case]]
        tool = "list_values"
        arguments = [1]
    "#;
    let pieces = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../pieces/files/archive.toml");
    let cases = home.path().join("cases.toml");
    std::fs::write(&cases, std::fs::read_to_string(&pieces).unwrap() + more).unwrap();
    let (config, cases) = (config.to_str().unwrap(), cases.to_str().unwrap());
    let done = run(&["--json", "compare", "python", "rust", "--config", config, "--cases", cases]);
    let done: Vec<Value> = lines(&done);
    assert_eq!(done[0]["verdict"], "yes", "{:#}", done[0]);
    assert_eq!(done[0]["cases"].as_array().unwrap().len(), 17);

    // The piece measures it, and only because that is so.
    let measure = |server: &str, original: &str| {
        let work = ["--cases", pieces.to_str().unwrap(), "--repeats", "3", "--at-once", "2", "--era", "legacy"];
        let args = ["--json", "probe", "session", server, "--config", config, "--same-as", original];
        run(&[&args[..], &work].concat())
    };
    let good: Vec<Measure> = lines(&measure("rust", "python"));
    assert_eq!((good[0].metrics["round_ms"].samples.len(), good[0].metrics["call_ms"].samples.len()), (3, 18));
    assert!(good[0].failures.is_empty());
}

/// One session for each round or one for all, by both ways, and never one that answers something else.
#[test]
fn a_session_is_measured_by_both_ways() {
    let home = tempfile::tempdir().unwrap();
    let log = home.path().join("log");
    let log = log.to_str().unwrap();
    let http = ["test-server", "--http", "0", "--until-input-ends", "--writes-to", log];
    let config = config(
        home.path(),
        &[
            ("one", &["test-server", "--busy", "1", "--writes-to", log]),
            ("web", &http),
            ("other", &["test-server", "--different"]),
        ],
    );
    let cases = home.path().join("cases.toml");
    std::fs::write(&cases, "[[case]]\ntool = 'count'\n[[case]]\ntool = 'count'\n").unwrap();
    let probe = |server: &str, more: &[&str]| {
        let args = ["probe", "session", server, "--config", &config, "--cases", cases.to_str().unwrap()];
        let done = run(&[&args[..], &["--repeats", "6", "--at-once", "3"], more].concat());
        let starts = std::fs::read_to_string(log).unwrap_or_default().lines().count();
        let _ = std::fs::remove_file(log);
        (done, starts)
    };
    for (server, more, starts) in [
        // One more, that finds out the age.
        ("one", &["--session", "new"][..], 7),
        ("one", &["--session", "kept"], 1),
        ("web", &["--session", "new", "--over", "http"], 1),
        ("web", &["--session", "kept", "--over", "http", "--era", "legacy"], 1),
    ] {
        let (done, started) = probe(server, more);
        assert_eq!((done.status.code(), started), (Some(0), starts), "{more:?}: {done:?}");
        let measure: Measure = lines(&done).remove(0);
        assert_eq!((measure.probe.as_str(), measure.labels["session"].as_str()), ("mcp.session", more[1]));
        assert_eq!(measure.labels["transport"], if server == "web" { "http" } else { "stdio" });
        let count = |name: &str| measure.metrics.get(name).map_or(0, |series| series.samples.len());
        let ready = if more[1] == "new" { 6 } else { 0 };
        assert_eq!((count("round_ms"), count("call_ms"), count("ready_ms")), (6, 12, ready), "{more:?}");
        if server == "one" {
            assert!(measure.metrics["call_ms"].samples.iter().all(|time| *time >= 1.0), "{measure:?}");
        }
    }
    let (refused, _) = probe("other", &["--same-as", "one"]);
    assert_eq!((refused.status.code(), refused.stdout.len()), (Some(1), 0), "{refused:?}");
    let (nothing, _) = probe("one", &["--over", "http", "--start-limit", "1"]);
    assert_eq!(nothing.status.code(), Some(2), "{nothing:?}");
}

/// Each arm of the pieces about servers does what it says, with the files that `prepare.sh` writes, in a lab of its own.
#[test]
fn the_pieces_about_servers_can_be_measured() {
    let there = |program: &str| Command::new(program).arg("--version").output().is_ok();
    if !there("node") || !there("python3") {
        eprintln!("skipped: it needs node and python3");
        return;
    }
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let home = tempfile::tempdir().unwrap();
    let root = home.path().canonicalize().unwrap();
    let (pieces, private) = (root.join("pieces"), root.join("pieces/private"));
    for name in ["everything", "everything-old"] {
        let server = private.join("servers/node_modules").join(name);
        std::fs::create_dir_all(&server).unwrap();
        std::fs::write(server.join("package.json"), r#"{"bin": "index.js"}"#).unwrap();
    }
    std::os::unix::fs::symlink(repository.join("fixtures"), root.join("fixtures")).unwrap();
    std::os::unix::fs::symlink(repository.join("pieces/files"), pieces.join("files")).unwrap();
    let prepare = std::fs::read_to_string(repository.join("pieces/prepare.sh")).unwrap();
    let script = prepare.split_once("<<'JS'\n").unwrap().1.split_once("\nJS\n").unwrap().0;
    std::fs::write(root.join("prepare.cjs"), script).unwrap();
    let wrote = Command::new("node").arg(root.join("prepare.cjs")).arg(&private).output().unwrap();
    assert!(wrote.status.success(), "{wrote:?}");

    let bin = Path::new(PROGRAM).parent().unwrap().to_str().unwrap();
    let path = format!("{bin}:{}", std::env::var("PATH").unwrap());
    let ours = |args: &[&str]| {
        let mut command = Command::new(PROGRAM);
        command.args(args).current_dir(&pieces).env("PATH", &path).env_remove("CC_LAB_HOME").output().unwrap()
    };
    let mut done = Vec::new();
    for name in ["EXP-P17", "EXP-P18"] {
        let file = repository.join(format!("pieces/experiments/{name}.toml"));
        let experiment: toml::Table = toml::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
        for arm in experiment["arm"].as_array().unwrap() {
            let words = experiment["workload"]["command"].as_array().unwrap();
            let mut words: Vec<String> = words.iter().map(|word| word.as_str().unwrap().to_owned()).collect();
            for (var, value) in arm["vars"].as_table().unwrap() {
                words.iter_mut().for_each(|word| *word = word.replace(&format!("{{{var}}}"), value.as_str().unwrap()));
            }
            let repeats = words.iter().position(|word| word == "--repeats").unwrap() + 1;
            words[repeats] = "8".into();
            let words: Vec<&str> = words[1..].iter().map(String::as_str).collect();
            done.push((arm["name"].as_str().unwrap().to_owned(), ours(&words)));
        }
    }
    // Before anything can fail, because the daemon would stay.
    let status = ours(&["--lab", ".", "--json", "proxy", "status"]);
    let stopped = ours(&["--lab", ".", "proxy", "stop"]);
    for (arm, output) in &done {
        assert_eq!(output.status.code(), Some(0), "{arm}: {output:?}");
        let measure: Measure = lines(output).remove(0);
        assert_eq!(measure.metrics["round_ms"].samples.len(), 8, "{arm}");
    }
    assert_eq!(done.len(), 13);
    let status: Value = serde_json::from_slice(&status.stdout).unwrap_or_else(|_| panic!("{status:?}"));
    let processes = |name: &str| {
        let one = status["servers"].as_array().unwrap().iter().find(|one| one["server"] == name).unwrap();
        one["processes"].as_array().unwrap().len()
    };
    assert_eq!((processes("busy"), processes("busy-pool"), processes("archive")), (1, 4, 1), "{status}");
    assert!(stopped.status.success(), "{stopped:?}");
}
