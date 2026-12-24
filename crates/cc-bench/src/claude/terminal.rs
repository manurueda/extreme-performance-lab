//! Claude Code as a person has it: in a terminal, that here is one of ours.
//!
//! The harness starts this program again ([`drive`]) with Claude Code as what it has to run, so what looks at a headless
//! run looks at this one in the same way. It answers the questions that Claude Code has before it begins, such as
//! whether this folder can be trusted, and leaves when the work is delivered. That is said by a hook of ours
//! ([`delivered`]), because what is on a screen is for people.

use crate::stop::Stop;
use anyhow::{Context, Result};
use cc_term::Size;
use cc_term::pty::Session;
use lab_core::clock::{Clock, Stamp, SystemClock};
use lab_core::jsonl;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

/// How long Claude Code may take to leave, for each of the ways of asking.
const PATIENCE: Duration = Duration::from_secs(5);
/// How long we go on reading what was drawn once the work is delivered.
const LAST_WORDS: Duration = Duration::from_millis(500);
/// How much of the screen we keep to look for a question.
const LOOKED_AT: usize = 16 << 10;
/// The most that we keep of what is drawn.
const MOST_SCREEN: u64 = 64 << 20;

/// What the terminal shows when Claude Code asks something before it begins, and what to type then. Letters without
/// spaces, because the screen moves the cursor instead of writing some of them.
const QUESTIONS: [(&str, &[u8]); 3] = [
    // The first answer is yes, and it is chosen already.
    ("trustthisfolder", b"\r"),
    // Here it is no. An experiment says by itself that it wants this mode.
    ("Yes,Iaccept", b"\x1b[B\r"),
    ("wanttousethisAPIkey", b"\x1b[A\r"),
];

/// Claude Code said that it had finished.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Delivered {
    /// When.
    #[serde(flatten)]
    pub at: Stamp,
    /// How many agents and commands went on in the background.
    pub background: usize,
}

/// The settings that make Claude Code say when it delivers.
pub fn hooks(ours: &Path, file: &Path) -> Value {
    let hook = json!({ "type": "command", "command": ours, "args": ["delivered", file], "timeout": 5 });
    json!({ "hooks": { "Stop": [{ "hooks": [hook] }] } })
}

/// The hook: reads what Claude Code tells it and writes down that it has delivered.
pub fn delivered(file: &Path) -> Result<()> {
    let at = SystemClock.now();
    let mut input = Vec::new();
    std::io::stdin().lock().take(32 << 20).read_to_end(&mut input)?;
    let input: Value = serde_json::from_slice(&input)?;
    let tasks = input["background_tasks"].as_array().into_iter().flatten();
    let background = tasks.filter(|task| task["status"] == "running").count();
    jsonl::Writer::open(file)?.write(&Delivered { at, background })?;
    Ok(())
}

/// What the hook wrote.
pub fn deliveries(file: &Path) -> Vec<Delivered> {
    jsonl::read_all(file).map(|(all, _)| all).unwrap_or_default()
}

/// Runs a program in a terminal until it delivers, and says what to end with. What it draws goes to `screen`.
pub fn drive(words: &[std::ffi::OsString], delivered: &Path, screen: &Path, stop: &Stop) -> Result<i32> {
    let (program, arguments) = words.split_first().context("there is nothing to run")?;
    let mut command = Command::new(program);
    command.args(arguments).env("TERM", "xterm-256color").env("COLORTERM", "truecolor");
    let mut session = Session::start(&mut command, Size::USUAL)
        .with_context(|| format!("{} cannot be started", program.to_string_lossy()))?;
    let mut drawn = std::fs::File::create(screen)?;
    let (mut kept, mut text, mut piece) = (0_u64, String::new(), vec![0; 1 << 16]);
    loop {
        if let Some(count) = session.read_within(&mut piece, Duration::from_millis(20))? {
            if count == 0 {
                // It has left without delivering.
                let status = session.wait()?;
                return Ok(status.code().filter(|code| *code != 0).unwrap_or(1));
            }
            if kept < MOST_SCREEN {
                drawn.write_all(&piece[..count])?;
                kept += count as u64;
            }
            letters(&mut text, &piece[..count]);
            if let Some((question, answer)) = QUESTIONS.iter().find(|(question, _)| text.contains(question)) {
                eprintln!("cc-bench: the terminal asks `{question}`");
                // It draws the question and listens a moment later.
                std::thread::sleep(Duration::from_millis(300));
                session.write_all(answer)?;
                text.clear();
            }
        }
        let has_ended = deliveries(delivered).last().is_some_and(|last| last.background == 0);
        if has_ended || stop.asked() {
            // What it had drawn by then is of the run too. A spinner never ends, so this does.
            let until = Instant::now() + LAST_WORDS;
            while Instant::now() < until && kept < MOST_SCREEN {
                match session.read_within(&mut piece, Duration::from_millis(50))? {
                    Some(count) if count > 0 => {
                        drawn.write_all(&piece[..count])?;
                        kept += count as u64;
                    }
                    _ => break,
                }
            }
            leave(&mut session, has_ended)?;
            return Ok(if has_ended { 0 } else { 130 });
        }
    }
}

/// Asks it to leave as a person would, then with Ctrl-C twice, and at last without asking.
fn leave(session: &mut Session, politely: bool) -> Result<()> {
    if politely {
        // The name first and the key after it, or the list of commands takes the key.
        session.write_all(b"/exit").ok();
        if session.wait_within(Duration::from_millis(150))?.is_some() {
            return Ok(());
        }
        session.write_all(b"\r").ok();
        if session.wait_within(PATIENCE)?.is_some() {
            return Ok(());
        }
    }
    let until = Instant::now() + PATIENCE;
    while Instant::now() < until {
        session.write_all(b"\x03").ok();
        if session.wait_within(Duration::from_millis(400))?.is_some() {
            return Ok(());
        }
    }
    session.kill()?;
    Ok(())
}

/// Adds what can be read of what was drawn, without spaces and without what moves the cursor.
fn letters(text: &mut String, drawn: &[u8]) {
    let drawn = String::from_utf8_lossy(drawn);
    let mut rest = drawn.chars().peekable();
    while let Some(one) = rest.next() {
        if one == '\x1b' {
            match rest.next() {
                // Until its last letter.
                Some('[') => while rest.next().is_some_and(|next| !('@'..='~').contains(&next)) {},
                // Until a bell, or the escape before a backslash.
                Some(']') => while rest.next().is_some_and(|next| next != '\x07' && next != '\x1b') {},
                _ => {}
            }
        } else if !one.is_whitespace() && !one.is_control() {
            text.push(one);
        }
    }
    if text.len() > LOOKED_AT {
        let from = text.char_indices().map(|(at, _)| at).find(|at| text.len() - at <= LOOKED_AT / 2);
        *text = text.split_off(from.unwrap_or(0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_is_found_between_what_draws_it() {
        let mut text = String::new();
        letters(&mut text, b"\x1b]0;title\x07\x1b[2J\x1b[1;32mYes, I\x1b[1Ctrust\x1b[1Cthis \x1b[0mfolder\r\n");
        assert!(text.contains(QUESTIONS[0].0), "{text}");
        letters(&mut text, "é".repeat(LOOKED_AT).as_bytes());
        assert!(text.len() <= LOOKED_AT);
    }

    #[test]
    fn it_types_answers_and_leaves_when_the_work_is_delivered() {
        let folder = tempfile::tempdir().unwrap();
        let (file, screen) = (folder.path().join("delivered"), folder.path().join("screen"));
        jsonl::Writer::open(&file).unwrap().write(&Delivered { at: SystemClock.now(), background: 1 }).unwrap();
        let line = serde_json::to_string(&Delivered { at: SystemClock.now(), background: 0 }).unwrap();
        // It asks, and only works if somebody answers. Then it waits to be told to leave.
        let script = format!(
            "printf 'Yes, I trust this folder'; read answer; echo working; echo '{line}' >> '{}'; read order; \
             test \"$order\" = /exit && echo goodbye",
            file.display()
        );
        let words = ["sh", "-c", &script].map(std::ffi::OsString::from);
        assert_eq!(drive(&words, &file, &screen, &Stop::default()).unwrap(), 0);
        assert!(std::fs::read_to_string(&screen).unwrap().contains("working"));
        assert_eq!(deliveries(&file).len(), 2);

        let gone = folder.path().join("nobody");
        let words = ["sh", "-c", "exit 3"].map(std::ffi::OsString::from);
        assert_eq!(drive(&words, &gone, &screen, &Stop::default()).unwrap(), 3);
        let stop = Stop::default();
        stop.ask();
        let words = ["sleep", "600"].map(std::ffi::OsString::from);
        assert_eq!(drive(&words, &gone, &screen, &stop).unwrap(), 130);
    }
}
