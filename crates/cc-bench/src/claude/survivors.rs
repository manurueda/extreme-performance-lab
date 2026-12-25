//! Whoever Claude Code started and left behind, also outside of its group of processes, and whoever we left behind if
//! somebody killed us.

use cc_host::{TreeSampler, Who};
use lab_core::event::{Body, Event};
use lab_core::jsonl::{self, Writer};
use lab_core::lab::Lab;
use rustix::process::{Pid, Signal, kill_process, kill_process_group};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

/// How often we look at who there is.
const LOOK: Duration = Duration::from_millis(250);

/// How often once somebody has asked for a look: the program is about to end, and may start one more on its way out.
const LOOK_AT_THE_END: Duration = Duration::from_millis(20);

/// How long somebody waits for a look that they asked for. It takes some milliseconds.
const PATIENCE: Duration = Duration::from_secs(5);

/// What the one that looks is told.
#[derive(Debug)]
enum Tell {
    /// Which program it is.
    Follow(u32),
    /// To look now, and to say when it has.
    Look(Sender<()>),
}

/// Follows a program and all that it starts, to end whoever is left at the end.
#[derive(Debug)]
pub struct Survivors {
    say: Mutex<Option<Sender<Tell>>>,
    thread: Mutex<Option<JoinHandle<Vec<u32>>>>,
    /// Zero until somebody has looked at the program.
    pid: AtomicU32,
    /// Whether those who are left go on until [`Survivors::end`].
    stay: Arc<AtomicBool>,
}

impl Survivors {
    /// Waits to hear which program it is. All that are seen are written in the list of the lab, for
    /// [`end_left`].
    pub fn new(lab: &Lab) -> Self {
        let list = lab.processes();
        let (say, hear) = channel::<Tell>();
        let stay = Arc::new(AtomicBool::new(false));
        let may_stay = stay.clone();
        let thread = std::thread::spawn(move || {
            // Before we know who it is, there is nobody to look for.
            let Some(pid) = hear.iter().find_map(|told| match told {
                Tell::Follow(pid) => Some(pid),
                Tell::Look(_) => None,
            }) else {
                return Vec::new();
            };
            let mut tree = TreeSampler::new("claude", pid);
            // Without the list there is only more to look for if somebody kills us.
            let mut list = Writer::open(list).ok();
            let mut before = Vec::new();
            let (mut asked, mut is_about_to_end) = (None::<Sender<()>>, false);
            loop {
                tree.sample();
                let now = tree.who();
                for one in now.iter().filter(|one| !before.contains(*one)) {
                    let _ = list.as_mut().map(|list| list.write(one));
                }
                before = now;
                if let Some(asked) = asked.take() {
                    let _ = asked.send(());
                }
                // Not later: whoever is left can hold the output of the program open, and then nobody knows that all of
                // it was read.
                let has_ended = !tree.pids().contains(&pid);
                if has_ended && !may_stay.load(Ordering::SeqCst) {
                    return end(&mut tree);
                }
                match hear.recv_timeout(if is_about_to_end && !has_ended { LOOK_AT_THE_END } else { LOOK }) {
                    Ok(Tell::Look(done)) => (asked, is_about_to_end) = (Some(done), true),
                    Ok(Tell::Follow(_)) | Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return end(&mut tree),
                }
            }
        });
        Self { say: Mutex::new(Some(say)), thread: Mutex::new(Some(thread)), pid: AtomicU32::new(0), stay }
    }

    /// The first time that somebody has looked at the program, its number is there.
    pub fn hear(&self, event: &Event) {
        let Body::ProcessSample(sample) = &event.body else { return };
        self.pid.store(sample.pid, Ordering::SeqCst);
        self.tell(Tell::Follow(sample.pid));
    }

    fn tell(&self, what: Tell) {
        if let Some(say) = &*self.say.lock().unwrap_or_else(PoisonError::into_inner) {
            let _ = say.send(what);
        }
    }

    /// Looks now at who there is, and comes back when it has. For whoever is going to end the program: when it has gone,
    /// nobody can say any more that it started somebody whom we have not seen.
    pub fn look(&self) {
        let (done, wait) = channel();
        self.tell(Tell::Look(done));
        let _ = wait.recv_timeout(PATIENCE);
    }

    /// Kills the program and its group at once, as when the power goes, and lets whoever has a group of their own go on
    /// until [`Survivors::end`]. Only for somebody who knows that nobody has taken note yet of the end of the program:
    /// until then its number is its own. Says whether it was there.
    pub fn cut(&self) -> bool {
        let pid = i32::try_from(self.pid.load(Ordering::SeqCst)).ok().and_then(Pid::from_raw);
        let Some(pid) = pid else { return false };
        // What a cut waits for is often the first thing that a new program does. While Claude Code stands still it starts
        // nobody, so this look sees that one too.
        let _ = kill_process_group(pid, Signal::STOP);
        self.look();
        // Before: whoever follows it can see at any moment that it has gone.
        self.stay.store(true, Ordering::SeqCst);
        kill_process_group(pid, Signal::KILL).is_ok()
    }

    /// The program has ended. Says how many were still there, once they have been ended.
    pub fn end(&self) -> usize {
        drop(self.say.lock().unwrap_or_else(PoisonError::into_inner).take());
        let thread = self.thread.lock().unwrap_or_else(PoisonError::into_inner).take();
        thread.and_then(|thread| thread.join().ok()).map_or(0, |ended| ended.len())
    }
}

/// Ends those that runs of this lab started and that are still there, because somebody killed the program that would have
/// ended them, and forgets the list. On Linux Claude Code goes with that program, and what it had started stays. On a Mac
/// all of them stay, and they would work in the folder where a session goes on. Only for whoever holds the lab. Says how
/// many there were.
pub(crate) fn end_left(lab: &Lab) -> usize {
    let list = lab.processes();
    let all = jsonl::read_all::<Who>(&list).map(|(all, _)| all).unwrap_or_default();
    let there = all.iter().filter(|who| who.is_there());
    let ended = there.map(|who| end(&mut TreeSampler::new("left", who.pid)).len()).sum();
    let _ = std::fs::remove_file(list);
    ended
}

/// Ends all that are there, and looks again: somebody can start another one meanwhile.
pub(crate) fn end(tree: &mut TreeSampler) -> Vec<u32> {
    let mut ended = Vec::new();
    for _ in 0..20 {
        tree.sample();
        let there: Vec<u32> = tree.pids().into_iter().filter(|pid| !ended.contains(pid)).collect();
        if there.is_empty() {
            break;
        }
        for pid in there {
            // It was there a moment ago, with the same beginning: the sampler does not mistake another one for it.
            if let Some(process) = i32::try_from(pid).ok().and_then(Pid::from_raw)
                && kill_process(process, Signal::KILL).is_ok()
            {
                ended.push(pid);
            }
        }
    }
    ended
}

#[cfg(test)]
mod tests {
    use super::*;
    use lab_core::event::{ProcessSample, Source};
    use lab_core::{Clock, SystemClock};
    use std::process::{Command, Stdio};
    use std::time::Instant;

    fn lab() -> (tempfile::TempDir, Lab) {
        let folder = tempfile::tempdir().unwrap();
        let lab = Lab::open(folder.path()).unwrap();
        (folder, lab)
    }

    #[test]
    fn a_program_that_left_its_group_is_ended_too() {
        let (folder, lab) = lab();
        let file = folder.path().join("pid");
        // With job control each program of the background has a group of its own.
        let script = format!("set -m; sleep 600 & echo $! > '{}'; sleep 1", file.display());
        let mut command = Command::new("bash");
        let mut child = command.args(["-c", &script]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        let survivors = Survivors::new(&lab);
        let sample = ProcessSample { pid: child.id(), ..ProcessSample::default() };
        survivors.hear(&Event::new(SystemClock.now(), Source::Host, Body::ProcessSample(sample)));
        child.wait().unwrap();
        assert_eq!(survivors.end(), 1);
        let pid = Pid::from_raw(std::fs::read_to_string(file).unwrap().trim().parse().unwrap()).unwrap();
        let until = Instant::now() + Duration::from_secs(10);
        while rustix::process::test_kill_process(pid).is_ok() {
            assert!(Instant::now() < until, "it is still there");
            std::thread::sleep(Duration::from_millis(5));
        }
        // Nobody ever said which program it was.
        assert_eq!(Survivors::new(&lab).end(), 0);
        assert!(!Survivors::new(&lab).cut());
    }

    #[test]
    fn whoever_comes_later_ends_what_a_killed_program_left() {
        let (folder, lab) = lab();
        assert_eq!(end_left(&lab), 0);
        let file = folder.path().join("pid");
        let script = format!("set -m; sleep 600 & echo $! > '{0}.new'; mv '{0}.new' '{0}'; wait", file.display());
        let mut command = Command::new("bash");
        let mut child = command.args(["-c", &script]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        let until = Instant::now() + Duration::from_secs(20);
        while !file.exists() {
            assert!(Instant::now() < until, "it never started");
            std::thread::sleep(Duration::from_millis(5));
        }
        let survivors = Survivors::new(&lab);
        let sample = ProcessSample { pid: child.id(), ..ProcessSample::default() };
        survivors.hear(&Event::new(SystemClock.now(), Source::Host, Body::ProcessSample(sample)));
        while std::fs::read_to_string(lab.processes()).unwrap_or_default().lines().count() < 2 {
            assert!(Instant::now() < until, "nobody wrote them down");
            std::thread::sleep(Duration::from_millis(5));
        }
        // Another one has the number of somebody who has gone.
        let line = std::fs::read_to_string(lab.processes()).unwrap().lines().next().unwrap().to_owned();
        let mut other: serde_json::Value = serde_json::from_str(&line).unwrap();
        (other["pid"], other["began"]) = (std::process::id().into(), 1.into());
        Writer::open(lab.processes()).unwrap().write(&other).unwrap();
        let all = jsonl::read_all::<Who>(&lab.processes()).unwrap().0;
        // As if somebody had killed us: nobody asks for the end any more.
        std::mem::forget(survivors);
        assert!(end_left(&lab) > 0);
        assert!(!child.wait().unwrap().success() && !lab.processes().exists());
        while all.iter().any(Who::is_there) {
            assert!(Instant::now() < until, "somebody is still there");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!((all.len(), end_left(&lab)), (3, 0));
    }

    #[test]
    fn a_cut_leaves_who_has_a_group_of_its_own_until_the_end() {
        let (folder, lab) = lab();
        let file = folder.path().join("pid");
        let script =
            format!("set -m; read x; sleep 600 & echo $! > '{0}.new'; mv '{0}.new' '{0}'; wait", file.display());
        let mut command = Command::new("bash");
        command.args(["-c", &script]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
        let mut child = std::os::unix::process::CommandExt::process_group(&mut command, 0).spawn().unwrap();
        let survivors = Survivors::new(&lab);
        let sample = ProcessSample { pid: child.id(), ..ProcessSample::default() };
        survivors.hear(&Event::new(SystemClock.now(), Source::Host, Body::ProcessSample(sample)));
        survivors.look();
        // It starts, and that is what the cut was waiting for.
        drop(child.stdin.take());
        let until = Instant::now() + Duration::from_secs(20);
        while !file.exists() {
            assert!(Instant::now() < until, "it never started");
            std::thread::sleep(Duration::from_millis(1));
        }
        // The look finds it. That Claude Code stands still for it is not seen here, because this one only waits by then.
        assert!(survivors.cut());
        let other = Pid::from_raw(std::fs::read_to_string(file).unwrap().trim().parse().unwrap()).unwrap();
        child.wait().unwrap();
        std::thread::sleep(LOOK * 3);
        assert!(rustix::process::test_kill_process(other).is_ok(), "it did not stay");
        assert_eq!(survivors.end(), 1);
    }
}
