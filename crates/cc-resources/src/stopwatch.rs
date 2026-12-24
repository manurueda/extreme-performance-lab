//! How long each rustc and each linker of a build takes, from outside: this program goes in the place of both, notes when
//! each one begins and ends, and changes nothing of what they do.
//!
//! Cargo starts what `RUSTC_WRAPPER` says instead of rustc, and that is a link to this program. It starts the real one with
//! the same arguments, and with a folder before the others in `PATH` where the name of the linker is a link to this program
//! too. So rustc looks for its linker as always, with the same flags, and finds us, and we start the one that it would have
//! found. Only a linker that has a whole path is given to rustc in another way: as a link with the same name, because rustc
//! knows from the name what flags a linker takes.
//!
//! If a note cannot be written the build goes on, and that note is missing. All of it is in a folder of whoever measures,
//! and goes with it.

use crate::execute;
use anyhow::{Context, Result};
use lab_core::clock::{Clock, SystemClock};
use serde::{Deserialize, Serialize};
use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

/// The folder of the notes. Without it none of this happens.
const FOLDER: &str = "CC_LAB_STOPWATCH";
/// The linker that rustc would have started.
const LINKER: &str = "CC_LAB_STOPWATCH_LINKER";
/// Which rustc started it.
const OF: &str = "CC_LAB_STOPWATCH_OF";

/// What Cargo starts.
const RUSTC: &str = "cc-rustc";
/// Where the links with the names of linkers are.
const LINKS: &str = "links";
const NOTES: &str = "notes.jsonl";

/// The one that rustc looks for on a Mac and on Linux if nobody says another one.
const USUAL: &str = "cc";

/// No file of arguments is as long as this.
const MOST_ARGUMENTS: u64 = 64 << 20;

/// Who worked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Who {
    /// A compilation, with its linker if it had one.
    Rustc,
    /// A linker.
    Linker,
}

/// From when to when somebody worked, on the clock that all the processes of a computer share.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    /// Who.
    pub who: Who,
    /// The number of the process that is, or that started, the compilation.
    pub of: u32,
    /// When it began.
    pub begin_ns: u64,
    /// When it ended.
    pub end_ns: u64,
}

/// A folder where the builds of somebody write their notes.
#[derive(Debug)]
pub struct Stopwatch(PathBuf);

impl Stopwatch {
    /// In a new folder. `program` is the `cc-resources` that goes in the place of the others.
    pub fn new(folder: &Path, program: &Path) -> Result<Self> {
        let folder = std::path::absolute(folder)?;
        std::fs::create_dir_all(folder.join(LINKS)).with_context(|| format!("{}", folder.display()))?;
        for link in [folder.join(RUSTC), folder.join(LINKS).join(USUAL)] {
            std::os::unix::fs::symlink(program, &link).with_context(|| format!("{}", link.display()))?;
        }
        Ok(Self(folder))
    }

    /// Makes the Cargo that this command starts, by itself or through others, write here. Another wrapper that whoever
    /// measures has, such as one with a cache, is not used: every compilation is done.
    pub fn prepare(&self, command: &mut Command) {
        command.env("RUSTC_WRAPPER", self.0.join(RUSTC)).env(FOLDER, &self.0);
    }

    /// What they have written since the last time.
    pub fn take(&self) -> Result<Vec<Note>> {
        let path = self.0.join(NOTES);
        if !path.exists() {
            return Ok(Vec::new());
        }
        let (notes, _) = lab_core::jsonl::read_all(&path)?;
        std::fs::remove_file(&path).with_context(|| format!("{}", path.display()))?;
        Ok(notes)
    }
}

/// If we are here in the place of a compiler or of a linker, does its work and says how it ended. If not, nothing.
pub fn instead() -> Option<ExitCode> {
    let folder = PathBuf::from(std::env::var_os(FOLDER)?);
    let mut arguments = std::env::args_os();
    let name = arguments.next()?;
    let called = Path::new(&name).file_name()?.to_owned();
    if called == RUSTC {
        // Cargo says which rustc it is, and then what is for it.
        let rustc = arguments.next()?;
        return Some(compile(&folder, &rustc, arguments.collect()));
    }
    let linker = std::env::var_os(LINKER)?;
    (Path::new(&linker).file_name() == Some(&called)).then(|| link(&folder, &linker, arguments.collect()))
}

fn compile(folder: &Path, rustc: &OsStr, arguments: Vec<OsString>) -> ExitCode {
    let mut command = Command::new(rustc);
    command.args(&arguments);
    if !compiles(&arguments) {
        return follow(rustc, &mut command, |_, _| ());
    }
    let linker = linker_in(&arguments).unwrap_or_else(|| USUAL.into());
    let links = folder.join(LINKS);
    if let Some(name) = Path::new(&linker).file_name() {
        let ours = links.join(name);
        // Another compilation can be making the same one.
        let _ = std::fs::read_link(folder.join(RUSTC)).and_then(|program| std::os::unix::fs::symlink(program, &ours));
        if ours.exists() {
            if name == linker {
                let before = std::env::var_os("PATH").unwrap_or_default();
                if let Ok(path) = std::env::join_paths(std::iter::once(links).chain(std::env::split_paths(&before))) {
                    command.env("PATH", path);
                }
            } else {
                // The last one counts.
                let mut option = OsString::from("linker=");
                option.push(&ours);
                command.arg("-C").arg(option);
            }
            command.env(LINKER, &linker).env(OF, std::process::id().to_string());
        }
    }
    follow(rustc, &mut command, |begin_ns, end_ns| {
        note(folder, Note { who: Who::Rustc, of: std::process::id(), begin_ns, end_ns });
    })
}

fn link(folder: &Path, linker: &OsStr, arguments: Vec<OsString>) -> ExitCode {
    let mut command = Command::new(linker);
    command.args(arguments);
    // It starts as if we were not there.
    let links = folder.join(LINKS);
    let path = std::env::var_os("PATH").unwrap_or_default();
    if let Ok(path) = std::env::join_paths(std::env::split_paths(&path).filter(|one| *one != links)) {
        command.env("PATH", path);
    }
    for name in [FOLDER, LINKER, OF] {
        command.env_remove(name);
    }
    let of = std::env::var(OF).ok().and_then(|of| of.parse().ok()).unwrap_or(0);
    follow(linker, &mut command, |begin_ns, end_ns| {
        note(folder, Note { who: Who::Linker, of, begin_ns, end_ns });
    })
}

/// Runs it, says from when to when, and ends as it ended.
fn follow(name: &OsStr, command: &mut Command, ran: impl FnOnce(u64, u64)) -> ExitCode {
    let begin = SystemClock.now().mono_ns;
    match execute::run(command, |_| ()) {
        Ok(ended) => {
            ran(begin, SystemClock.now().mono_ns);
            ended.follow()
        }
        Err(problem) => {
            eprintln!("{}: {problem}", name.display());
            ExitCode::from(127)
        }
    }
}

/// In one write to the end of the file, so that the lines of several do not mix.
fn note(folder: &Path, note: Note) {
    let Ok(mut line) = serde_json::to_vec(&note) else { return };
    line.push(b'\n');
    let file = std::fs::OpenOptions::new().create(true).append(true).open(folder.join(NOTES));
    let _ = file.and_then(|mut file| file.write_all(&line));
}

/// Whether this rustc compiles something of the build. Cargo also asks it what it is.
fn compiles(arguments: &[OsString]) -> bool {
    let mut said = arguments.iter().skip_while(|one| *one != "--crate-name");
    let asks = arguments.iter().any(|one| one.as_bytes().starts_with(b"--print"));
    let in_a_file = arguments.iter().any(|one| one.as_bytes().starts_with(b"@"));
    in_a_file || (!asks && said.nth(1).is_some_and(|name| name != "___"))
}

/// The linker that somebody told rustc to use, also if it is in a file of arguments, which is where Cargo puts them if
/// they are too many for the system.
fn linker_in(arguments: &[OsString]) -> Option<OsString> {
    let mut all = Vec::new();
    for one in arguments {
        match one.as_bytes().strip_prefix(b"@") {
            Some(file) => {
                let file = Path::new(OsStr::from_bytes(file));
                let small = std::fs::metadata(file).is_ok_and(|file| file.len() <= MOST_ARGUMENTS);
                let text = if small { std::fs::read(file).unwrap_or_default() } else { Vec::new() };
                all.extend(text.split(|byte| *byte == b'\n').map(|line| OsString::from_vec(line.to_vec())));
            }
            None => all.push(one.clone()),
        }
    }
    let mut found = None;
    let mut before: &[u8] = b"";
    for one in &all {
        let bytes = one.as_bytes();
        let option = match before {
            b"-C" | b"--codegen" => Some(bytes),
            _ => bytes.strip_prefix(b"-C").or_else(|| bytes.strip_prefix(b"--codegen=")),
        };
        if let Some(linker) = option.and_then(|option| option.strip_prefix(b"linker=")) {
            found = Some(OsString::from_vec(linker.to_vec()));
        }
        before = bytes;
    }
    found.filter(|linker| !linker.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<OsString> {
        text.split_whitespace().map(OsString::from).collect()
    }

    #[test]
    fn the_last_linker_that_somebody_said_counts() {
        let of = |text: &str| linker_in(&words(text)).map(|one| one.into_string().unwrap());
        assert_eq!(of("--crate-name a -C opt-level=3 -C linker-plugin-lto"), None);
        assert_eq!(of("-C linker=clang --crate-name a").as_deref(), Some("clang"));
        assert_eq!(of("-Clinker=/usr/bin/gcc -C debuginfo=2").as_deref(), Some("/usr/bin/gcc"));
        assert_eq!(of("-C linker=one --codegen linker=two").as_deref(), Some("two"));
        assert_eq!(of("--codegen=linker=lld -C linker=").as_deref(), None);
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("arguments");
        std::fs::write(&file, b"--crate-name\na\n-C\nlinker=of the file\n\xff\n").unwrap();
        assert_eq!(of(&format!("@{}", file.display())).as_deref(), Some("of the file"));
        assert_eq!(of("@/nowhere/at/all"), None);
    }

    #[test]
    fn only_what_compiles_is_noted() {
        let of = |text: &str| compiles(&words(text));
        assert!(of("--crate-name a --edition=2024 src/lib.rs") && of("@/tmp/arguments"));
        assert!(!of("-vV") && !of("- --crate-name ___ --print=file-names") && !of("--crate-name"));
    }

    #[test]
    fn what_is_written_is_read_once() {
        let folder = tempfile::tempdir().unwrap();
        let watch = Stopwatch::new(&folder.path().join("new"), Path::new("/nowhere/cc-resources")).unwrap();
        assert_eq!(watch.take().unwrap(), []);
        let one = Note { who: Who::Linker, of: 7, begin_ns: 1, end_ns: 5 };
        note(&watch.0, one);
        note(&watch.0, Note { who: Who::Rustc, ..one });
        assert_eq!(watch.take().unwrap(), [one, Note { who: Who::Rustc, ..one }]);
        assert_eq!(watch.take().unwrap(), []);
    }
}
