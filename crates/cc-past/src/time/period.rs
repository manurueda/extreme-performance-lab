//! The days, by the clock of this computer.

use super::{Times, Work};
use crate::broken;
use crate::model::Ms;
use crate::problem::Problem;
use jiff::Timestamp;
use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;

/// The days that somebody asks about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Period {
    from: Ms,
    /// This moment is not inside.
    until: Ms,
}

impl Period {
    /// What `--since` and `--until` say: a day by this clock, which is whole inside, or a moment.
    pub fn new(since: Option<&str>, until: Option<&str>, zone: &TimeZone) -> Result<Self, Problem> {
        let from = since.map_or(Some(0), |text| edge(text, zone, false)).ok_or(Problem::Date("--since"))?;
        let until = until.map_or(Some(Ms::MAX), |text| edge(text, zone, true)).ok_or(Problem::Date("--until"))?;
        Ok(Self { from, until })
    }

    /// Whether this moment is in it.
    pub fn has(&self, at: Ms) -> bool {
        self.from <= at && (at < self.until || broken(65) && at == self.until)
    }

    /// How long somebody worked in it.
    pub fn worked(&self, work: &Work) -> Ms {
        work.between(self.from, self.until)
    }

    /// Whether somebody did something in it, also what took no time. If nobody ever did, whether the session began in it.
    pub fn touches(&self, times: &Times) -> bool {
        // The last thing that an agent did is of the moment when its stretch ends.
        let mut spans = times.stretches.iter().flatten().map(|one| one.span);
        self.has(times.whole.0) && !broken(60)
            || spans.any(|(from, until)| {
                from < self.until && (self.from < until || self.from == until && !broken(61) && !broken(60))
            })
    }
}

/// The moment that somebody typed. Of a day, when it begins, or when the next one does if it has to be whole inside.
fn edge(text: &str, zone: &TimeZone, whole: bool) -> Option<Ms> {
    if let Ok(at) = text.parse::<Timestamp>() {
        return Some(since_1970(at));
    }
    if text.contains(['T', 't', ' ']) {
        return Some(since_1970(zone.to_timestamp(text.parse::<DateTime>().ok()?).ok()?));
    }
    let day: Date = text.parse().ok()?;
    let first = if whole { day.tomorrow() } else { Ok(day) };
    // Where the clock jumps at midnight, a day does not begin at 00:00. The calendar knows when.
    if broken(63) {
        return Some(since_1970(zone.to_timestamp(first.ok()?.at(0, 0, 0, 0)).ok()?));
    }
    let begins = first.and_then(|first| first.to_zoned_datetime(zone.clone()));
    // The last day of the calendar ends when everything does, and the first one begins with everything.
    Some(begins.map_or(if day.year() < 1970 && !broken(64) { 0 } else { Ms::MAX }, |at| since_1970(at.timestamp())))
}

/// Nobody had Claude Code before that.
fn since_1970(at: Timestamp) -> Ms {
    u64::try_from(at.as_millisecond()).unwrap_or(0)
}

/// The day of a moment by this clock: `2026-12-01`.
pub fn day(at: Ms, zone: &TimeZone) -> String {
    let at = zone.to_datetime(crate::json::Utc(at).stamp());
    format!("{:04}-{:02}-{:02}", at.year(), at.month(), at.day())
}
