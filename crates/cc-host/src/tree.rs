//! How one program is, with all that it has started.
//!
//! Processes come and go between one look and the next, and what the ended ones used must not be lost or counted twice.
//! The system helps with some of it: when a parent waits for a child, the time of the child is added to the parent. So
//! for each process that is gone we look for the nearest one above that is still there. If what was added to it covers
//! what we had seen, there is nothing to do, and if not, we keep the rest ourselves. What the system does not add to
//! anybody, such as the energy, we always keep: then what was used between our last look and the end is missing, and so
//! are processes that began and ended between two looks. It is never more than what was used.

use crate::sys;
use lab_core::event::ProcessSample;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Somebody who is there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Process {
    pub pid: u32,
    pub parent: u32,
    pub group: u32,
    /// It has ended and nobody has waited for it yet.
    pub ended: bool,
    pub name: String,
}

/// What a process has used since it started. What the system does not say, or says only to its owner, is not there.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Usage {
    /// Its own, and of those that it waited for.
    pub cpu_ns: Option<u64>,
    /// The part of those that it waited for.
    pub waited_cpu_ns: Option<u64>,
    pub rss: Option<u64>,
    pub footprint: Option<u64>,
    pub read: Option<u64>,
    pub written: Option<u64>,
    pub energy_nj: Option<u64>,
    pub faults: Option<u64>,
    /// The part of those that it waited for, if the system adds them.
    pub waited_faults: Option<u64>,
}

/// Where the processes come from. The real ones, or those of a test.
pub(crate) trait Table {
    fn processes(&self) -> Vec<Process>;
    fn start(&self, pid: u32) -> Option<u64>;
    fn usage(&self, pid: u32) -> Option<Usage>;
    /// Whether what a process read and wrote is added to its parent when it ends.
    fn waited_io(&self) -> bool;
}

/// Those of this machine.
#[derive(Debug, Clone, Copy)]
pub(crate) struct System;

impl Table for System {
    fn processes(&self) -> Vec<Process> {
        sys::processes()
    }

    fn start(&self, pid: u32) -> Option<u64> {
        sys::start(pid)
    }

    fn usage(&self, pid: u32) -> Option<Usage> {
        sys::usage(pid)
    }

    fn waited_io(&self) -> bool {
        sys::WAITED_IO
    }
}

/// One process, that nobody mistakes for a later one with the same number. It can be written down.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Who {
    /// Its number.
    pub pid: u32,
    /// When it began, as the system counts it.
    began: u64,
    /// In which start of the machine.
    boot: String,
}

impl Who {
    /// The one that has this number now. Nothing if there is none, or if this system does not say enough to know it again.
    pub fn now(pid: u32) -> Option<Self> {
        Some(Self { pid, began: sys::start(pid)?, boot: crate::boot_id()? })
    }

    /// Whether it is still there.
    pub fn is_there(&self) -> bool {
        Self::now(self.pid).as_ref() == Some(self)
    }
}

/// Follows a program and all that it has started, also what has lost its parent, once it has seen it.
#[derive(Debug)]
pub struct TreeSampler {
    label: String,
    root: u32,
    /// Whether the program was the first one of its group, so that all of the group is of it.
    leads: bool,
    known: BTreeMap<u32, Seen>,
    /// What the ended ones used and nobody that is there has counted.
    gone: Totals,
    /// The last answer. The next one is never less.
    last: Totals,
}

/// How a process was the last time that we saw it.
#[derive(Debug, Clone, Copy)]
struct Seen {
    start: Option<u64>,
    parent: u32,
    ended: bool,
    usage: Usage,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Totals {
    cpu_ns: Option<u64>,
    read: Option<u64>,
    written: Option<u64>,
    energy_nj: Option<u64>,
    faults: Option<u64>,
}

impl TreeSampler {
    /// Follows the process with this number. `label` is what it is for us, such as `claude`.
    pub fn new(label: impl Into<String>, pid: u32) -> Self {
        Self::of(&System, label.into(), pid)
    }

    fn of(table: &impl Table, label: String, root: u32) -> Self {
        let mut tree = Self {
            label,
            root,
            leads: table.processes().iter().any(|one| one.pid == root && one.group == root),
            known: BTreeMap::new(),
            gone: Totals::default(),
            last: Totals::default(),
        };
        if let Some(start) = table.start(root) {
            let seen = Seen { start: Some(start), parent: 0, ended: false, usage: Usage::default() };
            tree.known.insert(root, seen);
        }
        tree
    }

    /// How it is now, and what it has used since it started. When all have ended, `processes` is zero and the rest is
    /// what they used.
    pub fn sample(&mut self) -> ProcessSample {
        self.sample_from(&System)
    }

    /// The numbers of the processes that were there the last time.
    pub fn pids(&self) -> Vec<u32> {
        self.known.iter().filter(|(_, seen)| !seen.ended).map(|(pid, _)| *pid).collect()
    }

    /// The same ones, to know them again later. Nothing if this system does not say enough for that.
    pub fn who(&self) -> Vec<Who> {
        let Some(boot) = crate::boot_id() else { return Vec::new() };
        let there = self.known.iter().filter(|(_, seen)| !seen.ended);
        there.filter_map(|(pid, seen)| Some(Who { pid: *pid, began: seen.start?, boot: boot.clone() })).collect()
    }

    fn sample_from(&mut self, table: &impl Table) -> ProcessSample {
        // Between the list and the last reading somebody may end, and be in their parent and in our list. So we look
        // again until nobody has moved. A tree that never rests gets the last look.
        let mut now = self.look(table);
        for _ in 0..3 {
            let there: BTreeSet<u32> = table.processes().iter().map(|one| one.pid).collect();
            if now.whole && now.seen.keys().all(|pid| there.contains(pid)) {
                break;
            }
            now = self.look(table);
        }
        self.settle(&now.seen, table.waited_io());

        let there = || now.seen.values().filter(|seen| !seen.ended);
        let sum = |of: fn(&Usage) -> Option<u64>| add(there().map(|seen| of(&seen.usage)));
        let all = |of: fn(&Usage) -> Option<u64>| add(now.seen.values().map(|seen| of(&seen.usage)));
        let more = |now: Option<u64>, gone: Option<u64>, last: Option<u64>| add([now, gone]).max(last);
        self.last = Totals {
            cpu_ns: more(all(|usage| usage.cpu_ns), self.gone.cpu_ns, self.last.cpu_ns),
            read: more(all(|usage| usage.read), self.gone.read, self.last.read),
            written: more(all(|usage| usage.written), self.gone.written, self.last.written),
            energy_nj: more(all(|usage| usage.energy_nj), self.gone.energy_nj, self.last.energy_nj),
            faults: more(all(|usage| usage.faults), self.gone.faults, self.last.faults),
        };
        let sample = ProcessSample {
            label: self.label.clone(),
            pid: self.root,
            processes: u32::try_from(there().count()).unwrap_or(u32::MAX),
            cpu_ms: self.last.cpu_ns.map(|nanos| nanos as f64 / 1e6),
            rss_bytes: sum(|usage| usage.rss),
            footprint_bytes: sum(|usage| usage.footprint),
            disk_read_bytes: self.last.read,
            disk_written_bytes: self.last.written,
            energy_mj: self.last.energy_nj.map(|nanos| nanos as f64 / 1e6),
            page_faults: self.last.faults,
        };
        self.known = now.seen;
        sample
    }

    /// Who is of the program now, and what each one has used.
    fn look(&self, table: &impl Table) -> Look {
        let processes = table.processes();
        let by_pid: BTreeMap<u32, &Process> = processes.iter().map(|one| (one.pid, one)).collect();
        let mut children: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for one in &processes {
            children.entry(one.parent).or_default().push(one.pid);
        }
        // Those that we knew and are still the same, not others that have their number now.
        let mut next: Vec<u32> = self
            .known
            .iter()
            .filter(|(pid, seen)| by_pid.contains_key(pid) && table.start(**pid) == seen.start)
            .map(|(pid, _)| *pid)
            .collect();
        // Those of its group, even if we never saw who started them. While one of them is there, nobody else can get
        // the number of the group.
        if self.leads && !next.is_empty() {
            next.extend(processes.iter().filter(|one| one.group == self.root).map(|one| one.pid));
        }
        let mut members = BTreeSet::new();
        while let Some(pid) = next.pop() {
            if members.insert(pid) {
                next.extend(children.get(&pid).into_iter().flatten());
            }
        }
        let mut look = Look { seen: BTreeMap::new(), whole: true };
        for pid in members {
            let Some(process) = by_pid.get(&pid) else { continue };
            let before = self.known.get(&pid);
            let start = match before {
                Some(seen) => seen.start,
                None => table.start(pid),
            };
            let usage = table.usage(pid);
            // It is there and does not say it: it is of somebody else. If it is not there, we have to look again.
            look.whole &= usage.is_some() || table.start(pid).is_none() == start.is_none();
            let usage = usage.unwrap_or_default().or(before.map(|seen| seen.usage).unwrap_or_default());
            look.seen.insert(pid, Seen { start, parent: process.parent, ended: process.ended, usage });
        }
        look
    }

    /// Keeps what those that are gone used, unless it is already in somebody that is there.
    fn settle(&mut self, now: &BTreeMap<u32, Seen>, waited_io: bool) {
        let mut cpu: BTreeMap<u32, u64> = BTreeMap::new();
        let mut faults: BTreeMap<u32, u64> = BTreeMap::new();
        for (pid, seen) in &self.known {
            if now.get(pid).is_some_and(|other| other.start == seen.start) {
                continue;
            }
            let heir = self.heir(*pid, now);
            let usage = seen.usage;
            keep(&mut self.gone.energy_nj, usage.energy_nj);
            if heir.is_none() || !waited_io {
                keep(&mut self.gone.read, usage.read);
                keep(&mut self.gone.written, usage.written);
            }
            match (heir, usage.waited_faults) {
                (Some(heir), Some(_)) => *faults.entry(heir).or_default() += usage.faults.unwrap_or(0),
                _ => keep(&mut self.gone.faults, usage.faults),
            }
            match (heir, usage.waited_cpu_ns) {
                (Some(heir), Some(_)) => *cpu.entry(heir).or_default() += usage.cpu_ns.unwrap_or(0),
                _ => keep(&mut self.gone.cpu_ns, usage.cpu_ns),
            }
        }
        let added = |heir: &u32, of: fn(&Usage) -> Option<u64>| {
            let before = self.known.get(heir).and_then(|seen| of(&seen.usage)).unwrap_or(0);
            now.get(heir).and_then(|seen| of(&seen.usage)).unwrap_or(0).saturating_sub(before)
        };
        let missing = |all: &BTreeMap<u32, u64>, of: fn(&Usage) -> Option<u64>| -> Option<u64> {
            add(all.iter().map(|(heir, used)| Some(used.saturating_sub(added(heir, of)))))
        };
        let (cpu, faults) = (missing(&cpu, |usage| usage.waited_cpu_ns), missing(&faults, |usage| usage.waited_faults));
        keep(&mut self.gone.cpu_ns, cpu);
        keep(&mut self.gone.faults, faults);
    }

    /// The nearest one above that is still there, which is who can have waited for it, or for whoever waited for it.
    fn heir(&self, pid: u32, now: &BTreeMap<u32, Seen>) -> Option<u32> {
        let mut parent = self.known.get(&pid)?.parent;
        // Nobody is above themselves, but a list that is read bit by bit could say so.
        for _ in 0..self.known.len() {
            let seen = self.known.get(&parent)?;
            if now.get(&parent).is_some_and(|other| other.start == seen.start) {
                return Some(parent);
            }
            parent = seen.parent;
        }
        None
    }
}

struct Look {
    seen: BTreeMap<u32, Seen>,
    /// Whether everybody was there to be read.
    whole: bool,
}

impl Usage {
    /// What it says now, and where it does not say anything, what it said before.
    fn or(self, before: Usage) -> Usage {
        Usage {
            cpu_ns: self.cpu_ns.or(before.cpu_ns),
            waited_cpu_ns: self.waited_cpu_ns.or(before.waited_cpu_ns),
            rss: self.rss,
            footprint: self.footprint,
            read: self.read.or(before.read),
            written: self.written.or(before.written),
            energy_nj: self.energy_nj.or(before.energy_nj),
            faults: self.faults.or(before.faults),
            waited_faults: self.waited_faults.or(before.waited_faults),
        }
    }
}

/// The sum of what is known. Nothing if nothing is.
fn add(all: impl IntoIterator<Item = Option<u64>>) -> Option<u64> {
    all.into_iter().flatten().reduce(u64::saturating_add)
}

fn keep(sum: &mut Option<u64>, more: Option<u64>) {
    *sum = add([*sum, more]);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Processes that a test makes up: parent, group, start and usage of each one.
    #[derive(Default)]
    struct Fake {
        all: BTreeMap<u32, (u32, u32, u64, Usage)>,
        waited_io: bool,
    }

    impl Table for Fake {
        fn processes(&self) -> Vec<Process> {
            let one = |(pid, (parent, group, _, _)): (&u32, &(u32, u32, u64, Usage))| Process {
                pid: *pid,
                parent: *parent,
                group: *group,
                ended: false,
                name: String::new(),
            };
            self.all.iter().map(one).collect()
        }

        fn start(&self, pid: u32) -> Option<u64> {
            self.all.get(&pid).map(|one| one.2)
        }

        fn usage(&self, pid: u32) -> Option<Usage> {
            self.all.get(&pid).map(|one| one.3)
        }

        fn waited_io(&self) -> bool {
            self.waited_io
        }
    }

    impl Fake {
        /// A process that has used `own` milliseconds, and those that it waited for `waited`.
        fn set(&mut self, pid: u32, parent: u32, own: u64, waited: u64) {
            let usage = Usage {
                cpu_ns: Some((own + waited) * 1_000_000),
                waited_cpu_ns: Some(waited * 1_000_000),
                rss: Some(10),
                energy_nj: Some(own * 1_000_000),
                read: Some(own),
                ..Default::default()
            };
            self.all.insert(pid, (parent, 1, 1000 + u64::from(pid), usage));
        }
    }

    fn cpu(tree: &mut TreeSampler, table: &Fake) -> f64 {
        tree.sample_from(table).cpu_ms.unwrap()
    }

    #[test]
    fn what_the_parent_has_counted_is_not_counted_again() {
        let mut table = Fake::default();
        table.set(10, 1, 100, 0);
        table.set(11, 10, 50, 0);
        table.set(12, 11, 7, 0);
        table.set(99, 1, 9999, 0);
        let mut tree = TreeSampler::of(&table, "x".into(), 10);
        let first = tree.sample_from(&table);
        assert_eq!((first.processes, first.cpu_ms, first.rss_bytes), (3, Some(157.0), Some(30)));
        // 12 ends and 11 waits for it, 11 ends and 10 waits for it, all between two looks. 11 worked 3 more.
        table.all.remove(&12);
        table.all.remove(&11);
        table.set(10, 1, 100, 60);
        let second = tree.sample_from(&table);
        assert_eq!((second.processes, second.cpu_ms), (1, Some(160.0)));
        // Nobody adds up energy for us, so what we had seen stays.
        assert_eq!(second.energy_mj, Some(157.0));
    }

    #[test]
    fn what_nobody_has_counted_is_kept() {
        let mut table = Fake::default();
        table.set(10, 1, 100, 0);
        table.set(11, 10, 50, 0);
        table.set(12, 11, 7, 0);
        let mut tree = TreeSampler::of(&table, "x".into(), 10);
        assert_eq!(cpu(&mut tree, &table), 157.0);
        // 11 ends without waiting for 12, and 10 does not wait for 11 as a parent that ignores its children.
        table.all.remove(&11);
        table.set(12, 1, 8, 0);
        assert_eq!(cpu(&mut tree, &table), 158.0);
        // The orphan ends, and somebody outside waits for it.
        table.all.remove(&12);
        assert_eq!(cpu(&mut tree, &table), 158.0);
        // The program ends.
        table.all.clear();
        let last = tree.sample_from(&table);
        assert_eq!((last.processes, last.cpu_ms, last.rss_bytes), (0, Some(158.0), None));
        assert_eq!(cpu(&mut tree, &table), 158.0);
    }

    #[test]
    fn another_process_with_the_same_number_is_another_one() {
        let mut table = Fake::default();
        table.set(10, 1, 100, 0);
        table.set(11, 10, 50, 0);
        let mut tree = TreeSampler::of(&table, "x".into(), 10);
        tree.sample_from(&table);
        table.set(10, 1, 100, 50);
        table.set(11, 1, 7000, 0);
        table.all.get_mut(&11).unwrap().2 = 5;
        let sample = tree.sample_from(&table);
        assert_eq!((sample.processes, sample.cpu_ms), (1, Some(150.0)));
    }

    #[test]
    fn what_was_read_is_in_the_parent_where_the_system_puts_it_there() {
        for (waited_io, expected) in [(true, 150), (false, 151)] {
            let mut table = Fake { waited_io, ..Default::default() };
            table.set(10, 1, 100, 0);
            table.set(11, 10, 50, 0);
            let mut tree = TreeSampler::of(&table, "x".into(), 10);
            assert_eq!(tree.sample_from(&table).disk_read_bytes, Some(150));
            table.all.remove(&11);
            table.set(10, 1, 101, 50);
            // Where it is not added we keep the 50, and where it is, the parent has at least what we had said.
            assert_eq!(tree.sample_from(&table).disk_read_bytes, Some(expected));
        }
    }

    #[test]
    fn a_circle_has_an_end() {
        let mut table = Fake::default();
        table.set(10, 12, 1, 0);
        table.set(11, 10, 1, 0);
        table.set(12, 11, 1, 0);
        let mut tree = TreeSampler::of(&table, "x".into(), 10);
        assert_eq!(cpu(&mut tree, &table), 3.0);
        table.all.clear();
        assert_eq!(cpu(&mut tree, &table), 3.0);
    }

    #[test]
    fn a_program_that_was_never_there() {
        let mut tree = TreeSampler::new("nobody", 99_999_999);
        let sample = tree.sample();
        assert_eq!((sample.processes, sample.cpu_ms), (0, None));
    }
}
