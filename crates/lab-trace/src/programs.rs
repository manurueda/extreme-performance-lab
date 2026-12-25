//! What each program used, of those that Claude Code starts, and which kind of program it is.

use crate::gather::Gathered;
use lab_core::event::{OTHER_PROGRAMS, ProgramSample};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Which kind of program it is. There are always these, so that two arms can be compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProgramKind {
    /// Claude Code.
    Itself,
    /// Compilers, linkers and Cargo, by their names.
    Compilers,
    /// Servers of MCP, with what they start. Nobody says which processes they are, so it is an estimate.
    Mcp,
    /// All the others, and what nobody can tell.
    Others,
}

/// What the processes with one name used.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Program {
    /// What the system calls it. Nothing for the time of processes that ended before anybody saw them use it.
    pub name: Option<String>,
    /// Without a name, who waited for those processes.
    pub waited_by: Option<String>,
    /// Which kind it is.
    pub kind: ProgramKind,
    /// The time of the processor that they used, without that of those that they waited for.
    pub cpu_ms: Option<f64>,
    /// The most memory that they had at once.
    pub max_rss_bytes: Option<u64>,
    /// The most that there were at once.
    pub max_processes: u32,
}

/// What all the programs of one kind used.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Sum {
    pub(crate) cpu_ms: Option<f64>,
    pub(crate) rss_bytes: Option<u64>,
}

/// What all of them used.
#[derive(Debug, Default)]
pub(crate) struct Programs {
    /// Who used most of the processor is the first.
    pub(crate) all: Vec<Program>,
    pub(crate) kinds: BTreeMap<ProgramKind, Sum>,
    /// How much of the time is of processes that nobody can tell the kind of.
    pub(crate) unseen_ms: f64,
    /// Whether there were too many programs to tell all of them apart.
    pub(crate) crowded: bool,
}

/// What Claude Code starts without a shell in between and is no server: shells, what it uses by itself, what a sandbox
/// needs, servers of languages, and our own hooks.
#[rustfmt::skip]
const NO_SERVERS: [&str; 58] = [
    "sh", "bash", "zsh", "dash", "ash", "fish", "ksh", "tcsh", "csh", "nu", "pwsh", "busybox", "git", "gh", "rg", "ugrep",
    "bfs", "fd", "tmux", "ps", "pgrep", "which", "uname", "ldd", "getconf", "id", "cat", "tail", "sleep", "kill",
    "caffeinate", "security", "open", "xdg-open", "osascript", "afplay", "pbcopy", "xclip", "wl-copy", "sw_vers",
    "defaults", "ioreg", "sandbox-exec", "bwrap", "socat", "rust-analyzer", "gopls", "clangd", "cc-profiler", "cc-bench",
    "cc-disk", "cc-cache", "dpkg", "dpkg-query", "rpm", "pacman", "apk", "xdg-mime",
];

#[rustfmt::skip]
const COMPILERS: [&str; 30] = [
    "cargo", "chispa", "rustc", "rustdoc", "clippy-driver", "sccache", "cc", "c++", "gcc", "g++", "cc1", "cc1plus", "clang",
    "clang++", "collect2", "lto1", "lto-wrapper", "as", "ar", "ranlib", "ld", "ld.bfd", "ld.gold", "ld.lld", "ld64.lld",
    "lld", "rust-lld", "mold", "swiftc", "swift-frontend",
];

fn is_compiler(name: &str) -> bool {
    // Debian calls them `x86_64-linux-gnu-gcc-13`.
    let short = name.rsplit_once("-gnu-").map_or(name, |(_, short)| short);
    let short = short.trim_end_matches(|one: char| one.is_ascii_digit() || one == '.').trim_end_matches('-');
    [name, short].iter().any(|name| COMPILERS.contains(name)) || name.starts_with("cargo-")
}

fn kind(one: &ProgramSample, servers: bool) -> ProgramKind {
    let is_server = |name: &str| !NO_SERVERS.contains(&name) && !is_compiler(name);
    if one.own {
        ProgramKind::Itself
    } else if servers && one.branch.as_deref().is_some_and(is_server) {
        ProgramKind::Mcp
    } else if one.name.as_deref().is_some_and(is_compiler) {
        ProgramKind::Compilers
    } else if one.waited_by.as_deref().is_some_and(|name| is_compiler(name) && !starts_anything(name)) {
        // A compiler waits for its linker and for its own parts.
        ProgramKind::Compilers
    } else {
        ProgramKind::Others
    }
}

/// Cargo also waits for tests, and for whatever a build script is, and rustdoc for the examples that it tests.
fn starts_anything(name: &str) -> bool {
    name.starts_with("cargo") || matches!(name, "chispa" | "sccache" | "rustdoc")
}

/// Adds them up. Nothing if nobody said what each program used.
pub(crate) fn of(all: &Gathered) -> Option<Programs> {
    let claude = || all.processes.iter().filter(|((label, _), _)| label == "claude").map(|(_, samples)| samples);
    claude().flatten().find(|(_, sample)| !sample.programs.is_empty())?;
    let servers = all.servers() != Some(false);
    let mut found = Programs::default();
    let mut programs: BTreeMap<_, Program> = BTreeMap::new();
    for samples in claude() {
        // Until Claude Code came, there was only whoever started it, and nobody knew that yet.
        let is_claude = |one: &ProgramSample| one.own && one.name.as_deref() == Some("claude");
        let came = samples.iter().position(|(_, sample)| sample.programs.iter().any(is_claude)).unwrap_or(0);
        // Each sample only says what has changed.
        let mut now = BTreeMap::new();
        for (at, (_, sample)) in samples.iter().enumerate().filter(|(_, (_, sample))| !sample.programs.is_empty()) {
            for one in &sample.programs {
                let key = (&one.name, one.own, &one.branch, &one.waited_by);
                found.crowded |= one.name.as_deref() == Some(OTHER_PROGRAMS);
                let is_empty = one.processes == 0 && one.cpu_ms == Some(0.0);
                let kind = match now.get(&key) {
                    // What it had was given to somebody else, and it is still what it was.
                    Some((before, _)) if is_empty => *before,
                    _ if at < came => ProgramKind::Others,
                    _ => kind(one, servers),
                };
                now.insert(key, (kind, one));
            }
            let mut kinds: BTreeMap<ProgramKind, Option<u64>> = BTreeMap::new();
            let mut each: BTreeMap<_, (Option<u64>, u32)> = BTreeMap::new();
            for (kind, one) in now.values() {
                let of_kind = kinds.entry(*kind).or_default();
                *of_kind = plus(*of_kind, one.rss_bytes);
                let (rss, processes) = each.entry((&one.name, &one.waited_by, *kind)).or_default();
                *rss = plus(*rss, one.rss_bytes);
                *processes += one.processes;
            }
            for (kind, rss) in kinds {
                let sum = found.kinds.entry(kind).or_default();
                sum.rss_bytes = sum.rss_bytes.max(rss);
            }
            for (key, (rss, processes)) in each {
                let (name, waited_by, kind) = key;
                let program = programs.entry(key).or_insert_with(|| Program {
                    name: name.clone(),
                    waited_by: waited_by.clone(),
                    kind,
                    cpu_ms: None,
                    max_rss_bytes: None,
                    max_processes: 0,
                });
                program.max_rss_bytes = program.max_rss_bytes.max(rss);
                program.max_processes = program.max_processes.max(processes);
            }
        }
        for (kind, one) in now.values() {
            let Some(time) = one.cpu_ms.filter(|time| time.is_finite()) else { continue };
            *found.kinds.entry(*kind).or_default().cpu_ms.get_or_insert(0.0) += time;
            if let Some(program) = programs.get_mut(&(&one.name, &one.waited_by, *kind)) {
                *program.cpu_ms.get_or_insert(0.0) += time;
            }
            let is_nobodys = one.name.as_deref().is_none_or(|name| name == OTHER_PROGRAMS);
            if is_nobodys && *kind == ProgramKind::Others {
                found.unseen_ms += time;
            }
        }
    }
    found.all = programs.into_values().collect();
    let size = |one: &Program| (one.cpu_ms.unwrap_or(0.0), one.max_rss_bytes.unwrap_or(0) as f64);
    found.all.sort_by(|one, other| {
        let (one, other) = (size(one), size(other));
        other.0.total_cmp(&one.0).then(other.1.total_cmp(&one.1))
    });
    Some(found)
}

fn plus(one: Option<u64>, other: Option<u64>) -> Option<u64> {
    one.into_iter().chain(other).reduce(u64::saturating_add)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn a_kind_goes_by_who_started_it_and_then_by_its_name() {
        let kind_of = |name: Option<&str>, branch: &str, waited_by: Option<&str>| {
            let text = |text: Option<&str>| text.map(str::to_owned);
            let one = ProgramSample {
                name: text(name),
                branch: Some(branch.to_owned()),
                waited_by: text(waited_by),
                ..ProgramSample::default()
            };
            kind(&one, true)
        };
        assert_eq!(kind_of(Some("python3"), "python3", None), ProgramKind::Mcp);
        assert_eq!(kind_of(Some("cargo"), "cc-index", None), ProgramKind::Mcp);
        assert_eq!(kind_of(None, "python3", Some("python3")), ProgramKind::Mcp);
        assert_eq!(kind_of(Some("python3"), "bash", None), ProgramKind::Others);
        assert_eq!(kind_of(Some("git-remote-https"), "git", None), ProgramKind::Others);
        assert_eq!(kind_of(Some("rust-analyzer"), "rust-analyzer", None), ProgramKind::Others);
        for name in ["rustc", "cargo-nextest", "x86_64-linux-gnu-gcc-13", "clang-18", "x86_64-linux-gnu-ld.bfd"] {
            assert_eq!(kind_of(Some(name), "bash", None), ProgramKind::Compilers, "{name}");
            assert_eq!(kind_of(Some(name), "rust-analyzer", None), ProgramKind::Compilers, "{name}");
        }
        assert_eq!(kind_of(None, "bash", Some("rustc")), ProgramKind::Compilers);
        assert_eq!(kind_of(None, "bash", Some("cargo")), ProgramKind::Others);
        // It starts the examples of the documents itself.
        assert_eq!(kind_of(None, "bash", Some("rustdoc")), ProgramKind::Others);
    }

    #[test]
    fn no_name_is_twice_in_a_list() {
        assert_eq!(BTreeSet::from(NO_SERVERS).len(), NO_SERVERS.len());
        assert_eq!(BTreeSet::from(COMPILERS).len(), COMPILERS.len());
    }
}
