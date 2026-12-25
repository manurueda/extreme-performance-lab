//! The programs that run on this computer: whose child each one is, where it was started from, and what it uses.
//!
//! Only what the system tells without root. What it does not tell is `None`, and never a zero.

use rustix::process::{Pid, Signal, kill_process};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// A program that runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Process {
    /// Its number.
    pub pid: Pid,
    /// The number of whoever started it, or of whoever took it in.
    pub parent: Option<Pid>,
}

/// What a program has used.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Usage {
    /// Time of the processor since it started, its own and of the system for it.
    pub cpu: Duration,
    /// Memory that it has now. On a Mac it is its footprint, as Activity Monitor shows. On Linux, its resident set.
    pub memory_bytes: u64,
}

/// Every program that runs now.
pub fn all() -> Vec<Process> {
    system::all()
}

/// The file that this program was started from.
pub fn path(pid: Pid) -> Option<PathBuf> {
    system::path(pid)
}

/// Whether this program was started with these words among its arguments, or in its environment if the system shows that
/// one. Not if it has ended, or if it belongs to somebody else.
pub(crate) fn was_told(pid: Pid, words: &[u8]) -> bool {
    system::told(pid).is_some_and(|told| !words.is_empty() && told.windows(words.len()).any(|part| part == words))
}

/// What this program has used. Nothing if it has ended, or if it belongs to somebody else.
pub fn usage(pid: Pid) -> Option<Usage> {
    system::usage(pid)
}

/// These programs and everything that they started, as far as it still runs under them.
pub fn with_children(roots: &[Pid]) -> BTreeSet<i32> {
    let all = all();
    let mut found: BTreeSet<i32> = roots.iter().map(|pid| pid.as_raw_nonzero().get()).collect();
    loop {
        let before = found.len();
        for one in &all {
            if one.parent.is_some_and(|parent| found.contains(&parent.as_raw_nonzero().get())) {
                found.insert(one.pid.as_raw_nonzero().get());
            }
        }
        if found.len() == before {
            return found;
        }
    }
}

/// What each of these programs has used, by its number. One that is named twice is there once.
pub fn each(pids: impl IntoIterator<Item = Pid>) -> BTreeMap<i32, Usage> {
    pids.into_iter().filter_map(|pid| Some((pid.as_raw_nonzero().get(), usage(pid)?))).collect()
}

/// What these programs have used together. Nothing if none of them says.
pub fn total(pids: impl IntoIterator<Item = Pid>) -> Option<Usage> {
    together(&each(pids))
}

/// The same, of what [`each`] gave.
pub fn together(each: &BTreeMap<i32, Usage>) -> Option<Usage> {
    each.values()
        .copied()
        .reduce(|one, other| Usage { cpu: one.cpu + other.cpu, memory_bytes: one.memory_bytes + other.memory_bytes })
}

/// How much processor they used from one look to another one. All that somebody new has used is from in between. What
/// somebody used who has ended since then nobody can say any more, so it is not in it.
pub fn spent(before: &BTreeMap<i32, Usage>, after: &BTreeMap<i32, Usage>) -> Duration {
    let had = |pid| before.get(pid).map_or(Duration::ZERO, |usage| usage.cpu);
    after.iter().map(|(pid, usage)| usage.cpu.saturating_sub(had(pid))).sum()
}

/// Waits this long until nobody of these is left, asks those that are to end, and after as long again makes them.
pub(crate) fn end(mut who: impl FnMut() -> Vec<Pid>, patience: Duration) {
    let start = Instant::now();
    let mut asked = false;
    loop {
        let left = who();
        let waited = start.elapsed();
        if left.is_empty() || waited > patience * 2 + Duration::from_secs(2) {
            return;
        }
        if waited > patience {
            let how = if waited > patience * 2 { Signal::KILL } else { Signal::TERM };
            if how == Signal::KILL || !asked {
                asked = true;
                for pid in left {
                    // It may have ended meanwhile.
                    let _ = kill_process(pid, how);
                }
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Kills everybody in the session of this leader, whatever group they are in, and looks again until there is nobody new.
/// The leader must not have been waited for, because after that its number can be of somebody else.
pub(crate) fn kill_session(leader: Pid) {
    if session(rustix::process::getpid()) == leader.as_raw_nonzero().get() {
        return;
    }
    let mut killed = BTreeSet::new();
    // Somebody can start another one while we look, so it takes more than one round. Whoever starts them faster than
    // this does not end, and is left when the terminal closes.
    for _ in 0..20 {
        let mut found = false;
        for pid in all().into_iter().map(|one| one.pid).filter(|pid| session(*pid) == leader.as_raw_nonzero().get()) {
            if killed.insert(pid.as_raw_nonzero()) {
                found = true;
                let _ = kill_process(pid, Signal::KILL);
            }
        }
        if !found {
            return;
        }
    }
}

/// The leader of the session of this program. Zero for what the kernel runs by itself, which rustix does not expect, and
/// -1 for who is not there any more.
fn session(pid: Pid) -> i32 {
    // SAFETY: it takes a number and gives another one.
    unsafe { libc::getsid(pid.as_raw_nonzero().get()) }
}

#[cfg(target_os = "macos")]
mod system {
    use super::*;
    use std::os::unix::ffi::OsStringExt;
    use std::sync::LazyLock;

    pub fn all() -> Vec<Process> {
        // With no buffer it says about how many there are. Some more can start until we ask again.
        // SAFETY: a null buffer of size zero is how one asks for the size, and nothing is written.
        let about = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
        let mut pids: Vec<libc::pid_t> = vec![0; usize::try_from(about).unwrap_or(0) + 256];
        let bytes = libc::c_int::try_from(size_of_val(pids.as_slice())).unwrap_or(libc::c_int::MAX);
        // SAFETY: the buffer has `bytes` bytes, is writable, and any bits are a pid_t.
        let count = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), bytes) };
        pids.truncate(usize::try_from(count).unwrap_or(0));
        pids.into_iter().filter_map(Pid::from_raw).map(|pid| Process { pid, parent: parent(pid) }).collect()
    }

    fn parent(pid: Pid) -> Option<Pid> {
        // SAFETY: it is numbers and an array of characters, and all of them may be zero.
        let mut info: libc::proc_bsdshortinfo = unsafe { std::mem::zeroed() };
        let size = size_of_val(&info) as libc::c_int;
        // SAFETY: the buffer is a proc_bsdshortinfo, which is what this flavor writes, and `size` is its size.
        let written = unsafe {
            libc::proc_pidinfo(
                pid.as_raw_nonzero().get(),
                libc::PROC_PIDT_SHORTBSDINFO,
                0,
                (&raw mut info).cast(),
                size,
            )
        };
        (written == size).then(|| Pid::from_raw(info.pbsi_ppid as i32)).flatten()
    }

    pub fn path(pid: Pid) -> Option<PathBuf> {
        let mut text = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
        // SAFETY: the buffer is writable and has the size that we say, which is the one that the call wants.
        let length =
            unsafe { libc::proc_pidpath(pid.as_raw_nonzero().get(), text.as_mut_ptr().cast(), text.len() as u32) };
        text.truncate(usize::try_from(length).ok().filter(|length| *length > 0)?);
        Some(std::ffi::OsString::from_vec(text).into())
    }

    /// How many arguments there are, the program, the arguments and the environment, with zeros between them.
    pub fn told(pid: Pid) -> Option<Vec<u8>> {
        let mut name = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid.as_raw_nonzero().get()];
        let mut ask = |to: *mut libc::c_void, size: &mut usize| {
            // SAFETY: the name has the three numbers that we say, and `to` is null or has room for `size` bytes. With null
            // the system only writes how many there are.
            let failed = unsafe { libc::sysctl(name.as_mut_ptr(), 3, to, size, std::ptr::null_mut(), 0) };
            (failed == 0).then_some(())
        };
        let mut size = 0;
        ask(std::ptr::null_mut(), &mut size)?;
        let mut bytes = vec![0u8; size];
        ask(bytes.as_mut_ptr().cast(), &mut size)?;
        bytes.truncate(size);
        Some(bytes)
    }

    pub fn usage(pid: Pid) -> Option<Usage> {
        // SAFETY: it is only numbers, and all of them may be zero.
        let mut info: libc::rusage_info_v4 = unsafe { std::mem::zeroed() };
        // SAFETY: with this flavor the call writes a rusage_info_v4 where the pointer says, in spite of its type.
        let failed =
            unsafe { libc::proc_pid_rusage(pid.as_raw_nonzero().get(), libc::RUSAGE_INFO_V4, (&raw mut info).cast()) };
        (failed == 0).then(|| Usage {
            cpu: ticks(info.ri_user_time.saturating_add(info.ri_system_time)),
            memory_bytes: info.ri_phys_footprint,
        })
    }

    /// These times are in ticks of the processor's clock, and not in nanoseconds.
    fn ticks(ticks: u64) -> Duration {
        #[repr(C)]
        struct Timebase {
            numer: u32,
            denom: u32,
        }
        unsafe extern "C" {
            // The one of the libc crate is marked as old, in favour of a crate that we do not need for one function.
            fn mach_timebase_info(info: *mut Timebase) -> libc::c_int;
        }
        static BASE: LazyLock<(u32, u32)> = LazyLock::new(|| {
            let mut base = Timebase { numer: 1, denom: 1 };
            // SAFETY: the struct is the one of <mach/mach_time.h>, two 32-bit numbers, and it is writable.
            let failed = unsafe { mach_timebase_info(&raw mut base) };
            if failed == 0 && base.denom > 0 { (base.numer, base.denom) } else { (1, 1) }
        });
        let nanos = u128::from(ticks) * u128::from(BASE.0) / u128::from(BASE.1);
        Duration::from_nanos(u64::try_from(nanos).unwrap_or(u64::MAX))
    }
}

#[cfg(not(target_os = "macos"))]
mod system {
    use super::*;

    pub fn all() -> Vec<Process> {
        let Ok(folder) = std::fs::read_dir("/proc") else { return Vec::new() };
        folder
            .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse().ok().and_then(Pid::from_raw))
            .filter_map(|pid| Some(Process { pid, parent: Pid::from_raw(stat(pid)?.first()?.parse().ok()?) }))
            .collect()
    }

    /// The fields of `/proc/PID/stat` from the fourth one, which is the parent. The second one is a name that can have
    /// spaces and parentheses, so they are counted from the last parenthesis.
    fn stat(pid: Pid) -> Option<Vec<String>> {
        let text = std::fs::read_to_string(format!("/proc/{}/stat", pid.as_raw_nonzero())).ok()?;
        Some(text.rsplit_once(')')?.1.split_ascii_whitespace().skip(1).map(str::to_owned).collect())
    }

    pub fn path(pid: Pid) -> Option<PathBuf> {
        std::fs::read_link(format!("/proc/{}/exe", pid.as_raw_nonzero())).ok()
    }

    /// The arguments, with a zero after each one.
    pub fn told(pid: Pid) -> Option<Vec<u8>> {
        std::fs::read(format!("/proc/{}/cmdline", pid.as_raw_nonzero())).ok()
    }

    pub fn usage(pid: Pid) -> Option<Usage> {
        let fields = stat(pid)?;
        // Counted from 1 as in its manual: 14 and 15 are the time, 24 the memory, and ours begin at 4.
        let number = |field: usize| fields.get(field - 4)?.parse::<u64>().ok();
        // SAFETY: it only reads a number of the system.
        let (tick, page) = unsafe { (libc::sysconf(libc::_SC_CLK_TCK), libc::sysconf(libc::_SC_PAGESIZE)) };
        let per_second = u64::try_from(tick).ok().filter(|tick| *tick > 0)?;
        let ticks = number(14)?.saturating_add(number(15)?);
        let cpu = Duration::from_millis(ticks.saturating_mul(1000) / per_second).max(of_its_threads(pid));
        Some(Usage { cpu, memory_bytes: number(24)?.saturating_mul(u64::try_from(page).ok()?) })
    }

    /// A tick is 10 ms, and tmux can need less for a whole task. This count is in nanoseconds, but it forgets the threads
    /// that have ended.
    fn of_its_threads(pid: Pid) -> Duration {
        let threads = std::fs::read_dir(format!("/proc/{}/task", pid.as_raw_nonzero()));
        let time = |thread: std::fs::DirEntry| {
            let text = std::fs::read_to_string(thread.path().join("schedstat")).ok()?;
            text.split_ascii_whitespace().next()?.parse::<u64>().ok()
        };
        Duration::from_nanos(threads.into_iter().flatten().flatten().filter_map(time).sum())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn we_are_there_with_our_file_and_our_child() {
        let me = rustix::process::getpid();
        let mut child = std::process::Command::new("sleep").arg("60").spawn().unwrap();
        let pid = Pid::from_child(&child);
        let found = with_children(&[me]);
        let (path, usage) = (path(me).unwrap(), usage(me).unwrap());
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(found.contains(&pid.as_raw_nonzero().get()), "{found:?}");
        assert_eq!(path.canonicalize().unwrap(), std::env::current_exe().unwrap().canonicalize().unwrap());
        assert!(usage.memory_bytes > 100_000, "{usage:?}");
        assert_eq!(super::usage(pid), None);
    }

    #[test]
    fn a_program_that_hardly_did_anything_has_used_something() {
        let mut child = std::process::Command::new("cat").stdin(std::process::Stdio::piped()).spawn().unwrap();
        let (pid, start) = (Pid::from_child(&child), std::time::Instant::now());
        // Until it waits for us, the system may not have written it down.
        while usage(pid).unwrap().cpu.is_zero() {
            assert!(start.elapsed() < Duration::from_secs(60));
            std::thread::sleep(Duration::from_millis(5));
        }
        drop(child.stdin.take());
        child.wait().unwrap();
    }

    #[test]
    fn each_program_counts_once_whoever_comes_and_goes() {
        let me = rustix::process::getpid();
        assert_eq!(each([me, me, me]).len(), 1);
        let used = |ms, memory_bytes| Usage { cpu: Duration::from_millis(ms), memory_bytes };
        let before = BTreeMap::from([(1, used(100, 10)), (2, used(5000, 20))]);
        // The second one has ended, and the third one is new.
        let after = BTreeMap::from([(1, used(130, 15)), (3, used(7, 30))]);
        assert_eq!(spent(&before, &after), Duration::from_millis(37));
        assert_eq!(together(&after), Some(used(137, 45)));
        assert_eq!(together(&BTreeMap::new()), None);
    }

    #[test]
    fn time_of_the_processor_is_in_seconds_of_the_clock() {
        // With the wrong unit it is 40 times more or less on a Mac. One thread cannot use more than the clock.
        let me = rustix::process::getpid();
        let (before, start) = (usage(me).unwrap().cpu, std::time::Instant::now());
        let mut work = 0u64;
        while start.elapsed() < Duration::from_millis(400) {
            work = std::hint::black_box(work.wrapping_mul(31).wrapping_add(7));
        }
        let used = usage(me).unwrap().cpu - before;
        assert!(used > Duration::from_millis(40) && used < Duration::from_millis(1600), "{used:?}");
    }
}
