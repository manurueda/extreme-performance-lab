//! A large session is read piece by piece, and does not stay in memory.
#![cfg(target_os = "linux")]

mod common;

use common::*;
use serde_json::json;
use std::io::Write;
use std::process::Stdio;

/// The most memory that a program has had, in megabytes, as long as it goes on.
fn peak(id: u32) -> Option<u64> {
    let status = std::fs::read_to_string(format!("/proc/{id}/status")).ok()?;
    let line = status.lines().find_map(|line| line.strip_prefix("VmHWM:"))?;
    Some(line.trim().trim_end_matches(" kB").parse::<u64>().unwrap() / 1024)
}

/// What `list` says of the only session, and the most memory that it has needed.
fn listed(world: &World) -> (serde_json::Value, u64) {
    let mut child = world.command(&["list", "--json"]).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
    let mut most = 0;
    while child.try_wait().unwrap().is_none() {
        most = most.max(peak(child.id()).unwrap_or(0));
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    (serde_json::from_slice(&child.wait_with_output().unwrap().stdout).unwrap(), most)
}

#[test]
fn a_large_session_does_not_fill_the_memory() {
    let world = World::new();
    let path = world.session(SHOP, FIRST, &[person(0.0, "go")]);
    let mut file = std::io::BufWriter::new(std::fs::File::options().append(true).open(path).unwrap());
    let (long, rounds) = ("x".repeat(50_000), 2000);
    for round in 0..rounds {
        let at = f64::from(round);
        let call = format!("toolu_{round}");
        let block = json!({ "type": "tool_result", "tool_use_id": call, "content": long });
        let answer = line("user", at + 0.5, json!({ "message": { "role": "user", "content": [block] } }));
        writeln!(file, "{}\n{answer}", uses(at, &format!("msg_{round}"), "Bash", &call)).unwrap();
    }
    file.into_inner().unwrap().sync_all().unwrap();
    let (one, most) = listed(&world);
    assert_eq!((&one["requests"], &one["working_ms"]), (&json!(rounds), &json!(1_999_500)));
    // The file has a hundred.
    assert!((1..50).contains(&most), "{most} MB");
}

#[test]
fn many_answers_do_not_fill_the_memory_with_their_names() {
    let world = World::new();
    let path = world.session(SHOP, FIRST, &[person(0.0, "go")]);
    let mut file = std::io::BufWriter::new(std::fs::File::options().append(true).open(path).unwrap());
    // Each one as short as it can be, with a name as long as they are.
    let (time, answers) = (at(1.0), 200_000);
    for number in 0..answers {
        writeln!(
            file,
            r#"{{"type":"assistant","uuid":"{number}","timestamp":"{time}","message":{{"id":"msg_{number:024}","model":"claude-opus-5-6","usage":{{"input_tokens":1,"output_tokens":1}}}}}}"#
        )
        .unwrap();
    }
    file.into_inner().unwrap().sync_all().unwrap();
    let (one, most) = listed(&world);
    assert_eq!(one["requests"], answers);
    // Each one takes 88 bytes, besides a fingerprint or two.
    assert!((1..50).contains(&most), "{most} MB");
}
