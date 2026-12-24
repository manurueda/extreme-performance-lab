//! What the wait for the first event is made of, with answers that are known: invented requests, and those of our own
//! provider, which waits as long as it is told.

mod common;

use common::*;
use lab_core::event::{Body, Event, RequestFailed, RequestFinished, Source, Usage};
use lab_core::jsonl::Writer;
use lab_core::lab::Lab;
use lab_core::measure::{Measure, Unit};
use lab_core::run::Dataset;
use lab_core::{Clock, Observed, clock::ManualClock};
use serde_json::Value;
use std::time::Duration;

const MODEL: &str = "claude-opus-5-6";

/// Writes a run with a request for each of these: tokens to read, tokens from the cache, and how long it waited.
fn requests(lab: &Lab, name: &str, model: &str, all: &[(u64, u64, f64)]) {
    let record = run(name, "EXP-0001", "A", 0, 60_000.0);
    write(lab, &[record]);
    let mut writer = Writer::open(lab.run(&name.into()).join("events.jsonl")).unwrap();
    let clock = ManualClock::new();
    for (place, (uncached, cached, first_ms)) in all.iter().enumerate() {
        let mut event = |body: Body| {
            let mut event = Event::new(clock.now(), Source::Otel, body);
            event.run_id = Some(name.into());
            event.request_id = Some(format!("{name}-{place}").as_str().into());
            writer.write(&event).unwrap();
        };
        event(Body::RequestStarted { model: Some(model.into()) });
        clock.advance(Duration::from_secs_f64(first_ms / 1000.0));
        event(Body::RequestFirstEvent);
        clock.advance(Duration::from_secs(1));
        event(Body::RequestFinished(RequestFinished {
            model: Some(model.into()),
            usage: Usage { input: uncached / 2, cache_write: uncached - uncached / 2, cache_read: *cached, output: 50 },
            ttft_ms: Some(*first_ms),
            ..Default::default()
        }));
        clock.advance(Duration::from_secs(1));
    }
}

/// Ten requests of a run that wait 400 ms and 50 ms for each thousand tokens, with a little more or less.
fn ten(run: u64) -> Vec<(u64, u64, f64)> {
    let one = |n: u64| {
        let uncached = 200 + 1500 * n;
        let luck = [8.0, -5.0, -11.0, 8.0][((run + n) % 4) as usize];
        (uncached, 10_000 * ((run * 3 + n * 7) % 5), 400.0 + luck + 0.05 * uncached as f64)
    };
    (0..10).map(one).collect()
}

fn network(lab: &Lab, hosts: &[(&str, f64)]) -> String {
    let file = lab.root().join("path.jsonl");
    let mut writer = Writer::open(&file).unwrap();
    for (host, ms) in hosts {
        let mut line = Measure::new("net.path").label("host", *host).label("network", "wifi");
        (0..21).for_each(|n| line.sample("rtt_ms", Unit::Ms, ms + f64::from(n % 3) - 1.0));
        writer.write(&line).unwrap();
    }
    file.to_str().unwrap().to_owned()
}

/// The estimate and its two ends. It has to say that it is one.
fn estimated(value: &Value) -> [f64; 3] {
    let value = &value["estimated"]["value"];
    ["estimate", "low", "high"].map(|name| value[name].as_f64().unwrap_or_else(|| panic!("{value:#}")))
}

fn has(value: &Value, right: f64) {
    let [estimate, low, high] = estimated(value);
    assert!(low <= right && right <= high && (estimate - right).abs() < 0.05 * right, "{right}: {value:#}");
}

#[test]
fn the_parts_of_the_wait_come_back_and_are_never_a_measurement() {
    let (_folder, lab) = lab();
    for run in 0..8 {
        requests(&lab, &format!("w-{run}"), MODEL, &ten(run));
    }
    // Another model that is slower is not on the same line.
    requests(&lab, "w-other", "claude-haiku-5-5", &[(1000, 0, 9000.0), (9000, 0, 90_000.0)]);
    let net = network(&lab, &[("api.example.com", 30.0)]);
    let answer = &lines(&lab, &["waiting", "EXP-0001", "--net", &net], 0)[0];
    let models = answer["models"].as_array().unwrap();
    assert_eq!(models.len(), 2, "{answer:#}");
    let other = &models[0];
    assert!(other["reasons"][0].as_str().unwrap().contains("2 requests"), "{other:#}");
    assert!(other["fixed_ms"]["unknown"].is_string() && other["rest_ms"]["unknown"].is_string());
    let found = &models[1];
    assert_eq!((found["requests"].as_u64(), found["runs"].as_u64()), (Some(80), Some(8)));
    assert_eq!((&found["model"], &found["source"]), (&MODEL.into(), &"otel".into()));
    has(&found["read_ms_per_1k"], 50.0);
    has(&found["read_tps"], 20_000.0);
    has(&found["fixed_ms"], 400.0);
    has(&found["rest_ms"], 370.0);

    let text = said(&lab, &["waiting", "EXP-0001/A", "--net", &net], 0);
    for part in ["an estimate", "80 requests", "least squares", "NOT VALID", "Nobody outside sees the queue"] {
        assert!(text.contains(part), "{part}\n{text}");
    }
    // Without the network there is no rest, and nothing is made up.
    let alone = &lines(&lab, &["waiting"], 0)[0]["models"][1];
    assert!(alone["rest_ms"]["unknown"].as_str().unwrap().contains("--net"), "{alone:#}");
    // One run has no such phase, however many requests there are.
    let one = &lines(&lab, &["run", "w-1"], 0)[0];
    let metrics = one["metrics"].as_object().unwrap();
    let made = ["read_ms_per_1k", "read_tps", "reading_ms", "fixed_ms", "rest_ms"];
    assert!(made.iter().all(|name| !metrics.contains_key(*name)), "{metrics:?}");
}

#[test]
fn few_requests_or_other_kinds_are_no_answer() {
    let (_folder, lab) = lab();
    requests(&lab, "w-0", MODEL, &ten(0));
    let answer = &lines(&lab, &["waiting"], 1)[0];
    assert!(answer["models"][0]["reasons"][0].as_str().unwrap().contains("there are 10 requests"), "{answer:#}");
    assert!(answer["models"][0]["read_tps"]["unknown"].is_string());
    let mut simulated = run("sim-0", "EXP-0001", "A", 0, 1.0);
    simulated.dataset = Dataset::Simulated;
    write(&lab, &[simulated]);
    let mixed = ask(&lab, &["waiting", "w-0", "sim-0"]);
    assert_eq!(mixed.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&mixed.stderr).contains("never together"), "{mixed:?}");

    let net = network(&lab, &[("one.example.com", 30.0), ("two.example.com", 90.0)]);
    let several = ask(&lab, &["waiting", "--net", &net]);
    assert_eq!(several.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&several.stderr).contains("--host"), "{several:?}");
    let chosen = &lines(&lab, &["waiting", "--net", &net, "--host", "two.example.com"], 1)[0];
    assert_eq!(chosen["floor"]["rtt_ms"]["estimate"], 90.0);
    assert_eq!(ask(&lab, &["waiting", "--net", &net, "--host", "nobody"]).status.code(), Some(2));
}

#[test]
fn what_failed_or_was_tried_again_is_left_out_and_counted() {
    let (_folder, lab) = lab();
    for run in 0..8 {
        requests(&lab, &format!("w-{run}"), MODEL, &ten(run));
    }
    // One that failed for good after a very long time.
    let mut writer = Writer::open(lab.run(&"w-0".into()).join("events.jsonl")).unwrap();
    let clock = ManualClock::new();
    clock.advance(Duration::from_secs(1000));
    let mut event = |body: Body| {
        let mut event = Event::new(clock.now(), Source::Otel, body);
        event.request_id = Some("w-0-lost".into());
        writer.write(&event).unwrap();
    };
    event(Body::RequestStarted { model: Some(MODEL.into()) });
    clock.advance(Duration::from_secs(500));
    event(Body::RequestFailed(RequestFailed {
        model: Some(MODEL.into()),
        status: Some(529),
        last: true,
        ..Default::default()
    }));
    // And a run whose events nobody kept.
    write(&lab, &[run("w-empty", "EXP-0001", "A", 1, 1.0)]);
    let answer = &lines(&lab, &["waiting"], 0)[0];
    assert_eq!(answer["left_out"]["requests that failed"], 1, "{answer:#}");
    assert_eq!(answer["left_out"]["runs without their events here"], 1, "{answer:#}");
    assert_eq!(answer["models"][0]["requests"], 80);
    has(&answer["models"][0]["fixed_ms"], 400.0);
}

/// Our provider waits 200 ms and 100 ms more for each thousand tokens. It is never early, and how late it is depends on
/// the machine, so there is room above.
#[tokio::test]
async fn our_own_provider_waits_as_the_line_says() {
    let (_folder, lab) = lab();
    let mut scenario = String::new();
    for n in 0..40_u64 {
        let tokens = 100 + 200 * n;
        let first_ms = 200.0 + 0.1 * tokens as f64;
        scenario.push_str(&format!(
            "[[rule]]\nname = \"r{n}\"\nwhen = {{ prompt = \"^number {n}$\" }}\nanswer = [{{ tokens = 4 }}]\n\
             usage = {{ input = {tokens}, cache_read = {} }}\nfirst_event_ms = {first_ms}\n",
            10_000 * (n % 4)
        ));
    }
    let mut record = run("sim-line", "EXP-0001", "A", 0, 60_000.0);
    record.dataset = Dataset::Simulated;
    record.usage = Observed::unknown("nobody counted");
    write(&lab, &[record]);
    let options = cc_sim::Options {
        events: Some(lab.run(&"sim-line".into()).join("events.jsonl")),
        run_id: Some("sim-line".into()),
        quiet: true,
        ..Default::default()
    };
    let server =
        cc_sim::Server::start(cc_sim::Scenario::parse(&scenario, &Default::default()).unwrap(), options).await.unwrap();
    let client = reqwest::Client::new();
    let mut asked = tokio::task::JoinSet::new();
    for n in 0..40 {
        let body = serde_json::json!({ "model": MODEL, "max_tokens": 100, "stream": true,
            "messages": [{ "role": "user", "content": format!("number {n}") }] });
        let request = client.post(format!("{}/v1/messages", server.url())).header("x-api-key", "cc-sim").json(&body);
        asked.spawn(async move { request.send().await.unwrap().text().await.unwrap() });
    }
    while let Some(answer) = asked.join_next().await {
        assert!(answer.unwrap().contains("message_stop"));
    }
    assert!(server.stop().await.good());

    let answer = &lines(&lab, &["waiting", "sim-line"], 0)[0];
    assert!(answer["warning"].as_str().unwrap().starts_with("SIMULATED"));
    let found = &answer["models"][0];
    assert_eq!((found["requests"].as_u64(), found["source"].as_str()), (Some(40), Some("sim")), "{answer:#}");
    let [read, ..] = estimated(&found["read_ms_per_1k"]);
    let [fixed, ..] = estimated(&found["fixed_ms"]);
    assert!((read - 100.0).abs() < 20.0 && fixed > 180.0 && fixed < 350.0, "{read} {fixed}");
    assert!(found["notes"][0].as_str().unwrap().contains("fewer than 5 runs"), "{found:#}");
}
