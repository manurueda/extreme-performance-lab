//! The real Claude Code with a server behind our shim: two sessions at once, that share one process, and what the
//! profiler sees of it.
//!
//! Only where `CC_E2E_CLAUDE` says which `claude` to start, as `.github/workflows/e2e.yml` does. `CC_E2E_OUT` is a folder
//! to leave there what was seen.

mod common;

use cc_mcp::proxy;
use cc_profiler::{Input, Launch, Output, Recorder, launch};
use cc_sim::{Options, Scenario, Server};
use common::{Lab, PROGRAM};
use lab_core::event::{Body, Event, Source};
use lab_trace::{Kind, Trace};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// Uses the server twice. The second use is long enough for the two sessions to be there at once.
const SCENARIO: &str = r#"
[[rule]]
name = "count"
expected = true
when = { agent = "main", turn = 1, has_tool = "mcp__docs__count" }
answer = [{ tool = "mcp__docs__count", input = {} }]

[[rule]]
name = "stay"
expected = true
when = { agent = "main", turn = 2, after_tool = "mcp__docs__count", tool_result = '"count":[12]\b', tool_failed = false }
answer = [{ tool = "mcp__docs__sleep", input = { ms = 5000 } }]

[[rule]]
name = "end"
expected = true
when = { agent = "main", turn = 3, after_tool = "mcp__docs__sleep", tool_result = '"slept":5000', tool_failed = false }
answer = [{ text = "Done." }]
"#;

/// One session, and what everybody saw of it.
async fn session(claude: &Path, name: &str, folder: &Path, servers: &str) -> Vec<Event> {
    let home = tempfile::tempdir().unwrap();
    let out = std::env::var_os("CC_E2E_OUT").map_or_else(|| home.path().join("out"), PathBuf::from);
    let out = out.join(format!("mcp-{name}"));
    std::fs::create_dir_all(&out).unwrap();
    let options = Options { keep_requests: Some(out.join("requests")), ..Default::default() };
    let server = Server::start(Scenario::parse(SCENARIO, &[].into()).unwrap(), options).await.unwrap();
    let args = [
        "-p",
        "Do what the scenario says.",
        "--model",
        "claude-opus-5-6",
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        "--permission-mode",
        "bypassPermissions",
        "--strict-mcp-config",
        "--mcp-config",
        servers,
    ];
    let mut what = Launch::new(claude, args);
    what.clean = true;
    what.folder = Some(folder.to_owned());
    what.input = Input::Nothing;
    what.has_task = true;
    what.stream = true;
    what.own_group = true;
    what.limit = Some(Duration::from_secs(120));
    what.key = Some(home.path().join("seal.key"));
    what.stdout = Output::File(out.join("stdout.jsonl"));
    what.stderr = Output::File(out.join("stderr.txt"));
    let what = what
        .variable("PATH", std::env::var_os("PATH").unwrap_or_default())
        .variable("HOME", home.path())
        .variable("ANTHROPIC_BASE_URL", server.url())
        .variable("ANTHROPIC_API_KEY", cc_sim::key::DUMMY)
        .variable("DISABLE_AUTOUPDATER", "1")
        .variable("CLAUDE_CODE_DISABLE_FAST_MODE", "1")
        // So that the tools are in front of the model from the beginning, and nobody has to look for them.
        .variable("ENABLE_TOOL_SEARCH", "false");
    let path = out.join("events.jsonl");
    let recorder = Recorder::open(&path, Some("r-e2e".into()), Some("h-e2e".into())).unwrap();
    let finished = launch(what, Arc::new(recorder), std::future::pending()).await.unwrap();
    let report = server.stop().await;
    let said = std::fs::read_to_string(out.join("stderr.txt")).unwrap();
    assert!(report.good(), "{name}: {report:#?}\n{finished:#?}\n{said}");
    assert_eq!((finished.exit_code, finished.stopped), (Some(0), None), "{name}: {said}");
    let (events, broken) = lab_core::jsonl::read_all::<Event>(&path).unwrap();
    assert_eq!(broken, 0);
    events
}

#[tokio::test(flavor = "multi_thread")]
async fn two_sessions_share_a_server_and_the_profiler_sees_it() {
    let Some(claude) = std::env::var_os("CC_E2E_CLAUDE").map(PathBuf::from) else {
        eprintln!("skipped: CC_E2E_CLAUDE does not say where a Claude Code is");
        return;
    };
    // It says where its home is, which is another one for each session. A server that is the same for both does not
    // depend on it, but the proxy cannot know that, so both have the same here.
    let lab = Lab::new(&[("docs", &[], "")]);
    let folder = lab.path("project");
    std::fs::create_dir(&folder).unwrap();
    let shim = lab.args(&["shim", "docs"]);
    let servers = json!({"mcpServers": {"docs": {
        "command": PROGRAM, "args": shim, "env": {"HOME": lab.path("home")},
    }}})
    .to_string();

    let socket = lab.socket();
    let most = async {
        let mut most = 0;
        loop {
            let status = proxy::status(&socket).unwrap_or_default();
            most = status.servers.iter().map(|one| one.sessions).max().unwrap_or(0).max(most);
            if most >= 2 {
                return status;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    let both =
        async { tokio::join!(session(&claude, "one", &folder, &servers), session(&claude, "two", &folder, &servers)) };
    let (together, (one, two)) = tokio::join!(tokio::time::timeout(Duration::from_secs(100), most), both);
    let after = lab.status().await;
    eprintln!("together: {together:#?}\nafter: {after:#?}");
    if let Some(out) = std::env::var_os("CC_E2E_OUT") {
        std::fs::write(Path::new(&out).join("mcp-status.json"), serde_json::to_vec_pretty(&after).unwrap()).unwrap();
    }
    let together = together.expect("the two sessions were there at once");
    let shared: Vec<_> = after.servers.iter().filter(|one| one.requests > 0).collect();
    assert_eq!(shared.len(), 1, "both speak the same age and share one process");
    assert_eq!((shared[0].starts, shared[0].private, shared[0].waiting), (1, false, 0));
    assert!(together.servers.iter().any(|one| one.process == shared[0].process && one.sessions == 2));

    for events in [&one, &two] {
        let trace = Trace::of(events);
        for (name, value) in trace.metrics.iter().filter(|(name, _)| name.starts_with("phase_")) {
            eprintln!("{name}: {value:?}");
        }
        let connections: Vec<_> = events
            .iter()
            .filter_map(|event| match &event.body {
                Body::McpConnection { server, status, transport, duration_ms } => {
                    Some((event.source, server.as_deref(), status.as_str(), transport.as_deref(), *duration_ms))
                }
                _ => None,
            })
            .collect();
        eprintln!("{connections:#?}");
        assert!(connections.iter().any(|one| (one.0, one.1, one.2) == (Source::Cli, Some("docs"), "connected")));
        // The telemetry does not say which server it is, and says how it is reached and how long that took.
        let seen = connections.iter().find(|one| one.0 == Source::Otel).expect("the telemetry tells of the connection");
        assert_eq!((seen.2, seen.3), ("connected", Some("stdio")));
        assert!(seen.4.is_some_and(|took| took > 0.0));
        // Each use is one tool, and it is of the server.
        let tools: Vec<_> = trace.timeline.of(Kind::Tool).map(|(_, piece)| piece).collect();
        assert_eq!(tools.len(), 2, "{tools:#?}");
        let started = events.iter().filter_map(|event| match (&event.body, event.source) {
            (Body::ToolStarted { tool, mcp_server, .. }, Source::Cli) => Some((tool.as_str(), mcp_server.as_deref())),
            _ => None,
        });
        assert_eq!(
            started.collect::<Vec<_>>(),
            [("mcp__docs__count", Some("docs")), ("mcp__docs__sleep", Some("docs"))]
        );
        let mcp = trace.metrics["phase_mcp_ms"].value().copied().unwrap_or_default();
        assert!(mcp >= 4900.0, "{mcp}");
    }
}
