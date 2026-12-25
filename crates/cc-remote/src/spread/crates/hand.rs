//! What Cargo calls in the place of rustc. It is this same program under another name, and it does next to nothing: it
//! tells the one that started Cargo what Cargo wants, waits for its turn, and says to Cargo what it hears.
//!
//! They talk through a socket in a folder where only this user enters, one line of JSON at a time. If nobody answers, the
//! compiler runs as if we were not here.

use super::rustc::Call;
use anyhow::{Context, Result};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::os::unix::net::UnixStream;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, ExitStatus};

/// The name of the program for Cargo.
pub(super) const NAME: &str = "cc-remote-rustc";

/// The name of the socket, in the same folder.
pub(super) const SOCKET: &str = "socket";

/// What Cargo wants.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Ask {
    pub call: Call,
    pub compiler: String,
    /// The folder where Cargo starts it.
    pub folder: String,
    pub env: BTreeMap<String, String>,
    /// The group of Cargo. Whoever ends Cargo ends all of it.
    pub group: i32,
}

/// What it hears.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Say {
    /// Run the compiler, with the threads that come out of this pipe. The conversation ends when it does.
    Go(PathBuf),
    /// Cargo has to hear this from the compiler.
    Said(String),
    /// This is for the standard output.
    Printed(String),
    /// The compiler has ended with this.
    End(i32),
}

/// Sends one line.
pub(super) fn say(to: &mut impl Write, what: &impl Serialize) -> Result<()> {
    let mut line = serde_json::to_vec(what)?;
    line.push(b'\n');
    Ok(to.write_all(&line)?)
}

/// Waits for one line. Nothing if nobody is there any more.
pub(super) fn hear<T: DeserializeOwned>(from: &mut impl BufRead) -> Result<Option<T>> {
    let mut line = Vec::new();
    match from.read_until(b'\n', &mut line) {
        Ok(0) => Ok(None),
        Ok(_) => Ok(Some(serde_json::from_slice(&line)?)),
        Err(problem) if problem.kind() == ErrorKind::ConnectionReset => Ok(None),
        Err(problem) => Err(problem.into()),
    }
}

/// How a compiler ended, in one number, as a shell says it.
pub(super) fn code(status: ExitStatus) -> i32 {
    status.code().unwrap_or_else(|| 128 + status.signal().unwrap_or(0))
}

/// Tells a compiler where it gets the turns for more threads.
pub(super) fn threads(command: &mut Command, from: &Path) {
    let mut words = OsString::from("-j --jobserver-auth=fifo:");
    words.push(from);
    command.env("CARGO_MAKEFLAGS", words);
}

/// If Cargo has called this program in the place of rustc, does that and says how it ended. Whoever calls [`super::crates`]
/// calls this first of all.
pub fn instead() -> Option<ExitCode> {
    let mut words = std::env::args_os();
    let me = PathBuf::from(words.next()?);
    if me.file_name() != Some(OsStr::new(NAME)) {
        return None;
    }
    let Some(compiler) = words.next() else {
        eprintln!("cc-remote: Cargo does not say which compiler it wants");
        return Some(ExitCode::from(2));
    };
    let words: Vec<_> = words.collect();
    let mut command = Command::new(&compiler);
    command.args(&words);
    let call = Call::read(&words);
    if call != Call::Asks {
        match talk(&me.with_file_name(SOCKET), call, &compiler, &mut command) {
            Ok(Some(code)) => return Some(ExitCode::from(u8::try_from(code).unwrap_or(1))),
            Ok(None) => {}
            Err(why) => eprintln!("cc-remote: {why:#}"),
        }
    }
    let why = command.exec();
    eprintln!("cc-remote: {} does not start: {why}", Path::new(&compiler).display());
    Some(ExitCode::from(127))
}

/// Tells it to whoever started Cargo, and does what they say. Nothing if they are not there.
fn talk(socket: &Path, call: Call, compiler: &OsStr, command: &mut Command) -> Result<Option<i32>> {
    let Ok(mut stream) = UnixStream::connect(socket) else { return Ok(None) };
    say(&mut stream, &ask(call, compiler)?)?;
    let mut from = BufReader::new(stream);
    let mut heard = false;
    loop {
        match hear(&mut from)? {
            Some(Say::Go(jobs)) => {
                threads(command, &jobs);
                return Ok(Some(code(command.status().context("the compiler does not start")?)));
            }
            Some(Say::Said(text)) => std::io::stderr().write_all(text.as_bytes())?,
            Some(Say::Printed(text)) => std::io::stdout().write_all(text.as_bytes())?,
            Some(Say::End(code)) => return Ok(Some(code)),
            // Cargo has heard a part of it, so nobody can begin again.
            None if heard => return Ok(Some(1)),
            None => return Ok(None),
        }
        heard = true;
    }
}

/// All that somebody else needs to do the same.
fn ask(call: Call, compiler: &OsStr) -> Result<Ask> {
    let folder = std::env::current_dir().context("this folder is not there any more")?;
    let text = |word: OsString| word.into_string().ok();
    let env: Option<BTreeMap<_, _>> =
        std::env::vars_os().map(|(name, value)| Some((text(name)?, text(value)?))).collect();
    let group = rustix::process::getpgrp().as_raw_nonzero().get();
    Ok(match (compiler.to_str(), folder.to_str(), env) {
        (Some(compiler), Some(folder), Some(env)) => {
            Ask { call, compiler: compiler.to_owned(), folder: folder.to_owned(), env, group }
        }
        _ => {
            let call = Call::Stays("a variable or a folder has a name that is not text".to_owned());
            Ask { call, compiler: String::new(), folder: String::new(), env: BTreeMap::new(), group }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_go_and_come_back() {
        let mut wire = Vec::new();
        let all = [Say::Go("/a b/jobs".into()), Say::Said("one\ntwo".into()), Say::End(101)];
        for one in &all {
            say(&mut wire, one).unwrap();
        }
        let mut from = BufReader::new(wire.as_slice());
        for one in &all {
            assert_eq!(hear::<Say>(&mut from).unwrap().as_ref(), Some(one));
        }
        assert_eq!(hear::<Say>(&mut from).unwrap(), None);
        // A line that was cut is no line.
        assert!(hear::<Say>(&mut &b"{\"End\":1"[..]).is_err());
    }

    #[test]
    fn whoever_calls_us_by_our_name_is_a_person() {
        assert!(instead().is_none());
    }
}
