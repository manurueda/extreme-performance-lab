//! The program, as somebody uses it.

mod common;

use cc_mcp::client::{Client, Options};
use common::{LIMIT, Lab, PROGRAM, start, tool};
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
