//! How much memory it takes to read a large session. It is alone here, so that nothing runs next to it.

use cc_past::read::{self, Conversations};
use serde_json::{Value, json};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::process::Command;
use std::time::Duration;

/// The variable that says where to read. This program starts itself with it.
const FROM: &str = "CC_PAST_TEST_FROM";
/// How many calls the session has, and how many bytes each one was answered with.
const CALLS: usize = 13;
const ANSWER: usize = 5 << 20;

#[test]
fn a_large_session_does_not_take_its_size_in_memory() {
    if let Some(from) = std::env::var_os(FROM) {
        return look(Path::new(&from));
    }
    let folder = tempfile::tempdir().unwrap();
    let file = File::create(folder.path().join("large.jsonl")).unwrap();
    write(&mut BufWriter::new(file)).unwrap();
    let bytes = std::fs::metadata(folder.path().join("large.jsonl")).unwrap().len();
    assert!(bytes >= 64 << 20, "{bytes}");

    let mut itself = Command::new(std::env::current_exe().unwrap());
    itself.args(["--exact", "a_large_session_does_not_take_its_size_in_memory"]).env(FROM, folder.path());
    let finished = cc_host::child::measure(itself, Some(Duration::from_secs(150))).unwrap();
    assert_eq!(finished.problem(), None);
    assert!(finished.max_rss_bytes < 40 << 20, "{} bytes of memory", finished.max_rss_bytes);
}

/// What the other one does: it reads the session, and everything is there.
fn look(from: &Path) {
    let all = Conversations::open(from).unwrap();
    let (session, problems) = all.read(read::find(&all.places().0, "large").unwrap()).unwrap();
    assert_eq!((problems, session.broken_lines), (vec![], 0));
    let main = &session.agents[0];
    assert_eq!((main.marks.len(), main.requests.len()), (CALLS * 2, CALLS));
    assert_eq!(main.calls.iter().filter(|call| call.ended.is_some()).count(), CALLS);
}

/// Piece by piece: the most memory of a program counts what whoever started it had.
fn write(to: &mut impl Write) -> std::io::Result<()> {
    let piece = r#"xyzzy-said \"é\"\n"#.repeat(1 << 10);
    for call in 0..CALLS {
        let (when, id) = (format!("2026-12-01T10:00:{call:02}.000Z"), format!("toolu_{call}"));
        let line =
            |kind: &str, message: Value| json!({ "type": kind, "timestamp": when, "message": message }).to_string();
        let uses = json!([{ "type": "tool_use", "id": id, "name": "Bash", "input": {} }]);
        let message = json!({ "id": format!("msg_{call}"), "model": "claude-opus-5-6", "content": uses });
        writeln!(to, "{}", line("assistant", message))?;
        let result = json!([{ "type": "tool_result", "tool_use_id": id, "content": "HERE" }]);
        let answer = line("user", json!({ "content": result }));
        let (before, after) = answer.split_once("HERE").unwrap();
        to.write_all(before.as_bytes())?;
        for _ in 0..ANSWER.div_ceil(piece.len()) {
            to.write_all(piece.as_bytes())?;
        }
        writeln!(to, "{after}")?;
    }
    to.flush()
}
