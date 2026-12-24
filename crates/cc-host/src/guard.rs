//! What we start does not outlive us.
//!
//! Each command that we measure is in a group of processes of its own, so Ctrl-C reaches us and not it. A program that
//! calls [`install`] at its beginning ends those groups when it is told to end. If somebody ends it with `SIGKILL`
//! nobody can do anything, except on Linux, where the kernel ends the first process of the group.

use std::io;
use std::sync::atomic::{AtomicI32, Ordering};

/// The groups that are running. A signal can come at any moment, so there are no locks here, only numbers.
static GROUPS: [AtomicI32; 128] = [const { AtomicI32::new(0) }; 128];

/// Ends every command that we have started when this program gets `SIGINT`, `SIGTERM` or `SIGHUP`, and then ends it with
/// 128 plus the signal, which for Ctrl-C is 130.
pub fn install() -> io::Result<()> {
    for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
        // SAFETY: it is made of numbers and a set of signals, and all of it can be zero.
        let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
        action.sa_sigaction = end as extern "C" fn(libc::c_int) as libc::sighandler_t;
        // SAFETY: `end` takes what a handler without `SA_SIGINFO` gets, and only calls what may be called from one.
        if unsafe { libc::sigaction(signal, &action, std::ptr::null_mut()) } != 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

/// What happens then. Here only `kill` and `_exit`, which may be called from a handler.
extern "C" fn end(signal: libc::c_int) {
    for group in &GROUPS {
        let group = group.load(Ordering::SeqCst);
        if group > 1 {
            // SAFETY: it takes two numbers. The group is there while its number is in the list.
            unsafe { libc::kill(-group, libc::SIGKILL) };
        }
    }
    // SAFETY: it does not come back, and does not touch anything of this program.
    unsafe { libc::_exit(128 + signal) }
}

/// A group of processes that is running. It leaves the list when this goes.
#[derive(Debug)]
pub(crate) struct Group {
    place: usize,
    number: i32,
}

impl Group {
    /// The group whose first process has this number.
    pub(crate) fn enter(pid: u32) -> io::Result<Self> {
        let number = i32::try_from(pid).map_err(io::Error::other)?;
        let free = |place: &AtomicI32| place.compare_exchange(0, number, Ordering::SeqCst, Ordering::SeqCst).is_ok();
        match GROUPS.iter().position(free) {
            Some(place) => Ok(Self { place, number }),
            None => Err(io::Error::other("128 commands are running already")),
        }
    }

    /// Ends all of it now. Only while nobody has waited for its first process: after that, its number can be of others.
    pub(crate) fn kill(&self) {
        // SAFETY: it takes two numbers.
        unsafe { libc::kill(-self.number, libc::SIGKILL) };
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        GROUPS[self.place].store(0, Ordering::SeqCst);
    }
}
