//! The program, as whoever starts it sees it.

use lab_core::event::{Body, Event, Source};
use lab_core::measure::Measure;
use std::io::{BufRead as _, BufReader, Write as _};
use std::path::Path;
use std::process::{Command, Output, Stdio};

fn program(lab: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cc-profiler"));
    command
        .env("CC_LAB_HOME", lab)
        .env_remove("CC_LAB_EVENTS")
        .env_remove("CC_LAB_SEAL_KEY")
        .env_remove("CC_LAB_RUN_ID");
    command
}

fn with_input(mut command: Command, input: &[u8]) -> Output {
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    // It may have ended without reading it.
    let _ = child.stdin.take().unwrap().write_all(input);
    child.wait_with_output().unwrap()
}

fn events(path: &Path) -> Vec<Event> {
    lab_core::jsonl::read_all(path).unwrap().0
}

#[test]
fn a_hook_writes_a_line_and_never_says_a_word() {
    let lab = tempfile::tempdir().unwrap();
    let input = br#"{"hook_event_name":"PreToolUse","session_id":"s","tool_name":"Bash","tool_use_id":"t","tool_input":{"command":"secret"}}"#;
    let mut hook = program(lab.path());
    hook.arg("hook").env("CC_LAB_RUN_ID", "r-9");
    let output = with_input(hook, input);
    assert_eq!((output.status.code(), output.stdout.len(), output.stderr.len()), (Some(0), 0, 0), "{output:?}");
    let events = events(&lab.path().join("data/hooks.jsonl"));
    assert_eq!((events.len(), events[0].source, events[0].run_id.clone()), (1, Source::Hook, Some("r-9".into())));
    let Body::ToolStarted { input: Some(input), .. } = &events[0].body else { panic!("{events:?}") };
    assert!(input.fingerprint.is_some() && input.text.is_none());
}

#[test]
fn a_hook_does_not_write_through_a_link_of_the_lab() {
    use std::os::unix::fs::symlink;
    let place = tempfile::tempdir().unwrap();
    let mine = place.path().join("mine");
    std::fs::create_dir(&mine).unwrap();
    std::fs::write(mine.join("precious"), "mine").unwrap();
    // One lab with a link for the file, and another one with links for the folders.
    let (one, two) = (place.path().join("one"), place.path().join("two"));
    std::fs::create_dir_all(one.join("data")).unwrap();
    symlink(mine.join("precious"), one.join("data/hooks.jsonl")).unwrap();
    std::fs::create_dir(&two).unwrap();
    symlink(&mine, two.join("data")).unwrap();
    symlink(&mine, two.join("private")).unwrap();
    for lab in [&one, &two] {
        let mut hook = program(lab);
        hook.arg("hook");
        let output = with_input(hook, br#"{"hook_event_name":"Stop"}"#);
        assert_eq!((output.status.code(), output.stderr.len()), (Some(0), 0), "{output:?}");
    }
    assert_eq!(std::fs::read_to_string(mine.join("precious")).unwrap(), "mine");
    assert_eq!(std::fs::read_dir(&mine).unwrap().count(), 1);
}

#[test]
fn a_hook_ends_with_zero_whatever_happens() {
    let lab = tempfile::tempdir().unwrap();
    let good = br#"{"hook_event_name":"Stop"}"#;
    let cases: [(&[&str], &[u8]); 6] = [
        (&["hook"], b""),
        (&["hook"], b"not json"),
        (&["hook"], b"{\"hook_event_name\":"),
        (&["hook", "--what"], good),
        (&["hook", "--help"], good),
        // Nobody can write there.
        (&["hook", "--events", "/dev/null/x/events.jsonl"], good),
    ];
    for (arguments, input) in cases {
        let mut hook = program(lab.path());
        hook.args(arguments);
        let output = with_input(hook, input);
        assert_eq!((output.status.code(), output.stdout.len()), (Some(0), 0), "{arguments:?} {output:?}");
    }
    // Whoever never closes the input does not keep it either.
    let mut child = program(lab.path()).arg("hook").stdin(Stdio::piped()).spawn().unwrap();
    let input = child.stdin.take();
    assert_eq!(child.wait().unwrap().code(), Some(0));
    drop(input);
}

#[test]
fn run_ends_with_what_the_command_ends_with() {
    let lab = tempfile::tempdir().unwrap();
    let path = lab.path().join("events.jsonl");
    let run = |script: &str| {
        let mut run = program(lab.path());
        run.args(["run", "--events"]).arg(&path).args(["--every", "20", "--", "/bin/sh", "-c", script]);
        with_input(run, b"what it reads")
    };
    let output = run("cat; echo $OTEL_EXPORTER_OTLP_PROTOCOL $TRACEPARENT; exit 5");
    assert_eq!(output.status.code(), Some(5));
    let said = String::from_utf8(output.stdout).unwrap();
    let parent = said.strip_prefix("what it readshttp/protobuf 00-").unwrap_or_else(|| panic!("{said}"));
    let events = events(&path);
    let span = events.iter().find_map(|event| match &event.body {
        Body::Span(span) => Some(span),
        _ => None,
    });
    let span = span.unwrap();
    assert_eq!(parent.trim(), format!("{}-{}-01", span.trace_id, span.span_id));
    assert!(matches!(events[0].body, Body::RunStarted(_)));
    assert!(events.iter().all(|event| event.run_id.is_some()));
    assert_eq!(run("kill -9 $$").status.code(), Some(137));
}

#[test]
fn serve_says_where_it_is_and_stops() {
    let lab = tempfile::tempdir().unwrap();
    let mut child = program(lab.path())
        .args(["serve", "--listen", "127.0.0.1:0"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.as_mut().unwrap()).read_line(&mut line).unwrap();
    assert!(std::net::TcpStream::connect(line.trim().strip_prefix("http://").unwrap()).is_ok());
    assert!(Command::new("kill").args(["-TERM", &child.id().to_string()]).status().unwrap().success());
    assert_eq!(child.wait().unwrap().code(), Some(0));
}

#[test]
fn a_kept_stream_is_read() {
    let lab = tempfile::tempdir().unwrap();
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/stream.jsonl");
    let output = program(lab.path()).arg("parse").arg(data).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let events: Vec<Event> =
        String::from_utf8(output.stdout).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    assert!(events.len() > 60);
    // It is of another day, and its times go on one after another all the same.
    let (first, last) = (events.first().unwrap().at, events.last().unwrap().at);
    assert!(last.since(first).as_millis() > 900 && last.since(first).as_millis() < 5000);
}

#[test]
fn what_measuring_costs_is_a_measure() {
    let lab = tempfile::tempdir().unwrap();
    let output = program(lab.path())
        .args(["probe", "overhead", "--rounds", "2", "--", "/bin/sh", "-c", "exit 0"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let read = |output: &Output| -> Vec<Measure> {
        let text = String::from_utf8(output.stdout.clone()).unwrap();
        text.lines().map(|line| serde_json::from_str(line).unwrap()).collect()
    };
    let measures = read(&output);
    assert_eq!(measures.len(), 4);
    assert!(
        measures.iter().all(|measure| measure.metrics["wall_ms"].samples.len() == 2 && measure.failures.is_empty())
    );
    let hook = program(lab.path()).args(["probe", "hook", "--rounds", "5"]).output().unwrap();
    assert_eq!(read(&hook)[0].metrics["wall_ms"].samples.len(), 5, "{hook:?}");
}

#[test]
fn what_it_prints_for_others_to_use() {
    let lab = tempfile::tempdir().unwrap();
    let hooks = program(lab.path()).args(["hooks", "--events", "here.jsonl"]).output().unwrap();
    let hooks: serde_json::Value = serde_json::from_slice(&hooks.stdout).unwrap();
    let path = hooks["hooks"]["PreToolUse"][0]["hooks"][0]["args"][2].as_str().unwrap();
    assert!(path.starts_with('/') && path.ends_with("/here.jsonl"), "{path}");
    // A shell understands it.
    let env = program(lab.path()).args(["env", "--endpoint", "http://127.0.0.1:9"]).output().unwrap();
    let script = format!("{}\necho $OTEL_EXPORTER_OTLP_ENDPOINT", String::from_utf8(env.stdout).unwrap());
    let shell = Command::new("/bin/sh").args(["-c", &script]).output().unwrap();
    assert_eq!(String::from_utf8(shell.stdout).unwrap().trim(), "http://127.0.0.1:9");
    let missing = program(lab.path()).args(["env", "--check", "--claude", "/no/such/claude"]).output().unwrap();
    assert_eq!(missing.status.code(), Some(2));
    let sample = program(lab.path()).args(["sample", "--count", "2", "--every", "20"]).output().unwrap();
    assert_eq!(String::from_utf8(sample.stdout).unwrap().lines().count(), 2);
}
