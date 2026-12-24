//! Bookings as text.

use crate::{Booking, Minute};
use std::fmt;

/// A line that is not a booking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// Which line, from 1.
    pub line: usize,
    /// What is wrong with it.
    pub what: &'static str,
}

impl fmt::Display for Problem {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(to, "line {}: {}", self.line, self.what)
    }
}

/// Reads one booking for each line. Empty lines, and those that begin with `#`, say nothing.
pub fn parse(text: &str) -> Result<Vec<Booking<Minute>>, Problem> {
    let mut bookings = Vec::new();
    for (at, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        bookings.push(booking(line).map_err(|what| Problem { line: at + 1, what })?);
    }
    Ok(bookings)
}

fn booking(line: &str) -> Result<Booking<Minute>, &'static str> {
    let mut parts = line.splitn(5, ' ');
    let mut next = |what| parts.next().ok_or(what);
    let resource = next("no resource")?.parse().map_err(|_| "the resource is not a number")?;
    let start = next("no start")?.parse().map_err(|_| "the start is not a number of minutes")?;
    let end = next("no end")?.parse().map_err(|_| "the end is not a number of minutes")?;
    let load = u64::from(next("no load")?.parse::<u32>().map_err(|_| "the load is not a number")?);
    if end <= start {
        return Err("it ends before it begins");
    }
    Ok(Booking { resource, start: Minute(start), end: Minute(end), load, label: next("no label")?.to_owned() })
}
