//! The real Claude Code against a scenario: with its tools and its agents, without an account and without a cent.
//!
//! Only where `CC_E2E_CLAUDE` says which `claude` to start, as `.github/workflows/e2e.yml` does. `CC_E2E_OUT` is a folder
//! to leave there what it said, to look at it.

use cc_sim::{Options, Report, Scenario, Server};
use lab_core::event::{Body, Event};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

struct Played {
    lines: Vec<Value>,
    events: Vec<Event>,
    report: Report,
    code: Option<i32>,
    work: tempfile::TempDir,
}

/// Nothing if there is no Claude Code here.
///
/// `--bare` has no more tools than Bash, Edit and Read, so not every scenario can have it. Its home is a new folder, and
/// nobody has configured anything there.
async fn play(scenario: &str, more: &[&str]) -> Option<Played> {
    let Some(claude) = std::env::var_os("CC_E2E_CLAUDE") else {
        eprintln!("skipped: CC_E2E_CLAUDE does not say where a Claude Code is");
        return None;
    };
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    // As the system calls it: on a Mac, `/var` is somewhere else.
    let folder = work.path().canonicalize().unwrap();
    let out = std::env::var_os("CC_E2E_OUT").map_or_else(|| home.path().join("out"), PathBuf::from).join(scenario);
    std::fs::create_dir_all(&out).unwrap();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("scenarios/{scenario}.toml"));
    let values = [("dir".to_owned(), folder.to_str().unwrap().to_owned())].into();
    let events = out.join("events.jsonl");
    let options =
        Options { events: Some(events.clone()), keep_requests: Some(out.join("requests")), ..Default::default() };
    let server = Server::start(Scenario::open(&path, &values).unwrap(), options).await.unwrap();

    let mut command = tokio::process::Command::new(claude);
    command
        .args(["-p", "Do what the scenario says.", "--model", "claude-opus-5-6"])
        .args(["--output-format", "stream-json", "--verbose", "--include-partial-messages"])
        .args(["--permission-mode", "bypassPermissions"])
        .args(more)
        .current_dir(&folder)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", home.path())
        .env("ANTHROPIC_BASE_URL", server.url())
        .env("ANTHROPIC_API_KEY", cc_sim::key::DUMMY)
        .env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1")
        .env("CLAUDE_CODE_DISABLE_FAST_MODE", "1")
        .env("CLAUDE_CODE_GATEWAY_HINT_HEADERS", "1")
        .stdin(Stdio::null())
        .kill_on_drop(true);
    let output = tokio::time::timeout(Duration::from_secs(150), command.output())
        .await
        .expect("Claude Code ends in time")
        .expect("Claude Code starts");
    std::fs::write(out.join("stdout.jsonl"), &output.stdout).unwrap();
    std::fs::write(out.join("stderr.txt"), &output.stderr).unwrap();
    let report = server.stop().await;
    std::fs::write(out.join("report.json"), serde_json::to_vec_pretty(&report).unwrap()).unwrap();
    eprintln!("{}\n{report:#?}", String::from_utf8_lossy(&output.stderr));
    let text = String::from_utf8(output.stdout).unwrap();
    Some(Played {
        lines: text.lines().map(|line| serde_json::from_str(line).unwrap()).collect(),
        events: lab_core::jsonl::read_all(&events).unwrap().0,
        report,
        code: output.status.code(),
        work,
    })
}

#[tokio::test]
async fn it_writes_a_file_runs_a_command_and_launches_three_agents() {
    let Some(played) = play("three-agents", &[]).await else { return };
    assert_eq!(played.code, Some(0));
    assert!(played.report.good(), "{:?}", played.report);
    assert_eq!(std::fs::read_to_string(played.work.path().join("hello.txt")).unwrap(), "hello from cc-sim\n");
    let agents: std::collections::BTreeSet<_> =
        played.events.iter().filter_map(|event| event.agent_id.clone()).collect();
    assert_eq!(agents.len(), 3);
    // Those that go to the background let the main one go on, and it has another turn when they end.
    assert!(played.report.rules["put it together"] >= 1);
    assert_eq!(played.report.rules["an agent runs a command"], 3);
    assert_eq!(played.report.rules["an agent answers"], 3);
    let result = played.lines.iter().rfind(|line| line["type"] == "result").unwrap();
    assert_eq!((result["subtype"].as_str(), result["is_error"].as_bool()), (Some("success"), Some(false)));
    assert_eq!(result["result"], "Everything is done.");
}

#[tokio::test]
async fn it_tries_again_after_what_fails() {
    let Some(played) = play("bad-day", &["--bare"]).await else { return };
    assert_eq!(played.code, Some(0));
    assert!(played.report.good(), "{:?}", played.report);
    let failed = played.events.iter().filter(|event| matches!(event.body, Body::RequestFailed(_))).count();
    assert_eq!(failed, 3);
    let result = played.lines.iter().rfind(|line| line["type"] == "result").unwrap();
    assert_eq!(result["result"], "Here it is.");
}
