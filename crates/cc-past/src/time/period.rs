//! The days, by the clock of this computer.

use super::{Times, Work};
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
        self.from <= at && at < self.until
    }

    /// How long somebody worked in it.
    pub fn worked(&self, work: &Work) -> Ms {
        work.between(self.from, self.until)
    }

    /// Whether somebody worked in it. If nobody worked for any time, whether the session began in it.
    pub fn touches(&self, times: &Times) -> bool {
        let spans = times.work.spans();
        self.has(times.whole.0) || spans.iter().any(|span| span.0 < self.until && self.from < span.1)
    }
}

/// The moment that somebody typed. Of a day, when it begins, or when the next one does if it has to be whole inside.
fn edge(text: &str, zone: &TimeZone, whole: bool) -> Option<Ms> {
    let at = if let Ok(at) = text.parse::<Timestamp>() {
        at
    } else if text.contains(['T', 't', ' ']) {
        zone.to_timestamp(text.parse::<DateTime>().ok()?).ok()?
    } else {
        let day: Date = text.parse().ok()?;
        let first = if whole { day.tomorrow().ok()? } else { day };
        zone.to_timestamp(first.at(0, 0, 0, 0)).ok()?
    };
    Some(u64::try_from(at.as_millisecond()).unwrap_or(0))
}

/// The day of a moment by this clock: `2026-12-01`.
pub fn day(at: Ms, zone: &TimeZone) -> String {
    let at = zone.to_datetime(crate::json::Utc(at).stamp());
    format!("{:04}-{:02}-{:02}", at.year(), at.month(), at.day())
}
