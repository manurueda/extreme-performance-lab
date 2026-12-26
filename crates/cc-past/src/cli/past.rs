//! The sessions that somebody asks about, read one at a time: of each one its numbers stay and what it did goes.

use super::notes::{self, Notes};
use super::screen::Here;
use super::which::{enough, order};
use super::{Cli, Which};
use crate::answer::{Days, Row, Shown};
use crate::count::{self, Prices};
use crate::facts::Session;
use crate::problem::{Problem, why};
use crate::read::{self, Conversations, PROJECTS, Place};
use crate::tell;
use jiff::tz::TimeZone;
use lab_core::lab::Lab;
use std::fs::File;
use std::io::{self, ErrorKind};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};

/// Everything from outside that an answer needs.
pub struct Past {
    conversations: Conversations,
    places: Vec<Place>,
    /// What could not even be looked at.
    unseen: Vec<Problem>,
    /// What each model costs.
    pub prices: Prices,
    /// Whether anybody has said what any of them costs.
    pub priced: bool,
    /// The clock of this computer.
    pub zone: TimeZone,
    /// What is missing in what was read.
    pub notes: Notes,
    /// How many sessions were.
    read: usize,
}

impl Past {
    /// Looks where the conversations are, and reads none.
    pub fn open(cli: &Cli) -> Result<Self, Problem> {
        // Next to the projects, Claude Code has files that look like a session.
        let from = cli.from.clone().or_else(|| Some(usual()?.join(PROJECTS))).ok_or(Problem::NoHome)?;
        let prices = prices(cli.prices.as_deref(), cli.lab.as_deref())?;
        let conversations = Conversations::open(&from)?;
        let (places, unseen) = conversations.places();
        let priced = prices != Prices::default();
        let zone = TimeZone::system();
        Ok(Self { conversations, places, unseen, prices, priced, zone, notes: Notes::default(), read: 0 })
    }

    /// What a screen needs to know.
    pub fn here(&self) -> Here<'_> {
        Here { zone: &self.zone, short: enough(self.places.iter().map(Place::session)), priced: self.priced }
    }

    /// The sessions that somebody asks for, the last to end first, and how many there are without `most`. Of each one
    /// there is its row, and what `keep` leaves of it. What is missing in them is noted, and not what is in the others. A
    /// session that cannot be read is noted too, because nobody knows which one it was, and the rest go on.
    pub fn choose<T>(
        &mut self,
        which: &Which,
        days: Days,
        most: Option<NonZeroUsize>,
        keep: impl Fn(Session) -> T,
    ) -> (Vec<(Row, T)>, usize) {
        self.unseen.drain(..).for_each(|problem| self.notes.problem(problem));
        let mut all = Vec::new();
        for place in &self.places {
            let (session, problems) = match self.conversations.read(place) {
                Ok(read) => read,
                Err(problem) => {
                    self.notes.problem(problem);
                    continue;
                }
            };
            self.read += 1;
            if which.has(session.project.as_deref()) && count::on(&session, days, &self.zone) {
                all.push((count::row(&session, &self.prices), keep(session), problems));
            }
        }
        all.sort_by(|(a, ..), (b, ..)| order(a).cmp(&order(b)));
        let many = all.len();
        all.truncate(most.map_or(many, NonZeroUsize::get));
        let chosen = all.into_iter().map(|(row, kept, problems)| {
            self.notes.session(&row.numbers, problems);
            (row, kept)
        });
        (chosen.collect(), many)
    }

    /// Says why there is no session to answer with.
    pub fn nothing(&self) {
        self.notes.tell([], self.priced);
        if self.read > 0 {
            let read = self.read as i64;
            notes::say(&format!(
                "no session is like that. There {} {} without --project, --since, --until and --limit",
                tell::are(read),
                tell::count(read)
            ));
        } else if self.notes.whole() {
            notes::say("there are no sessions here. --from says where to look");
        }
    }

    /// One session from the inside.
    pub fn show(&mut self, said: &str) -> Result<Shown, Problem> {
        let place = self.find(said)?;
        let (session, problems) = self.one(&place)?;
        let shown = count::show(&session, &self.prices);
        self.notes.session(&shown.row.numbers, problems);
        Ok(shown)
    }

    /// The rows of two sessions. They can be the same one, and then it is read once.
    pub fn two(&mut self, a: &str, b: &str) -> Result<(Row, Row), Problem> {
        let (a, b) = (self.find(a)?, self.find(b)?);
        let first = self.row(&a)?;
        let second = if a == b { first.clone() } else { self.row(&b)? };
        Ok((first, second))
    }

    fn row(&mut self, place: &Place) -> Result<Row, Problem> {
        let (session, problems) = self.one(place)?;
        let row = count::row(&session, &self.prices);
        self.notes.session(&row.numbers, problems);
        Ok(row)
    }

    /// Reads the one that somebody means. If it is in two folders, they can mean the other one.
    fn one(&self, place: &Place) -> Result<(Session, Vec<Problem>), Problem> {
        let id = place.session();
        let many = self.places.iter().filter(|one| one.session() == id).count();
        if many > 1 {
            notes::say(&format!(
                "{many} projects have the session {id}, and this is the one of the first. With --from, the folder of a \
                 project says which one"
            ));
        }
        self.conversations.read(place)
    }

    /// The one that somebody means. If there is none, it can be where nobody could look, and that is said.
    fn find(&mut self, said: &str) -> Result<Place, Problem> {
        let found = read::find(&self.places, said).cloned();
        if found.is_err() {
            self.unseen.drain(..).for_each(|problem| notes::say(&problem.to_string()));
        }
        found
    }
}

fn usual() -> Option<PathBuf> {
    read::usual(std::env::var_os("CLAUDE_CONFIG_DIR"), std::env::var_os("HOME"))
}

/// Where nothing is written: the folder of Claude Code, also the one of the home if a variable says another, the one that
/// somebody says, and their conversations, that can be a link to somewhere else.
pub fn folders(cli: &Cli) -> Vec<PathBuf> {
    let home = read::usual(None, std::env::var_os("HOME"));
    // The folder of one project, such as `-home-ana-shop`, is among those of the others.
    let others = cli.from.as_ref().and_then(|from| {
        let from = from.canonicalize().ok()?;
        let one = from.file_name()?.as_encoded_bytes().starts_with(b"-");
        from.parent().filter(|above| one && above.ends_with(PROJECTS)).map(Path::to_owned)
    });
    let all = cli.from.clone().into_iter().chain(usual()).chain(home).chain(others);
    all.flat_map(|folder| [folder.join(PROJECTS), folder]).collect()
}

/// The prices of the file that somebody says, or those of the lab, that may have none.
fn prices(said: Option<&Path>, lab: Option<&Path>) -> Result<Prices, Problem> {
    let read = match said {
        Some(path) => small(path),
        None => {
            let lab = Lab::find(lab).map_err(|problem| Problem::Lab(why(&problem)))?;
            match small(&lab.prices()) {
                Err(problem) if problem.kind() == ErrorKind::NotFound => return Ok(Prices::default()),
                read => read,
            }
        }
    };
    Prices::parse(&read.map_err(|problem| Problem::NoPrices(problem.kind()))?)
}

fn small(path: &Path) -> io::Result<String> {
    File::open(path).and_then(read::small)
}
