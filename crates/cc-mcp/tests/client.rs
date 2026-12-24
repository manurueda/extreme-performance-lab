//! Our client with servers of both ages, good ones and bad ones, that are real processes.

mod common;

use cc_mcp::client::{Client, Options, Problem};
use cc_mcp::config::{Scope, Server, Transport};
use cc_mcp::process::{Ending, Incoming, Process, Start};
use cc_mcp::protocol::Era;
use common::{LIMIT, server, tool};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::time::Duration;

fn options() -> Options {
    Options { probe: Duration::from_secs(15), ..Options::default() }
}

fn only(era: Era) -> Options {
    Options { era: Some(era), ..options() }
}

async fn echo(client: &Client, text: &str) -> Value {
    client.call(&tool("echo"), &json!({"text": text}), LIMIT).await.unwrap().structured.unwrap()
}

#[tokio::test]
async fn it_finds_out_the_age() {
    for (faults, era) in [
        (&["--era", "both"][..], Era::Modern),
        (&["--era", "modern"], Era::Modern),
        (&["--era", "legacy"], Era::Legacy),
        // It ends when it hears the question, so the real one has to be another process.
        (&["--era", "legacy", "--shy"], Era::Legacy),
    ] {
        let client = Client::start(&server(faults), &options()).await.unwrap();
        assert_eq!(client.hello.era, era, "{faults:?}");
        assert_eq!(client.hello.name.as_deref(), Some("test-server"));
        assert_eq!(client.hello.instructions.as_deref(), Some("Tools to try a client with."));
        assert_eq!(echo(&client, "ñ").await, json!({"text": "ñ"}));
        assert_eq!(client.close().await, Some(Ending::ByItself));
    }
    // One that says nothing is of the old age too, once we have waited enough.
    let quick = Options { probe: Duration::from_millis(300), ..options() };
    let client = Client::start(&server(&["--era", "legacy", "--silent"]), &quick).await.unwrap();
    assert_eq!(client.hello.era, Era::Legacy);
    client.close().await;

    assert!(Client::start(&server(&["--era", "modern"]), &only(Era::Legacy)).await.is_err());
    assert!(Client::start(&server(&["--era", "legacy"]), &only(Era::Modern)).await.is_err());
    let nobody = Start { command: "/nowhere/at/all".into(), ..server(&[]) };
    assert!(matches!(Client::start(&nobody, &options()).await, Err(Problem::NotReached(_))));
}

#[tokio::test]
async fn lists_have_pages_and_an_end() {
    for era in [Era::Modern, Era::Legacy] {
        let whole = Client::start(&server(&[]), &only(era)).await.unwrap();
        let expected = whole.tools().await.unwrap();
        assert!(expected.oddities.is_empty() && expected.tools.len() == 13, "{expected:?}");
        let pages = Client::start(&server(&["--page", "5"]), &only(era)).await.unwrap();
        assert_eq!(pages.tools().await.unwrap().tools, expected.tools);
    }
    let client = Client::start(&server(&["--loops"]), &only(Era::Legacy)).await.unwrap();
    let tools = client.tools().await.unwrap();
    assert_eq!(tools.tools.len(), 1);
    assert!(tools.oddities.iter().any(|one| one.contains("same page")), "{:?}", tools.oddities);
}

#[tokio::test]
async fn failures_are_told_apart() {
    for era in [Era::Modern, Era::Legacy] {
        let client = Client::start(&server(&["--noisy"]), &only(era)).await.unwrap();
        let failed = client.call(&tool("fails"), &json!({"how": "tool"}), LIMIT).await.unwrap();
        assert!(failed.is_error);
        let refused = client.call(&tool("fails"), &json!({"how": "protocol"}), LIMIT).await.unwrap_err();
        assert!(matches!(&refused, Problem::Refused(failure) if failure.code == -32603));
        // A server can put anything in a message.
        assert!(!refused.to_string().contains("abcdef"), "{refused}");
        let unknown = client.call(&tool("nothing"), &json!({}), LIMIT).await.unwrap_err();
        assert!(matches!(unknown, Problem::Refused(failure) if failure.code == -32602));
        let heard = client.heard();
        assert_eq!(heard["a line that is no message"], 1);
        assert_eq!(heard["an answer that nobody waits for"], 1);

        // It asks for something that we said that we cannot do.
        match era {
            Era::Legacy => {
                assert!(client.call(&tool("ask"), &json!({}), LIMIT).await.unwrap().is_error);
                assert_eq!(client.heard()["asked us: roots/list"], 1);
            }
            Era::Modern => {
                let asked = client.call(&tool("ask"), &json!({}), LIMIT).await;
                assert!(matches!(asked, Err(Problem::Invalid(_))), "{asked:?}");
            }
        }

        let died = client.call(&tool("die"), &json!({}), LIMIT).await.unwrap_err();
        assert!(matches!(&died, Problem::Lost(why) if why.contains("I was asked to die")), "{died:?}");
        let after = client.call(&tool("echo"), &json!({}), LIMIT).await.unwrap_err();
        assert!(matches!(after, Problem::NotReached(_)), "{after:?}");
    }
    // An answer that is too large ends the conversation: nobody knows where the next one would begin.
    let small = Start { largest: 20_000, ..server(&[]) };
    let client = Client::start(&small, &options()).await.unwrap();
    let huge = client.call(&tool("big"), &json!({"bytes": 100_000}), LIMIT).await.unwrap_err();
    assert!(matches!(&huge, Problem::Lost(why) if why.contains("more than 20000")), "{huge:?}");
}

#[tokio::test]
async fn whoever_stops_waiting_stops_the_tool() {
    for era in [Era::Modern, Era::Legacy] {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join("log");
        let client = Client::start(&server(&["--writes-to", file.to_str().unwrap()]), &only(era)).await.unwrap();
        let slow = client.call(&tool("sleep"), &json!({"ms": 800}), Duration::from_millis(200)).await;
        assert!(matches!(slow, Err(Problem::TimedOut(_))), "{slow:?}");
        // This one ends after the other one would have.
        client.call(&tool("sleep"), &json!({"ms": 1200}), LIMIT).await.unwrap();
        let log = std::fs::read_to_string(&file).unwrap();
        assert_eq!(log.lines().filter(|line| *line == "sleep ends").count(), 1, "{log}");
        assert_eq!(log.lines().filter(|line| *line == "sleep begins").count(), 2, "{log}");
    }
}

#[tokio::test]
async fn one_that_does_not_end_is_ended() {
    let client = Client::start(&server(&["--stays"]), &options()).await.unwrap();
    assert_eq!(client.close().await, Some(Ending::Asked));
}

/// A server over HTTP, that ends when this goes.
struct Web {
    _process: Process,
    url: String,
}

impl Web {
    async fn new(faults: &[&str]) -> Self {
        let (process, mut lines) = Process::start(&server(&[&["--http", "0"], faults].concat())).unwrap();
        let Some(Incoming::Line(line)) = lines.recv().await else { panic!("{}", process.last_words()) };
        Self { _process: process, url: String::from_utf8(line).unwrap() }
    }
}

fn at(url: &str, headers: &[(&str, &str)]) -> Server {
    let headers: BTreeMap<String, String> = headers.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    Server {
        name: "web".into(),
        transport: Transport::Http { url: url.into(), headers, helper: false },
        scope: Scope::Given,
        file: "servers.json".into(),
        plugin: None,
        hidden_by: None,
        timeout: None,
        always_load: None,
        wants: vec![],
        missing: vec![],
    }
}

#[tokio::test]
async fn over_http_it_is_the_same() {
    for (faults, era) in [
        (&["--era", "both"][..], Era::Modern),
        (&["--era", "both", "--stream"], Era::Modern),
        (&["--era", "legacy"], Era::Legacy),
        // Each answer comes in a stream that is cut, and has to be asked for again.
        (&["--era", "legacy", "--stream"], Era::Legacy),
        // Each session is forgotten after two requests.
        (&["--era", "legacy", "--forgets", "2"], Era::Legacy),
    ] {
        let web = Web::new(faults).await;
        let client = Client::connect(&at(&web.url, &[]), &options()).await.unwrap();
        assert_eq!(client.hello.era, era, "{faults:?}");
        let tools = client.tools().await.unwrap();
        assert_eq!(tools.tools.len(), 13, "{faults:?}");
        // Its parameter goes in a header too, and this one does not fit in one as it is.
        let real = tools.tools.iter().find(|tool| tool.name == "echo").unwrap();
        for text in ["plain", " ñ\n"] {
            let answer = client.call(real, &json!({"text": text}), LIMIT).await.unwrap();
            assert_eq!(answer.structured, Some(json!({"text": text})), "{faults:?}");
        }
        // Nobody asked twice, not even when the session was forgotten.
        for expected in 1..=5 {
            let answer = client.call(&tool("count"), &json!({}), LIMIT).await.unwrap();
            assert_eq!(answer.structured, Some(json!({"count": expected})), "{faults:?}");
        }
        let refused = client.call(&tool("nothing"), &json!({}), LIMIT).await.unwrap_err();
        assert!(refused.to_string().contains("-32602"), "{refused}");
        client.close().await;
    }
}

#[tokio::test]
async fn over_http_a_server_can_want_to_know_who_we_are() {
    let web = Web::new(&["--wants", "Bearer abc"]).await;
    let nobody = Client::connect(&at(&web.url, &[]), &options()).await;
    assert!(matches!(nobody, Err(Problem::Http { status: 401, .. })));
    let client = Client::connect(&at(&web.url, &[("Authorization", "Bearer abc")]), &options()).await.unwrap();
    assert_eq!(echo_without_header(&client).await, 1);
    // Something on a page of the web cannot use a server of this computer.
    let page = at(&web.url, &[("Authorization", "Bearer abc"), ("Origin", "https://example.com")]);
    assert!(matches!(Client::connect(&page, &options()).await, Err(Problem::Http { status: 403, .. })));
}

async fn echo_without_header(client: &Client) -> u64 {
    let answer = client.call(&tool("count"), &json!({}), LIMIT).await.unwrap();
    answer.structured.unwrap()["count"].as_u64().unwrap()
}

#[tokio::test]
async fn over_http_whoever_hangs_up_stops_the_tool() {
    for faults in [&["--era", "modern"][..], &["--era", "modern", "--stream"], &["--era", "legacy"]] {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join("log");
        let web = Web::new(&[faults, &["--writes-to", file.to_str().unwrap()]].concat()).await;
        let client = Client::connect(&at(&web.url, &[]), &options()).await.unwrap();
        let slow = client.call(&tool("sleep"), &json!({"ms": 800}), Duration::from_millis(200)).await;
        assert!(matches!(slow, Err(Problem::TimedOut(_))), "{slow:?}");
        client.call(&tool("sleep"), &json!({"ms": 1200}), LIMIT).await.unwrap();
        let log = std::fs::read_to_string(&file).unwrap();
        assert_eq!(log.lines().filter(|line| *line == "sleep ends").count(), 1, "{faults:?}: {log}");
    }
}

/// Answers every connection with this, whatever it asks.
fn always(answers: &'static [(&'static str, &'static str)]) -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/mcp", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut read = BufReader::new(stream.try_clone().unwrap());
            let mut first = String::new();
            let _ = read.read_line(&mut first);
            let mut length = 0;
            let mut line = String::new();
            while read.read_line(&mut line).is_ok_and(|bytes| bytes > 2) {
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
                line.clear();
            }
            let _ = std::io::Read::read_exact(&mut read, &mut vec![0; length]);
            let answer = answers.iter().find(|(method, _)| first.starts_with(method)).unwrap().1;
            let _ = stream.write_all(answer.as_bytes());
        }
    });
    url
}

#[tokio::test]
async fn what_is_no_server_of_ours_says_what_it_is() {
    // Whoever follows this takes the headers to somebody else.
    let away = always(&[
        ("POST", "HTTP/1.1 307 Go\r\nLocation: http://127.0.0.1:1/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
        ("GET", "HTTP/1.1 404 No\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
    ]);
    let went = Client::connect(&at(&away, &[("X-Key", "abc")]), &options()).await;
    assert!(matches!(went, Err(Problem::Http { status: 307, .. })));
    let oldest = always(&[
        ("POST", "HTTP/1.1 405 No\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
        (
            "GET",
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\nevent: endpoint\ndata: /messages\n\n",
        ),
    ]);
    let problem = Client::connect(&at(&oldest, &[]), &options()).await.err().unwrap();
    assert!(problem.to_string().contains("2024-11-05"), "{problem}");
    let closed = Client::connect(&at("http://127.0.0.1:1/mcp", &[]), &options()).await;
    assert!(matches!(closed, Err(Problem::NotReached(_))));
}
