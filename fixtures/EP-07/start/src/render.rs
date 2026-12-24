//! The report as text.

use crate::{Booking, Minute, Report};
use std::fmt::Write;

/// What the command prints.
pub fn render(bookings: &[Booking<Minute>], report: &Report<Minute>) -> String {
    let mut text = String::new();
    // Writing to a String does not fail.
    let _ = write(&mut text, bookings, report);
    text
}

fn write(to: &mut String, bookings: &[Booking<Minute>], report: &Report<Minute>) -> std::fmt::Result {
    writeln!(to, "bookings {}", bookings.len())?;
    for (resource, pairs) in &report.conflicts {
        writeln!(to, "conflicts {resource} {pairs}")?;
    }
    if let Some(busiest) = &report.busiest {
        writeln!(to, "busiest {} {}", busiest.at.0, busiest.load)?;
    }
    for (resource, gap) in &report.gaps {
        match gap {
            Some(gap) => writeln!(to, "gap {resource} {} {}", gap.from.0, gap.to.0)?,
            None => writeln!(to, "gap {resource} none")?,
        }
    }
    for (at, previous) in report.previous.iter().enumerate() {
        if let Some(previous) = previous {
            writeln!(to, "previous {at} {previous}")?;
        }
    }
    for group in &report.twins {
        let group: Vec<String> = group.iter().map(usize::to_string).collect();
        writeln!(to, "twins {}", group.join(" "))?;
    }
    for (at, length) in report.typical.iter().enumerate() {
        writeln!(to, "typical {at} {length}")?;
    }
    Ok(())
}
