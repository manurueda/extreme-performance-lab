//! The program, as somebody uses it.

mod common;

use common::Place;
use serde_json::Value;
use std::process::{Command, Output, Stdio};

fn small() -> Place {
    let place = Place::new();
    place.write("src/lib.rs", "pub fn scrub(text: &str) -> String {\n    text.to_owned()\n}\n");
    place.write(
        "src/main.rs",
        "fn main() {\n    // scrub is only a word here\n    scrub(\"a\");\n    let scrub = 1;\n}\n",
    );
    place.commit();
    place
}

fn out(done: &Output) -> &str {
    std::str::from_utf8(&done.stdout).unwrap()
}

#[test]
fn it_answers_and_says_how_it_ended() {
    let place = small();
    let run = |args: &[&str]| place.program().args(args).output().unwrap();
    let done = run(&["search", r"scrub\("]);
    assert_eq!(done.status.code(), Some(0), "{done:?}");
    assert_eq!(
        out(&done),
        "src/lib.rs:1:8: pub fn scrub(text: &str) -> String {\nsrc/main.rs:3:5:     scrub(\"a\");\n"
    );
    assert!(String::from_utf8_lossy(&done.stderr).contains("2 found"));
    assert_eq!(out(&run(&["symbols", "scrub"])), "src/lib.rs:1:8: function: pub fn scrub(text: &str) -> String {\n");
    assert_eq!(out(&run(&["refs", "scrub"])).lines().count(), 2);
    assert_eq!(out(&run(&["refs", "scrub", "--kind", "call"])), "src/main.rs:3:5: call in main: scrub(\"a\");\n");

    assert_eq!(run(&["search", "nothing like this"]).status.code(), Some(1));
    assert_eq!(run(&["search", "("]).status.code(), Some(2));
    assert_eq!(run(&["--root", "/nowhere/at/all", "build"]).status.code(), Some(2));
    assert_eq!(run(&["--rev", "nothing", "build"]).status.code(), Some(2));
    assert_eq!(run(&["verify", "scrub"]).status.code(), Some(0));
    assert_eq!(run(&["gc"]).status.code(), Some(0));

    let answer: Value = serde_json::from_slice(&run(&["--json", "search", "scrub", "--limit", "1"]).stdout).unwrap();
    assert_eq!(answer["total"], 4);
    assert_eq!(answer["next"], 1);
    assert_eq!(answer["revision"]["commit"], place.git(&["rev-parse", "HEAD"]));
    let built: Value = serde_json::from_slice(&run(&["--json", "--rev", "HEAD", "build"]).stdout).unwrap();
    assert_eq!(built["built"]["files"], 2);
}

#[test]
fn many_programs_at_once_give_the_same_answer() {
    let place = Place::new();
    for n in 0..120 {
        place.write(&format!("src/f{n}.rs"), format!("fn common_{n}() {{ common_{}() }}\n", n / 2));
    }
    let start =
        |args: &[&str]| place.program().args(args).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    // With nothing there, while some of them clean.
    for round in 0..3 {
        let searches: Vec<_> = (0..8).map(|_| start(&["search", "common_7\\("])).collect();
        let cleans: Vec<_> = (0..2).map(|_| start(&["gc"])).collect();
        for one in searches {
            let done = one.wait_with_output().unwrap();
            assert_eq!(done.status.code(), Some(0), "{round}: {done:?}");
            assert_eq!(out(&done).lines().count(), 3, "{round}: {done:?}");
        }
        for one in cleans {
            let done = one.wait_with_output().unwrap();
            // Two at once is one too many, and it says so.
            assert!(done.status.success() || String::from_utf8_lossy(&done.stderr).contains("another"), "{done:?}");
        }
        place.write("src/more.rs", format!("fn round_{round}() {{}}"));
    }
    assert!(place.program().arg("verify").status().unwrap().success());
}

/// A server that knows one name, and tells of three places: a right one, one where the file says something else, and one
/// in another copy of the code.
const SERVER: &str = r#"
import json, os, sys
def send(message):
    body = json.dumps(message).encode()
    sys.stdout.buffer.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
    sys.stdout.buffer.flush()
def place(path, line, character):
    at = {"line": line, "character": character}
    return {"uri": "file://" + path, "range": {"start": at, "end": at}}
root = os.getcwd()
busy = True
while True:
    length = 0
    while (header := sys.stdin.buffer.readline().strip()):
        name, value = header.split(b":")
        if name.lower() == b"content-length": length = int(value)
    if not length: break
    message = json.loads(sys.stdin.buffer.read(length))
    method, id = message.get("method"), message.get("id")
    if method == "initialize":
        send({"jsonrpc": "2.0", "id": id, "result": {"capabilities": {"positionEncoding": "utf-8"}}})
    elif method == "initialized":
        send({"jsonrpc": "2.0", "id": 1, "method": "workspace/configuration", "params": {"items": [{}, {}]}})
    elif method is None and id == 1:
        assert message["result"] == [None, None]
        send({"jsonrpc": "2.0", "method": "experimental/serverStatus", "params": {"health": "ok", "quiescent": False}})
        send({"jsonrpc": "2.0", "method": "experimental/serverStatus", "params": {"health": "ok", "quiescent": True}})
    elif method == "workspace/symbol":
        send({"jsonrpc": "2.0", "id": id, "result": [
            {"name": "scrub", "location": place(root + "/src/lib.rs", 0, 7)},
            {"name": "scrubber", "location": place(root + "/src/lib.rs", 1, 0)}]})
    elif method == "textDocument/references":
        assert message["params"]["position"] == {"line": 0, "character": 7}, message
        if busy:
            busy = False
            send({"jsonrpc": "2.0", "id": id, "error": {"code": -32801, "message": "content modified"}})
        else:
            send({"jsonrpc": "2.0", "id": id, "result": [
                place(root + "/src/main.rs", 2, 4), place(root + "/src/main.rs", 0, 0), place("/other/src/main.rs", 2, 4)]})
"#;

#[test]
fn the_same_questions_to_everybody() {
    if Command::new("python3").arg("--version").output().is_err() {
        eprintln!("not tested: there is no python3 to be the language server");
        return;
    }
    let place = small();
    place.write("Cargo.toml", "[package]\nname = \"x\"\n");
    let questions = place.path("questions.toml");
    std::fs::write(
        &questions,
        r#"
            [[question]]
            name = "words"
            ask = "text"
            find = "scrub"

            [[question]]
            name = "who calls it"
            ask = "references"
            find = "scrub"
            language = "rust"
            expect = ["src/main.rs:3"]

            [[question]]
            name = "where is it"
            ask = "definition"
            find = "scrub"
            expect = ["src/lib.rs:1"]
        "#,
    )
    .unwrap();
    let server = place.path("server.py");
    std::fs::write(&server, SERVER).unwrap();
    let mut command = place.program();
    command.args(["compare", "--repeats", "2", "--limit", "60"]).arg(&questions);
    let done = command.args(["--language-server", "python3"]).arg(&server).output().unwrap();
    assert!(done.status.success(), "{done:?}");
    let measures: Vec<lab_core::measure::Measure> =
        out(&done).lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    let one = |tool: &str, question: &str, metric: &str| {
        let is = |measure: &&lab_core::measure::Measure| {
            measure.labels["tool"] == tool && measure.labels["question"] == question
        };
        let measure = measures.iter().find(is).unwrap_or_else(|| panic!("{tool} {question}: {done:?}"));
        assert!(measure.failures.is_empty(), "{measure:?}");
        measure.metrics.get(metric).map(|series| series.samples.clone()).unwrap_or_default()
    };
    for tool in ["walk", "git grep", "cc-index", "cc-index, open"] {
        assert_eq!(one(tool, "words", "precision"), [1.0], "{tool}");
        assert_eq!(one(tool, "words", "recall"), [1.0], "{tool}");
        assert_eq!(one(tool, "words", "warm_ms").len(), 2, "{tool}");
    }
    // Four lines have the word, and one is a call.
    assert_eq!(one("walk", "who calls it", "precision"), [0.25]);
    assert_eq!(one("cc-index", "who calls it", "precision"), [0.5]);
    assert_eq!(one("cc-index", "where is it", "precision"), [1.0]);
    // What is elsewhere, or not true any more, is no answer.
    assert_eq!(one("rust-analyzer", "who calls it", "lines"), [1.0]);
    assert_eq!(one("rust-analyzer", "who calls it", "precision"), [1.0]);
    assert_eq!(one("rust-analyzer", "where is it", "recall"), [1.0]);
    assert!(!measures.iter().any(|one| one.labels["tool"] == "rust-analyzer" && one.labels["question"] == "words"));
}
