//! What `deploy/feed.py` sends of a run that has ended, from what the real `cc-report` says of it. The check of
//! `deploy/` begins with an answer that it makes up, and would not notice another form.

mod common;

use common::*;
use lab_core::lab::Lab;
use serde_json::Value;
use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Command, Output};

/// `deploy/feed.py` with the programs that are in this folder before any others.
fn feed(programs: &Path, lab: &Lab, to: &str, run: &str) -> Output {
    let mut path = vec![programs.to_owned()];
    path.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()));
    let mut command = Command::new("python3");
    command.arg("-I").arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy/feed.py"));
    command.arg("--lab").arg(lab.root()).args(["--to", to, "--run", run]);
    command.env("PATH", std::env::join_paths(path).unwrap()).output().unwrap()
}

/// Takes one request as a Collector does. Its first line, and its body.
fn take(stream: TcpStream) -> (String, Value) {
    let mut reads = BufReader::new(stream);
    let (mut first, mut long) = (String::new(), 0);
    reads.read_line(&mut first).unwrap();
    loop {
        let mut line = String::new();
        reads.read_line(&mut line).unwrap();
        if line.trim().is_empty() {
            break;
        }
        if let Some(bytes) = line.to_lowercase().strip_prefix("content-length:") {
            long = bytes.trim().parse().unwrap();
        }
    }
    let mut body = vec![0; long];
    reads.read_exact(&mut body).unwrap();
    reads.get_mut().write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
    (first, serde_json::from_slice(&body).unwrap())
}

#[test]
fn a_run_that_has_ended_goes_to_jaeger_with_its_agents_and_what_they_did() {
    if Command::new("python3").arg("--version").output().is_err() {
        eprintln!("skipped: there is no python3");
        return;
    }
    let (_folder, lab) = lab();
    said(&lab, &["demo"], 0);
    let run = "demo-candidate-03";
    let report = lines(&lab, &["run", run], 0).remove(0);
    let lanes = report["view"]["lanes"].as_array().unwrap();
    let pieces: usize = lanes.iter().map(|lane| lane["pieces"].as_array().unwrap().len()).sum();
    assert!(lanes.len() > 2 && pieces > lanes.len(), "{} agents, {pieces} pieces", lanes.len());

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let to = format!("http://{}", listener.local_addr().unwrap());
    let collector = std::thread::spawn(move || take(listener.accept().unwrap().0));
    let done = feed(Path::new(env!("CARGO_BIN_EXE_cc-report")).parent().unwrap(), &lab, &to, run);
    assert!(done.status.success(), "{done:?}");
    let (first, sent) = collector.join().unwrap();
    assert!(first.starts_with("POST /v1/traces "), "{first}");

    let spans = sent["resourceSpans"][0]["scopeSpans"][0]["spans"].as_array().unwrap();
    assert_eq!(spans.len(), 1 + lanes.len() + pieces);
    let numbers: BTreeSet<_> = spans.iter().map(|span| span["spanId"].as_str().unwrap()).collect();
    assert_eq!(numbers.len(), spans.len(), "two have the same number");
    let above: Vec<_> = spans.iter().filter_map(|span| span.get("parentSpanId")?.as_str()).collect();
    assert!(above.len() == spans.len() - 1 && above.iter().all(|one| numbers.contains(one)));
    let agents = spans.iter().filter(|span| span["name"] == "cc_lab.agent").count();
    assert_eq!(agents, lanes.len());
    let nanos = |span: &Value, name: &str| span[name].as_str().unwrap().parse::<u64>().unwrap();
    let took = nanos(&spans[0], "endTimeUnixNano") - nanos(&spans[0], "startTimeUnixNano");
    let long = report["view"]["length_ms"].as_f64().unwrap();
    assert!((took as f64 / 1e6 - long).abs() < 1.0, "{took} ns, and it took {long} ms");
}

#[test]
fn a_report_that_ends_without_a_word_is_a_failure_that_somebody_hears() {
    use std::os::unix::fs::PermissionsExt;
    if Command::new("python3").arg("--version").output().is_err() {
        eprintln!("skipped: there is no python3");
        return;
    }
    let (folder, lab) = lab();
    let program = folder.path().join("cc-report");
    std::fs::write(&program, "#!/bin/sh\nkill -9 $$\n").unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let done = feed(folder.path(), &lab, "http://127.0.0.1:9", "last");
    assert_eq!(done.status.code(), Some(2), "{done:?}");
    assert!(String::from_utf8_lossy(&done.stderr).contains("cc-report ended with -9"), "{done:?}");
}
