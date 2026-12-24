//! The receiver, as whoever sends it something sees it.

use cc_profiler::Recorder;
use cc_profiler::otlp::{Options, Receiver};
use lab_core::event::{Body, Event};
use std::io::Write as _;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

const TRACES: &str = include_str!("data/traces.json");
const METRICS: &str = include_str!("data/metrics.json");

async fn start(folder: &Path, name: &str, forward: Option<String>) -> Receiver {
    let recorder = Recorder::open(folder.join(name), Some("r-1".into()), None).unwrap();
    let options = Options { forward: forward.map(|url| url.parse().unwrap()), ..Default::default() };
    Receiver::start(Arc::new(recorder), &options).await.unwrap()
}

fn events(path: &Path) -> Vec<Event> {
    lab_core::jsonl::read_all(path).unwrap().0
}

fn post(url: &str, kind: &str, body: impl Into<reqwest::Body>) -> reqwest::RequestBuilder {
    reqwest::Client::new().post(url).header("content-type", kind).body(body).timeout(Duration::from_secs(20))
}

fn zip(bytes: &[u8]) -> Vec<u8> {
    let mut zipped = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    zipped.write_all(bytes).unwrap();
    zipped.finish().unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_sent_on_says_the_same_and_nothing_private() {
    let folder = tempfile::tempdir().unwrap();
    let last = start(folder.path(), "last.jsonl", None).await;
    let first = start(folder.path(), "first.jsonl", Some(last.url())).await;
    let traces = format!("{}/v1/traces", first.url());
    let answer = post(&traces, "application/json; charset=utf-8", TRACES).send().await.unwrap();
    assert_eq!((answer.status().as_u16(), answer.text().await.unwrap().as_str()), (200, "{}"));
    let metrics = format!("{}/v1/metrics", first.url());
    let zipped = post(&metrics, "application/json", zip(METRICS.as_bytes())).header("content-encoding", "gzip");
    assert_eq!(zipped.send().await.unwrap().status(), 200);

    let numbers = reqwest::get(format!("{}/metrics", first.url())).await.unwrap();
    assert_eq!(numbers.headers()["content-type"], "text/plain; version=0.0.4; charset=utf-8");
    let numbers = numbers.text().await.unwrap();
    assert!(
        numbers.ends_with('\n') && numbers.contains("cc_profiler_requests_total{signal=\"traces\"} 1\n"),
        "{numbers}"
    );
    let output: f64 = numbers
        .lines()
        .filter(|line| line.starts_with("claude_code_token_usage_tokens_total{") && line.contains("type=\"output\""))
        .map(|line| line.rsplit(' ').next().unwrap().parse::<f64>().unwrap())
        .sum();
    assert_eq!(output, 309.0);

    let received = first.stop(Duration::from_secs(20)).await;
    assert_eq!((received.taken, received.refused, received.forwarded, received.dropped), (2, 0, 2, 0));
    assert_eq!(last.stop(Duration::from_secs(5)).await.taken, 2);
    let bodies =
        |name: &str| -> Vec<Body> { events(&folder.path().join(name)).into_iter().map(|one| one.body).collect() };
    assert!(bodies("first.jsonl").len() > 60);
    assert_eq!(bodies("first.jsonl"), bodies("last.jsonl"));
    let written = std::fs::read_to_string(folder.path().join("last.jsonl")).unwrap();
    assert!(!written.contains("user.id") && !written.contains("8ac311d0de59"));
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_wrong_is_refused_in_the_words_of_whoever_asked() {
    let folder = tempfile::tempdir().unwrap();
    let receiver = start(folder.path(), "events.jsonl", None).await;
    let url = format!("{}/v1/logs", receiver.url());
    assert_eq!(post(&url, "text/plain", "x").send().await.unwrap().status(), 415);
    let json = post(&url, "application/json", "x").send().await.unwrap();
    assert_eq!(json.status(), 400);
    let said: serde_json::Value = serde_json::from_str(&json.text().await.unwrap()).unwrap();
    assert_eq!(said["code"], 3);
    let protobuf = post(&url, "application/x-protobuf", vec![0xff; 9]).send().await.unwrap();
    assert_eq!(
        (protobuf.status().as_u16(), protobuf.headers()["content-type"].to_str().unwrap()),
        (400, "application/x-protobuf")
    );
    assert_eq!(
        post(&url, "application/json", "{}").header("content-encoding", "gzip").send().await.unwrap().status(),
        400
    );
    let bomb = post(&url, "application/json", zip(&vec![b' '; 65 << 20])).header("content-encoding", "gzip");
    assert_eq!(bomb.send().await.unwrap().status(), 413);
    // An empty one is good, and so is a number that we cannot read, but that one is said.
    assert_eq!(post(&url, "application/x-protobuf", "").send().await.unwrap().bytes().await.unwrap().len(), 0);
    let odd = r#"{"resourceMetrics":[{"scopeMetrics":[{"metrics":[{"name":"x","sum":{"dataPoints":[{"timeUnixNano":"1"}]}}]}]}]}"#;
    let odd = post(&format!("{}/v1/metrics", receiver.url()), "application/json", odd).send().await.unwrap();
    assert_eq!(odd.status(), 200);
    assert!(odd.text().await.unwrap().contains(r#""rejectedDataPoints":"1""#));
    assert_eq!(receiver.stop(Duration::from_secs(5)).await.refused, 5);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_can_be_tried_again_is_and_the_rest_is_not() {
    let folder = tempfile::tempdir().unwrap();
    let asked = Arc::new(AtomicU64::new(0));
    let ours = asked.clone();
    // The first time it has no room, then it takes one, and then it does not want any more.
    let router = axum::Router::new().fallback(move || {
        let number = ours.fetch_add(1, Ordering::SeqCst);
        async move {
            let status = [503, 200, 500][number.min(2) as usize];
            (axum::http::StatusCode::from_u16(status).unwrap(), [("retry-after", "0")])
        }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let other = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, router).await });
    let receiver = start(folder.path(), "events.jsonl", Some(other)).await;
    for _ in 0..2 {
        let url = format!("{}/v1/traces", receiver.url());
        assert_eq!(post(&url, "application/json", "{}").send().await.unwrap().status(), 200);
    }
    let received = receiver.stop(Duration::from_secs(20)).await;
    assert_eq!((received.forwarded, received.dropped, asked.load(Ordering::SeqCst)), (1, 1, 3));
    server.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_asks_us_to_wait_for_ever_does_not_break_us() {
    let folder = tempfile::tempdir().unwrap();
    let busy = || async { (axum::http::StatusCode::SERVICE_UNAVAILABLE, [("retry-after", "18446744073709551615")]) };
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let other = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, axum::Router::new().fallback(busy)).await });
    let receiver = start(folder.path(), "events.jsonl", Some(other)).await;
    for _ in 0..2 {
        let url = format!("{}/v1/traces", receiver.url());
        assert_eq!(post(&url, "application/json", "{}").send().await.unwrap().status(), 200);
    }
    let received = receiver.stop(Duration::from_secs(20)).await;
    assert_eq!((received.forwarded, received.dropped), (0, 2));
    server.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_page_with_a_name_that_leads_here_gets_nothing() {
    let folder = tempfile::tempdir().unwrap();
    let receiver = start(folder.path(), "events.jsonl", None).await;
    let port = receiver.address().port();
    let ask = async |host: String| {
        let numbers = reqwest::Client::new().get(format!("{}/metrics", receiver.url())).header("host", &host);
        let traces = post(&format!("{}/v1/traces", receiver.url()), "application/json", TRACES).header("host", host);
        (numbers.send().await.unwrap().status().as_u16(), traces.send().await.unwrap().status().as_u16())
    };
    for host in [format!("evil.example:{port}"), "127.0.0.1.evil.example".to_owned()] {
        assert_eq!(ask(host).await, (421, 421));
    }
    assert!(events(&folder.path().join("events.jsonl")).is_empty());
    for host in [format!("LOCALHOST:{port}"), format!("[::1]:{port}"), "host.docker.internal:4318".to_owned()] {
        assert_eq!(ask(host).await, (200, 200));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn nobody_waits_for_a_receiver_that_is_not_there() {
    let folder = tempfile::tempdir().unwrap();
    // A port that was free a moment ago.
    let gone = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let receiver = start(folder.path(), "events.jsonl", Some(format!("http://{gone}"))).await;
    let url = format!("{}/v1/traces", receiver.url());
    assert_eq!(post(&url, "application/json", TRACES).send().await.unwrap().status(), 200);
    let received = receiver.stop(Duration::from_millis(300)).await;
    assert_eq!((received.taken, received.forwarded, received.dropped), (1, 0, 1));
    assert!(!events(&folder.path().join("events.jsonl")).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn it_does_not_listen_to_others_nor_talk_to_itself() {
    let folder = tempfile::tempdir().unwrap();
    let recorder = || Arc::new(Recorder::open(folder.path().join("events.jsonl"), None, None).unwrap());
    let open = Options { listen: ([0, 0, 0, 0], 0).into(), forward: None };
    assert!(Receiver::start(recorder(), &open).await.is_err());
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let itself = Options { listen: free, forward: Some(format!("http://localhost:{}", free.port()).parse().unwrap()) };
    assert!(Receiver::start(recorder(), &itself).await.unwrap_err().to_string().contains("itself"));
}
