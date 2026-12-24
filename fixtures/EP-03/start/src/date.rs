//! Days of the calendar.

use std::fmt;

/// A day. They are in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    pub year: u16,
    pub month: u8,
    pub day: u8,
}

/// A week of ISO 8601.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Week {
    pub year: u16,
    pub number: u16,
}

pub fn is_leap(year: u16) -> bool {
    year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
}

pub fn days_in_month(year: u16, month: u8) -> u8 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

impl Date {
    /// Reads a date such as `2026-03-02`.
    pub fn parse(text: &str) -> Option<Self> {
        let bytes = text.as_bytes();
        let digits = |range: std::ops::Range<usize>| {
            let part = text.get(range)?;
            part.bytes().all(|byte| byte.is_ascii_digit()).then(|| part.parse::<u16>().ok()).flatten()
        };
        if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
            return None;
        }
        let (year, month, day) = (digits(0..4)?, digits(5..7)? as u8, digits(8..10)? as u8);
        let good = year >= 1 && (1..=12).contains(&month) && (1..=days_in_month(year, month)).contains(&day);
        good.then_some(Self { year, month, day })
    }

    /// The day after.
    pub fn next(self) -> Self {
        if self.day < days_in_month(self.year, self.month) {
            Self { day: self.day + 1, ..self }
        } else if self.month < 12 {
            Self { month: self.month + 1, day: 1, ..self }
        } else {
            Self { year: self.year + 1, month: 1, day: 1 }
        }
    }

    /// Which day of the year it is, from 1.
    pub fn ordinal(self) -> u16 {
        (1..self.month).map(|month| u16::from(days_in_month(self.year, month))).sum::<u16>() + u16::from(self.day)
    }

    /// From 1, Monday, to 7, Sunday.
    pub fn weekday(self) -> u16 {
        let before = u32::from(self.year) - 1;
        let days = before * 365 + before / 4 - before / 100 + before / 400 + u32::from(self.ordinal());
        // The first day of the year 1 was a Monday.
        ((days - 1) % 7) as u16 + 1
    }

    /// The week where it is.
    pub fn week(self) -> Week {
        Week { year: self.year, number: (self.ordinal() + 10 - self.weekday()) / 7 }
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

impl fmt::Display for Week {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-W{:02}", self.year, self.number)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(text: &str) -> Date {
        Date::parse(text).unwrap()
    }

    #[test]
    fn the_day_after() {
        for (day, next) in [
            ("2026-03-02", "2026-03-03"),
            ("2026-04-30", "2026-05-01"),
            ("2026-12-31", "2027-01-01"),
            ("2028-02-28", "2028-02-29"),
            ("2100-02-28", "2100-03-01"),
        ] {
            assert_eq!(date(day).next(), date(next));
        }
    }

    #[test]
    fn weekdays_and_weeks() {
        assert_eq!(date("2026-03-02").weekday(), 1);
        assert_eq!(date("2000-02-29").weekday(), 2);
        assert_eq!(date("2026-03-02").week().to_string(), "2026-W10");
        assert_eq!(date("2026-03-01").week().to_string(), "2026-W09");
    }

    #[test]
    fn what_is_not_a_date() {
        for text in [
            "2026-02-29",
            "2026-13-01",
            "2026-1-01",
            "2026-01-00",
            "0000-01-01",
            "+026-01-01",
            "2026/01/01",
            "2026-01-0ñ",
        ] {
            assert_eq!(Date::parse(text), None, "{text}");
        }
    }
}
