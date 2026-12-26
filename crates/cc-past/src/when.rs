//! What a person writes after `--since` and `--until`: a day, which is that of their clock, or a moment with its zone.

use crate::Trouble;
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;

/// From when on. A day is its beginning.
pub fn since(said: &str, zone: &TimeZone) -> Result<Timestamp, Trouble> {
    moment(said, zone, Some)
}

/// Until when, without that moment. A day is the beginning of the next one, so all of it is in.
pub fn until(said: &str, zone: &TimeZone) -> Result<Timestamp, Trouble> {
    moment(said, zone, |day| day.tomorrow().ok())
}

fn moment(said: &str, zone: &TimeZone, begins: impl Fn(Date) -> Option<Date>) -> Result<Timestamp, Trouble> {
    // Whoever writes a time without its zone gets no day in its place.
    let day = said.len() == "2026-12-01".len() && said.bytes().all(|one| one.is_ascii_digit() || one == b'-');
    let at = if day {
        // Where the clock jumps over midnight, a day begins after it.
        said.parse().ok().and_then(begins).and_then(|day| zone.to_timestamp(day.at(0, 0, 0, 0)).ok())
    } else {
        said.parse().ok()
    };
    at.ok_or(Trouble::When)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> Result<Timestamp, Trouble> {
        Ok(text.parse().unwrap())
    }

    #[test]
    fn a_day_is_that_of_the_clock_of_whoever_asks() {
        let east = TimeZone::posix("<+02>-2").unwrap();
        assert_eq!(since("2026-12-01", &TimeZone::UTC), at("2026-12-01T00:00:00Z"));
        assert_eq!(until("2026-12-01", &TimeZone::UTC), at("2026-12-02T00:00:00Z"));
        assert_eq!(since("2026-12-01", &east), at("2026-11-30T22:00:00Z"));
        assert_eq!(until("2026-12-31", &east), at("2026-12-31T22:00:00Z"));
    }

    #[test]
    fn a_day_with_another_length_is_still_whole() {
        // Central Europe: the 25th of October of 2026 has 25 hours.
        let zone = TimeZone::posix("CET-1CEST,M3.5.0,M10.5.0/3").unwrap();
        assert_eq!(since("2026-10-25", &zone), at("2026-10-24T22:00:00Z"));
        assert_eq!(until("2026-10-25", &zone), at("2026-10-25T23:00:00Z"));
        // A zone that goes from midnight to one o'clock.
        let jumps = TimeZone::posix("<-03>3<-02>,M10.3.0/0,M2.3.0/0").unwrap();
        assert_eq!(since("2026-10-18", &jumps), at("2026-10-18T03:00:00Z"));
    }

    #[test]
    fn a_moment_with_its_zone_is_that_moment() {
        for said in ["2026-12-01T10:00:00Z", "2026-12-01T12:00:00+02:00"] {
            assert_eq!(since(said, &TimeZone::UTC), at("2026-12-01T10:00:00Z"));
            assert_eq!(until(said, &TimeZone::UTC), at("2026-12-01T10:00:00Z"));
        }
    }

    #[test]
    fn what_is_not_a_date_is_said_without_repeating_it() {
        for said in ["", "SECRET", "2026-13-01", "2026-02-30", "2026-12-01T10:00:00", "01-12-2026", "9999999999"] {
            let trouble = since(said, &TimeZone::UTC).unwrap_err();
            assert!(!trouble.to_string().contains("SECRET"));
            assert_eq!(until(said, &TimeZone::UTC), Err(trouble), "{said}");
        }
        assert_eq!(until("9999-12-31", &TimeZone::UTC), Err(Trouble::When));
    }
}
