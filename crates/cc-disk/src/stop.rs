//! Ctrl-C, so that whoever is measuring can stop and clean up.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

static STOPPED: AtomicBool = AtomicBool::new(false);

extern "C" fn stop(_: libc::c_int) {
    STOPPED.store(true, Ordering::Relaxed);
}

/// From now on, Ctrl-C and `kill` only raise a flag, and every loop of ours looks at it.
pub fn listen() {
    let handler = stop as extern "C" fn(libc::c_int);
    for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
        // SAFETY: the function lives as long as the program, and all that it does is to store into an atomic, which is
        // allowed inside of a signal.
        unsafe { libc::signal(signal, handler as libc::sighandler_t) };
    }
}

/// Whether somebody wants us to stop.
pub fn asked() -> bool {
    STOPPED.load(Ordering::Relaxed)
}

/// Waits this long, or until somebody wants us to stop.
pub fn wait(time: Duration) {
    let end = Instant::now() + time;
    while !asked() {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return;
        }
        std::thread::sleep(left.min(Duration::from_millis(20)));
    }
}
