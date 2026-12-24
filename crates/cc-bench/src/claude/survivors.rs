//! Whoever Claude Code started and left behind, also outside of its group of processes.

use cc_host::TreeSampler;
use lab_core::event::{Body, Event};
use rustix::process::{Pid, Signal, kill_process};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

/// How often we look at who there is.
const LOOK: Duration = Duration::from_millis(250);

/// Follows a program and all that it starts, to end whoever is left at the end.
#[derive(Debug)]
pub struct Survivors {
    say: Mutex<Option<Sender<u32>>>,
    thread: Mutex<Option<JoinHandle<Vec<u32>>>>,
}

impl Survivors {
    /// Waits to hear which program it is.
    pub fn new() -> Self {
        let (say, hear) = channel::<u32>();
        let thread = std::thread::spawn(move || {
            let Ok(pid) = hear.recv() else { return Vec::new() };
            let mut tree = TreeSampler::new("claude", pid);
            loop {
                tree.sample();
                // Not later: whoever is left can hold the output of the program open, and then nobody knows that all of
                // it was read.
                let has_ended = !tree.pids().contains(&pid);
                if has_ended || hear.recv_timeout(LOOK) == Err(RecvTimeoutError::Disconnected) {
                    return end(&mut tree);
                }
            }
        });
        Self { say: Mutex::new(Some(say)), thread: Mutex::new(Some(thread)) }
    }

    /// The first time that somebody has looked at the program, its number is there.
    pub fn hear(&self, event: &Event) {
        if let Body::ProcessSample(sample) = &event.body
            && let Some(say) = &*self.say.lock().unwrap_or_else(PoisonError::into_inner)
        {
            let _ = say.send(sample.pid);
        }
    }

    /// The program has ended. Says how many were still there, once they have been ended.
    pub fn end(&self) -> usize {
        drop(self.say.lock().unwrap_or_else(PoisonError::into_inner).take());
        let thread = self.thread.lock().unwrap_or_else(PoisonError::into_inner).take();
        thread.and_then(|thread| thread.join().ok()).map_or(0, |ended| ended.len())
    }
}

/// Ends all that are there, and looks again: somebody can start another one meanwhile.
fn end(tree: &mut TreeSampler) -> Vec<u32> {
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
    }
}
