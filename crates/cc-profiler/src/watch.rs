//! Looks at a program and at the machine from time to time.

use crate::recorder::Recorder;
use cc_host::{Sampler, TreeSampler};
use lab_core::event::{Body, Event, Source};
use lab_core::{Clock, SystemClock};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Nobody needs to look more often than this, and it would cost more than what it looks at.
const SHORTEST: Duration = Duration::from_millis(10);

/// A thread that looks. It has its own, so that a machine that is full does not make it late with anything else.
#[derive(Debug)]
pub struct Watcher(Option<(Sender<()>, JoinHandle<()>)>);

/// Something to look at, every so often.
struct Look<T> {
    every: Duration,
    next: Instant,
    at: T,
}

impl<T> Look<T> {
    fn new(every: Duration, at: T) -> Self {
        // The first time at once: whoever compares needs the beginning.
        Self { every: every.max(SHORTEST), next: Instant::now(), at }
    }

    fn is_due(&mut self, now: Instant, last: bool) -> bool {
        if now < self.next && !last {
            return false;
        }
        // If we are late, the ones that were missed are not done all together.
        self.next = (self.next + self.every).max(now);
        true
    }
}

impl Watcher {
    /// Begins to look at the program with this number, and at the machine and its disk with this path.
    pub fn start(
        recorder: Arc<Recorder>,
        program: Option<(Duration, String, u32)>,
        machine: Option<(Duration, PathBuf)>,
    ) -> Self {
        if program.is_none() && machine.is_none() {
            return Self(None);
        }
        let (stop, stopped) = channel::<()>();
        let thread = std::thread::spawn(move || {
            let mut program = program.map(|(every, label, pid)| Look::new(every, TreeSampler::new(label, pid)));
            let mut machine = machine.map(|(every, disk)| Look::new(every, Sampler::new(disk)));
            let mut last = false;
            loop {
                let now = Instant::now();
                let write = |body: Body| {
                    // If the disk is full, whoever writes the other events says so.
                    let _ = recorder.record(Event::new(SystemClock.now(), Source::Host, body));
                };
                if let Some(look) = &mut program
                    && look.is_due(now, last)
                {
                    write(Body::ProcessSample(look.at.sample()));
                }
                if let Some(look) = &mut machine
                    && look.is_due(now, last)
                {
                    write(Body::HostSample(look.at.sample()));
                }
                if last {
                    return;
                }
                let next = [program.as_ref().map(|look| look.next), machine.as_ref().map(|look| look.next)];
                let wait =
                    next.into_iter().flatten().min().map_or(SHORTEST, |next| next.saturating_duration_since(now));
                // Somebody says that it is over, or nobody is there any more. One last look.
                last = stopped.recv_timeout(wait) != Err(RecvTimeoutError::Timeout);
            }
        });
        Self(Some((stop, thread)))
    }

    /// Looks one last time, and stops.
    pub async fn stop(mut self) {
        if let Some((stop, thread)) = self.0.take() {
            drop(stop);
            let _ = tokio::task::spawn_blocking(move || thread.join()).await;
        }
    }
}
