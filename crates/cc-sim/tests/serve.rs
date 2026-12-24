//! The server as whoever asks it sees it, through a real socket.

use cc_sim::{Options, Scenario, Server};
use lab_core::event::{Body, Event, Source};
use serde_json::{Value, json};
use std::io::Write as _;
use std::path::Path;
use std::time::{Duration, Instant};

async fn start(scenario: &str, events: Option<&Path>) -> Server {
    let scenario = Scenario::parse(scenario, &Default::default()).unwrap();
    let options =
        Options { events: events.map(Path::to_owned), run_id: Some("r-1".into()), quiet: true, ..Default::default() };
    Server::start(scenario, options).await.unwrap()
}

fn ask(server: &Server, stream: bool) -> reqwest::RequestBuilder {
    let body = json!({ "model": "claude-opus-5-6", "max_tokens": 100, "stream": stream,
        "messages": [{ "role": "user", "content": "hello" }] });
    reqwest::Client::new()
        .post(format!("{}/v1/messages?beta=true", server.url()))
        .header("x-api-key", "cc-sim")
        .header("x-claude-code-session-id", "s-1")
        .timeout(Duration::from_secs(20))
        .json(&body)
}

fn events(path: &Path) -> Vec<Event> {
    let (events, broken) = lab_core::jsonl::read_all(path).unwrap();
    assert_eq!(broken, 0);
    events
}

#[tokio::test]
async fn a_stream_comes_in_pieces_and_at_its_speed() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("events.jsonl");
    let server = start(
        "[defaults]\nfirst_event_ms = 100\ntokens_per_second = 100\nheaders = { x-extra = \"yes\" }\n\
         [[rule]]\nname = \"a\"\nanswer = [{ tokens = 40 }]\nusage = { input = 3, cache_read = 97 }",
        Some(&path),
    )
    .await;
    let begun = Instant::now();
    let mut response = ask(&server, true).send().await.unwrap();
    let first = begun.elapsed();
    assert_eq!(response.headers()["content-type"], "text/event-stream; charset=utf-8");
    assert_eq!(response.headers()["x-extra"], "yes");
    let request = response.headers()["request-id"].to_str().unwrap().to_owned();
    let mut arrivals = 0;
    let mut text = Vec::new();
    while let Some(piece) = response.chunk().await.unwrap() {
        arrivals += 1;
        text.extend_from_slice(&piece);
    }
    let whole = begun.elapsed();
    let text = String::from_utf8(text).unwrap();
    assert!(
        text.starts_with("event: message_start\n") && text.ends_with("data: {\"type\":\"message_stop\"}\n\n"),
        "{text}"
    );
    // Never before its time. How late it may be depends on the machine, so nobody asks that here.
    assert!(first >= Duration::from_millis(100), "{first:?}");
    assert!(whole >= Duration::from_millis(500), "{whole:?}");
    assert!(arrivals >= 5, "{arrivals}");

    let events = events(&path);
    assert!(events.iter().all(|event| event.source == Source::Sim
        && event.run_id == Some("r-1".into())
        && event.session_id == Some("s-1".into())
        && event.request_id == Some(request.as_str().into())));
    assert!(matches!(events[0].body, Body::RequestStarted { .. }));
    assert_eq!(events[1].body, Body::RequestFirstEvent);
    assert_eq!(events.iter().filter(|event| matches!(event.body, Body::StreamChunk { .. })).count(), 10);
    let Body::RequestFinished(finished) = &events.last().unwrap().body else { panic!("{events:?}") };
    assert_eq!((finished.usage.output, finished.usage.cache_read), (40, 97));
    assert!(finished.ttft_ms.unwrap() >= 100.0 && finished.duration_ms.unwrap() >= 500.0);
    assert!(server.stop().await.good());
}

#[tokio::test]
async fn without_a_stream_the_message_comes_whole() {
    let server = start("[[rule]]\nname = \"a\"\nanswer = [{ text = \"Hi.\" }, { tool = \"Bash\" }]", None).await;
    let message: Value = ask(&server, false).send().await.unwrap().json().await.unwrap();
    assert_eq!(message["content"][0]["text"], "Hi.");
    assert_eq!((message["stop_reason"].as_str(), message["role"].as_str()), (Some("tool_use"), Some("assistant")));
}

#[tokio::test]
async fn a_bad_day_is_told_as_it_was() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("events.jsonl");
    let server = start(include_str!("../scenarios/bad-day.toml"), Some(&path)).await;
    let first = ask(&server, true).send().await.unwrap();
    assert_eq!(first.status(), 529);
    assert_eq!(first.json::<Value>().await.unwrap()["error"]["type"], "overloaded_error");
    let second = ask(&server, true).send().await.unwrap();
    assert_eq!((second.status().as_u16(), second.headers()["retry-after"].to_str().unwrap()), (429, "1"));
    let third = ask(&server, true).send().await.unwrap();
    assert_eq!(third.status(), 200);
    assert!(third.bytes().await.is_err(), "a cut is not a clean end");
    let last = ask(&server, true).send().await.unwrap().text().await.unwrap();
    assert!(last.contains("message_stop"));

    let failures: Vec<_> = events(&path)
        .into_iter()
        .filter_map(|event| match event.body {
            Body::RequestFailed(failed) => Some((failed.status, failed.error.unwrap(), failed.retry_in_ms)),
            _ => None,
        })
        .collect();
    assert_eq!(
        failures,
        [
            (Some(529), "overloaded_error".to_owned(), None),
            (Some(429), "rate_limit_error".to_owned(), Some(1000.0)),
            (None, "cut".to_owned(), None)
        ]
    );
    let report = server.stop().await;
    assert!(report.good(), "{report:?}");
}

#[tokio::test]
async fn refusing_ends_the_connection_and_limits_say_when_to_come_back() {
    let server = start(
        "[[limit]]\nname = \"one\"\nwindow_ms = 60000\nrequests = 2\n\
         [[rule]]\nname = \"a\"\ntimes = 1\nfail = \"refuse\"\n[[rule]]\nname = \"b\"\nanswer = [{ text = \"x\" }]",
        None,
    )
    .await;
    assert!(ask(&server, true).send().await.is_err());
    assert_eq!(ask(&server, true).send().await.unwrap().status(), 200);
    let limited = ask(&server, true).send().await.unwrap();
    assert_eq!(limited.status(), 429);
    let seconds: u64 = limited.headers()["retry-after"].to_str().unwrap().parse().unwrap();
    assert!((1..=60).contains(&seconds), "{seconds}");
    assert_eq!(server.stop().await.limited, 1);
}

#[tokio::test]
async fn whoever_goes_away_in_the_middle_is_written_down() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("events.jsonl");
    let slow = "[defaults]\ntokens_per_second = 50\n[[rule]]\nname = \"a\"\nanswer = [{ tokens = 100000 }]";
    let server = start(slow, Some(&path)).await;
    let mut response = ask(&server, true).send().await.unwrap();
    response.chunk().await.unwrap();
    drop(response);
    let limit = Instant::now() + Duration::from_secs(20);
    loop {
        let gone = events(&path)
            .iter()
            .any(|event| matches!(&event.body, Body::RequestFailed(failed) if failed.status.is_none()));
        if gone {
            break;
        }
        assert!(Instant::now() < limit, "nobody noticed");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn a_key_that_looks_real_is_refused_and_written_nowhere() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("events.jsonl");
    let server = start("[[rule]]\nname = \"a\"\nanswer = [{ text = \"x\" }]", Some(&path)).await;
    let key = format!("sk-ant-api03-{}", "q".repeat(80));
    let response = reqwest::Client::new()
        .post(format!("{}/v1/messages", server.url()))
        .bearer_auth(&key)
        .body("{}")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 401);
    assert_eq!(response.headers()["x-should-retry"], "false");
    let said = response.text().await.unwrap();
    assert!(said.contains("looks real") && !said.contains("qqqq"), "{said}");
    assert!(!std::fs::read_to_string(&path).unwrap().contains("qqqq"));
    assert_eq!(server.stop().await.real_keys, 1);
}

#[tokio::test]
async fn the_other_things_that_claude_code_asks() {
    let folder = tempfile::tempdir().unwrap();
    let scenario = Scenario::parse("[[rule]]\nname = \"a\"\nanswer = [{ text = \"x\" }]", &Default::default()).unwrap();
    let kept = folder.path().join("requests");
    let options = Options { keep_requests: Some(kept.clone()), quiet: true, ..Default::default() };
    let server = Server::start(scenario, options).await.unwrap();
    let client = reqwest::Client::new();
    let url = |path: &str| format!("{}{path}", server.url());
    assert_eq!(client.head(url("/api/hello")).send().await.unwrap().status(), 200);
    let models: Value = client.get(url("/v1/models?limit=1000")).send().await.unwrap().json().await.unwrap();
    assert!(models["data"].as_array().unwrap().len() > 2);
    assert_eq!(client.get(url("/v1/files")).send().await.unwrap().status(), 404);

    let body = json!({ "model": "m", "messages": [{ "role": "user", "content": "x".repeat(4000) }] }).to_string();
    let mut zipped = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    zipped.write_all(body.as_bytes()).unwrap();
    let zipped = zipped.finish().unwrap();
    let count = |body: Vec<u8>| {
        client
            .post(url("/v1/messages/count_tokens"))
            .header("content-encoding", "gzip")
            .header("x-api-key", "cc-sim")
            .body(body)
    };
    let counted: Value = count(zipped.clone()).send().await.unwrap().json().await.unwrap();
    assert!((1000..1100).contains(&counted["input_tokens"].as_u64().unwrap()), "{counted}");
    assert_eq!(count(b"not gzip".to_vec()).send().await.unwrap().status(), 400);
    assert_eq!(count(zipped[..zipped.len() / 2].to_vec()).send().await.unwrap().status(), 400);

    // Kept whole, for whoever asked for it, and without the key.
    let last = std::fs::read_dir(&kept).unwrap().map(|file| std::fs::read_to_string(file.unwrap().path()).unwrap());
    let all: Vec<_> = last.collect();
    assert!(all.iter().any(|text| text.contains("count_tokens")) && !all.iter().any(|text| text.contains("x-api-key")));
}

#[tokio::test]
async fn a_bomb_of_gzip_is_too_large() {
    let server = start("[[rule]]\nname = \"a\"\nanswer = [{ text = \"x\" }]", None).await;
    let mut bomb = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    let zeros = vec![0u8; 1 << 20];
    for _ in 0..65 {
        bomb.write_all(&zeros).unwrap();
    }
    let response = reqwest::Client::new()
        .post(format!("{}/v1/messages", server.url()))
        .header("content-encoding", "gzip")
        .body(bomb.finish().unwrap())
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 413);
}

#[tokio::test]
async fn it_listens_only_here() {
    let scenario = Scenario::parse("[[rule]]\nname = \"a\"\nanswer = [{ text = \"x\" }]", &Default::default()).unwrap();
    let options = Options { listen: ([0, 0, 0, 0], 0).into(), ..Default::default() };
    assert!(
        Server::start(scenario, options).await.unwrap_err().to_string().contains("not an address of this computer")
    );
}
