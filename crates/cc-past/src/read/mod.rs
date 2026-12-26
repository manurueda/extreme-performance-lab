//! From the files of Claude Code to what they say about time, tokens and tools, and nothing of what was said in them.

pub mod clean;
mod folder;
mod json;
mod line;
mod lines;
pub mod meta;
pub mod transcript;

pub use folder::{Found, look};

use folder::AgentFiles;
use meta::Meta;
use std::fs::File;
use std::io::{self, BufReader, ErrorKind};
use std::path::Path;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use transcript::{Transcript, Whose};

/// So many files at once, at most. More of them wait for the same disk, and each one takes memory.
const AT_ONCE: usize = 8;

/// Why a file could not be read, in our words: those of the system have its path.
pub type Why = &'static str;

/// What the files of a session say.
#[derive(Debug, Default)]
pub struct Read {
    /// The main agent, if its file is there.
    pub main: Option<Transcript>,
    /// The subagents whose file could be read, by id.
    pub agents: Vec<Subagent>,
    /// How many files could not be read.
    pub unread: u64,
}

/// What the files of a subagent say.
#[derive(Debug)]
pub struct Subagent {
    pub id: String,
    pub lines: Transcript,
    /// Nothing if the file is not there, or is broken.
    pub meta: Option<Meta>,
}

/// Says what is wrong without the words of the system.
pub fn why(problem: &io::Error) -> Why {
    match problem.kind() {
        ErrorKind::NotFound => "it is not there",
        ErrorKind::PermissionDenied => "the system does not allow it",
        ErrorKind::NotADirectory => "it is not a folder",
        ErrorKind::IsADirectory => "it is a folder",
        _ => "the system could not do it",
    }
}

/// Opens a file, only to read it, and only if it is one: anything else could make us wait forever.
fn open(path: &Path) -> io::Result<File> {
    let about = std::fs::metadata(path)?;
    if about.is_dir() {
        return Err(ErrorKind::IsADirectory.into());
    }
    if !about.is_file() {
        return Err(ErrorKind::Unsupported.into());
    }
    File::open(path)
}

/// The files of an agent, to be read one after the other.
struct Job<'a> {
    /// The place of its session.
    session: usize,
    /// Which subagent it is, or nothing if it is the main agent.
    agent: Option<&'a AgentFiles>,
    lines: &'a Path,
    size: u64,
}

type Done = (Result<Transcript, Why>, Option<Result<Meta, Why>>);

impl<'a> Job<'a> {
    fn new(session: usize, agent: Option<&'a AgentFiles>, lines: &'a Path) -> Self {
        Self { session, agent, lines, size: std::fs::metadata(lines).map_or(0, |about| about.len()) }
    }

    fn run(&self, folder: &str) -> Done {
        let whose = if self.agent.is_some() { Whose::Subagent } else { Whose::Main };
        let lines =
            open(self.lines).and_then(|file| transcript::read(BufReader::with_capacity(1 << 18, file), whose, folder));
        let meta = self.agent.and_then(|agent| agent.meta.as_deref()).map(meta::read);
        (lines.map_err(|problem| why(&problem)), meta)
    }
}

/// Does all the jobs, several at once. What comes out is in the same order.
fn run(jobs: &[Job<'_>], sessions: &[&Found]) -> Vec<Done> {
    // The largest go first, so that nobody waits at the end for one that began late.
    let mut places: Vec<usize> = (0..jobs.len()).collect();
    places.sort_by_key(|place| std::cmp::Reverse(jobs[*place].size));

    let done: Vec<OnceLock<Done>> = jobs.iter().map(|_| OnceLock::new()).collect();
    let turn = AtomicUsize::new(0);
    let work = || {
        while let Some(place) = places.get(turn.fetch_add(1, Ordering::Relaxed)) {
            let job = &jobs[*place];
            done[*place].get_or_init(|| job.run(&sessions[job.session].folder));
        }
    };
    let threads = thread::available_parallelism().map_or(1, usize::from).min(AT_ONCE).min(jobs.len());
    thread::scope(|scope| {
        for _ in 1..threads {
            scope.spawn(work);
        }
        work();
    });
    done.into_iter().filter_map(OnceLock::into_inner).collect()
}

/// Reads all the files of these sessions. The result is in the same order, with what could not be read.
pub fn read(sessions: &[&Found]) -> (Vec<Read>, Vec<String>) {
    let (mut jobs, mut all, mut remarks) = (Vec::new(), Vec::new(), Vec::new());
    for (place, found) in sessions.iter().enumerate() {
        jobs.extend(found.main.iter().map(|lines| Job::new(place, None, lines)));
        jobs.extend(found.agents.iter().map(|agent| Job::new(place, Some(agent), &agent.lines)));
        all.push(Read { unread: u64::from(found.closed), ..Read::default() });
        if found.closed {
            remarks.push(format!("the folder of the subagents of the session {} could not be read", found.id));
        }
    }
    for (job, (lines, meta)) in jobs.iter().zip(run(&jobs, sessions)) {
        let read = &mut all[job.session];
        let mut unread = |what: &str, why: Why| {
            read.unread += 1;
            let session = &sessions[job.session].id;
            let who = job.agent.map(|agent| format!("the agent {} of ", agent.id)).unwrap_or_default();
            remarks.push(format!("{what} of {who}the session {session} could not be read: {why}"));
        };
        let meta = meta.and_then(|meta| meta.map_err(|why| unread("the name", why)).ok());
        let lines = lines.map_err(|why| unread("the file", why)).ok();
        match (lines, job.agent) {
            (Some(lines), Some(agent)) => read.agents.push(Subagent { id: agent.id.clone(), lines, meta }),
            (lines, None) => read.main = lines,
            (None, Some(_)) => {}
        }
    }
    (all, remarks)
}
