//! Which sessions somebody asks for, in which order they go, and how much of an id is enough.

use super::Which;
use crate::answer::{Days, Row};
use crate::facts::Moment;
use crate::read::composed;
use anyhow::{Result, bail};
use jiff::civil::Date;
use std::cmp::Reverse;

/// How many letters of an id are said, if no other session begins with the same.
const SHORT: usize = 8;

impl Which {
    /// The days, if there can be one.
    pub fn days(&self) -> Result<Days> {
        if self.since.zip(self.until).is_some_and(|(since, until)| since > until) {
            bail!("--since is after --until, so there is no day between them");
        }
        Ok(Days { since: self.since, until: self.until })
    }

    /// Whether somebody asks for a session of this project. Capital letters or not are the same, and so is an accent that
    /// is not in its letter.
    pub fn has(&self, project: Option<&str>) -> bool {
        let Some(wanted) = &self.project else { return true };
        project.unwrap_or_default().to_lowercase().contains(&composed(wanted).to_lowercase())
    }
}

/// The day that somebody says. An hour next to it would not count, so it is not a day.
pub fn day(text: &str) -> Result<Date, &'static str> {
    text.parse::<Date>().ok().filter(|day| day.to_string() == text).ok_or("a day is like 2026-12-01")
}

/// What to order sessions by: the last to end first, and then the last to start. One that goes on from another has a copy
/// of its lines, so it says that it started when the old one did. Those without a time go last.
pub fn order(row: &Row) -> (Reverse<Option<Moment>>, Reverse<Option<Moment>>, &str) {
    (Reverse(row.ended), Reverse(row.started), &row.session)
}

/// How many letters of each of these ids tell it from all the others.
pub fn enough<'a>(ids: impl IntoIterator<Item = &'a str>) -> usize {
    let mut ids: Vec<&str> = ids.into_iter().collect();
    ids.sort_unstable();
    // The same one can be in two folders, and no letters tell it from itself.
    ids.dedup();
    let alike = |a: &str, b: &str| a.chars().zip(b.chars()).take_while(|(a, b)| a == b).count();
    ids.windows(2).map(|two| alike(two[0], two[1]) + 1).max().unwrap_or(0).max(SHORT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::example::{at, resumed_row};

    #[test]
    fn the_last_to_end_is_first_and_the_ones_without_a_time_are_last() {
        let row = |id: &str, started: Option<i64>, ended: Option<i64>| Row {
            session: id.to_owned(),
            started: started.map(at),
            ended: ended.map(at),
            ..resumed_row()
        };
        let mut rows = [
            row("never", None, None),
            row("b", Some(0), Some(5)),
            row("old", Some(-9), Some(99)),
            row("a", Some(0), Some(5)),
            row("longer", Some(0), Some(6)),
            row("late", Some(3), Some(5)),
            row("short", Some(1), Some(2)),
        ];
        rows.sort_by(|a, b| order(a).cmp(&order(b)));
        let ids: Vec<_> = rows.iter().map(|row| row.session.as_str()).collect();
        assert_eq!(ids, ["old", "longer", "late", "a", "b", "short", "never"]);
    }

    #[test]
    fn an_id_is_as_short_as_it_can_be() {
        assert_eq!(enough([]), 8);
        assert_eq!(enough(["5f3c0000-1", "9a7b0000-1", "5f3c0000-1"]), 8);
        assert_eq!(enough(["5f3c0000-1", "9a7b0000-1", "5f3c0000-2"]), 10);
        assert_eq!(enough(["5f3c0000-1", "5f3c0000-12"]), 11);
    }

    #[test]
    fn a_project_is_found_by_a_part_of_its_name() {
        let which = |project: Option<&str>| Which {
            project: project.map(str::to_owned),
            since: None,
            until: None,
            limit: None,
        };
        assert!(which(None).has(None) && which(Some("HO")).has(Some("shop")) && which(Some("é")).has(Some("CAFÉ")));
        assert!(which(Some("cafe\u{301}")).has(Some("caf\u{e9}s")));
        assert!(!which(Some("shop")).has(None) && !which(Some("shops")).has(Some("shop")));
    }
}
