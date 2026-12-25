//! How one program is, with all that it has started.
//!
//! Processes come and go between one look and the next, and what the ended ones used must not be lost or counted twice.
//! The system helps with some of it: when a parent waits for a child, the time of the child is added to the parent. So
//! for each process that is gone we look for the nearest one above that is still there. If what was added to it covers
//! what we had seen, there is nothing to do, and if not, we keep the rest ourselves. What the system does not add to
//! anybody, such as the energy, we always keep: then what was used between our last look and the end is missing, and so
//! are processes that began and ended between two looks. It is never more than what was used.
//!
//! The same time is shared out by program. What a process has used by itself is of its name, as much as we saw of it. What
//! was added to a parent and we had not seen is of nobody that we could name, so it stays apart, with the name of who
//! waited. Both together are always the whole.

use crate::sys;
use lab_core::event::{OTHER_PROGRAMS, ProcessSample, ProgramSample};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// How many programs are told apart. What comes later is of [`OTHER_PROGRAMS`]. A large workspace has more than a hundred
/// programs of tests, and this many are some 20 KB in the last sample, which says all of them.
const PROGRAMS: usize = 256;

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
    /// The file that it runs.
    fn file(&self, pid: u32) -> Option<PathBuf>;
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

    fn file(&self, pid: u32) -> Option<PathBuf> {
        sys::file(pid)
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
    /// Whether the first process only started the program, as Node.js with the Agent SDK does.
    wrapped: bool,
    /// What each program has used until now, in nanoseconds of a processor.
    programs: BTreeMap<Program, Option<u64>>,
    /// What we last said of each one.
    said: BTreeMap<Program, ProgramSample>,
}

/// What tells one program from another.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Program {
    name: Option<String>,
    own: bool,
    branch: Option<String>,
    waited_by: Option<String>,
}

/// Where in the tree a process is.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Place {
    /// It is the program itself.
    Own,
    /// The program itself started a process that was called like this, and it is that one or comes from it.
    Under(String),
    /// Nobody saw that it comes from the program itself.
    Apart,
}

/// How a process was the last time that we saw it.
#[derive(Debug, Clone)]
struct Seen {
    start: Option<u64>,
    parent: u32,
    ended: bool,
    usage: Usage,
    name: String,
    file: Option<PathBuf>,
    place: Place,
}

impl Seen {
    fn program(&self) -> Program {
        Program { name: Some(self.name.clone()), own: self.place == Place::Own, branch: self.branch(), waited_by: None }
    }

    fn branch(&self) -> Option<String> {
        match &self.place {
            Place::Under(name) => Some(name.clone()),
            Place::Own | Place::Apart => None,
        }
    }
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
            wrapped: false,
            programs: BTreeMap::new(),
            said: BTreeMap::new(),
        };
        if let Some(start) = table.start(root) {
            let (usage, name) = (Usage::default(), tree.label.clone());
            let seen = Seen { start: Some(start), parent: 0, ended: false, usage, name, file: None, place: Place::Own };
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
        if now.wrapped && !self.wrapped {
            self.unwrap_programs();
        }
        self.wrapped = now.wrapped;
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
            programs: self.by_program(&now.seen),
        };
        self.known = now.seen;
        sample
    }

    /// The program itself has just come, so until now there was only whoever started it, with what that started. The
    /// old entries stay with nothing, so that they are said again.
    fn unwrap_programs(&mut self) {
        for (one, nanos) in self.programs.clone() {
            let apart = Program { own: false, branch: None, ..one.clone() };
            if apart != one && nanos.is_some() {
                self.programs.insert(one, Some(0));
                self.credit(apart, nanos);
            }
        }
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
        let mut look = Look { seen: BTreeMap::new(), whole: true, wrapped: self.wrapped };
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
            // One that has ended can have lost its file, and on some systems its name.
            let file = table.file(pid).or_else(|| before.and_then(|seen| seen.file.clone()));
            let name = match before {
                Some(seen) if process.name.is_empty() => seen.name.clone(),
                _ => full(&process.name, file.as_deref()),
            };
            let place = Place::Apart;
            look.seen
                .insert(pid, Seen { start, parent: process.parent, ended: process.ended, usage, name, file, place });
        }
        self.place(&mut look);
        look
    }

    /// Says where each one is, and gives the program itself one name.
    fn place(&self, look: &mut Look) {
        let first = look.seen.get(&self.root).map(|seen| seen.name.clone());
        // A program that is called like the label and a version is the program too, and what it starts is not.
        look.wrapped |= first.as_ref().is_some_and(|name| !self.is_called(name) && !name.starts_with(&self.label))
            && look.seen.values().any(|seen| self.is_called(&seen.name));
        let mut places = BTreeMap::new();
        for pid in look.seen.keys() {
            self.place_of(*pid, look, &mut places);
        }
        let own = first.filter(|name| !look.wrapped && !self.is_called(name)).unwrap_or_else(|| self.label.clone());
        for (pid, place) in places {
            let Some(seen) = look.seen.get_mut(&pid) else { continue };
            if place == Place::Own {
                seen.name.clone_from(&own);
            }
            seen.place = place;
        }
    }

    fn place_of(&self, pid: u32, look: &Look, places: &mut BTreeMap<u32, Place>) -> Place {
        if let Some(place) = places.get(&pid) {
            return place.clone();
        }
        // Until we know better, and so that a circle ends.
        places.insert(pid, Place::Apart);
        let Some(seen) = look.seen.get(&pid) else { return Place::Apart };
        // What we saw before the program itself came was not started by it.
        let is_new = look.wrapped && !self.wrapped;
        let before = self.known.get(&pid).filter(|before| before.start == seen.start && !is_new);
        let before = before.map(|before| &before.place);
        let place = if pid == self.root {
            if look.wrapped { Place::Apart } else { Place::Own }
        } else if self.is_called(&seen.name) {
            Place::Own
        } else if let Some(place @ Place::Under(_)) = before {
            // A shell that becomes the command that it was asked for is still what a shell started.
            place.clone()
        } else if let Some(parent) = look.seen.get(&seen.parent) {
            match self.place_of(seen.parent, look, places) {
                // It runs the same file: it does a part of the work, or is not yet what it is going to be. We read the
                // file after the name, so with the name of its parent it can have another file already. The next look
                // has both.
                Place::Own if seen.name == parent.name || (seen.file.is_some() && seen.file == parent.file) => {
                    Place::Own
                }
                Place::Own => Place::Under(seen.name.clone()),
                other => other,
            }
        } else {
            before.cloned().unwrap_or(Place::Apart)
        };
        places.insert(pid, place.clone());
        place
    }

    /// Whether the program that we follow is called like this. Claude Code keeps each version in a file whose name is
    /// the version, and nothing else.
    fn is_called(&self, name: &str) -> bool {
        let version = name.split('.').count() == 3
            && name.split('.').all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()));
        name == self.label || version
    }

    /// What is not as we last said it. When nobody is there, all.
    fn by_program(&mut self, now: &BTreeMap<u32, Seen>) -> Vec<ProgramSample> {
        let mut there: BTreeMap<Program, (u32, Option<u64>)> = BTreeMap::new();
        for seen in now.values() {
            let one = self.credit(seen.program(), None);
            if !seen.ended {
                let (processes, rss) = there.entry(one).or_default();
                *processes += 1;
                keep(rss, seen.usage.rss);
            }
        }
        let mut news = Vec::new();
        for (one, cpu) in &self.programs {
            let (processes, rss_bytes) = there.get(one).copied().unwrap_or_default();
            let sample = ProgramSample {
                name: one.name.clone(),
                own: one.own,
                branch: one.branch.clone(),
                waited_by: one.waited_by.clone(),
                processes,
                cpu_ms: cpu.map(|nanos| nanos as f64 / 1e6),
                rss_bytes,
            };
            let before = self.said.get(one);
            let idle = processes == 0 && cpu.unwrap_or(0) == 0;
            if before.is_some_and(|before| there.is_empty() || *before != sample) || (before.is_none() && !idle) {
                self.said.insert(one.clone(), sample.clone());
                news.push(sample);
            }
        }
        news
    }

    /// Adds this time to a program, and says to which one: there is a last one for all that are too many.
    fn credit(&mut self, one: Program, nanos: Option<u64>) -> Program {
        let full = self.programs.len() >= PROGRAMS && !one.own && !self.programs.contains_key(&one);
        let one = if full { Program { name: Some(OTHER_PROGRAMS.to_owned()), ..Program::default() } } else { one };
        keep(self.programs.entry(one.clone()).or_default(), nanos);
        one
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
        let waited = cpu;
        let cpu = missing(&waited, |usage| usage.waited_cpu_ns);
        let faults = missing(&faults, |usage| usage.waited_faults);
        let mut used = Vec::new();
        for (pid, seen) in now {
            let own = |usage: &Usage| Some(usage.cpu_ns?.saturating_sub(usage.waited_cpu_ns.unwrap_or(0)));
            let before = self.known.get(pid).and_then(|before| own(&before.usage)).unwrap_or(0);
            used.push((seen.program(), own(&seen.usage).map(|nanos| nanos.saturating_sub(before))));
            let unseen = added(pid, |usage| usage.waited_cpu_ns).saturating_sub(waited.get(pid).copied().unwrap_or(0));
            if unseen > 0 {
                let waited_by = Some(seen.name.clone());
                used.push((Program { name: None, own: false, branch: seen.branch(), waited_by }, Some(unseen)));
            }
        }
        keep(&mut self.gone.cpu_ns, cpu);
        keep(&mut self.gone.faults, faults);
        for (program, nanos) in used {
            self.credit(program, nanos);
        }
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
    wrapped: bool,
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

/// The name of a program. The system cuts it after some letters, and Node.js puts there that of its thread: then it is
/// that of its file. Cargo ends the names of tests with a number that is another one for each version.
fn full(name: &str, file: Option<&Path>) -> String {
    let file = file.and_then(Path::file_name).and_then(|file| file.to_str());
    let is_cut = |file: &&str| name.ends_with("MainThread") || (name.len() >= 15 && file.starts_with(name));
    let name = file.filter(is_cut).unwrap_or(name);
    let name = match name.rsplit_once('-') {
        Some((name, end)) if end.len() == 16 && end.bytes().all(|byte| byte.is_ascii_hexdigit()) => name,
        _ => name,
    };
    name.chars().take(64).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Processes that a test makes up: parent, group, start and usage of each one, and what they are called.
    #[derive(Default)]
    struct Fake {
        all: BTreeMap<u32, (u32, u32, u64, Usage)>,
        names: BTreeMap<u32, &'static str>,
        /// The file of a process, if it is not called like that.
        files: BTreeMap<u32, &'static str>,
        waited_io: bool,
    }

    impl Table for Fake {
        fn processes(&self) -> Vec<Process> {
            let one = |(pid, (parent, group, _, _)): (&u32, &(u32, u32, u64, Usage))| Process {
                pid: *pid,
                parent: *parent,
                group: *group,
                ended: false,
                name: self.names.get(pid).copied().unwrap_or_default().to_owned(),
            };
            self.all.iter().map(one).collect()
        }

        fn start(&self, pid: u32) -> Option<u64> {
            self.all.get(&pid).map(|one| one.2)
        }

        fn usage(&self, pid: u32) -> Option<Usage> {
            self.all.get(&pid).map(|one| one.3)
        }

        /// Each program has one file.
        fn file(&self, pid: u32) -> Option<PathBuf> {
            self.files.get(&pid).or(self.names.get(&pid)).map(|name| Path::new("/bin").join(name))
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

        fn call(&mut self, pid: u32, name: &'static str, parent: u32, own: u64, waited: u64) {
            self.names.insert(pid, name);
            self.set(pid, parent, own, waited);
        }
    }

    /// What a reader of the samples knows of each program: name, branch, who waited, and then processes, time and memory.
    type Known = BTreeMap<(String, String, String), (u32, f64, u64)>;

    /// Looks, keeps what is new, and adds it up.
    fn look(tree: &mut TreeSampler, table: &Fake, known: &mut Known) -> ProcessSample {
        let sample = tree.sample_from(table);
        for one in &sample.programs {
            let text = |text: &Option<String>| text.clone().unwrap_or_default();
            let branch = if one.own { "itself".to_owned() } else { text(&one.branch) };
            let numbers = (one.processes, one.cpu_ms.unwrap_or(0.0), one.rss_bytes.unwrap_or(0));
            known.insert((text(&one.name), branch, text(&one.waited_by)), numbers);
        }
        let sum: f64 = known.values().map(|one| one.1).sum();
        assert_eq!(Some(sum), sample.cpu_ms, "{known:?}");
        assert_eq!(known.values().map(|one| one.0).sum::<u32>(), sample.processes, "{known:?}");
        assert_eq!(known.values().map(|one| one.2).sum::<u64>(), sample.rss_bytes.unwrap_or(0), "{known:?}");
        sample
    }

    fn at(known: &Known, name: &str, branch: &str, waited_by: &str) -> (u32, f64, u64) {
        let key = (name.to_owned(), branch.to_owned(), waited_by.to_owned());
        *known.get(&key).unwrap_or_else(|| panic!("{key:?} is not in {known:?}"))
    }

    #[test]
    fn the_time_of_a_compiler_is_not_of_whoever_waited_for_it() {
        let (mut table, mut known) = (Fake::default(), Known::new());
        table.call(10, "claude", 1, 100, 0);
        let mut tree = TreeSampler::of(&table, "claude".into(), 10);
        table.call(11, "bash", 10, 1, 0);
        table.call(12, "cargo", 11, 20, 0);
        table.call(13, "rustc", 12, 300, 0);
        table.call(14, "rustc", 12, 200, 0);
        look(&mut tree, &table, &mut known);
        assert_eq!(at(&known, "rustc", "bash", ""), (2, 500.0, 20));
        // One ends after 50 more that nobody saw. Cargo waited for it, and for another one that nobody saw at all.
        table.all.remove(&13);
        table.call(12, "cargo", 11, 25, 300 + 50 + 40);
        look(&mut tree, &table, &mut known);
        assert_eq!(at(&known, "rustc", "bash", ""), (1, 500.0, 10));
        assert_eq!(at(&known, "cargo", "bash", ""), (1, 25.0, 10));
        assert_eq!(at(&known, "", "bash", "cargo"), (0, 90.0, 0));
        // All of them end at once, each one with somebody who waited.
        for pid in [11, 12, 14] {
            table.all.remove(&pid);
        }
        table.call(10, "claude", 1, 110, 1 + 25 + 390 + 200 + 7);
        let sample = look(&mut tree, &table, &mut known);
        assert_eq!((sample.processes, sample.cpu_ms), (1, Some(733.0)));
        assert_eq!(at(&known, "claude", "itself", ""), (1, 110.0, 10));
        assert_eq!(at(&known, "rustc", "bash", ""), (0, 500.0, 0));
        assert_eq!(at(&known, "", "", "claude"), (0, 7.0, 0));
    }

    #[test]
    fn a_program_keeps_its_time_if_nobody_waits_for_it() {
        let (mut table, mut known) = (Fake::default(), Known::new());
        table.call(10, "claude", 1, 100, 0);
        table.call(11, "bash", 10, 1, 0);
        table.call(12, "node", 11, 50, 0);
        let mut tree = TreeSampler::of(&table, "claude".into(), 10);
        look(&mut tree, &table, &mut known);
        // The shell ends, and what it started goes on with another parent, and then ends too.
        table.all.remove(&11);
        table.call(12, "node", 1, 60, 0);
        look(&mut tree, &table, &mut known);
        assert_eq!(at(&known, "node", "bash", ""), (1, 60.0, 10));
        table.all.remove(&12);
        look(&mut tree, &table, &mut known);
        assert_eq!((at(&known, "node", "bash", ""), at(&known, "bash", "bash", "")), ((0, 60.0, 0), (0, 1.0, 0)));
        // Nothing has changed, so there is nothing to say, until nobody is there: then all is said once more.
        assert_eq!(look(&mut tree, &table, &mut known).programs, []);
        table.all.clear();
        assert_eq!(look(&mut tree, &table, &mut known).programs.len(), 3);
    }

    #[test]
    fn a_server_and_what_it_starts_are_told_from_what_a_shell_starts() {
        let (mut table, mut known) = (Fake::default(), Known::new());
        table.call(10, "claude", 1, 100, 0);
        // The same file again: it searches, or has not become yet what it is going to be.
        table.call(11, "claude", 10, 5, 0);
        table.call(12, "python3", 10, 30, 0);
        table.call(13, "git", 12, 4, 0);
        table.call(14, "bash", 10, 1, 0);
        // The one with the higher number is above.
        table.call(15, "python3", 16, 8, 0);
        table.call(16, "sh", 14, 2, 0);
        let mut tree = TreeSampler::of(&table, "claude".into(), 10);
        look(&mut tree, &table, &mut known);
        assert_eq!(at(&known, "claude", "itself", ""), (2, 105.0, 20));
        assert_eq!(at(&known, "python3", "python3", ""), (1, 30.0, 10));
        assert_eq!(at(&known, "git", "python3", ""), (1, 4.0, 10));
        assert_eq!(at(&known, "python3", "bash", ""), (1, 8.0, 10));
        // Now they are what they were going to be. The shell is still a shell for whoever asks where it comes from.
        table.call(11, "node", 10, 9, 0);
        table.call(14, "make", 10, 3, 0);
        look(&mut tree, &table, &mut known);
        assert_eq!(at(&known, "claude", "itself", ""), (1, 105.0, 10));
        assert_eq!(at(&known, "node", "node", ""), (1, 4.0, 10));
        assert_eq!(at(&known, "make", "bash", ""), (1, 2.0, 10));
    }

    #[test]
    fn who_only_starts_the_program_is_not_the_program() {
        let (mut table, mut known) = (Fake::default(), Known::new());
        table.call(10, "node", 1, 40, 0);
        table.call(11, "2.1.358", 10, 100, 0);
        table.call(12, "node", 11, 30, 0);
        table.call(13, "watcher", 10, 1, 0);
        let mut tree = TreeSampler::of(&table, "claude".into(), 10);
        look(&mut tree, &table, &mut known);
        assert_eq!(at(&known, "node", "", ""), (1, 40.0, 10));
        assert_eq!(at(&known, "claude", "itself", ""), (1, 100.0, 10));
        assert_eq!(at(&known, "node", "node", ""), (1, 30.0, 10));
        assert_eq!(at(&known, "watcher", "", ""), (1, 1.0, 10));
        // With nobody of that name below, the first one is the program, whatever it is called.
        for pid in [11, 12, 13] {
            table.all.remove(&pid);
        }
        let mut tree = TreeSampler::of(&table, "claude".into(), 10);
        let sample = tree.sample_from(&table);
        assert_eq!((sample.programs[0].name.as_deref(), sample.programs[0].own), (Some("node"), true));
    }

    #[test]
    fn what_was_used_before_the_program_came_is_of_whoever_started_it() {
        let (mut table, mut known) = (Fake::default(), Known::new());
        table.call(10, "node", 1, 40, 0);
        table.call(13, "watcher", 10, 2, 0);
        let mut tree = TreeSampler::of(&table, "claude".into(), 10);
        look(&mut tree, &table, &mut known);
        assert_eq!(at(&known, "node", "itself", ""), (1, 40.0, 10));
        table.call(10, "node", 1, 45, 0);
        table.call(11, "claude", 10, 100, 0);
        look(&mut tree, &table, &mut known);
        assert_eq!((at(&known, "node", "itself", ""), at(&known, "node", "", "")), ((0, 0.0, 0), (1, 45.0, 10)));
        assert_eq!((at(&known, "watcher", "watcher", ""), at(&known, "watcher", "", "")), ((0, 0.0, 0), (1, 2.0, 10)));
        assert_eq!(at(&known, "claude", "itself", ""), (1, 100.0, 10));
    }

    #[test]
    fn who_changes_between_its_name_and_its_file_has_not_changed_yet() {
        let (mut table, mut known) = (Fake::default(), Known::new());
        table.call(10, "claude", 1, 100, 0);
        table.call(11, "claude", 10, 0, 0);
        table.files.insert(11, "python3");
        let mut tree = TreeSampler::of(&table, "shells".into(), 10);
        look(&mut tree, &table, &mut known);
        assert_eq!(at(&known, "claude", "itself", ""), (2, 100.0, 20));
        table.call(11, "python3", 10, 7, 0);
        look(&mut tree, &table, &mut known);
        assert_eq!(at(&known, "python3", "python3", ""), (1, 7.0, 10));
    }

    #[test]
    fn too_many_programs_are_one() {
        let (mut table, mut known) = (Fake::default(), Known::new());
        table.call(10, "claude", 1, 100, 0);
        table.call(11, "bash", 10, 1, 0);
        for pid in 100..500 {
            let name: &'static str = format!("test-{pid}").leak();
            table.call(pid, name, 11, 1, 0);
        }
        let mut tree = TreeSampler::of(&table, "claude".into(), 10);
        let sample = look(&mut tree, &table, &mut known);
        assert_eq!(sample.programs.len(), PROGRAMS + 1);
        assert_eq!(at(&known, OTHER_PROGRAMS, "", "").0 as usize, 402 - PROGRAMS);
    }

    #[test]
    fn a_name_that_was_cut_is_whole_and_that_of_a_thread_is_not_a_name() {
        let named = |name, file: &str| full(name, Some(Path::new(file)));
        assert_eq!(named("rust-analyzer-p", "/x/rust-analyzer-proc-macro-srv"), "rust-analyzer-proc-macro-srv");
        assert_eq!(named("MainThread", "/usr/bin/node"), "node");
        assert_eq!(named("cc", "/usr/bin/x86_64-linux-gnu-gcc-13"), "cc");
        assert_eq!(named("lab_core-0a1b2c", "/t/deps/lab_core-0a1b2c3d4e5f6071"), "lab_core");
        assert_eq!(full("npm exec a-serv", None), "npm exec a-serv");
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
