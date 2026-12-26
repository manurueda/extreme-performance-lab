//! Moments and days: in UTC for a program, and on the clock of this computer for a person.

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan, ZonedDateTime};
use serde::{Serialize, Serializer};

/// A moment, in milliseconds since 1970. As JSON it is in UTC, such as `2026-12-01T10:00:00.000Z`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Moment(pub u64);

impl Moment {
    fn time(self) -> Timestamp {
        let ms = i64::try_from(self.0).unwrap_or(i64::MAX);
        Timestamp::from_millisecond(ms).unwrap_or(Timestamp::MAX)
    }

    fn here(self, zone: &TimeZone) -> ZonedDateTime {
        self.time().to_zoned_datetime(zone.clone())
    }

    /// The day on the calendar of this zone, such as `2026-12-01`.
    pub fn day(self, zone: &TimeZone) -> String {
        self.here(zone).strftime("%Y-%m-%d").to_string()
    }

    /// The day and the minute.
    pub fn minute(self, zone: &TimeZone) -> String {
        self.here(zone).strftime("%Y-%m-%d %H:%M").to_string()
    }

    /// The day and the second.
    pub fn second(self, zone: &TimeZone) -> String {
        self.here(zone).strftime("%Y-%m-%d %H:%M:%S").to_string()
    }

    /// The same without the year, for where somebody has already said it.
    pub fn day_and_clock(self, zone: &TimeZone) -> String {
        self.here(zone).strftime("%m-%d %H:%M:%S").to_string()
    }

    /// The day of the month and the minute, for where there is little room.
    pub fn brief(self, zone: &TimeZone) -> String {
        self.here(zone).strftime("%m-%d %H:%M").to_string()
    }

    /// Only the hour, the minute and the second.
    pub fn clock(self, zone: &TimeZone) -> String {
        self.here(zone).strftime("%H:%M:%S").to_string()
    }
}

impl Serialize for Moment {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.collect_str(&format_args!("{}.{:03}Z", self.time().strftime("%Y-%m-%dT%H:%M:%S"), self.0 % 1000))
    }
}

/// What somebody says with `--since` or `--until`: a day of this computer, or a moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    /// All of that day.
    Day(Date),
    /// Exactly then.
    At(Timestamp),
}

impl std::str::FromStr for When {
    type Err = &'static str;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        // A day is also the beginning of a moment, and jiff would take the rest of one for nothing.
        match text.parse::<Timestamp>() {
            Ok(at) => Ok(Self::At(at)),
            Err(_) if text.len() == "2026-12-01".len() => text.parse().map(Self::Day).map_err(|_| HOW),
            Err(_) => Err(HOW),
        }
    }
}

const HOW: &str = "it is a day, such as 2026-12-01, or a moment, such as 2026-12-01T10:00:00Z";

impl When {
    /// The first millisecond that is inside, if it is the beginning.
    pub fn first(self, zone: &TimeZone) -> u64 {
        match self {
            // Even if it is the last one of all, something can be after it.
            Self::Day(day) => midnight(day, zone).min(u64::MAX - 1),
            Self::At(at) => ms(at),
        }
    }

    /// The first millisecond that is not inside any more, if it is the end. A day is inside until its end.
    pub fn after(self, zone: &TimeZone) -> u64 {
        match self {
            Self::Day(day) => midnight(day.saturating_add(1.day()), zone),
            Self::At(at) => ms(at).saturating_add(1),
        }
    }
}

/// What is before 1970 is then, and what is after all the days that there are, never.
fn midnight(day: Date, zone: &TimeZone) -> u64 {
    let beyond = if day.year() > 1970 { u64::MAX } else { 0 };
    day.to_zoned_datetime(zone.clone()).map_or(beyond, |time| ms(time.timestamp()))
}

/// Milliseconds since 1970. What was before is then.
pub(crate) fn ms(at: Timestamp) -> u64 {
    u64::try_from(at.as_millisecond()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEN: u64 = 1_796_119_200_000;

    #[test]
    fn a_moment_is_written_in_the_same_way_always() {
        let said = |ms| serde_json::to_value(Moment(ms)).unwrap();
        assert_eq!(said(TEN), "2026-12-01T10:00:00.000Z");
        assert_eq!(said(TEN + 7), "2026-12-01T10:00:00.007Z");
        assert_eq!(said(0), "1970-01-01T00:00:00.000Z");
    }

    #[test]
    fn a_day_that_is_beyond_all_is_not_before_any() {
        let last: When = "9999-12-31".parse().unwrap();
        assert_eq!((last.first(&TimeZone::UTC), last.after(&TimeZone::UTC)), (u64::MAX - 1, u64::MAX));
        let old: When = "0001-01-01".parse().unwrap();
        assert_eq!((old.first(&TimeZone::UTC), old.after(&TimeZone::UTC)), (0, 0));
    }

    #[test]
    fn a_day_begins_and_ends_on_the_clock_of_this_computer() {
        let madrid = TimeZone::fixed(jiff::tz::offset(1));
        let day: When = "2026-12-01".parse().unwrap();
        let hour = 3_600_000;
        assert_eq!((day.first(&madrid), day.after(&madrid)), (TEN - 11 * hour, TEN + 13 * hour));
        assert_eq!(Moment(TEN + 13 * hour).day(&madrid), "2026-12-02");
        assert_eq!(Moment(TEN).minute(&madrid), "2026-12-01 11:00");
        let at: When = "2026-12-01T10:00:00Z".parse().unwrap();
        assert_eq!((at.first(&madrid), at.after(&madrid)), (TEN, TEN + 1));
        for wrong in ["", "today", "2026-13-01", "2026-12-01T10:00", "1/12/2026", "2026-12"] {
            assert!(wrong.parse::<When>().is_err(), "{wrong}");
        }
    }
}
