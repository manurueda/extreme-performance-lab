//! Times of the day, and how much there is between them.

use std::fmt;

/// Minutes since midnight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Time(pub u32);

/// From when to when.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub from: Time,
    pub to: Time,
}

impl Time {
    /// Reads a time such as `09:05`.
    pub fn parse(text: &str) -> Option<Self> {
        let (hours, minutes) = text.split_once(':')?;
        let number = |part: &str, limit: u32| {
            let good = (1..=2).contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_digit());
            good.then(|| part.parse::<u32>().ok()).flatten().filter(|number| *number < limit)
        };
        if minutes.len() != 2 {
            return None;
        }
        Some(Self(number(hours, 24)? * 60 + number(minutes, 60)?))
    }
}

impl Span {
    /// Reads two times such as `09:00-12:30`.
    pub fn parse(text: &str) -> Option<Self> {
        let (from, to) = text.split_once('-')?;
        Some(Self { from: Time::parse(from)?, to: Time::parse(to)? })
    }

    /// How long it is.
    pub fn minutes(self) -> u32 {
        self.to.0.abs_diff(self.from.0)
    }
}

/// Minutes as hours, such as `7:05`.
pub fn hours(minutes: u32) -> String {
    format!("{}:{:02}", minutes / 60, minutes % 60)
}

impl fmt::Display for Time {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02}:{:02}", self.0 / 60, self.0 % 60)
    }
}

impl fmt::Display for Span {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}-{}", self.from, self.to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times() {
        assert_eq!(Span::parse("9:00-12:30").unwrap().minutes(), 210);
        assert_eq!(Span::parse("9:00-12:30").unwrap().to_string(), "09:00-12:30");
        assert_eq!(hours(425), "7:05");
        for text in ["24:00", "12:60", "12", "12:5", "123:00", ":30", "-1:00"] {
            assert_eq!(Time::parse(text), None, "{text}");
        }
    }
}
