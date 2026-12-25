//! The lab that each run has for itself, and who gives the turns to all that run at once.
//!
//! What a task, its checks or Claude Code start can use our programs: `cc-cache`, `cc-index`, `cc-resources`. Without a lab
//! of their own they would use the one that whoever measures has for every day, and what one run left there another one
//! would find. So each copy of a task has an empty lab ([`OwnLab`]), and everything in it is cold.
//!
//! The processors are not of a copy. Those that run at once share one server of turns ([`Turns`]), as they would on the
//! computer of somebody who works with all of them. It is in this program, so it ends with it.

use crate::claude::survivors;
use crate::copy::Places;
use crate::files::{self, Scratch};
use anyhow::{Context, Result, bail};
use cc_host::TreeSampler;
use cc_resources::client::{RUN, TURNS};
use cc_resources::server::{Server, Settings, Stopper};
use lab_core::event::{Body, Event, Source};
use lab_core::jsonl::{self, Reader};
use lab_core::lab::{Lab, VARIABLE};
use lab_core::{RunId, Stamp};
use lab_store::conversation;
use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::fs::FileTypeExt;
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// How long we wait for the last word of who gives the turns.
const LAST_WORD: Duration = Duration::from_secs(2);
/// How often we look meanwhile.
const LOOK: Duration = Duration::from_millis(5);
/// More than this of events nobody reads.
const MOST: u64 = 64 << 20;
/// How many sockets of one lab we look at.
const SOCKETS: usize = 256;

/// The lab of one run. When it goes, whoever listens in it goes too.
#[derive(Debug)]
pub(crate) struct OwnLab {
    lab: Lab,
    /// Nothing for the one of a session that goes on another day: its folder goes with those of the session.
    _scratch: Option<Scratch>,
}

impl OwnLab {
    /// A new one, that is empty.
    pub fn new(places: &Places) -> Result<Self> {
        let scratch = places.scratch()?;
        Ok(Self { lab: Lab::open(scratch.path())?, _scratch: Some(scratch) })
    }

    /// The one of a session, that is there since it began.
    pub fn at(folder: &Path) -> Result<Self> {
        std::fs::create_dir_all(folder).with_context(|| format!("{} cannot be made", folder.display()))?;
        Ok(Self { lab: Lab::open(folder)?, _scratch: None })
    }

    /// Says to a program where this lab is, over whatever was said before.
    pub fn say_alone(&self, env: &mut BTreeMap<String, String>) {
        env.insert(VARIABLE.to_owned(), self.lab.root().to_string_lossy().into_owned());
    }

    /// What everybody in this run hears: where the lab is, who gives the turns, and which run it is.
    pub fn variables(&self, turns: &Turns, run: &RunId) -> [(&'static str, String); 3] {
        let path = |lab: &Lab| lab.root().to_string_lossy().into_owned();
        [(VARIABLE, path(&self.lab)), (TURNS, path(&turns.lab)), (RUN, run.as_str().to_owned())]
    }

    /// Ends whoever still listens in this lab, with all that they started.
    pub fn close(&self) {
        end_listeners(&self.lab.sockets());
    }
}

/// Ends whoever listens in this folder, with all that they started, and takes it away. A server that began by itself has
/// left its group and its parent, and nobody else would find it. Says how many there were.
fn end_listeners(sockets: &Path) -> usize {
    // A folder of somebody else, or a link, is not ours to look into.
    if cc_resources::folder::check(sockets).is_err() {
        return 0;
    }
    let mut ended = 0;
    for entry in std::fs::read_dir(sockets).into_iter().flatten().flatten().take(SOCKETS) {
        if entry.file_type().is_ok_and(|kind| kind.is_socket())
            && let Some(pid) = cc_resources::folder::listener(&entry.path())
            && pid != std::process::id()
        {
            ended += survivors::end(&mut TreeSampler::new("server", pid)).len();
        }
    }
    take_away(sockets);
    ended
}

/// Ends all that runs of this lab started and that is still there, because the program that would have ended it was
/// killed. Only for whoever holds the lab. Says how many processes there were.
pub(crate) fn end_left(lab: &Lab) -> usize {
    // First whoever could start another server.
    let processes = survivors::end_left(lab);
    let folders = jsonl::read_all::<PathBuf>(&lab.scratches()).map(|(all, _)| all).unwrap_or_default();
    let ours = folders.iter().filter(|folder| conversation::is_scratch(folder));
    processes + ours.flat_map(|folder| conversation::sockets_of(folder)).map(|one| end_listeners(&one)).sum::<usize>()
}

impl Drop for OwnLab {
    fn drop(&mut self) {
        self.close();
    }
}

/// Who gives the turns to all that run at once.
pub(crate) struct Turns {
    lab: Lab,
    stopper: Stopper,
    thread: Option<JoinHandle<()>>,
    _scratch: Scratch,
}

impl Turns {
    /// Begins to give turns, in a new folder.
    pub fn begin(places: &Places) -> Result<Self> {
        let scratch = places.scratch()?;
        let lab = Lab::open(scratch.path())?;
        let Some(server) = Server::bind(Settings::of(&lab)).context("nobody can give turns to the builds")? else {
            bail!("somebody gives turns in a folder that we have just made");
        };
        let stopper = server.stopper();
        let thread = std::thread::spawn(move || {
            if let Err(problem) = server.run() {
                eprintln!("cc-bench: nobody gives turns to the builds any more: {problem:#}");
            }
        });
        Ok(Self { lab, stopper, thread: Some(thread), _scratch: scratch })
    }

    /// What there is to say of the turns of a run that has ended. Its tickets begin after `last`, for a run that had others
    /// before. With `between`, only of those that were asked for in that time: a setup can build too, and that is not of the
    /// task. The error says why nobody knows all of it.
    pub fn of(&self, run: &RunId, last: u64, between: Option<(Stamp, Stamp)>) -> Result<Vec<Event>, String> {
        // The end of a turn is written when its connection closes, which can be a moment after the end of its program.
        let until = Instant::now() + LAST_WORD;
        while self.stopper.has(run) {
            if Instant::now() >= until {
                return Err("a build of this run still had its turn when the run had ended".to_owned());
            }
            std::thread::sleep(LOOK);
        }
        let mut all = read(&self.lab.data().join("resources.jsonl"), run)?;
        let counts = |at: Stamp| between.is_none_or(|(from, to)| (from.mono_ns..=to.mono_ns).contains(&at.mono_ns));
        let queued = all.iter().filter(|event| matches!(event.body, Body::BuildQueued { .. }) && counts(event.at));
        let queued: BTreeSet<u64> = queued.filter_map(|event| ticket(&event.body)).collect();
        all.retain(|event| ticket(&event.body).is_some_and(|ticket| queued.contains(&ticket)));
        for event in &mut all {
            if let Body::BuildQueued { ticket, .. }
            | Body::BuildStarted { ticket, .. }
            | Body::BuildFinished { ticket, .. } = &mut event.body
            {
                *ticket = ticket.saturating_add(last);
            }
        }
        Ok(all)
    }
}

impl Drop for Turns {
    fn drop(&mut self) {
        self.stopper.stop();
        // If somebody took its socket away, nobody can wake it, and it goes with this program.
        let until = Instant::now() + LAST_WORD;
        while self.thread.as_ref().is_some_and(|thread| !thread.is_finished()) && Instant::now() < until {
            std::thread::sleep(LOOK);
        }
        if let Some(thread) = self.thread.take_if(|thread| thread.is_finished()) {
            let _ = thread.join();
        }
        take_away(&self.lab.sockets());
    }
}

/// The highest ticket in these events.
pub(crate) fn last_ticket(events: &[Event]) -> u64 {
    events.iter().filter_map(|event| ticket(&event.body)).max().unwrap_or(0)
}

fn ticket(body: &Body) -> Option<u64> {
    match body {
        Body::BuildQueued { ticket, .. } | Body::BuildStarted { ticket, .. } | Body::BuildFinished { ticket, .. } => {
            Some(*ticket)
        }
        _ => None,
    }
}

/// The events of a run in the file of who gives the turns. Everybody who runs there can write in it, so only what such a
/// server says is taken.
fn read(path: &Path, run: &RunId) -> Result<Vec<Event>, String> {
    let failed = |problem: &dyn std::fmt::Display| format!("the turns of the builds cannot be read: {problem}");
    let bytes = std::fs::metadata(path).map_err(|problem| failed(&problem))?.len();
    if bytes > MOST {
        return Err(failed(&format_args!("there are {bytes} bytes of them")));
    }
    let mut reader = Reader::<Event>::open(path).map_err(|problem| failed(&problem))?;
    let mut all = Vec::new();
    for event in reader.by_ref() {
        let event = event.map_err(|problem| failed(&problem))?;
        if event.source == Source::Resources && event.run_id.as_ref() == Some(run) {
            all.push(event);
        }
    }
    match reader.broken() {
        0 => Ok(all),
        broken => Err(failed(&format_args!("{broken} lines are broken"))),
    }
}

fn take_away(sockets: &Path) {
    if let Err(problem) = files::remove(sockets) {
        eprintln!("cc-bench: {problem:#}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cc_resources::client::{Ask, Start, lease};
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};

    fn places(folder: &Path) -> Places {
        Places::new(Some(folder), folder.join("kept")).unwrap()
    }

    #[test]
    fn each_run_has_its_own_turns_and_nothing_stays() {
        let folder = tempfile::tempdir().unwrap();
        let turns = Turns::begin(&places(folder.path())).unwrap();
        let (one, other) = (RunId::from("r-one"), RunId::from("r-other"));
        for (run, times) in [(&one, 2), (&other, 1)] {
            for _ in 0..times {
                let run = Some(run.as_str().to_owned());
                let ask = Ask { label: "a build".into(), memory_bytes: 0, run, ..Ask::default() };
                lease(&turns.lab, &ask, &Start::Never, |_, _| {}).unwrap().finish(Some(0));
            }
        }
        let of_one = turns.of(&one, 0, None).unwrap();
        let count = |events: &[Event], wanted: fn(&Body) -> bool| events.iter().filter(|one| wanted(&one.body)).count();
        assert_eq!(count(&of_one, |body| matches!(body, Body::BuildQueued { .. })), 2);
        assert_eq!(count(&of_one, |body| matches!(body, Body::BuildFinished { .. })), 2);
        assert_eq!(count(&turns.of(&other, 0, None).unwrap(), |body| matches!(body, Body::BuildFinished { .. })), 1);
        // Who goes on another day has no ticket twice.
        let last = last_ticket(&of_one);
        assert_eq!(last_ticket(&turns.of(&one, last, None).unwrap()), 2 * last);
        // What was asked for before the task is not of the task, whenever it ended.
        let second = of_one.iter().rfind(|event| matches!(event.body, Body::BuildQueued { .. })).unwrap();
        let later = turns.of(&one, 0, Some((second.at, second.at))).unwrap();
        assert!(!later.is_empty() && later.iter().all(|event| ticket(&event.body) == ticket(&second.body)));

        // What somebody who works there writes in the file is not what a server says.
        let mut file = lab_core::jsonl::Writer::open(turns.lab.data().join("resources.jsonl")).unwrap();
        let mut made_up = of_one[0].clone();
        made_up.source = Source::Hook;
        file.write(&made_up).unwrap();
        assert_eq!(turns.of(&one, 0, None).unwrap().len(), of_one.len());
        file.write(&"not an event").unwrap();
        assert!(turns.of(&one, 0, None).unwrap_err().contains("1 lines are broken"));

        let (sockets, root) = (turns.lab.sockets(), turns.lab.root().to_owned());
        assert!(sockets.is_dir() && root.is_dir());
        drop(turns);
        assert!(!sockets.exists() && !root.exists());
    }

    #[test]
    fn whoever_listens_in_the_lab_of_a_run_ends_with_it() {
        if Command::new("python3").arg("--version").output().is_err() {
            eprintln!("skipped: there is no python3 here");
            return;
        }
        let folder = tempfile::tempdir().unwrap();
        let own = OwnLab::new(&places(folder.path())).unwrap();
        let sockets = own.lab.sockets();
        cc_resources::folder::prepare(&sockets).unwrap();
        let script = "import socket, sys\ns = socket.socket(socket.AF_UNIX)\ns.bind(sys.argv[1])\ns.listen()\n\
                      print('ready', flush=True)\nsys.stdin.read()\n";
        let mut command = Command::new("python3");
        command.args(["-I", "-c", script]).arg(sockets.join("a.sock")).process_group(0);
        let mut server = command.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let mut line = String::new();
        std::io::BufRead::read_line(&mut std::io::BufReader::new(server.stdout.take().unwrap()), &mut line).unwrap();
        assert_eq!(line, "ready\n");
        // One that nobody listens to any more, and a link, stop nobody.
        drop(std::os::unix::net::UnixListener::bind(sockets.join("b.sock")).unwrap());
        std::os::unix::fs::symlink("/nowhere", sockets.join("c.sock")).unwrap();
        drop(own);
        assert!(!sockets.exists());
        assert!(!server.wait().unwrap().success());
    }
}
