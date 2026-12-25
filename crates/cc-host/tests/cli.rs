//! The program, as somebody would start it.

use lab_core::event::{Body, Event};
use lab_core::measure::Measure;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

fn host(lab: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cc-host"));
    command.arg("--lab").arg(lab).stdin(Stdio::null());
    command
}

fn run(lab: &Path, arguments: &[&str]) -> Output {
    host(lab).args(arguments).output().unwrap()
}

/// What it says when it goes well.
fn answer(lab: &Path, arguments: &[&str]) -> String {
    let output = run(lab, arguments);
    assert!(output.status.success(), "{arguments:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn measures(lab: &Path, arguments: &[&str]) -> Vec<Measure> {
    answer(lab, arguments).lines().map(|line| serde_json::from_str(line).unwrap()).collect()
}

#[test]
fn how_the_machine_is() {
    let lab = tempfile::tempdir().unwrap();
    let json: serde_json::Value = serde_json::from_str(&answer(lab.path(), &["--json", "sample"])).unwrap();
    assert!(json["cpu"].as_f64().is_some_and(|cpu| (0.0..=1.0).contains(&cpu)), "{json}");
    assert!(answer(lab.path(), &["sample", "--over-ms", "50"]).contains("memory_used_bytes"));
    let json = answer(lab.path(), &["environment", "--json", "--tools", "cargo"]);
    let found: lab_core::environment::Environment = serde_json::from_str(&json).unwrap();
    assert!(found.os.is_some() && found.tools.contains_key("cargo"), "{found:?}");
}

#[test]
fn it_watches_until_the_program_has_ended() {
    let lab = tempfile::tempdir().unwrap();
    let mut child = Command::new("sleep").arg("1").spawn().unwrap();
    let file = lab.path().join("events.jsonl");
    let watcher = host(lab.path())
        .args(["watch", "--every-ms", "100", "--run", "r-1", "--pid", &format!("claude={}", child.id()), "--out"])
        .arg(&file)
        .spawn()
        .unwrap();
    child.wait().unwrap();
    assert!(watcher.wait_with_output().unwrap().status.success());
    let (events, broken) = lab_core::jsonl::read_all::<Event>(&file).unwrap();
    assert!(broken == 0 && events.len() >= 4, "{}", events.len());
    assert!(events.iter().all(|event| event.run_id == Some("r-1".into())));
    assert!(events.windows(2).all(|two| two[0].at.mono_ns <= two[1].at.mono_ns));
    let last = events.last().unwrap();
    assert!(matches!(&last.body, Body::ProcessSample(one) if one.processes == 0 && one.label == "claude"), "{last:?}");
    assert!(events.iter().any(|one| matches!(&one.body, Body::ProcessSample(one) if one.processes == 1)));
    assert!(events.iter().any(|one| matches!(&one.body, Body::HostSample(_))));
}

#[test]
fn the_inventory_is_kept_only_for_its_owner() {
    let lab = tempfile::tempdir().unwrap();
    let json: serde_json::Value =
        serde_json::from_str(&answer(lab.path(), &["inventory", "--save", "--json"])).unwrap();
    assert!(json["shell"]["startup_files"].is_object(), "{json}");
    let kept: Vec<_> = std::fs::read_dir(lab.path().join("private")).unwrap().map(|one| one.unwrap().path()).collect();
    assert_eq!(kept.len(), 1);
    assert_eq!(std::fs::metadata(&kept[0]).unwrap().permissions().mode() & 0o777, 0o600);
}

#[test]
fn work_for_a_while_and_with_each_priority() {
    let lab = tempfile::tempdir().unwrap();
    let found = &measures(lab.path(), &["probe", "sustained", "--seconds", "1", "--every-ms", "100"])[0];
    let speeds = &found.metrics["work_per_s"].samples;
    // On a machine that is busy with other tests nothing may get done in a tenth of a second.
    assert!(speeds.len() >= 2 && speeds.iter().any(|speed| *speed > 0.0), "{found:?}");
    // It takes fewer samples too. Then it is not known, and that is said.
    let unknown = found.notes.iter().any(|note| note.contains("speed_kept_ratio is unknown"));
    assert_eq!(found.metrics.contains_key("speed_kept_ratio"), speeds.len() >= 8, "{found:?}");
    assert_eq!(unknown, speeds.len() < 8, "{found:?}");

    let all = measures(lab.path(), &["probe", "qos", "--repeat", "2", "--units", "200", "--only-idle"]);
    assert!(all.len() >= 3);
    for one in &all {
        assert_eq!(one.metrics["work_ms"].samples.len(), 2, "{one:?}");
        assert!(one.failures.is_empty(), "{one:?}");
    }
    // Nobody waits again for what has already taken too long.
    let slow = ["--repeat", "3", "--units", "10000000", "--only-idle", "--longest-s", "1"];
    for one in measures(lab.path(), &[&["probe", "qos"][..], &slow].concat()) {
        assert_eq!((one.metrics.len(), one.failures.get("timed out")), (0, Some(&1)), "{one:?}");
        assert!(one.notes.iter().any(|note| note.contains("more than 1 s")), "{one:?}");
    }
}

#[test]
fn memory_until_the_limit() {
    let lab = tempfile::tempdir().unwrap();
    let arguments = ["probe", "memory", "--step-mib", "16", "--max-mib", "64", "--leave-mib", "64"];
    let found = &measures(lab.path(), &arguments)[0];
    let taken = &found.metrics["taken_bytes"].samples;
    assert!(!taken.is_empty() && taken.iter().all(|bytes| *bytes <= 64.0 * 1048576.0), "{found:?}");
    // It says no when there is no room at all.
    let output = run(lab.path(), &["probe", "memory", "--leave-mib", "99999999"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
}

#[test]
fn the_graphics_processor_or_why_not() {
    let lab = tempfile::tempdir().unwrap();
    let output = run(lab.path(), &["probe", "gpu", "--from-kib", "64", "--to-kib", "1024", "--repeat", "2"]);
    if output.status.code() == Some(2) {
        assert!(String::from_utf8_lossy(&output.stderr).contains("Metal"), "{output:?}");
        return;
    }
    assert!(output.status.success(), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    let all: Vec<Measure> = text.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    // Three sizes in four ways, and two answers.
    assert_eq!(all.len(), 14);
    assert!(all.iter().all(|one| one.failures.is_empty()), "{text}");
}

#[test]
fn the_neural_engine_or_why_not() {
    let lab = tempfile::tempdir().unwrap();
    let arguments = ["probe", "neural", "--from", "64", "--to", "1024", "--repeat", "2", "--searches", "2"];
    let output = run(lab.path(), &arguments);
    if output.status.code() == Some(2) {
        // One line that says why, and nothing that looks like an answer.
        let said = String::from_utf8_lossy(&output.stderr);
        assert!(said.contains("Core ML") && said.lines().count() == 1 && output.stdout.is_empty(), "{output:?}");
        return;
    }
    assert!(output.status.success(), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    let all: Vec<Measure> = text.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    // Three sizes in four ways, and one answer.
    assert_eq!(all.len(), 13);
    assert!(all.iter().all(|one| one.failures.is_empty()), "{text}");
    let neural = all.iter().filter(|one| one.labels.get("way").is_some_and(|way| way == "coreml-neural"));
    assert!(neural.filter(|one| one.probe == "host.neural").all(|one| one.labels["ran_on"] == "unknown"), "{text}");
}

/// A folder with a program called `samply` that runs what is after `--`, and leaves a profile.
fn samply(folder: &Path, script: &str) -> std::ffi::OsString {
    let path = folder.join("samply");
    std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    let old = std::env::var_os("PATH").unwrap();
    std::env::join_paths(std::iter::once(folder.to_owned()).chain(std::env::split_paths(&old))).unwrap()
}

#[test]
fn a_command_with_a_profiler() {
    let lab = tempfile::tempdir().unwrap();
    let path = samply(lab.path(), r#"echo profile > "$4"; shift 5; "$@""#);
    let output = host(lab.path())
        .env("PATH", &path)
        .args(["probe", "deep", "--with", "samply", "--", "sh", "-c", "echo hello"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    // What the command says is not in the middle of the answer.
    assert!(String::from_utf8_lossy(&output.stderr).contains("hello"));
    let found: Measure = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(std::fs::read_to_string(&found.labels["profile"]).unwrap(), "profile\n");
    assert_eq!(found.metrics["wall_ms"].samples.len(), 1);
    let output = host(lab.path()).env("PATH", "/nowhere").args(["probe", "deep", "--", "true"]).output().unwrap();
    assert_eq!(output.status.code(), Some(2), "{output:?}");
}

#[test]
fn ctrl_c_ends_it_with_all_that_it_started() {
    let lab = tempfile::tempdir().unwrap();
    let pid = lab.path().join("pid");
    let path = samply(lab.path(), r#"sleep 60 & echo $! > "$PID.new"; mv "$PID.new" "$PID"; wait"#);
    let mut child = host(lab.path())
        .env("PATH", &path)
        .env("PID", &pid)
        .args(["probe", "deep", "--with", "samply", "--", "true"])
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let limit = Instant::now() + Duration::from_secs(30);
    while !pid.exists() {
        assert!(Instant::now() < limit);
        std::thread::sleep(Duration::from_millis(5));
    }
    // SAFETY: it takes two numbers, and it is our child.
    unsafe { libc::kill(child.id() as i32, libc::SIGINT) };
    let status = child.wait().unwrap();
    assert_eq!((status.code(), status.signal()), (Some(130), None));
    // Its standard error was that of all of them, so it ends when the last one does.
    let mut rest = String::new();
    let began = Instant::now();
    child.stderr.take().unwrap().read_to_string(&mut rest).unwrap();
    assert!(began.elapsed() < Duration::from_secs(30), "{rest}");
}

#[test]
fn what_cannot_be_done_is_a_two() {
    let lab = tempfile::tempdir().unwrap();
    assert_eq!(run(lab.path(), &["watch", "--pid", "claude"]).status.code(), Some(2));
    assert_eq!(run(lab.path(), &["nothing"]).status.code(), Some(2));
    std::fs::write(lab.path().join("lab.toml"), "nonsense = 1").unwrap();
    assert_eq!(run(lab.path(), &["sample"]).status.code(), Some(2));
}
