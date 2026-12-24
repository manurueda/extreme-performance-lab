//! The program, as whoever starts it sees it.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};

fn program() -> Command {
    Command::new(env!("CARGO_BIN_EXE_cc-sim"))
}

fn scenario(name: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios").join(name)
}

/// Starts it, and says where it listens.
fn serve() -> (Child, String) {
    let mut child = program()
        .args(["serve", "--scenario"])
        .arg(scenario("bad-day.toml"))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.as_mut().unwrap()).read_line(&mut line).unwrap();
    (child, line.trim().strip_prefix("http://").unwrap().to_owned())
}

fn stop(mut child: Child, signal: &str) -> (Option<i32>, String) {
    assert!(Command::new("kill").args([signal, &child.id().to_string()]).status().unwrap().success());
    let mut said = String::new();
    child.stderr.take().unwrap().read_to_string(&mut said).unwrap();
    (child.wait().unwrap().code(), said)
}

#[test]
fn it_says_at_the_end_what_did_not_happen() {
    let (child, address) = serve();
    let mut socket = TcpStream::connect(&address).unwrap();
    socket.write_all(b"HEAD /api/hello HTTP/1.1\r\nhost: here\r\nconnection: close\r\n\r\n").unwrap();
    let mut answer = String::new();
    socket.read_to_string(&mut answer).unwrap();
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    let (code, said) = stop(child, "-TERM");
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("0 requests") && said.contains("\"at last\""), "{said}");
}

#[test]
fn ctrl_c_is_130() {
    let (child, _) = serve();
    assert_eq!(stop(child, "-INT").0, Some(130));
}

#[test]
fn a_scenario_is_checked_before_anything_else() {
    let good = program().arg("check").arg(scenario("three-agents.toml")).args(["--set", "dir=/tmp"]).output().unwrap();
    assert_eq!(good.status.code(), Some(0));
    assert_eq!(String::from_utf8(good.stdout).unwrap().lines().count(), 6);
    let bad = program().arg("check").arg(scenario("three-agents.toml")).output().unwrap();
    assert_eq!(bad.status.code(), Some(2));
    assert!(String::from_utf8(bad.stderr).unwrap().contains("--set dir="));
}
