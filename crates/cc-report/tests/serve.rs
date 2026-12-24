//! The server, through a socket, as a browser and as somebody who should not get in.

mod common;

use cc_report::page::{Builder, Dashboard, Options, html, serve};
use common::*;
use lab_core::event::{Body, Event, Source};
use lab_core::jsonl::Writer;
use lab_core::{Clock, SystemClock};
use lab_stats::Bootstrap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

const QUICK: Bootstrap = Bootstrap { resamples: 200, confidence: 0.95, seed: 1 };

fn connect(address: SocketAddr, request: &str) -> TcpStream {
    let mut stream = TcpStream::connect(address).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    stream
}

fn ask(address: SocketAddr, method: &str, path: &str, host: &str) -> (u16, String, String) {
    let request = format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
    let mut text = String::new();
    connect(address, &request).read_to_string(&mut text).unwrap();
    let (head, body) = text.split_once("\r\n\r\n").unwrap();
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    (status, head.to_ascii_lowercase(), body.to_owned())
}

/// Serves a lab while the test runs, on threads that go on while the test waits for its sockets.
fn serving(lab: &lab_core::lab::Lab) -> (tokio::runtime::Runtime, Dashboard) {
    let engine = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let options = Options { port: 0, every: Duration::from_millis(50), bootstrap: QUICK };
    let dashboard = engine.block_on(serve(lab, options)).unwrap();
    (engine, dashboard)
}

#[test]
fn only_this_computer_gets_in_and_only_to_read() {
    let (_folder, lab) = lab();
    write(&lab, &[run("r-1", "EXP-0001", "A", 0, 5.0)]);
    let (_engine, dashboard) = serving(&lab);
    let address = dashboard.address();
    assert!(address.ip().is_loopback());
    let ours = address.to_string();

    let (status, head, body) = ask(address, "GET", "/", &ours);
    assert_eq!(status, 200);
    assert!(body.contains("Extreme Performance Lab") && body.contains("EXP-0001"));
    for part in ["default-src 'none'", "script-src 'sha256-", "frame-ancestors 'none'", "nosniff", "no-store"] {
        assert!(head.contains(part), "{part}\n{head}");
    }
    assert!(!head.contains("access-control-allow-origin") && !head.contains("unsafe-inline"));

    assert_eq!(ask(address, "GET", "/", &format!("localhost:{}", address.port())).0, 200);
    for host in ["evil.example", &format!("evil.example:{}", address.port()), "127.0.0.1", "127.0.0.1:1", ""] {
        let (status, _, body) = ask(address, "GET", "/api/data", host);
        assert_eq!(status, 421, "{host:?}");
        assert!(!body.contains("EXP-0001"));
    }
    let twice = format!("GET /api/data HTTP/1.1\r\nHost: {ours}\r\nHost: evil.example\r\nConnection: close\r\n\r\n");
    let mut text = String::new();
    connect(address, &twice).read_to_string(&mut text).unwrap();
    assert!(!text.starts_with("HTTP/1.1 200") && !text.contains("EXP-0001"));
    for method in ["POST", "PUT", "DELETE", "OPTIONS"] {
        assert_eq!(ask(address, method, "/api/data", &ours).0, 405, "{method}");
    }
    assert_eq!(ask(address, "GET", "/api/run/r-404", &ours).0, 404);
    assert_eq!(ask(address, "GET", "/api/run/..%2f..%2flab.toml", &ours).0, 404);
    assert!(ask(address, "GET", "/api/run/r-1", &ours).2.contains("\"run_id\":\"r-1\""));
}

#[test]
fn it_says_what_is_new_while_a_run_goes_on() {
    let (_folder, lab) = lab();
    let (_engine, dashboard) = serving(&lab);
    let address = dashboard.address();
    let request = format!("GET /api/events HTTP/1.1\r\nHost: {address}\r\n\r\n");
    let mut news = BufReader::new(connect(address, &request)).lines();
    let mut next = || -> u64 {
        // The socket gives up after a minute without a word.
        let line = news.by_ref().map(Result::unwrap).find(|line| line.starts_with("data:")).unwrap();
        line.trim_start_matches("data:").trim().parse().unwrap()
    };
    let data = || -> serde_json::Value {
        serde_json::from_str(&ask(address, "GET", "/api/data", &address.to_string()).2).unwrap()
    };
    let mut wait = |what: &str, holds: &dyn Fn(&serde_json::Value) -> bool| {
        for _ in 0..100 {
            if holds(&data()) {
                return;
            }
            next();
        }
        panic!("it never said {what}: {:#}", data());
    };
    wait("the first word", &|data| data["datasets"].as_array().unwrap().is_empty());

    let folder = lab.run(&"r-1".into());
    std::fs::create_dir_all(&folder).unwrap();
    let mut events = Writer::open(folder.join("events.jsonl")).unwrap();
    events.write(&Event::new(SystemClock.now(), Source::Harness, Body::PromptSent)).unwrap();
    wait("that it goes on", &|data| data["now"][0]["run_id"] == "r-1");
    write(&lab, &[run("r-1", "EXP-0001", "A", 0, 5.0)]);
    wait("that it ended", &|data| {
        data["now"].as_array().unwrap().is_empty() && data["datasets"][0]["experiments"][0]["id"] == "EXP-0001"
    });
}

#[test]
fn nothing_that_comes_with_the_data_gets_out_of_its_place() {
    let (folder, lab) = lab();
    let bad = "</script><script>alert(1)</script><!--DATA--><img src=x onerror=alert(1)>\u{2028}";
    let mut run = run("r-1", "EXP-0001", bad, 0, 5.0);
    run.task = Some(bad.into());
    write(&lab, &[run]);
    let data = Builder::new(&lab, QUICK).unwrap().whole(jiff::Timestamp::now(), 5).unwrap();
    let page = html(&data).unwrap();
    assert_eq!(page.matches("</script>").count(), 2);
    assert!(!page.contains("alert(1)</") && !page.contains("<img") && !page.contains('\u{2028}'));
    let json = page.split_once(r#"id="data">"#).unwrap().1.split_once("</script>").unwrap().0;
    let back: serde_json::Value = serde_json::from_str(json).unwrap();
    assert_eq!(back["datasets"][0]["experiments"][0]["arms"][0]["name"], bad);
    // A page travels, and where the lab is stays here.
    assert!(!page.contains(folder.path().to_str().unwrap()));
}

#[test]
fn ctrl_c_ends_it_with_130() {
    let (_folder, lab) = lab();
    let mut child = command(lab.root())
        .args(["dashboard", "serve", "--port", "0", "--json"])
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
    assert!(line.contains("http://127.0.0.1:"), "{line}");
    let sent = std::process::Command::new("kill").args(["-INT", &child.id().to_string()]).status().unwrap();
    assert!(sent.success());
    assert_eq!(child.wait().unwrap().code(), Some(130));
}
