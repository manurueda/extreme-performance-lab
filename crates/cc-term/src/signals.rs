//! Ctrl-C and the others: whoever waits wakes up, puts everything back as it was, and then we end.

use crate::pty::timespec;
use rustix::event::{PollFd, PollFlags, poll};
use rustix::fs::{OFlags, fcntl_setfl};
use rustix::io::{FdFlags, fcntl_setfd};
use std::io;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, OwnedFd};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

static STOPPED: AtomicI32 = AtomicI32::new(0);
static RESIZED: AtomicBool = AtomicBool::new(false);
/// Where the handler writes. It is the number of a pipe that is never closed.
static WAKE: AtomicI32 = AtomicI32::new(-1);
static PIPE: OnceLock<(OwnedFd, OwnedFd)> = OnceLock::new();
static ONE: Mutex<()> = Mutex::new(());

#[cfg(target_os = "macos")]
fn errno() -> *mut libc::c_int {
    // SAFETY: it only gives the address of the number of this thread.
    unsafe { libc::__error() }
}

#[cfg(not(target_os = "macos"))]
fn errno() -> *mut libc::c_int {
    // SAFETY: it only gives the address of the number of this thread.
    unsafe { libc::__errno_location() }
}

extern "C" fn caught(signal: libc::c_int) {
    tell(signal);
}

/// The same as if this signal had come here: for a program that has handlers of its own. A handler can call it.
pub fn tell(signal: i32) {
    if signal == libc::SIGWINCH {
        RESIZED.store(true, Ordering::SeqCst);
    } else {
        STOPPED.store(signal, Ordering::SeqCst);
    }
    let errno = errno();
    // SAFETY: `write` can be called from a handler. The pipe is never closed and does not block, and the byte is there.
    // The number of the last error of this thread is left as it was, for whoever we interrupted.
    unsafe {
        let before = *errno;
        libc::write(WAKE.load(Ordering::SeqCst), b"!".as_ptr().cast(), 1);
        *errno = before;
    }
}

/// From here on Ctrl-C, `SIGTERM` and `SIGHUP` do not end this program at once: whoever works has to look at
/// [`stopped`]. The same if the terminal changes its size: see [`take_resized`].
pub fn watch() -> io::Result<()> {
    let _alone = ONE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if PIPE.get().is_some() {
        return Ok(());
    }
    let (read, write) = rustix::pipe::pipe()?;
    for end in [&read, &write] {
        fcntl_setfd(end, FdFlags::CLOEXEC)?;
        fcntl_setfl(end, OFlags::NONBLOCK)?;
    }
    WAKE.store(write.as_raw_fd(), Ordering::SeqCst);
    let _ = PIPE.set((read, write));
    for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP, libc::SIGWINCH] {
        // SAFETY: the struct is numbers and may be zero, and the handler only does what a handler can.
        let failed = unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = caught as extern "C" fn(libc::c_int) as libc::sighandler_t;
            libc::sigemptyset(&raw mut action.sa_mask);
            libc::sigaction(signal, &raw const action, std::ptr::null_mut())
        };
        if failed != 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

/// The signal that asked us to end, if there was one.
pub fn stopped() -> Option<i32> {
    Some(STOPPED.load(Ordering::SeqCst)).filter(|signal| *signal != 0)
}

/// Whether the terminal has changed its size since the last time that somebody asked.
pub fn take_resized() -> bool {
    RESIZED.swap(false, Ordering::SeqCst)
}

/// Something that can be read when a signal has come. Whoever wakes up calls [`forget`].
pub fn waker() -> Option<BorrowedFd<'static>> {
    PIPE.get().map(|(read, _)| read.as_fd())
}

/// Empties what [`waker`] gives.
pub fn forget() {
    let mut waste = [0; 64];
    while let Some(waker) = waker() {
        if !matches!(rustix::io::read(waker, &mut waste), Ok(count) if count > 0) {
            break;
        }
    }
}

/// Waits for so long, or until somebody asks us to end. False: we have to end.
pub fn pause(time: Duration) -> bool {
    let end = Instant::now() + time;
    loop {
        let left = end.saturating_duration_since(Instant::now());
        if stopped().is_some() {
            return false;
        }
        if left.is_zero() {
            return true;
        }
        match waker() {
            Some(waker) => {
                let _ = poll(&mut [PollFd::new(&waker, PollFlags::IN)], Some(&timespec(left)));
                forget();
            }
            None => std::thread::sleep(left),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_signal_wakes_whoever_waits_and_does_not_end_us() {
        watch().unwrap();
        watch().unwrap();
        assert!(pause(Duration::from_millis(5)));
        rustix::process::kill_process(rustix::process::getpid(), rustix::process::Signal::WINCH).unwrap();
        assert!(pause(Duration::from_millis(5)), "a new size is not a reason to end");
        assert!(take_resized());
        assert!(!take_resized());
        rustix::process::kill_process(rustix::process::getpid(), rustix::process::Signal::TERM).unwrap();
        assert!(!pause(Duration::from_secs(60)));
        assert_eq!(stopped(), Some(libc::SIGTERM));
    }
}
