//! Ctrl-C, and whoever tells us to end.
//!
//! What we start is in groups of its own, so the Ctrl-C of a terminal reaches us and not it. Everybody here who waits
//! for something also looks at a [`Stop`], ends what was running, and writes down that it was stopped.

use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Somebody pressed Ctrl-C, or told us to end. A signal can come at any moment, so it is only a flag.
static SIGNALLED: AtomicBool = AtomicBool::new(false);

/// Whether to go on.
#[derive(Debug, Clone, Default)]
pub struct Stop {
    asked: Arc<AtomicBool>,
    signals: bool,
}

impl Stop {
    /// Listens to `SIGINT`, `SIGTERM` and `SIGHUP`, for the whole program.
    pub fn on_signals() -> io::Result<Self> {
        for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
            // SAFETY: it is made of numbers and a set of signals, and all of it can be zero.
            let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
            action.sa_sigaction = heard as extern "C" fn(libc::c_int) as libc::sighandler_t;
            // SAFETY: `heard` takes what a handler without `SA_SIGINFO` gets, and only writes to atomics and a pipe.
            if unsafe { libc::sigaction(signal, &action, std::ptr::null_mut()) } != 0 {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(Self { asked: Arc::default(), signals: true })
    }

    /// Asks everybody who looks at this one to stop.
    pub fn ask(&self) {
        self.asked.store(true, Ordering::SeqCst);
    }

    /// Whether somebody has asked.
    pub fn asked(&self) -> bool {
        self.asked.load(Ordering::SeqCst) || self.signals && SIGNALLED.load(Ordering::SeqCst)
    }
}

extern "C" fn heard(signal: libc::c_int) {
    SIGNALLED.store(true, Ordering::SeqCst);
    // Whoever waits there for a window to open looks at its own.
    cc_term::signals::tell(signal);
}
