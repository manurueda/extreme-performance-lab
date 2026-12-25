//! Processes, as `libproc` tells them. It tells all of the user's, and of others only who they are.

use super::mach::nanos;
use crate::tree::{Process, Usage};
use std::ffi::{c_int, c_void};
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;

/// Whether what a process read and wrote is added to its parent when it ends. Not here.
pub(crate) const WAITED_IO: bool = false;

/// `struct rusage_info_v6`: the fourth version, and what came later.
#[repr(C)]
struct Rusage {
    base: libc::rusage_info_v4,
    flags: u64,
    user_performance: u64,
    system_performance: u64,
    instructions_performance: u64,
    cycles_performance: u64,
    energy_nj: u64,
    energy_performance_nj: u64,
    secure: [u64; 2],
    neural_footprint: u64,
    rest: [u64; 11],
}

const _: () = assert!(size_of::<Rusage>() == 464);

/// One of the structs of `proc_pidinfo`. With `zombies`, also of processes that have ended and nobody has waited for.
fn info<T>(pid: u32, flavor: c_int, zombies: bool) -> Option<T> {
    let mut value = std::mem::MaybeUninit::<T>::zeroed();
    let size = size_of::<T>() as c_int;
    let pid = c_int::try_from(pid).ok()?;
    // SAFETY: the kernel writes `size` bytes at most, which is what `value` has.
    let wrote =
        unsafe { libc::proc_pidinfo(pid, flavor, u64::from(zombies), value.as_mut_ptr().cast::<c_void>(), size) };
    // SAFETY: the callers only ask for structs of numbers, for which any bytes are good, and the kernel wrote all.
    (wrote == size).then(|| unsafe { value.assume_init() })
}

/// Everybody who is there now.
pub(crate) fn processes() -> Vec<Process> {
    pids().into_iter().filter_map(process).collect()
}

fn pids() -> Vec<u32> {
    // SAFETY: with nothing to write to, it says how many there are, more or less.
    let about = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
    let mut pids = vec![0_i32; usize::try_from(about).unwrap_or(0) + 256];
    let size = c_int::try_from(size_of_val(pids.as_slice())).unwrap_or(c_int::MAX);
    // SAFETY: it writes `size` bytes at most, which is what `pids` has, and says how many numbers it wrote.
    let count = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast::<c_void>(), size) };
    pids.truncate(usize::try_from(count).unwrap_or(0));
    pids.into_iter().filter_map(|pid| u32::try_from(pid).ok()).filter(|pid| *pid > 0).collect()
}

fn process(pid: u32) -> Option<Process> {
    let short: libc::proc_bsdshortinfo = info(pid, libc::PROC_PIDT_SHORTBSDINFO, true)?;
    Some(Process {
        pid,
        parent: short.pbsi_ppid,
        group: short.pbsi_pgid,
        ended: short.pbsi_status == libc::SZOMB,
        name: super::c_text(&short.pbsi_comm),
    })
}

/// When it started, to tell it from another one with the same number.
pub(crate) fn start(pid: u32) -> Option<u64> {
    let long: libc::proc_bsdinfo = info(pid, libc::PROC_PIDTBSDINFO, true)?;
    Some(long.pbi_start_tvsec.wrapping_mul(1_000_000).wrapping_add(long.pbi_start_tvusec))
}

/// The file that it runs.
pub(crate) fn file(pid: u32) -> Option<PathBuf> {
    let pid = c_int::try_from(pid).ok()?;
    let mut path = vec![0_u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: it writes as many bytes as `path` has at most, and says how many it wrote.
    let wrote = unsafe { libc::proc_pidpath(pid, path.as_mut_ptr().cast::<c_void>(), path.len() as u32) };
    path.truncate(usize::try_from(wrote).ok().filter(|wrote| *wrote > 0)?);
    Some(std::ffi::OsString::from_vec(path).into())
}

fn rusage(pid: u32) -> Option<Rusage> {
    let pid = c_int::try_from(pid).ok()?;
    let mut value = std::mem::MaybeUninit::<Rusage>::zeroed();
    // An older system does not know the sixth version, and the fourth one is the beginning of it.
    for version in [6, libc::RUSAGE_INFO_V4] {
        // SAFETY: whatever the type says, the kernel writes the struct of that version where the pointer points, and
        // `value` has the size of the largest one.
        if unsafe { libc::proc_pid_rusage(pid, version, value.as_mut_ptr().cast()) } == 0 {
            // SAFETY: it is made of numbers. What the kernel did not write is still zero.
            return Some(unsafe { value.assume_init() });
        }
    }
    None
}

/// What it has used since it started. Nothing if it is of somebody else, or is not there any more.
pub(crate) fn usage(pid: u32) -> Option<Usage> {
    let all = rusage(pid)?;
    let base = &all.base;
    let own = nanos(base.ri_user_time.saturating_add(base.ri_system_time));
    let children = nanos(base.ri_child_user_time.saturating_add(base.ri_child_system_time));
    let task: Option<libc::proc_taskinfo> = info(pid, libc::PROC_PIDTASKINFO, false);
    Some(Usage {
        cpu_ns: Some(own.saturating_add(children)),
        waited_cpu_ns: Some(children),
        rss: Some(base.ri_resident_size),
        footprint: Some(base.ri_phys_footprint),
        read: Some(base.ri_diskio_bytesread),
        written: Some(base.ri_diskio_byteswritten),
        // A virtual machine does not know, and says zero.
        energy_nj: (all.energy_nj > 0).then_some(all.energy_nj),
        faults: task.map(|task| u64::from(task.pti_faults as u32)),
        waited_faults: None,
    })
}

/// What only a Mac counts about one process, without its children. It works until somebody waits for it.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Counters {
    pub(crate) instructions: u64,
    pub(crate) cycles: u64,
    pub(crate) energy_nj: u64,
    pub(crate) cpu_ns: u64,
    pub(crate) performance_ns: u64,
}

pub(crate) fn counters(pid: u32) -> Option<Counters> {
    let all = rusage(pid)?;
    Some(Counters {
        instructions: all.base.ri_instructions,
        cycles: all.base.ri_cycles,
        energy_nj: all.energy_nj,
        cpu_ns: nanos(all.base.ri_user_time.saturating_add(all.base.ri_system_time)),
        performance_ns: nanos(all.user_performance.saturating_add(all.system_performance)),
    })
}

/// The memory of a process that is for the Neural Engine.
pub(crate) fn neural_bytes(pid: u32) -> Option<u64> {
    rusage(pid).map(|all| all.neural_footprint)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn we_are_there_and_the_first_one_too() {
        let all = processes();
        let us = all.iter().find(|one| one.pid == std::process::id()).unwrap();
        assert_eq!(us.parent, std::os::unix::process::parent_id());
        assert!(all.iter().any(|one| one.pid == 1), "{}", all.len());
        assert!(start(us.pid).unwrap() > 1_000_000_000_000_000);
        assert!(file(us.pid).unwrap().ends_with(std::env::current_exe().unwrap().file_name().unwrap()));
    }

    #[test]
    fn the_unit_is_the_nanosecond_and_not_the_tick() {
        let began = std::time::Instant::now();
        let mut x = 0_u64;
        while began.elapsed().as_millis() < 200 {
            x = std::hint::black_box(x.wrapping_mul(3).wrapping_add(1));
        }
        // SAFETY: `ours` has the struct that it writes, and it is made of numbers.
        let ours = unsafe {
            let mut ours: libc::rusage = std::mem::zeroed();
            libc::getrusage(libc::RUSAGE_SELF, &mut ours);
            ours
        };
        let micros = |time: libc::timeval| time.tv_sec as u64 * 1_000_000 + time.tv_usec as u64;
        let expected = (micros(ours.ru_utime) + micros(ours.ru_stime)) * 1000;
        let counted = counters(std::process::id()).unwrap();
        assert!(counted.cpu_ns.abs_diff(expected) < expected / 4, "{} {expected}", counted.cpu_ns);
        assert!(counted.performance_ns <= counted.cpu_ns);
    }

    #[test]
    fn nobody_has_this_number() {
        assert!(usage(u32::MAX).is_none());
        assert!(usage(99_999_999).is_none());
    }
}
