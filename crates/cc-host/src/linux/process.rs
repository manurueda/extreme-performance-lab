//! Processes, as `/proc` tells them.

use super::parse::{self, field};
use super::text;
use crate::tree::{Process, Usage};
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;

/// Whether what a process read and wrote is added to its parent when it ends. The kernel does it, in the same numbers.
pub(crate) const WAITED_IO: bool = true;

fn stat(pid: u32) -> Option<parse::Stat> {
    parse::process(&text(format!("/proc/{pid}/stat"))?)
}

/// Everybody who is there now.
pub(crate) fn processes() -> Vec<Process> {
    let entries = std::fs::read_dir("/proc").into_iter().flatten();
    entries
        .filter_map(|entry| {
            let pid = entry.ok()?.file_name().to_str()?.parse().ok()?;
            let stat = stat(pid)?;
            let ended = matches!(stat.state, 'Z' | 'X');
            Some(Process { pid, parent: stat.parent, group: stat.group, ended, name: stat.name })
        })
        .collect()
}

/// When it started, to tell it from another one with the same number.
pub(crate) fn start(pid: u32) -> Option<u64> {
    Some(stat(pid)?.start)
}

/// The file that it runs. Only for the owner of the process.
pub(crate) fn file(pid: u32) -> Option<PathBuf> {
    std::fs::read_link(format!("/proc/{pid}/exe")).ok().map(without_mark)
}

/// The kernel adds a word to the path of a file that is not there any more, as when a build writes a new one.
fn without_mark(path: PathBuf) -> PathBuf {
    match path.as_os_str().as_bytes().strip_suffix(b" (deleted)") {
        Some(path) => OsStr::from_bytes(path).into(),
        None => path,
    }
}

/// What it has used since it started.
pub(crate) fn usage(pid: u32) -> Option<Usage> {
    let stat = stat(pid)?;
    let tick = 1_000_000_000 / rustix::param::clock_ticks_per_second().max(1);
    let rss = stat.rss_pages * rustix::param::page_size() as u64;
    // These two are only for the owner of the process.
    let io = text(format!("/proc/{pid}/io"));
    let shares = text(format!("/proc/{pid}/smaps_rollup"));
    Some(Usage {
        cpu_ns: Some((stat.ticks + stat.waited_ticks) * tick),
        waited_cpu_ns: Some(stat.waited_ticks * tick),
        rss: Some(rss),
        // A page that three have counts a third for each one, so that they can be added up.
        footprint: shares.and_then(|all| parse::meminfo(&all, "Pss")),
        read: io.as_deref().and_then(|all| field(all, "read_bytes")),
        written: io.as_deref().and_then(|all| field(all, "write_bytes")),
        energy_nj: None,
        faults: Some(stat.faults + stat.waited_faults),
        waited_faults: Some(stat.waited_faults),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_was_replaced_is_called_as_before() {
        assert_eq!(without_mark("/t/deps/a-0a1b (deleted)".into()), PathBuf::from("/t/deps/a-0a1b"));
        assert_eq!(without_mark("/t/deps/a-0a1b".into()), PathBuf::from("/t/deps/a-0a1b"));
    }

    #[test]
    fn we_are_there_and_our_parent_too() {
        let all = processes();
        let us = all.iter().find(|one| one.pid == std::process::id()).unwrap();
        assert_eq!(us.parent, std::os::unix::process::parent_id());
        assert!(usage(us.pid).unwrap().rss.unwrap() > 0);
        assert!(usage(us.pid).unwrap().footprint.unwrap() > 0);
        assert!(usage(4_000_000_000).is_none());
        assert_eq!(file(us.pid), std::env::current_exe().ok());
    }
}
