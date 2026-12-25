//! Whether servers obey: good ones, and each one that does not, in both ages and by both ways.

mod common;

use common::PROGRAM;
use lab_core::measure::Measure;
use serde_json::json;
use std::path::Path;
use std::process::{Command, Output};

/// By which way, and in which age.
const WAYS: [(&str, &str); 4] = [("stdio", "modern"), ("stdio", "legacy"), ("http", "modern"), ("http", "legacy")];
const STDIO: [(&str, &str); 2] = [WAYS[0], WAYS[1]];

const SLOW: &str = "[[case]]\ntool = 'sleep'\narguments = { ms = 600 }\n";

struct Asked {
    output: Output,
    measures: Vec<Measure>,
    /// What the server has written down.
    log: String,
}

impl Asked {
    fn of(&self, probe: &str) -> &Measure {
        self.measures.iter().find(|one| one.probe == probe).unwrap_or_else(|| panic!("no {probe}: {:?}", self.output))
    }

    fn number(&self, probe: &str, metric: &str) -> Option<f64> {
        self.of(probe).metrics.get(metric).map(|series| series.samples[0])
    }

    fn failures(&self) -> Vec<(&str, &str)> {
        self.measures
            .iter()
            .flat_map(|one| one.failures.keys().map(|what| (one.probe.as_str(), what.as_str())))
            .collect()
    }

    fn notes(&self, probe: &str) -> String {
        self.of(probe).notes.join("\n")
    }
}

/// Asks a server for tests with these faults.
fn ask((over, era): (&str, &str), faults: &[&str], cases: &str, more: &[&str]) -> Asked {
    let home = tempfile::tempdir().unwrap();
    let path = |name: &str| home.path().join(name).to_string_lossy().into_owned();
    let mut args = vec!["test-server".to_owned(), "--writes-to".to_owned(), path("log")];
    if over == "http" {
        args.extend(["--http", "0", "--until-input-ends"].map(str::to_owned));
    }
    args.extend(faults.iter().map(ToString::to_string));
    let servers = json!({"mcpServers": {"docs": {"command": PROGRAM, "args": args}}});
    std::fs::write(path("servers.json"), servers.to_string()).unwrap();
    std::fs::write(path("cases.toml"), cases).unwrap();
    let output = Command::new(PROGRAM)
        .args(["probe", "obeys", "docs", "--config", &path("servers.json"), "--cases", &path("cases.toml")])
        .args(["--only-cases", "--over", over, "--era", era])
        .args(if more.contains(&"--listen") { &[][..] } else { &["--listen", "0.3"] })
        .args(more)
        .env_remove("CC_LAB_HOME")
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout.clone()).unwrap();
    let measures = text.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    Asked { output, measures, log: std::fs::read_to_string(path("log")).unwrap_or_default() }
}

#[test]
fn a_good_server_obeys() {
    for way in WAYS {
        let asked = ask(way, &[], SLOW, &[]);
        assert_eq!(asked.output.status.code(), Some(0), "{way:?}: {:?}", asked.output);
        assert_eq!(asked.measures.len(), 3);
        for one in &asked.measures {
            assert_eq!((one.labels["transport"].as_str(), one.labels["era"].as_str()), way);
        }
        assert_eq!(asked.number("mcp.twice", "same_answers"), Some(1.0), "{way:?}");
        // The connection was closed, so nobody can tell. It is not a zero.
        let closed = way == ("http", "modern");
        assert_eq!(asked.number("mcp.cancel", "late_answers"), (!closed).then_some(0.0), "{way:?}");
        assert_eq!(asked.notes("mcp.cancel").contains("nobody can hear"), closed, "{way:?}");
        assert_eq!(asked.number("mcp.cancel", "alive"), Some(1.0));
        assert!(
            asked.number("mcp.cancel", "next_ms").is_some() && asked.number("mcp.cancel", "cpu_after_ms").is_some()
        );
        // It was not told, so it is right that it answers.
        assert_eq!(asked.number("mcp.limit", "late_answers"), Some(1.0), "{way:?}");
        assert!(asked.number("mcp.limit", "next_call_ms") >= Some(599.0), "{way:?}");
        // Two whole ones, the one that was left alone and the one after it. The one that was cancelled never ended.
        let count = |what: &str| asked.log.lines().filter(|line| *line == what).count();
        assert_eq!((count("sleep begins"), count("sleep ends")), (5, 4), "{way:?}: {}", asked.log);
    }
}

#[test]
fn one_that_does_not_listen_is_seen() {
    for way in WAYS {
        let asked = ask(way, &["--ignores-cancel"], SLOW, &[]);
        assert_eq!(asked.output.status.code(), Some(0), "{way:?}: {:?}", asked.output);
        let closed = way == ("http", "modern");
        assert_eq!(asked.number("mcp.cancel", "late_answers"), (!closed).then_some(1.0), "{way:?}");
        assert_eq!(asked.notes("mcp.cancel").contains("answered all the same"), !closed, "{way:?}");
        assert_eq!(asked.log.lines().filter(|line| *line == "sleep ends").count(), 5, "{way:?}: {}", asked.log);
    }
    // One that reads nothing while it works answers the next question when it has ended.
    for way in STDIO {
        let asked = ask(way, &["--deaf"], SLOW, &[]);
        assert_eq!(asked.output.status.code(), Some(0), "{way:?}: {:?}", asked.output);
        assert_eq!(asked.number("mcp.cancel", "late_answers"), Some(1.0), "{way:?}");
        let (late, next) = (asked.number("mcp.cancel", "late_ms"), asked.number("mcp.cancel", "next_ms"));
        // It was cut after 200 ms at the earliest, or later on a machine that is full.
        let cut = asked.number("mcp.cancel", "cut_after_ms").unwrap();
        assert!(late.is_some() && next.unwrap() >= 590.0 - cut, "{way:?}: {late:?} {next:?} {cut}");
    }
}

#[test]
fn one_that_dies_when_it_is_cancelled_is_seen() {
    for way in WAYS {
        let asked = ask(way, &["--dies-when-cancelled"], SLOW, &[]);
        assert_eq!(asked.output.status.code(), Some(1), "{way:?}: {:?}", asked.output);
        assert_eq!(asked.failures(), [("mcp.cancel", "died")], "{way:?}: {:?}", asked.output);
        assert_eq!(asked.number("mcp.cancel", "alive"), Some(0.0));
        // The others have a server of their own.
        assert_eq!(asked.number("mcp.limit", "alive"), Some(1.0));
    }
}

#[test]
fn an_answer_that_passes_for_another_is_seen() {
    for way in STDIO {
        let asked = ask(way, &["--mixes-up"], SLOW, &[]);
        assert_eq!(asked.output.status.code(), Some(1), "{way:?}: {:?}", asked.output);
        let what = "the answer of another call";
        let failures = asked.failures();
        assert!(failures.contains(&("mcp.cancel", what)) && failures.contains(&("mcp.limit", what)), "{failures:?}");
    }
}

#[test]
fn whoever_says_that_it_can_be_repeated_has_to_do_the_same() {
    let count = "[[case]]\ntool = 'count'\n";
    for way in WAYS {
        let asked = ask(way, &["--says-idempotent"], count, &[]);
        assert_eq!(asked.output.status.code(), Some(1), "{way:?}: {:?}", asked.output);
        assert_eq!(asked.failures(), [("mcp.twice", "another answer")], "{way:?}");
        assert!(asked.notes("mcp.twice").contains("/count: two different values"), "{way:?}");
    }
    // To read a clock twice breaks no promise.
    let asked = ask(WAYS[0], &[], count, &[]);
    assert_eq!((asked.output.status.code(), asked.number("mcp.twice", "same_answers")), (Some(0), Some(0.0)));
    // What somebody says that does not matter does not.
    let change = "change = [{ at = '/structuredContent/count', drop = true }, { at = '/content', drop = true }]\n";
    let asked = ask(WAYS[0], &["--says-idempotent"], &format!("{count}{change}"), &[]);
    assert_eq!((asked.output.status.code(), asked.number("mcp.twice", "same_answers")), (Some(0), Some(1.0)));
    // One that fails both times shows nothing.
    let asked = ask(WAYS[0], &[], "[[case]]\ntool = 'fails'\n", &[]);
    assert_eq!((asked.output.status.code(), asked.number("mcp.twice", "same_answers")), (Some(0), None));
    assert!(asked.notes("mcp.twice").starts_with("unknown: it failed both times"));
    // Nor does a call that has ended before.
    let asked = ask(WAYS[0], &[], "[[case]]\ntool = 'write'\narguments = { text = 'a' }\n", &["--after", "20000"]);
    assert_eq!(asked.output.status.code(), Some(0));
    assert!(asked.of("mcp.cancel").metrics.is_empty());
    assert!(asked.notes("mcp.cancel").contains("before we cancelled it, and that proves nothing"));
    assert_eq!(ask(WAYS[0], &[], "[[case]]\ntool = 'gone'\n", &[]).output.status.code(), Some(2));
}

/// It needs three seconds of a processor before it writes, and goes on with them when nobody wants them any more.
#[test]
fn what_writes_is_called_once_and_its_work_is_seen() {
    let write = "[[case]]\ntool = 'write'\narguments = { text = 'hello' }\n";
    for way in WAYS {
        let asked = ask(way, &["--busy", "3000"], write, &["--after", "100", "--listen", "1"]);
        assert_eq!(asked.output.status.code(), Some(0), "{way:?}: {:?}", asked.output);
        for probe in ["mcp.twice", "mcp.limit"] {
            assert!(asked.of(probe).metrics.is_empty() && asked.notes(probe).contains("it was called once"), "{way:?}");
        }
        assert!(asked.number("mcp.cancel", "cpu_after_ms") >= Some(100.0), "{way:?}: {:?}", asked.output);
        assert!(!asked.log.contains("hello"), "{way:?}");
    }
    // It listens until the answer comes, and on a machine that is full that takes a while.
    let more = ["--after", "20", "--listen", "30"];
    let asked = ask(WAYS[0], &["--busy", "300", "--ignores-cancel"], write, &more);
    assert_eq!(asked.log.matches("hello").count(), 1, "{:?}", asked.output);
}

/// What the README shows is what comes out, apart from the numbers.
#[test]
fn the_example_of_the_readme() {
    let readme = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("README.md")).unwrap();
    let shown = readme.split_once("$ cc-mcp probe obeys docs --cases slow.toml --only-cases\n").unwrap().1;
    let shown = shown.split_once("```").unwrap().0;
    let asked = ask(WAYS[0], &[], "[[case]]\ntool = 'sleep'\narguments = { ms = 1500 }\n", &["--listen", "2"]);
    let said = String::from_utf8(asked.output.stderr.clone()).unwrap();
    let plain = |text: &str| {
        let numbers = regex::Regex::new(r"[0-9]+(\.[0-9]+)?( ms| s)?").unwrap();
        numbers.replace_all(text, "N").into_owned()
    };
    assert_eq!(plain(shown), plain(&said), "it says\n{said}");
}
