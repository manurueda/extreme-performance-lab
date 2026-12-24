//! Shows measures to a person.

use lab_core::measure::{Measure, Unit};
use std::fmt::Write as _;

/// The one in the middle.
pub fn median(samples: &[f64]) -> Option<f64> {
    percentile(samples, 0.5)
}

/// The value with this part of all the others below it, from 0 to 1. Between two of them, in proportion.
pub fn percentile(samples: &[f64], part: f64) -> Option<f64> {
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    let place = part.clamp(0.0, 1.0) * sorted.len().checked_sub(1)? as f64;
    let (low, high) = (sorted[place.floor() as usize], sorted[place.ceil() as usize]);
    Some(low + (high - low) * place.fract())
}

/// Adds a measure to the one of the same thing, or to the list if there is none.
pub fn join(measures: &mut Vec<Measure>, one: Measure) {
    let same = measures.iter_mut().find(|before| before.probe == one.probe && before.labels == one.labels);
    let Some(before) = same else { return measures.push(one) };
    for (name, series) in one.metrics {
        series.samples.iter().for_each(|value| before.sample(&name, series.unit, *value));
    }
    for (what, count) in one.failures {
        *before.failures.entry(what).or_default() += count;
    }
}

/// Prints a measure: a line of JSON for programs, or something to read for people.
pub fn show(measure: &Measure, json: bool) -> std::io::Result<()> {
    if json {
        return measure.print();
    }
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    out.write_all(text(measure).as_bytes())?;
    out.flush()
}

fn text(measure: &Measure) -> String {
    let labels: Vec<String> = measure.labels.iter().map(|(name, value)| format!("{name}={value}")).collect();
    let mut text = format!("{}  {}\n", measure.probe, labels.join("  "));
    for (name, series) in &measure.metrics {
        let Some(middle) = median(&series.samples) else { continue };
        let _ = write!(text, "    {name:<24} {:>12}", number(middle, series.unit));
        if series.samples.len() > 1 {
            let edge =
                |part| percentile(&series.samples, part).map(|value| number(value, series.unit)).unwrap_or_default();
            let _ = write!(text, "   from {} to {}, {} times", edge(0.0), edge(1.0), series.samples.len());
        }
        text.push('\n');
    }
    for (what, count) in &measure.failures {
        let _ = writeln!(text, "    failed {count} times: {what}");
    }
    for note in &measure.notes {
        let _ = writeln!(text, "    {note}");
    }
    text
}

fn number(value: f64, unit: Unit) -> String {
    let (value, suffix) = match unit {
        Unit::Bytes if value.abs() >= 1e6 => (value / 1e6, " MB"),
        Unit::BytesPerSecond if value.abs() >= 1e6 => (value / 1e6, " MB/s"),
        _ => (value, unit.suffix()),
    };
    let digits = match value.abs() {
        size if size >= 1000.0 || (matches!(unit, Unit::Count) && value.fract() == 0.0) => 0,
        size if size >= 10.0 => 1,
        size if size >= 0.1 => 2,
        _ => 3,
    };
    format!("{value:.digits$}{suffix}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_middle_is_in_the_middle() {
        assert_eq!(median(&[3.0, 1.0, 2.0]), Some(2.0));
        assert_eq!(median(&[4.0, 1.0, 2.0, 3.0]), Some(2.5));
        assert_eq!(median(&[]), None);
        assert_eq!(percentile(&[1.0, 2.0, 3.0, 4.0, 5.0], 0.95), Some(4.8));
        assert_eq!(percentile(&[7.0], 0.95), Some(7.0));
    }

    #[test]
    fn people_read_it() {
        let mut measure = Measure::new("term.replay").label("terminal", "one");
        for one in [2_500_000.0, 1_500_000.0, 9_000_000.0] {
            measure.sample("speed", Unit::BytesPerSecond, one);
        }
        measure.sample("start_ms", Unit::Ms, 0.0123);
        measure.failed("it did not answer");
        measure.notes.push("Something to know.".into());
        assert_eq!(
            text(&measure),
            "term.replay  terminal=one\n    speed                       2.50 MB/s   from 1.50 MB/s to 9.00 MB/s, 3 times\n    start_ms                     0.012 ms\n    failed 1 times: it did not answer\n    Something to know.\n"
        );
    }
}
