//! Ctrl-C, and whoever tells us to end.
//!
//! What we start is in groups of its own, so the Ctrl-C of a terminal reaches us and not it. Everybody here who waits
//! for something also looks at a [`Stop`], ends what was running, and writes down that it was stopped.

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// Somebody pressed Ctrl-C, or told us to end. A signal can come at any moment, so it is only a flag.
static SIGNALLED: AtomicBool = AtomicBool::new(false);

/// Whether to go on.
#[derive(Debug, Clone, Default)]
pub struct Stop {
    asked: Arc<AtomicBool>,
    signals: bool,
    /// Why what runs now has to end, and nothing more than that.
    enough: Arc<Mutex<Option<String>>>,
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
        Ok(Self { signals: true, ..Self::default() })
    }

    /// Asks everybody who looks at this one to stop.
    pub fn ask(&self) {
        self.asked.store(true, Ordering::SeqCst);
    }

    /// Asks what runs now to stop, for this reason. Whoever started it calls [`Stop::over`] when it has ended, and goes on
    /// with something else.
    pub fn enough(&self, why: String) {
        *self.why() = Some(why);
    }

    /// Why only what ran had to stop, if that was so. From here on nobody asks for it any more.
    pub fn over(&self) -> Option<String> {
        self.why().take()
    }

    fn why(&self) -> MutexGuard<'_, Option<String>> {
        self.enough.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Whether somebody has asked.
    pub fn asked(&self) -> bool {
        let all = self.asked.load(Ordering::SeqCst) || self.signals && SIGNALLED.load(Ordering::SeqCst);
        all || self.why().is_some()
    }
}

extern "C" fn heard(signal: libc::c_int) {
    SIGNALLED.store(true, Ordering::SeqCst);
    // Whoever waits there for a window to open looks at its own.
    cc_term::signals::tell(signal);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_runs_now_can_stop_without_all_the_rest() {
        let stop = Stop::default();
        let other = stop.clone();
        other.enough("the machine is full".to_owned());
        assert!(stop.asked());
        assert_eq!((stop.over().as_deref(), stop.over(), stop.asked()), (Some("the machine is full"), None, false));
        // Whoever wants everything to stop is still heard.
        other.ask();
        other.enough("the machine is full".to_owned());
        assert!(stop.over().is_some() && stop.asked());
    }
}
