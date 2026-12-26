//! From the files of Claude Code to what happened. What was said is in those files too, and it stays here: nothing that
//! comes out has a place for it.
//!
//! Files are only read. A link among them is not followed, and a file that cannot be read is said and does not stop the
//! rest. Inside, `place` knows what each name in the folder is, `lines` cuts a file into lines, `line` says what one of them
//! is, and `agent` puts together what they say.

mod agent;
mod line;
mod lines;
mod place;

use crate::json::Utc;
use crate::model::{MAIN, Ms, Session, Unread, Which};
use crate::problem::Problem;
use crate::say::{cut, minute};
use agent::Reader;
use jiff::tz::TimeZone;
use lab_core::folder::{Folder, Kind};
use place::Files;
use std::cmp::Reverse;
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs::File;
use std::io::{self, ErrorKind};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread;

pub use place::Found;

/// How many letters a name has at most.
const LONGEST_NAME: usize = 200;
/// How many letters of a name anybody looks at.
const MOST_LETTERS: usize = 4_000;
/// How many files are read at once, at most. Each one can have a long line in memory.
const MOST_HANDS: usize = 8;
/// What nobody writes in a name: it holds the place of a space for a moment.
const HELD: char = '\u{e000}';

/// A name as it may get out. Every text that goes from a file to an answer comes through here, whatever it names: it loses
/// what a terminal obeys, what looks like a secret, an address or somebody's folder, and what is too much of it.
pub fn clean(text: &str) -> String {
    let mut some: String = text.chars().take(MOST_LETTERS).collect();
    if some.len() < text.len() {
        // The last word may be half a secret, and nobody recognises one of those.
        some.truncate(some.rfind(char::is_whitespace).unwrap_or(some.len()));
    }
    let some = if crate::broken(39) { some } else { cc_report::doc::plain(&some) };
    let good = if crate::broken(38) { some } else { lab_core::private::scrub(&hold(&some)).replace(HELD, " ") };
    cut(good.trim(), LONGEST_NAME)
}

/// `scrub` takes any long word after `basic` or `bearer` for a token, as in `Authorization: Basic abcdefgh`. In a name it is
/// nearly always a word, as in `Check basic functionality`. So there the space between the two is held for a moment, if
/// nobody talks of an authorization and what comes after has only letters.
fn hold(text: &str) -> String {
    if text.to_ascii_lowercase().contains("authorization") {
        return text.to_owned();
    }
    let (mut held, mut at) = (String::with_capacity(text.len()), 0);
    for piece in text.split_inclusive(char::is_whitespace) {
        at += piece.len();
        let word = piece.trim_end();
        let scheme = ["basic", "bearer"].iter().any(|scheme| word.to_ascii_lowercase().ends_with(scheme));
        let is_word = || {
            let next = text[at..].split_whitespace().next().unwrap_or_default();
            !next.contains(|one: char| one.is_ascii_digit() || one == '=')
        };
        if word.len() < piece.len() && scheme && is_word() {
            held.push_str(word);
            held.push(HELD);
        } else {
            held.push_str(piece);
        }
    }
    held
}

/// Where Claude Code keeps its sessions: the `projects` of `CLAUDE_CONFIG_DIR`, or of `.claude` in `HOME`. Nothing, if
/// nobody says either.
pub fn usual(config: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    let said = |value: Option<OsString>| value.filter(|value| !value.is_empty()).map(PathBuf::from);
    said(config).or_else(|| said(home).map(|home| home.join(".claude"))).map(|folder| folder.join("projects"))
}

/// The sessions of a folder. Opening it reads names, and nothing of what is inside of a file.
#[derive(Debug, Default)]
pub struct Past {
    folder: Option<Folder>,
    found: Vec<Found>,
    notes: Vec<String>,
}

impl Past {
    /// Looks at what there is. It takes the folder `projects`, the one that has it inside, or that of a single project.
    pub fn open(folder: &Path) -> io::Result<Self> {
        let mut folder = Folder::open(folder)?;
        // Some keep it in another place and have a link here. Whoever says this folder means that one.
        if matches!(folder.kind("projects")?, Some(Kind::Folder | Kind::Link)) {
            folder = Folder::open(folder.path().join("projects"))?;
        }
        let (found, notes) = place::sessions(&folder)?;
        Ok(Self { folder: Some(folder), found, notes })
    }

    /// Without any session: for a computer that has none yet.
    pub fn none() -> Self {
        Self::default()
    }

    /// Where the sessions are, so that nobody writes there.
    pub fn folder(&self) -> Option<&Path> {
        self.folder.as_ref().map(Folder::path)
    }

    /// All of them, by id.
    pub fn sessions(&self) -> &[Found] {
        &self.found
    }

    /// The one that somebody means with an id, or with the beginning of one. If several begin like that, the clock of
    /// `zone` says when each one did. If the same id is in several folders, it is the one with most in its file.
    pub fn find(&self, typed: &str, zone: &TimeZone) -> Result<&Found, Problem> {
        if !place::is_id(typed) {
            return Err(Problem::NotAnId);
        }
        // They are in order, so the same id is together, and a whole id comes before those that begin like it.
        let from = self.found.partition_point(|one| one.id.as_str() < typed);
        let some = self.found[from..].iter().take_while(|one| one.id.starts_with(typed));
        let mut ids: Vec<&Found> = some.collect();
        let first = *ids.first().ok_or_else(|| Problem::Nobody(typed.to_owned()))?;
        let same: Vec<&Found> = ids.iter().copied().take_while(|one| one.id == first.id).collect();
        if (first.id == typed && !crate::broken(47)) || same.len() == ids.len() {
            let size = |one: &&Found| self.folder.as_ref().map_or(0, |all| one.main(all).bytes);
            return Ok(if crate::broken(40) {
                first
            } else {
                same.into_iter().min_by_key(|one| Reverse(size(one))).unwrap_or(first)
            });
        }
        ids.dedup_by(|a, b| a.id == b.id);
        let letters = self.letters();
        let say = |one: &&Found| {
            let id = one.id.get(..letters).unwrap_or(&one.id);
            let (at, _) = self.start(one, |file| file.first().is_some());
            at.map_or(id.to_owned(), |at| format!("{id} ({})", minute(Utc(at), zone)))
        };
        let some: Vec<String> = ids.iter().take(5).map(say).collect();
        Err(Problem::Several { typed: typed.to_owned(), more: ids.len() - some.len(), some })
    }

    /// How many letters of an id are enough here to tell it from the others: 8, or more.
    pub fn letters(&self) -> usize {
        let same = |a: &str, b: &str| a.bytes().zip(b.bytes()).take_while(|(a, b)| a == b).count();
        let pairs = self.found.windows(2).filter(|pair| pair[0].id != pair[1].id);
        pairs.map(|pair| same(&pair[0].id, &pair[1].id) + 1).max().filter(|_| !crate::broken(41)).unwrap_or(0).max(8)
    }

    /// What is not in any answer, or could not be looked at, without saying what it is called.
    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    /// The project of a session: the same one that [`Session::project`] has. It reads only the beginning of its file, or all
    /// of it if the main agent does not say it.
    pub fn project(&self, one: &Found) -> Option<String> {
        self.start(one, |file| file.project().is_some()).1
    }

    /// All the projects, by when the first session of each one began. It reads as much as [`Past::project`] does.
    pub fn projects(&self) -> Vec<String> {
        let mut first: HashMap<String, Ms> = HashMap::new();
        for one in &self.found {
            if let (at, Some(project)) = self.start(one, |file| file.project().is_some() && file.first().is_some()) {
                let first = first.entry(project).or_insert(Ms::MAX);
                *first = if crate::broken(42) { at.unwrap_or(Ms::MAX) } else { at.unwrap_or(Ms::MAX).min(*first) };
            }
        }
        let mut all: Vec<(Ms, String)> = first.into_iter().map(|(project, at)| (at, project)).collect();
        all.sort();
        all.into_iter().map(|(_, project)| project).collect()
    }

    /// Reads a session with all of its agents.
    pub fn read(&self, one: &Found) -> Session {
        self.each(&[one], |session| session).pop().unwrap_or_default()
    }

    /// Reads them, and gives what `then` makes of each one, in this order. What was read goes when `then` ends.
    ///
    /// Several files are read at once. They are given out session by session, and the largest one of each first, so only a
    /// few sessions are in memory at the same time and nobody waits at the end for a large one that began late.
    pub fn each<T: Send>(&self, some: &[&Found], then: impl Fn(Session) -> T + Sync) -> Vec<T> {
        let sessions = at_once(some.len(), |at| self.look(some[at]));
        let files = sessions.iter().enumerate();
        let files: Vec<(usize, &Files)> =
            files.flat_map(|(at, one)| one.files.iter().map(move |files| (at, files))).collect();
        let done = at_once(files.len(), |at| {
            let (at, files) = files[at];
            let (session, id) = (&sessions[at], &some[at].id);
            let read = self.agent(id, files);
            let mut all = session.read.lock().unwrap_or_else(PoisonError::into_inner);
            all.push(read);
            if all.len() < session.files.len() {
                return None;
            }
            // That was the last one, so this is the only one who has it now.
            let mut all = std::mem::take(&mut *all);
            all.sort_by(|(a, _), (b, _)| (a.id() != MAIN, a.id()).cmp(&(b.id() != MAIN, b.id())));
            let (mut agents, mut unread) = (Vec::new(), Vec::new());
            for (agent, files) in all {
                agents.push(agent);
                unread.extend(files);
            }
            // The one of the session goes first, and then the folders that nobody could look into.
            let main = usize::from(unread.first().is_some_and(|one| one.what == Which::Main));
            let closed =
                session.closed.iter().map(|why| Unread { session: id.clone(), what: Which::Agents, why: *why });
            if !crate::broken(46) {
                unread.splice(main..main, closed);
            }
            Some((at, then(agent::together(id, agents, unread))))
        });
        let mut done: Vec<(usize, T)> = done.into_iter().flatten().collect();
        if !crate::broken(48) {
            done.sort_unstable_by_key(|(at, _)| *at);
        }
        done.into_iter().map(|(_, one)| one).collect()
    }

    /// Which files a session has, the largest first.
    fn look(&self, one: &Found) -> Looked {
        let (mut files, closed) = self.folder.as_ref().map(|all| one.agents(all)).unwrap_or_default();
        files.extend(self.folder.as_ref().map(|all| one.main(all)));
        files.sort_by_key(|files| Reverse(files.bytes));
        Looked { files, closed, read: Mutex::default() }
    }

    /// Reads the files of an agent, and says which ones cannot be read.
    fn agent(&self, session: &str, files: &Files) -> (Reader, Vec<Unread>) {
        let main = files.id == MAIN;
        let mut agent = if main { Reader::main() } else { Reader::called(&files.id) };
        let mut unread = Vec::new();
        let mut miss = |what, problem: &io::Error| {
            unread.push(Unread { session: session.to_owned(), what, why: problem.kind() });
        };
        for path in files.lines.iter().filter(|_| !main).filter_map(|lines| place::about(lines)) {
            match self.file(&path).and_then(|file| agent.about(file)) {
                Ok(true) => break,
                Ok(false) => {}
                Err(problem) if problem.kind() == ErrorKind::NotFound && !crate::broken(43) => {}
                Err(problem) => miss(Which::NameOf(files.id.clone()), &problem),
            }
        }
        let mut paths: Vec<&PathBuf> = files.lines.iter().collect();
        if paths.len() > 1 && !crate::broken(44) {
            // They are one file in two pieces, and the one that began before goes first.
            paths.sort_by_cached_key(|path| {
                let mut file = Reader::called(&files.id);
                let _ = self.file(path).and_then(|lines| file.begin(lines, |file| file.first().is_some()));
                (file.first().is_none(), file.first())
            });
        }
        for path in paths {
            if let Err(problem) = self.file(path).and_then(|file| agent.read(file)) {
                if !crate::broken(45) {
                    agent.miss();
                }
                miss(if main { Which::Main } else { Which::Agent(files.id.clone()) }, &problem);
            }
        }
        (agent, unread)
    }

    /// When a session began and in which project, by the beginning of its file. If that is not enough, by all of it: only
    /// then it is known which one of the agents says it.
    fn start(&self, one: &Found, enough: impl Fn(&Reader) -> bool) -> (Option<Ms>, Option<String>) {
        let mut main = Reader::main();
        for path in self.folder.as_ref().map(|all| one.main(all).lines).into_iter().flatten() {
            // Whoever reads all of it says what is wrong with it.
            let _ = self.file(&path).and_then(|file| main.begin(file, &enough));
        }
        if enough(&main) {
            return (main.first(), main.project().cloned());
        }
        let all = self.read(one);
        let events = all.agents.iter().filter_map(|agent| agent.events.first());
        (events.map(|event| event.at).min(), all.project)
    }

    /// Opens a file to read it, and only a file: nothing that would lead somewhere else or make us wait.
    fn file(&self, path: &Path) -> io::Result<File> {
        let (folder, name) = self.folder.as_ref().ok_or(ErrorKind::NotFound)?.towards(path, None)?;
        folder.read(&name).map_err(|problem| match folder.kind(&name) {
            // What the system says of a link or of a socket has little to do with what is wrong.
            Ok(Some(Kind::Folder | Kind::Link | Kind::Other)) => ErrorKind::InvalidInput.into(),
            _ => problem,
        })
    }
}

/// A session that is being read.
struct Looked {
    files: Vec<Files>,
    /// Why some of the folders of its agents cannot be read.
    closed: Vec<ErrorKind>,
    /// What there is until now.
    read: Mutex<Vec<(Reader, Vec<Unread>)>>,
}

/// Does something for each number below `count`, several at once, and returns what came out in order.
fn at_once<T: Send>(count: usize, each: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let next = AtomicUsize::new(0);
    let work = || {
        let mut done = Vec::new();
        loop {
            let at = next.fetch_add(1, Ordering::Relaxed);
            if at >= count {
                return done;
            }
            done.push((at, each(at)));
        }
    };
    let hands = thread::available_parallelism().map_or(1, NonZeroUsize::get).min(MOST_HANDS).min(count);
    let mut all: Vec<(usize, T)> = thread::scope(|scope| {
        // If the system gives us fewer, the others do it all.
        let others = (1..hands).filter_map(|_| thread::Builder::new().spawn_scoped(scope, work).ok());
        let others: Vec<_> = others.collect();
        let mut all = work();
        for one in others {
            all.extend(one.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)));
        }
        all
    });
    all.sort_unstable_by_key(|(at, _)| *at);
    all.into_iter().map(|(_, one)| one).collect()
}
