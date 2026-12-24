//! Puts what every source of a run says into one file.

use lab_core::event::Event;
use lab_core::{Error, HostId, RunId, jsonl};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

/// Writes events, and puts in each one the names that its source does not know: the run and the computer.
///
/// Hooks are other programs, and write in the same file by themselves: whole lines, added at its end.
pub struct Recorder {
    writer: Mutex<jsonl::Writer>,
    path: PathBuf,
    run_id: Option<RunId>,
    host_id: Option<HostId>,
    written: AtomicU64,
    listener: Option<Listener>,
}

/// Somebody who hears each event when it is written.
type Listener = Box<dyn Fn(&Event) + Send + Sync>;

impl std::fmt::Debug for Recorder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Recorder").field("path", &self.path).field("run_id", &self.run_id).finish_non_exhaustive()
    }
}

impl Recorder {
    /// Adds to this file, or makes it.
    pub fn open(path: impl Into<PathBuf>, run_id: Option<RunId>, host_id: Option<HostId>) -> Result<Self, Error> {
        let path = path.into();
        let writer = Mutex::new(jsonl::Writer::open(&path)?);
        Ok(Self { writer, path, run_id, host_id, written: AtomicU64::new(0), listener: None })
    }

    /// Tells this to somebody too, each event as soon as it is written. It has to be quick, because whoever writes waits
    /// for it: to do more, send it through a channel. What hooks write does not come by here.
    pub fn listen(mut self, listener: impl Fn(&Event) + Send + Sync + 'static) -> Self {
        self.listener = Some(Box::new(listener));
        self
    }

    /// Writes one.
    pub fn record(&self, event: Event) -> Result<(), Error> {
        self.record_all([event])
    }

    /// Writes all of these.
    pub fn record_all(&self, events: impl IntoIterator<Item = Event>) -> Result<(), Error> {
        let mut writer = self.writer.lock().unwrap_or_else(PoisonError::into_inner);
        for mut event in events {
            if event.run_id.is_none() {
                event.run_id.clone_from(&self.run_id);
            }
            if event.host_id.is_none() {
                event.host_id.clone_from(&self.host_id);
            }
            writer.write(&event)?;
            if let Some(listener) = &self.listener {
                listener(&event);
            }
            self.written.fetch_add(1, Ordering::Relaxed);
        }
        Ok(())
    }

    /// How many it has written.
    pub fn written(&self) -> u64 {
        self.written.load(Ordering::Relaxed)
    }

    /// The file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The run.
    pub fn run_id(&self) -> Option<&RunId> {
        self.run_id.as_ref()
    }

    /// The computer.
    pub fn host_id(&self) -> Option<&HostId> {
        self.host_id.as_ref()
    }
}
