//! What is compiled on this machine: everything that Cargo wants, and of what can go at least until its metadata is done.
//!
//! Cargo gets every word from the compiler of here, and the metadata too. So what waits for a library goes on with the
//! same that it always had, whoever makes the code.

use super::Floor;
use super::desk::{Theirs, Turn};
use super::hand::{Ask, Say, code, hear, say, threads};
use super::needs::Wanted;
use super::rustc::Call;
use anyhow::{Context, Result};
use rustix::fs::{CWD, Mode, mkfifoat};
use rustix::process::{Pid, Signal};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::os::unix::net::UnixStream;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;

/// What the compiler says when it has written a file.
#[derive(Debug, Serialize, Deserialize)]
struct Notice<'a> {
    #[serde(rename = "$message_type", borrow)]
    kind: Cow<'a, str>,
    #[serde(borrow)]
    artifact: Cow<'a, str>,
    #[serde(borrow)]
    emit: Cow<'a, str>,
}

/// Which file a line is about, if it says that one is written: `dep-info`, `metadata` or `link`.
pub(super) fn written(line: &str) -> Option<String> {
    let notice: Notice<'_> = serde_json::from_str(line).ok()?;
    (notice.kind == "artifact").then(|| notice.emit.into_owned())
}

/// The names in a folder.
fn names(folder: &Path) -> Result<BTreeSet<OsString>> {
    let all = std::fs::read_dir(folder).with_context(|| folder.display().to_string())?;
    Ok(all.map(|one| Ok(one?.file_name())).collect::<std::io::Result<_>>()?)
}

impl Floor<'_> {
    /// One thing that Cargo wants, until it has it.
    pub fn serve(&self, mut to: UnixStream) -> Result<()> {
        let mut from = BufReader::new(to.try_clone()?);
        let Some(Ask { call, compiler, folder, env, group }) = hear(&mut from)? else { return Ok(()) };
        // A pipe with a name for its threads, and the place for what the compiler leaves if somebody ends it.
        let own = tempfile::tempdir_in(self.place)?;
        let pipe = own.path().join("threads");
        mkfifoat(CWD, &pipe, Mode::RUSR | Mode::WUSR)?;
        let ends = File::options().read(true).write(true).open(&pipe)?;
        let mut wanted = Wanted { library: Default::default(), folder, env };
        match call {
            Call::Goes(library) => wanted.library = library,
            Call::Asks => return Ok(()),
            Call::Stays(why) => {
                self.stays(&wanted, why);
                let turn = self.desk.arrive(ends, true);
                turn.wait();
                say(&mut to, &Say::Go(pipe))?;
                // It says nothing more, and when it has ended nobody is there.
                std::io::copy(&mut from, &mut std::io::sink())?;
                return Ok(());
            }
        }
        let mut command = Command::new(&compiler);
        command.args(wanted.library.here()).arg("--out-dir").arg(&wanted.library.out).current_dir(&wanted.folder);
        command.env_clear().envs(&wanted.env).env("TMPDIR", own.path()).process_group(group);
        threads(&mut command, &pipe);
        let turn = self.desk.arrive(ends, false);
        let code = self.library(&turn, &Arc::new(wanted), command, own.path(), &mut to).unwrap_or_else(|why| {
            let _ = say(&mut to, &Say::Said(format!("cc-remote: {why:#}\n")));
            1
        });
        say(&mut to, &Say::End(code))
    }

    /// Compiles a library, until it is done or another machine has its code. Says how it ended.
    fn library(
        &self,
        turn: &Turn<'_>,
        wanted: &Arc<Wanted>,
        mut command: Command,
        own: &Path,
        to: &mut UnixStream,
    ) -> Result<i32> {
        let out = Path::new(&wanted.library.out);
        let before = names(out)?;
        let printed = own.join("printed");
        command.stdin(Stdio::null()).stdout(File::create(&printed)?).stderr(Stdio::piped());
        turn.wait();
        let mut child = command.spawn().context("the compiler does not start")?;
        turn.runs(Some(Pid::from_child(&child)));
        let said = child.stderr.take().context("a child has no pipes")?;
        let theirs = listen(turn, wanted, said, to);
        // Whatever happened, now nobody else has its number.
        let last = turn.done();
        if theirs.is_err() {
            let _ = child.kill();
        }
        let status = child.wait()?;
        let printed = std::fs::read(&printed)?;
        if !printed.is_empty() {
            say(to, &Say::Printed(String::from_utf8_lossy(&printed).into_owned()))?;
        }
        if let Some(theirs) = theirs?.or(last)
            && status.signal() == Some(Signal::KILL.as_raw())
        {
            put(wanted, &before, &theirs)?;
            let artifact = wanted.made("rlib").display().to_string();
            let notice = Notice { kind: "artifact".into(), artifact: artifact.into(), emit: "link".into() };
            say(to, &Say::Said(serde_json::to_string(&notice)? + "\n"))?;
            self.did(wanted, &theirs.machine, true);
            return Ok(0);
        }
        if status.success() && self.check {
            self.desk.compare(wanted.clone());
        } else if status.success() {
            self.did(wanted, "here", true);
        }
        Ok(code(status))
    }
}

/// Tells Cargo what the compiler says, and the others what there is to do. Says whether another machine was first.
fn listen(turn: &Turn<'_>, wanted: &Arc<Wanted>, said: impl Read, to: &mut UnixStream) -> Result<Option<Theirs>> {
    let (mut said, mut line, mut theirs) = (BufReader::new(said), Vec::new(), None);
    while said.read_until(b'\n', &mut line)? > 0 {
        let text = String::from_utf8_lossy(&line).into_owned();
        let written = written(&text);
        say(to, &Say::Said(text))?;
        match written.as_deref() {
            // It has read all that it reads, and says what that was.
            Some("dep-info") => turn.offer(wanted.clone()),
            Some("metadata") => turn.coded(),
            Some("link") => theirs = turn.done(),
            _ => {}
        }
        line.clear();
    }
    Ok(theirs)
}

/// Gives the code of another machine its place, as if the compiler of here had written it: whole or not at all.
fn put(wanted: &Wanted, before: &BTreeSet<OsString>, theirs: &Theirs) -> Result<()> {
    let folder = Path::new(&wanted.library.out);
    let ours = ["d", "rmeta", "rlib"].map(|kind| wanted.made(kind));
    for name in names(folder)?.difference(before) {
        // What our compiler was writing when it had to go.
        let path = folder.join(name);
        if !ours.contains(&path) {
            let _ = if path.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
        }
    }
    let [_, metadata, code] = ours;
    let new = tempfile::NamedTempFile::new_in(folder)?;
    std::fs::copy(theirs.ran.path(&theirs.file), new.path()).with_context(|| theirs.file.clone())?;
    std::fs::set_permissions(new.path(), std::fs::metadata(metadata)?.permissions())?;
    new.persist(&code).with_context(|| code.display().to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_written_file_is_one() {
        let line = r#"{"$message_type":"artifact","artifact":"/w/a \"b\"/libone-1.rmeta","emit":"metadata"}"#;
        assert_eq!(written(line).as_deref(), Some("metadata"));
        for other in [r#"{"$message_type":"diagnostic","message":"emit","level":"error"}"#, "warning: one", ""] {
            assert_eq!(written(other), None);
        }
    }
}
