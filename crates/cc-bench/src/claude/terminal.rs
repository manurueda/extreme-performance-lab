//! Claude Code as a person has it: in a terminal, that here is one of ours. If the arm says so, [a real
//! one](cc_term::window) shows it meanwhile.
//!
//! The harness starts this program again ([`drive`]) with Claude Code as what it has to run, so what looks at a headless
//! run looks at this one in the same way. It answers the questions that Claude Code has before it begins, such as
//! whether this folder can be trusted, and leaves when the work is delivered. That is said by a hook of ours
//! ([`delivered`]), because what is on a screen is for people.

use crate::stop::Stop;
use anyhow::{Context, Result};
use cc_term::pty::Session;
use cc_term::window::Shown;
use lab_core::clock::{Clock, Stamp, SystemClock};
use lab_core::jsonl;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

/// How long Claude Code may take to leave, for each of the ways of asking.
const PATIENCE: Duration = Duration::from_secs(5);
/// How long it may take to draw the name of a command that we type. It takes some milliseconds.
const DRAWS_A_NAME: Duration = Duration::from_millis(500);
/// How long we go on reading what was drawn once the work is delivered.
const LAST_WORDS: Duration = Duration::from_millis(500);
/// It draws a question in pieces and listens a moment later: it is answered when nothing has been drawn for this long.
const DRAWN: Duration = Duration::from_millis(300);
/// Something that never stops moving is answered all the same after this.
const DRAWS_FOR_EVER: Duration = Duration::from_secs(3);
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
    /// How many members its team had. They are there until the end, also when they have nothing to do.
    #[serde(default)]
    pub members: usize,
}

/// What one of our hooks heard. The members of a team only exist in a terminal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "heard", rename_all = "lowercase")]
enum Heard {
    /// The main agent has nothing more to say.
    Stop(Delivered),
    /// The turn of the main agent ended with an error, and nobody goes on by itself.
    Fails {
        /// What Claude Code calls it.
        error: String,
    },
    /// Claude Code has the prompt. From here on what is on the screen is not a question for us, whatever it says.
    Begins,
    /// Some agent begins to work.
    Works {
        /// Which one.
        who: String,
    },
    /// A member of the team has nothing to do. The main agent is told, and says something more.
    Rests {
        /// Which one.
        who: String,
    },
}

/// The moments of a session that say whether the work is delivered.
const MOMENTS: [&str; 5] = ["Stop", FAILS, "SubagentStart", "TeammateIdle", BEGINS];
/// It comes in the place of `Stop` when the provider says no for good, the model refuses, or an answer has no room.
const FAILS: &str = "StopFailure";
/// The one of them for which nobody has to wait.
const BEGINS: &str = "UserPromptSubmit";

/// How long nobody may say anything after the last word, if there is a team: a message can be on its way to the main agent.
const TEAM_IS_QUIET: Duration = Duration::from_secs(1);

/// The settings that make Claude Code say when it delivers.
pub fn hooks(ours: &Path, file: &Path) -> Value {
    let each = MOMENTS.map(|moment| {
        let mut hook = json!({ "type": "command", "command": ours, "args": ["delivered", file], "timeout": 5 });
        if moment == BEGINS {
            hook["async"] = true.into();
        }
        (moment.to_owned(), json!([{ "hooks": [hook] }]))
    });
    json!({ "hooks": Value::Object(each.into_iter().collect()) })
}

/// The hook: reads what Claude Code tells it and writes down what it says of the end.
pub fn delivered(file: &Path) -> Result<()> {
    let at = SystemClock.now();
    let mut input = Vec::new();
    std::io::stdin().lock().take(32 << 20).read_to_end(&mut input)?;
    let input: Value = serde_json::from_slice(&input)?;
    let who = || input["agent_id"].as_str().or(input["teammate_name"].as_str()).unwrap_or_default().to_owned();
    let heard = match input["hook_event_name"].as_str().unwrap_or_default() {
        BEGINS => Heard::Begins,
        // An agent that fails is something that the main one is told.
        FAILS if !who().is_empty() => return Ok(()),
        FAILS => {
            let error = input["error"].as_str().unwrap_or("an error").chars().take(100).collect::<String>();
            Heard::Fails { error: lab_core::private::scrub(&error) }
        }
        "SubagentStart" => Heard::Works { who: who() },
        "TeammateIdle" => Heard::Rests { who: who() },
        _ => {
            let tasks = input["background_tasks"].as_array().into_iter().flatten();
            let (members, others): (Vec<_>, Vec<_>) =
                tasks.filter(|task| task["status"] == "running").partition(|task| task["type"] == "teammate");
            Heard::Stop(Delivered { at, background: others.len(), members: members.len() })
        }
    };
    jsonl::Writer::open(file)?.write(&heard)?;
    Ok(())
}

fn heard(file: &Path) -> Vec<Heard> {
    jsonl::read_all(file).map(|(all, _)| all).unwrap_or_default()
}

/// Each time that the main agent had nothing more to say.
pub fn deliveries(file: &Path) -> Vec<Delivered> {
    let stops = heard(file).into_iter().filter_map(|one| match one {
        Heard::Stop(delivered) => Some(delivered),
        _ => None,
    });
    stops.collect()
}

/// With which error the last turn ended, if it was with one.
pub fn failure(file: &Path) -> Option<String> {
    let last = heard(file).into_iter().rfind(|one| matches!(one, Heard::Stop(_) | Heard::Fails { .. } | Heard::Begins));
    match last? {
        Heard::Fails { error } => Some(error),
        _ => None,
    }
}

/// How many members of a team worked and rested. How many Claude launched is for Claude to decide.
pub fn members(file: &Path) -> usize {
    let resting = heard(file).into_iter().filter_map(|one| match one {
        Heard::Rests { who } => Some(who),
        _ => None,
    });
    resting.collect::<BTreeSet<_>>().len()
}

/// The last word of the main agent, if nobody goes on: nothing in the background, and every member of the team has nothing
/// to do and said so before that word.
fn has_ended(file: &Path) -> Option<Delivered> {
    let mut resting = BTreeSet::new();
    let mut last = None;
    for one in heard(file) {
        match one {
            Heard::Stop(delivered) => {
                last = Some(delivered).filter(|one| one.background == 0 && one.members <= resting.len());
            }
            Heard::Begins => {}
            Heard::Fails { .. } => last = None,
            // Whoever is not of a team is in the background, and `Stop` counts it.
            Heard::Works { who } => _ = resting.remove(&who),
            Heard::Rests { who } => {
                resting.insert(who);
                last = None;
            }
        }
    }
    last.filter(|one| one.members == 0 || SystemClock.now().since(one.at) >= TEAM_IS_QUIET)
}

/// Runs a program in a terminal until it delivers or fails, and says what to end with. What it draws goes to `screen`,
/// and to the real `window` that listens at this socket. If that one goes away in the middle, the turn has failed.
pub fn drive(
    words: &[std::ffi::OsString],
    delivered: &Path,
    screen: &Path,
    window: Option<&Path>,
    stop: &Stop,
) -> Result<i32> {
    match drive_in(words, delivered, screen, window, stop) {
        Err(problem) if window.is_some() && is_gone(&problem) => {
            // Claude Code has been ended, and whoever reads the hooks hears why.
            jsonl::Writer::open(delivered)?.write(&Heard::Fails { error: problem.to_string() })?;
            Ok(1)
        }
        done => done,
    }
}

/// Whether the window is not there any more.
fn is_gone(problem: &anyhow::Error) -> bool {
    problem.downcast_ref::<std::io::Error>().is_some_and(|problem| problem.kind() == std::io::ErrorKind::BrokenPipe)
}

fn drive_in(
    words: &[std::ffi::OsString],
    delivered: &Path,
    screen: &Path,
    window: Option<&Path>,
    stop: &Stop,
) -> Result<i32> {
    let (program, arguments) = words.split_first().context("there is nothing to run")?;
    let mut command = Command::new(program);
    let mut shown = match Shown::start(command.args(arguments), window) {
        Err(problem) if problem.kind() != std::io::ErrorKind::BrokenPipe => {
            return Err(problem).with_context(|| format!("{} cannot be started", program.to_string_lossy()));
        }
        shown => shown?,
    };
    let goes_on = || !stop.asked();
    let mut drawn = std::fs::File::create(screen)?;
    let (mut kept, mut text, mut piece) = (0_u64, String::new(), vec![0; 1 << 16]);
    // What is asked, and since when. A question is drawn in pieces, and often drawn again once it is answered. A second
    // answer would go to whatever comes next: another question, where the first choice is no, or the prompt itself.
    let mut asked: Option<(usize, Instant)> = None;
    let mut answered = [false; QUESTIONS.len()];
    let mut drew = Instant::now();
    loop {
        if let Some(count) = shown.read_within(&mut piece, Duration::from_millis(20), &goes_on)? {
            if count == 0 {
                // It has left without delivering.
                let status = shown.session.wait()?;
                return Ok(status.code().filter(|code| *code != 0).unwrap_or(1));
            }
            if kept < MOST_SCREEN {
                drawn.write_all(&piece[..count])?;
                kept += count as u64;
            }
            drew = Instant::now();
            letters(&mut text, &piece[..count]);
            let is_there = |at: &usize| !answered[*at] && text.contains(QUESTIONS[*at].0);
            if asked.is_none() {
                asked = (0..QUESTIONS.len()).find(is_there).map(|at| (at, drew));
            }
        }
        if let Some((at, since)) = asked
            && (drew.elapsed() >= DRAWN || since.elapsed() >= DRAWS_FOR_EVER)
        {
            asked = None;
            text.clear();
            if !heard(delivered).contains(&Heard::Begins) {
                let (question, answer) = QUESTIONS[at];
                eprintln!("cc-bench: the terminal asks `{question}`");
                answered[at] = true;
                shown.session.write_all(answer)?;
            }
        }
        let has_ended = has_ended(delivered).is_some();
        let failed = !has_ended && failure(delivered).is_some();
        if has_ended || failed || stop.asked() {
            // What it had drawn by then is of the run too. A spinner never ends, so this does.
            let until = Instant::now() + LAST_WORDS;
            while Instant::now() < until && kept < MOST_SCREEN {
                // Without its window by now, it had delivered all the same.
                match shown.read_within(&mut piece, Duration::from_millis(50), &goes_on) {
                    Ok(Some(count)) if count > 0 => {
                        drawn.write_all(&piece[..count])?;
                        kept += count as u64;
                    }
                    _ => break,
                }
            }
            leave(&mut shown.session, has_ended || failed, DRAWS_A_NAME)?;
            return Ok(match (has_ended, failed) {
                (true, _) => 0,
                (_, true) => 1,
                _ => 130,
            });
        }
    }
}

/// Asks it to leave as a person would, then with Ctrl-C twice, and at last without asking. It may take so long to draw
/// what we type.
fn leave(session: &mut Session, politely: bool, draws: Duration) -> Result<()> {
    if politely {
        // The name first and the key once it is drawn, or the list of commands takes the key.
        session.write_all(b"/exit").ok();
        let (until, mut text, mut piece) = (Instant::now() + draws, String::new(), [0; 4096]);
        while !text.contains("/exit") && Instant::now() < until {
            match session.read_within(&mut piece, Duration::from_millis(20)) {
                Ok(Some(count)) if count > 0 => letters(&mut text, &piece[..count]),
                Ok(None) => {}
                // It has left.
                _ => break,
            }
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
    use cc_term::Size;

    #[test]
    fn a_question_is_found_between_what_draws_it() {
        let mut text = String::new();
        letters(&mut text, b"\x1b]0;title\x07\x1b[2J\x1b[1;32mYes, I\x1b[1Ctrust\x1b[1Cthis \x1b[0mfolder\r\n");
        assert!(text.contains(QUESTIONS[0].0), "{text}");
        letters(&mut text, "é".repeat(LOOKED_AT).as_bytes());
        assert!(text.len() <= LOOKED_AT);
    }

    #[test]
    fn a_team_has_ended_when_its_members_rest_and_the_main_one_knows() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("heard");
        let long_ago = Stamp { mono_ns: 1, ..SystemClock.now() };
        let stop = |members| Heard::Stop(Delivered { at: long_ago, background: 0, members });
        let who = || "alpha".to_owned();
        let say = |one: &Heard| jsonl::Writer::open(&file).unwrap().write(one).unwrap();
        // What the real one says, in its order: a member is always among those that run.
        say(&Heard::Works { who: who() });
        say(&stop(1));
        assert_eq!(has_ended(&file), None);
        say(&Heard::Rests { who: who() });
        assert_eq!(has_ended(&file), None, "the main one has not said anything since then");
        say(&stop(1));
        assert!(has_ended(&file).is_some());
        assert_eq!((members(&file), deliveries(&file).len()), (1, 2));
        say(&Heard::Works { who: who() });
        say(&stop(1));
        assert_eq!(has_ended(&file), None);
        // Another one that begins and is not of the team changes nothing.
        say(&Heard::Rests { who: who() });
        say(&Heard::Works { who: "a1".to_owned() });
        say(&stop(1));
        assert!(has_ended(&file).is_some());
    }

    #[test]
    fn a_turn_that_ends_with_an_error_delivers_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let (file, screen) = (folder.path().join("heard"), folder.path().join("screen"));
        let say = |one: &Heard| jsonl::Writer::open(&file).unwrap().write(one).unwrap();
        let stop = || Heard::Stop(Delivered { at: SystemClock.now(), background: 0, members: 0 });
        let fails = || Heard::Fails { error: "rate_limit".to_owned() };
        assert_eq!(failure(&file), None);
        say(&stop());
        say(&fails());
        assert_eq!((failure(&file).as_deref(), has_ended(&file)), (Some("rate_limit"), None));
        // Somebody said something more, and that one goes on.
        say(&Heard::Begins);
        assert_eq!(failure(&file), None);
        say(&stop());
        assert_eq!((failure(&file), has_ended(&file).is_some()), (None, true));

        // It would wait for ever, and nobody waits for it.
        std::fs::remove_file(&file).unwrap();
        let line = serde_json::to_string(&fails()).unwrap();
        let script = format!("echo '{line}' >> '{}'; read order; test \"$order\" = /exit", file.display());
        let words = ["sh", "-c", &script].map(std::ffi::OsString::from);
        assert_eq!(drive(&words, &file, &screen, None, &Stop::default()).unwrap(), 1);
    }

    /// Runs a script as if it was Claude Code, and says what it wrote in `typed`, a line for each thing that we typed.
    fn typed(script: &str) -> Vec<String> {
        let folder = tempfile::tempdir().unwrap();
        let (file, screen) = (folder.path().join("delivered"), folder.path().join("screen"));
        let typed = folder.path().join("typed");
        let line = |heard: &Heard| serde_json::to_string(heard).unwrap();
        let end = line(&Heard::Stop(Delivered { at: SystemClock.now(), background: 0, members: 0 }));
        let script = format!(
            "hear() {{ read -r answer; printf '%s\\n' \"$answer\" >> '{typed}'; }}\n\
             begin() {{ echo '{begins}' >> '{file}'; }}\n{script}\necho '{end}' >> '{file}'\nhear",
            typed = typed.display(),
            begins = line(&Heard::Begins),
            file = file.display(),
        );
        let words = ["sh", "-c", &script].map(std::ffi::OsString::from);
        assert_eq!(drive(&words, &file, &screen, None, &Stop::default()).unwrap(), 0);
        std::fs::read_to_string(typed).unwrap().lines().map(str::to_owned).collect()
    }

    #[test]
    fn the_key_only_comes_when_the_name_of_the_command_is_drawn() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("typed");
        // Nothing that is typed is drawn by itself, as with Claude Code. It looks for more before it draws the name.
        let script = format!(
            "stty raw -echo; printf ready; read -rsn5 name\n\
             read -rsn1 -t1 && before='the key' || before=nothing\n\
             printf %s \"$name\"\n\
             read -rsn1 -t60 && after='the key' || after=nothing\n\
             echo \"$name, $before, $after\" > '{}'",
            file.display()
        );
        let mut session = Session::start(Command::new("bash").args(["-c", &script]), Size::USUAL).unwrap();
        let (mut text, mut piece) = (String::new(), [0; 64]);
        while !text.contains("ready") {
            let count = session.read_within(&mut piece, Duration::from_secs(20)).unwrap().filter(|count| *count > 0);
            letters(&mut text, &piece[..count.expect("it never began")]);
        }
        leave(&mut session, true, Duration::from_secs(60)).unwrap();
        assert_eq!(std::fs::read_to_string(file).unwrap().trim(), "/exit, nothing, the key");
    }

    #[test]
    fn a_question_that_is_drawn_again_gets_no_second_answer() {
        // It is drawn whole only after our answer, which no clock decides: the script waits for it. Then comes the
        // question where the first choice is to leave.
        let all = typed(
            "printf 'Do you trust this folder?'; hear\n\
             printf '> Yes, I trust this folder\\r\\n'\n\
             printf 'It can do anything. No, exit. Yes, I accept'; hear",
        );
        assert_eq!(all, ["", "\x1b[B", "/exit"]);
    }

    #[test]
    fn what_claude_says_while_it_works_is_no_question() {
        let all = typed(
            "printf 'Do you trust this folder?'; hear; begin\n\
             printf 'It asks: do you want to use this API key? Yes, I accept'\n\
             sleep 1",
        );
        assert_eq!(all, ["", "/exit"]);
    }

    #[test]
    fn it_types_answers_and_leaves_when_the_work_is_delivered() {
        let folder = tempfile::tempdir().unwrap();
        let (file, screen) = (folder.path().join("delivered"), folder.path().join("screen"));
        let stop = |background| Heard::Stop(Delivered { at: SystemClock.now(), background, members: 0 });
        jsonl::Writer::open(&file).unwrap().write(&stop(1)).unwrap();
        let line = serde_json::to_string(&stop(0)).unwrap();
        // It asks, and only works if somebody answers. Then it waits to be told to leave.
        let script = format!(
            "printf 'Yes, I trust this folder'; read answer; echo working; echo '{line}' >> '{}'; read order; \
             test \"$order\" = /exit && echo goodbye",
            file.display()
        );
        let words = ["sh", "-c", &script].map(std::ffi::OsString::from);
        assert_eq!(drive(&words, &file, &screen, None, &Stop::default()).unwrap(), 0);
        assert!(std::fs::read_to_string(&screen).unwrap().contains("working"));
        assert_eq!(deliveries(&file).len(), 2);

        let gone = folder.path().join("nobody");
        let words = ["sh", "-c", "exit 3"].map(std::ffi::OsString::from);
        assert_eq!(drive(&words, &gone, &screen, None, &Stop::default()).unwrap(), 3);
        let stop = Stop::default();
        stop.ask();
        let words = ["sleep", "600"].map(std::ffi::OsString::from);
        assert_eq!(drive(&words, &gone, &screen, None, &stop).unwrap(), 130);
    }
}
