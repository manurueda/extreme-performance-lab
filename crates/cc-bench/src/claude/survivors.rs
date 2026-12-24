//! Whoever Claude Code started and left behind, also outside of its group of processes.

use cc_host::TreeSampler;
use lab_core::event::{Body, Event};
use rustix::process::{Pid, Signal, kill_process, kill_process_group};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

/// How often we look at who there is.
const LOOK: Duration = Duration::from_millis(250);

/// Follows a program and all that it starts, to end whoever is left at the end.
#[derive(Debug)]
pub struct Survivors {
    say: Mutex<Option<Sender<u32>>>,
    thread: Mutex<Option<JoinHandle<Vec<u32>>>>,
    /// Zero until somebody has looked at the program.
    pid: AtomicU32,
    /// Whether those who are left go on until [`Survivors::end`].
    stay: Arc<AtomicBool>,
}

impl Survivors {
    /// Waits to hear which program it is.
    pub fn new() -> Self {
        let (say, hear) = channel::<u32>();
        let stay = Arc::new(AtomicBool::new(false));
        let may_stay = stay.clone();
        let thread = std::thread::spawn(move || {
            let Ok(pid) = hear.recv() else { return Vec::new() };
            let mut tree = TreeSampler::new("claude", pid);
            loop {
                tree.sample();
                // Not later: whoever is left can hold the output of the program open, and then nobody knows that all of
                // it was read.
                let has_ended = !tree.pids().contains(&pid);
                if (has_ended && !may_stay.load(Ordering::SeqCst))
                    || hear.recv_timeout(LOOK) == Err(RecvTimeoutError::Disconnected)
                {
                    return end(&mut tree);
                }
            }
        });
        Self { say: Mutex::new(Some(say)), thread: Mutex::new(Some(thread)), pid: AtomicU32::new(0), stay }
    }

    /// The first time that somebody has looked at the program, its number is there.
    pub fn hear(&self, event: &Event) {
        let Body::ProcessSample(sample) = &event.body else { return };
        self.pid.store(sample.pid, Ordering::SeqCst);
        if let Some(say) = &*self.say.lock().unwrap_or_else(PoisonError::into_inner) {
            let _ = say.send(sample.pid);
        }
    }

    /// Kills the program and its group at once, as when the power goes, and lets whoever has a group of their own go on
    /// until [`Survivors::end`]. Only for somebody who knows that nobody has taken note yet of the end of the program:
    /// until then its number is its own. Says whether it was there.
    pub fn cut(&self) -> bool {
        let pid = i32::try_from(self.pid.load(Ordering::SeqCst)).ok().and_then(Pid::from_raw);
        let Some(pid) = pid else { return false };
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

    #[test]
    fn a_program_that_left_its_group_is_ended_too() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("pid");
        // With job control each program of the background has a group of its own.
        let script = format!("set -m; sleep 600 & echo $! > '{}'; sleep 1", file.display());
        let mut command = Command::new("bash");
        let mut child = command.args(["-c", &script]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        let survivors = Survivors::new();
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
        assert_eq!(Survivors::new().end(), 0);
        assert!(!Survivors::new().cut());
    }

    #[test]
    fn a_cut_leaves_who_has_a_group_of_its_own_until_the_end() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("pid");
        let script = format!("set -m; sleep 600 & echo $! > '{0}.new'; mv '{0}.new' '{0}'; wait", file.display());
        let mut command = Command::new("bash");
        command.args(["-c", &script]).stdout(Stdio::null()).stderr(Stdio::null());
        let mut child = std::os::unix::process::CommandExt::process_group(&mut command, 0).spawn().unwrap();
        let survivors = Survivors::new();
        let sample = ProcessSample { pid: child.id(), ..ProcessSample::default() };
        let until = Instant::now() + Duration::from_secs(20);
        while !file.exists() {
            assert!(Instant::now() < until, "it never started");
            std::thread::sleep(Duration::from_millis(5));
        }
        survivors.hear(&Event::new(SystemClock.now(), Source::Host, Body::ProcessSample(sample)));
        let other = Pid::from_raw(std::fs::read_to_string(file).unwrap().trim().parse().unwrap()).unwrap();
        // It has to have been seen before nobody is there to say whose it is.
        std::thread::sleep(LOOK * 2);
        assert!(survivors.cut());
        child.wait().unwrap();
        std::thread::sleep(LOOK * 3);
        assert!(rustix::process::test_kill_process(other).is_ok(), "it did not stay");
        assert_eq!(survivors.end(), 1);
    }
}
