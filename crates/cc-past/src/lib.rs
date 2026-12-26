//! Where the time and the money of past sessions of Claude Code went.
//!
//! Claude Code leaves a file for each session and one for each of its subagents. This reads them, and nothing else: it
//! starts nothing, asks nobody and writes nothing. [`Past`] is the folder where they are, and what it answers is in
//! [`answer`]:
//!
//! - an agent works in *stretches*, from a message for it to the last thing that it did for it;
//! - what overlaps counts once, so what a session worked and what it waited add up to what it took;
//! - each request counts once, though several lines, agents and sessions have a copy of it;
//! - the *path* gives each moment of work to the one agent for which the end was waiting.
//!
//! Three rules hold everywhere:
//!
//! 1. Nothing that was said comes out: not in an answer, not in a remark and not in a [`Trouble`]. Nor does any path. Only
//!    the names of projects, of agents and of their types do, and with [`names`] not even they.
//! 2. What is not known is nothing, and never a zero.
//! 3. What cannot be read is counted and said, and the rest goes on.

pub mod answer;
mod count;
pub mod names;
pub mod page;
pub mod prices;
mod read;
pub mod when;

use answer::{By, Comparison, Cost, Show, Summary};
use count::Session;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use prices::Prices;
use read::Found;
use read::clean::is_id;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The sessions in a folder: the one that has a folder for each place of work.
#[derive(Debug, Clone)]
pub struct Past {
    /// By id.
    sessions: Vec<Found>,
    remarks: Vec<String>,
}

/// Which sessions somebody asks for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    /// Only those of a project whose name contains this, in capital letters or not.
    pub project: Option<String>,
    /// Only what happened from this moment on.
    pub since: Option<Timestamp>,
    /// Only what happened before this moment.
    pub until: Option<Timestamp>,
    /// Only so many of those that are left, the newest ones.
    pub limit: Option<usize>,
}

/// An answer, and what whoever watches should know of it: a file that could not be read, a session that is there twice.
#[derive(Debug, Clone, PartialEq)]
pub struct Told<T> {
    /// What was asked for.
    pub answer: T,
    /// One line each, without any name or path.
    pub remarks: Vec<String>,
}

/// Why there is no answer. It never quotes a file or says a path.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Trouble {
    /// The folder with all of them.
    #[error("the folder of the sessions could not be read: {0}")]
    Folder(&'static str),
    /// No session has this id, or one that begins so.
    #[error("no session has an id that begins with {0}")]
    NoSession(String),
    /// It has something that no id has.
    #[error("this is not the id of a session, or its beginning: they have letters, digits and `-`")]
    NotAnId,
    /// Several sessions have an id that begins so.
    #[error("{} sessions have an id that begins with {said}: {}", .ids.len(), some(.ids))]
    Several {
        /// How it was said to begin.
        said: String,
        /// The whole ids, in order.
        ids: Vec<String>,
    },
    /// Its files are there, and nobody has worked in them.
    #[error("there is nothing in the session {0} yet")]
    Nothing(String),
    /// Its files are there, and none that could be read has any work.
    #[error("the files of the session {0} could not be read")]
    Unread(String),
    /// Somebody asks for a time that is not one.
    #[error(
        "this is not a date: it is a day such as 2026-12-01, or a moment with its zone such as 2026-12-01T10:00:00Z"
    )]
    When,
    /// The table of prices is not one.
    #[error("the table of prices could not be read: {0}")]
    Prices(String),
}

/// As many ids as somebody can look at.
fn some(ids: &[String]) -> String {
    const ENOUGH: usize = 20;
    let more = ids.len().saturating_sub(ENOUGH);
    let more = if more > 0 { format!(" and {more} more") } else { String::new() };
    format!("{}{more}", ids[..ids.len().min(ENOUGH)].join(", "))
}

impl Past {
    /// The folder of Claude Code of this computer: `projects` in `CLAUDE_CONFIG_DIR` if it says something, or in
    /// `~/.claude`.
    pub fn usual_folder() -> Option<PathBuf> {
        usual(std::env::var_os("CLAUDE_CONFIG_DIR"), std::env::var_os("HOME"))
    }

    /// Looks only at names. A folder that is not there is a [`Trouble`].
    pub fn open(folder: &Path) -> Result<Self, Trouble> {
        let (sessions, remarks) = read::look(folder).map_err(|problem| Trouble::Folder(read::why(&problem)))?;
        Ok(Self { sessions, remarks })
    }

    /// The session with this id, or with an id that begins so. The result is the whole id.
    pub fn find(&self, said: &str) -> Result<String, Trouble> {
        self.one(said).map(|(found, _)| found.id.clone())
    }

    /// The sessions that the filter lets through, from the newest to the oldest.
    pub fn list(&self, filter: &Filter, prices: &Prices) -> Result<Told<Vec<Summary>>, Trouble> {
        let Told { answer: sessions, mut remarks } = self.all();
        for twice in self.sessions.chunk_by(|one, other| one.id == other.id).filter(|them| them.len() > 1) {
            remarks.push(format!("the session {} is in {} folders", twice[0].id, twice.len()));
        }
        let chosen = count::choose(&sessions, filter);
        Ok(Told { answer: chosen.into_iter().map(|place| sessions[place].summary(prices)).collect(), remarks })
    }

    /// One session from the inside, by its id or the beginning of it.
    pub fn show(&self, id: &str, prices: &Prices) -> Result<Told<Show>, Trouble> {
        let Told { answer, remarks } = self.read(id)?;
        Ok(Told { answer: answer.show(prices), remarks })
    }

    /// What the sessions cost together that the filter lets through, in groups. Of a session that began before the time
    /// of the filter only the requests in that time count. The days are those of this zone.
    pub fn cost(&self, by: By, filter: &Filter, prices: &Prices, zone: &TimeZone) -> Result<Told<Vec<Cost>>, Trouble> {
        let Told { answer: sessions, mut remarks } = self.all();
        let chosen = count::choose(&sessions, filter);
        // The other answers have a number for them.
        let broken: u64 = chosen.iter().map(|place| sessions[*place].broken).sum();
        match broken {
            0 => {}
            1 => remarks.push("1 line is broken, and nobody knows what it cost".to_owned()),
            _ => remarks.push(format!("{broken} lines are broken, and nobody knows what they cost")),
        }
        Ok(Told { answer: count::cost(&sessions, &chosen, by, filter, prices, zone), remarks })
    }

    /// Two sessions, and what the second one has and the first one has not.
    pub fn compare(&self, a: &str, b: &str, prices: &Prices) -> Result<Told<Comparison>, Trouble> {
        let (a, b) = (self.read(a)?, self.read(b)?);
        let mut remarks = a.remarks;
        // Both can be the same one.
        remarks.extend(b.remarks.into_iter().filter(|_| a.answer.id != b.answer.id));
        Ok(Told { answer: Comparison::of(a.answer.summary(prices), b.answer.summary(prices)), remarks })
    }

    /// Reads all of them. Those in which nobody has worked are not there.
    fn all(&self) -> Told<Vec<Session>> {
        let found: Vec<&Found> = self.sessions.iter().collect();
        let (read, more) = read::read(&found);
        let answer = found.iter().zip(read).filter_map(|(found, read)| Session::of(&found.id, read)).collect();
        Told { answer, remarks: self.remarks.iter().cloned().chain(more).collect() }
    }

    /// Reads one, and says why if there is nothing in it.
    fn read(&self, said: &str) -> Result<Told<Session>, Trouble> {
        let (found, twice) = self.one(said)?;
        let (mut read, more) = read::read(&[found]);
        let read = read.pop().unwrap_or_default();
        let unread = read.unread > 0;
        let nothing = || if unread { Trouble::Unread(found.id.clone()) } else { Trouble::Nothing(found.id.clone()) };
        let answer = Session::of(&found.id, read).ok_or_else(nothing)?;
        Ok(Told { answer, remarks: twice.into_iter().chain(more).collect() })
    }

    /// The session that somebody means, and a remark if it is not the only one with that id.
    fn one(&self, said: &str) -> Result<(&Found, Option<String>), Trouble> {
        if !is_id(said) {
            return Err(Trouble::NotAnId);
        }
        let begin: Vec<&Found> = self.sessions.iter().filter(|one| one.id.starts_with(said)).collect();
        // A whole id is that session, also if another one goes on after it.
        let whole = begin.iter().copied().filter(|one| one.id == said).collect::<Vec<_>>();
        let these = if whole.is_empty() { begin } else { whole };
        let mut ids: Vec<String> = these.iter().map(|one| one.id.clone()).collect();
        ids.dedup();
        if ids.len() > 1 {
            return Err(Trouble::Several { said: said.to_owned(), ids });
        }
        let last = these.iter().copied().max_by_key(|one| one.written());
        let found = last.ok_or_else(|| Trouble::NoSession(said.to_owned()))?;
        let twice = (these.len() > 1).then(|| {
            format!("the session {} is in {} folders, and this is the one written last", found.id, these.len())
        });
        Ok((found, twice))
    }
}

/// Where Claude Code keeps its sessions, from what the variables say.
fn usual(configuration: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    let said = |variable: Option<OsString>| variable.filter(|text| !text.is_empty()).map(PathBuf::from);
    said(configuration).or_else(|| Some(said(home)?.join(".claude"))).map(|folder| folder.join("projects"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_of_claude_code_is_where_its_variable_says() {
        let of = |configuration: Option<&str>, home: Option<&str>| {
            usual(configuration.map(OsString::from), home.map(OsString::from))
        };
        assert_eq!(of(Some("/work"), Some("/home/ana")), Some("/work/projects".into()));
        assert_eq!(of(Some(""), Some("/home/ana")), Some("/home/ana/.claude/projects".into()));
        assert_eq!(of(None, Some("/home/ana")), Some("/home/ana/.claude/projects".into()));
        assert_eq!(of(None, None), None);
    }

    #[test]
    fn a_long_list_of_ids_is_cut() {
        let ids: Vec<String> = (0..25).map(|n| format!("a{n}")).collect();
        let trouble = Trouble::Several { said: "a".to_owned(), ids }.to_string();
        assert!(trouble.starts_with("25 sessions have an id that begins with a: a0, a1, "), "{trouble}");
        assert!(trouble.ends_with("a18, a19 and 5 more"), "{trouble}");
    }
}
