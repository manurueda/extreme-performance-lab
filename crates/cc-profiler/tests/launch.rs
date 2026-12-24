//! Real programs with everything around them.

use cc_profiler::{Finished, Input, Launch, Output, Recorder, Stopped, launch};
use lab_core::event::{Body, Event, Source};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn sh(script: &str) -> Launch {
    let mut what = Launch::new("/bin/sh", ["-c", script]);
    what.input = Input::Nothing;
    what.telemetry = false;
    what.own_group = true;
    what
}

fn events(folder: &Path) -> Vec<Event> {
    let (events, broken) = lab_core::jsonl::read_all(&folder.join("events.jsonl")).unwrap();
    assert_eq!(broken, 0);
    events
}

async fn run(what: Launch, folder: &Path) -> Finished {
    let recorder = Recorder::open(folder.join("events.jsonl"), Some("r-1".into()), Some("h-1".into())).unwrap();
    launch(what, Arc::new(recorder), std::future::pending()).await.unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn what_it_prints_goes_through_as_it_is() {
    let folder = tempfile::tempdir().unwrap();
    // Not all of it is JSON, and the last line has no end.
    let script =
        r#"printf '{"type":"result","subtype":"success","is_error":false}\n\000\377 odd\nlast'; echo said >&2; exit 7"#;
    let mut what = sh(script);
    what.stream = true;
    what.has_task = true;
    what.stdout = Output::File(folder.path().join("out"));
    what.stderr = Output::File(folder.path().join("err"));
    let finished = run(what, folder.path()).await;
    assert_eq!((finished.exit_code, finished.code(), finished.stopped), (Some(7), 7, None));
    let expected =
        [&b"{\"type\":\"result\",\"subtype\":\"success\",\"is_error\":false}\n"[..], b"\0\xff odd\nlast"].concat();
    assert_eq!(std::fs::read(folder.path().join("out")).unwrap(), expected);
    assert_eq!(std::fs::read(folder.path().join("err")).unwrap(), b"said\n");
    for name in ["out", "err"] {
        let about = std::fs::metadata(folder.path().join(name)).unwrap();
        let mode = std::os::unix::fs::PermissionsExt::mode(&about.permissions());
        assert_eq!(mode & 0o777, 0o600, "{name}");
    }
    assert!(finished.first_delivery().is_some());
    let stream = finished.stream.unwrap();
    assert_eq!((stream.lines, stream.broken), (1, 2));

    let events = events(folder.path());
    assert!(events.iter().all(|event| event.run_id == Some("r-1".into()) && event.host_id == Some("h-1".into())));
    let prompt = events.iter().find(|event| event.body == Body::PromptSent).unwrap();
    assert_eq!(prompt.at, finished.prompted);
    // At least one look at each, whatever short it was.
    assert!(events.iter().any(|event| matches!(event.body, Body::HostSample(_))));
    assert!(events.iter().any(|event| matches!(&event.body, Body::ProcessSample(sample) if sample.label == "claude")));
    let whole = events.iter().find(|event| event.source == Source::Harness && matches!(event.body, Body::Span(_)));
    assert!(matches!(&whole.unwrap().body, Body::Span(span) if span.failed));
}

#[tokio::test(flavor = "multi_thread")]
async fn it_gets_what_it_has_to_read_and_our_variables() {
    let folder = tempfile::tempdir().unwrap();
    let mut what = sh("cat; pwd; echo $CC_LAB_RUN_ID $CC_LAB_HOST_ID $CC_LAB_EVENTS ${HOME-none} $OURS")
        .variable("OURS", "yes")
        .variable("PATH", "/bin:/usr/bin");
    what.clean = true;
    what.folder = Some(folder.path().to_owned());
    what.input = Input::Bytes(b"the task\n".to_vec());
    what.stdout = Output::File(folder.path().join("out"));
    let finished = run(what, folder.path()).await;
    assert!(finished.prompted.mono_ns >= finished.started.mono_ns);
    let out = std::fs::read_to_string(folder.path().join("out")).unwrap();
    let lines: Vec<_> = out.lines().collect();
    assert_eq!(lines[0], "the task");
    assert_eq!(Path::new(lines[1]).canonicalize().unwrap(), folder.path().canonicalize().unwrap());
    assert_eq!(lines[2], format!("r-1 h-1 {} none yes", folder.path().join("events.jsonl").display()));
}

#[tokio::test(flavor = "multi_thread")]
async fn who_takes_too_long_is_told_and_all_of_its_group_goes() {
    let folder = tempfile::tempdir().unwrap();
    // It hears Ctrl-C and ends well, but leaves somebody behind who does not listen to anything polite.
    let script = "(trap '' INT TERM; while :; do sleep 0.05; done) & echo $! > child; trap 'exit 3' INT; while :; do sleep 0.05; done";
    let mut what = sh(script);
    what.folder = Some(folder.path().to_owned());
    what.limit = Some(Duration::from_secs(1));
    let finished = run(what, folder.path()).await;
    assert_eq!((finished.stopped, finished.exit_code), (Some(Stopped::TooLong), Some(3)));
    let child = std::fs::read_to_string(folder.path().join("child")).unwrap();
    let limit = std::time::Instant::now() + Duration::from_secs(10);
    while alive(child.trim()) {
        assert!(std::time::Instant::now() < limit, "somebody is still there");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Whether it runs. One that has ended and for whom nobody has waited does not.
fn alive(pid: &str) -> bool {
    let output = std::process::Command::new("ps").args(["-o", "stat=", "-p", pid]).output().unwrap();
    let state = String::from_utf8(output.stdout).unwrap();
    !state.trim().is_empty() && !state.trim().starts_with('Z')
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_asks_can_stop_it_and_hears_everything_meanwhile() {
    let folder = tempfile::tempdir().unwrap();
    let heard = Arc::new(Mutex::new(Vec::new()));
    let (ready, is_ready) = tokio::sync::oneshot::channel::<()>();
    let (ours, ready) = (heard.clone(), Mutex::new(Some(ready)));
    let recorder = Recorder::open(folder.path().join("events.jsonl"), None, None).unwrap().listen(move |event| {
        ours.lock().unwrap().push(event.clone());
        if matches!(event.body, Body::SessionFinished(_)) {
            ready.lock().unwrap().take().map(|ready| ready.send(()));
        }
    });
    let mut what = sh(r#"echo '{"type":"result","subtype":"success"}'; trap '' INT; while :; do sleep 0.05; done"#);
    what.stream = true;
    what.stdout = Output::Nowhere;
    // It does not care about Ctrl-C, so the second way is needed.
    let stop = async {
        let _ = is_ready.await;
    };
    let finished = launch(what, Arc::new(recorder), stop).await.unwrap();
    assert_eq!((finished.stopped, finished.signal, finished.code()), (Some(Stopped::Asked), Some(15), 143));
    assert_eq!(*heard.lock().unwrap(), events(folder.path()));
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_not_there_is_an_error() {
    let folder = tempfile::tempdir().unwrap();
    let recorder = Arc::new(Recorder::open(folder.path().join("events.jsonl"), None, None).unwrap());
    let what = Launch::new("/no/such/program", [""; 0]);
    let problem = launch(what, recorder, std::future::pending()).await.unwrap_err();
    assert!(format!("{problem:#}").contains("/no/such/program"), "{problem:#}");
}
