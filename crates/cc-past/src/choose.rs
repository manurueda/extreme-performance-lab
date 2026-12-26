//! Which sessions an answer is about.

use crate::session::Session;
use crate::when::When;
use anyhow::{Result, ensure};
use clap::Args;
use jiff::tz::TimeZone;
use lab_trace::Span;

/// What `list` and `cost` can be asked for less with.
#[derive(Debug, Clone, Default, Args)]
pub struct Filter {
    /// Only of the projects with this in their name. Capital letters do not matter
    #[arg(long, value_name = "TEXT")]
    pub project: Option<String>,
    /// Only what was worked from this day on, such as 2026-12-01, or since a moment, such as 2026-12-01T10:00:00Z
    #[arg(long, value_name = "DATE")]
    pub since: Option<When>,
    /// Only what was worked until the end of this day, or until a moment
    #[arg(long, value_name = "DATE")]
    pub until: Option<When>,
    /// Only the newest ones, as many as this
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..))]
    pub limit: Option<u32>,
}

/// The same, with its days as moments of this computer.
#[derive(Debug, Clone)]
pub struct Choice {
    project: Option<String>,
    limit: usize,
    /// What is between these two is asked for. The second one is not inside.
    pub time: Option<Span>,
}

impl Filter {
    /// What it means in this zone.
    pub fn here(&self, zone: &TimeZone) -> Result<Choice> {
        let since = self.since.map(|when| when.first(zone));
        let until = self.until.map(|when| when.after(zone));
        let time = (since.unwrap_or(0), until.unwrap_or(u64::MAX));
        ensure!(time.0 < time.1, "--until is before --since, so there is nothing in between");
        Ok(Choice {
            project: self.project.as_ref().map(|text| text.to_lowercase()),
            limit: self.limit.map_or(usize::MAX, |limit| limit as usize),
            time: (since.is_some() || until.is_some()).then_some(time),
        })
    }
}

impl Choice {
    /// The places of those that were asked for, from sessions with the newest first.
    pub fn of(&self, all: &[Session]) -> Vec<usize> {
        let good = |session: &Session| {
            let name = session.project.as_ref().map(|name| name.to_lowercase());
            let project = self.project.as_ref().is_none_or(|text| name.is_some_and(|name| name.contains(text)));
            project && self.time.is_none_or(|time| worked(session, time))
        };
        let good = all.iter().enumerate().filter(|(_, session)| good(session)).map(|(place, _)| place);
        good.take(self.limit).collect()
    }
}

/// Whether anybody worked in it in this time, or asked the model something without anybody knowing how long that took. If
/// nobody ever worked, whether somebody wrote something.
fn worked(session: &Session, (since, until): Span) -> bool {
    let inside = |span: &Span| span.0 < until && span.1 > since;
    // A stretch can begin and end in the same moment, and then it takes no time and yet it is there.
    let moment = |bounds: Span| bounds.0 < until && bounds.1 >= since && session.busy.is_empty();
    let asked = |at: u64| at >= since && at < until;
    let mut requests = session.agents.iter().flat_map(|agent| &agent.track.requests);
    session.busy.iter().any(inside)
        || session.bounds.is_some_and(moment)
        || requests.any(|request| request.at.is_some_and(asked))
}
