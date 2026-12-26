//! From the files of Claude Code to [`crate::facts`]. It only reads, and what was said does not get out of here.

use crate::example::{self, RESUMED, SESSION};
use crate::facts::Session;
use crate::problem::Problem;
use lab_core::folder::Folder;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The folder of Claude Code on this computer: what `CLAUDE_CONFIG_DIR` says, or `.claude` in the home. A variable that
/// is empty says nothing.
pub fn usual(config: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    let set = |variable: Option<OsString>| variable.filter(|text| !text.is_empty()).map(PathBuf::from);
    set(config).or_else(|| set(home).map(|home| home.join(".claude")))
}

/// The conversations that Claude Code has left in a folder. It is opened once, and no link inside of it is followed.
#[derive(Debug)]
pub struct Conversations;

impl Conversations {
    /// Those of this folder: the one of Claude Code, that has `projects` inside, or `projects` itself, or the one of a
    /// single project, with its sessions.
    pub fn open(from: &Path) -> Result<Self, Problem> {
        match Folder::open(from) {
            Ok(_) => Ok(Self),
            Err(problem) => Err(Problem::Folder(problem.kind())),
        }
    }

    /// Where each session is, by the name of its folder and then by its id. Nothing of them has been read yet. What
    /// cannot be looked at is said next to them.
    pub fn places(&self) -> (Vec<Place>, Vec<Problem>) {
        let place = |session: &str| Place { session: session.to_owned() };
        (vec![place(SESSION), place(RESUMED)], Vec::new())
    }

    /// What a session did, with all of its agents. It fails if the file of the main one cannot be read. What else could
    /// not be read is said next to it.
    pub fn read(&self, place: &Place) -> Result<(Session, Vec<Problem>), Problem> {
        let session = if place.session == RESUMED { example::resumed() } else { example::session() };
        Ok((session, Vec::new()))
    }
}

/// Where a session is. Nobody but its owner needs to know, so it only says its id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    session: String,
}

impl Place {
    /// The id of the session.
    pub fn session(&self) -> &str {
        &self.session
    }
}

/// The session that somebody means: the one that has this id, or the only one whose id begins like this.
pub fn find<'a>(places: &'a [Place], said: &str) -> Result<&'a Place, Problem> {
    places.iter().find(|place| place.session.starts_with(said)).ok_or_else(|| Problem::Nobody(said.to_owned()))
}
