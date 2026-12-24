//! What a probe found out.
//!
//! Every program of the lab that measures something prints one [`Measure`] for each thing that it looked at, as a line
//! of JSON, with all the samples and not only their summary. So `cc-bench` can repeat, mix and compare any of them
//! without knowing what they do, and a program that is not ours can join by printing the same.

use crate::say;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The version of the lines that we write.
pub const VERSION: u32 = 1;

/// What a probe found out about one thing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Measure {
    /// The version of the line: [`VERSION`].
    pub v: u32,
    /// Which probe it was: the program, a point, and what it looked at. Such as `net.tls`.
    pub probe: String,
    /// What tells it apart from others of the same probe: which server, which shell.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub labels: BTreeMap<String, String>,
    /// The numbers, by their name in `docs/metrics.md`.
    pub metrics: BTreeMap<String, Series>,
    /// What went wrong, and how many times. These tries are not in the numbers, so whoever reads has to know.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub failures: BTreeMap<String, u64>,
    /// What whoever reads the numbers has to know.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

impl Measure {
    /// Nothing yet, about this.
    pub fn new(probe: impl Into<String>) -> Self {
        Self {
            v: VERSION,
            probe: probe.into(),
            labels: BTreeMap::new(),
            metrics: BTreeMap::new(),
            failures: BTreeMap::new(),
            notes: Vec::new(),
        }
    }

    /// Tells it apart from others of the same probe.
    pub fn label(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.labels.insert(name.into(), value.into());
        self
    }

    /// Adds one number. The first one decides the unit.
    pub fn sample(&mut self, metric: &str, unit: Unit, value: f64) {
        let series = self.metrics.entry(metric.to_owned()).or_insert_with(|| Series { unit, samples: Vec::new() });
        debug_assert_eq!(series.unit, unit, "{metric} has one unit");
        series.samples.push(value);
    }

    /// Counts something that went wrong.
    pub fn failed(&mut self, what: impl Into<String>) {
        *self.failures.entry(what.into()).or_default() += 1;
    }

    /// Prints it as one line on standard output, whole even if others print too.
    pub fn print(&self) -> std::io::Result<()> {
        use std::io::Write;
        let mut line = serde_json::to_vec(self)?;
        line.push(b'\n');
        let mut out = std::io::stdout().lock();
        out.write_all(&line)?;
        out.flush()
    }
}

/// The numbers of one kind, in the order in which they were taken.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Series {
    /// What they count.
    pub unit: Unit,
    /// All of them.
    pub samples: Vec<f64>,
}

/// What a number counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    /// Milliseconds.
    Ms,
    /// Bytes.
    Bytes,
    /// Bytes per second.
    BytesPerSecond,
    /// Things.
    Count,
    /// Things per second.
    PerSecond,
    /// Tokens.
    Tokens,
    /// Tokens per second.
    TokensPerSecond,
    /// A part of a whole, from 0 to 1.
    Ratio,
    /// Dollars.
    Usd,
    /// Millijoules.
    Millijoules,
    /// Watts.
    Watts,
    /// Degrees Celsius.
    Celsius,
}

impl Unit {
    /// Whether more of it is better, when nobody says otherwise: speeds are, and times, sizes and costs are not. For a
    /// part of a whole or a count it depends on what of, so there is no answer.
    pub fn more_is_better(self) -> Option<bool> {
        match self {
            Self::BytesPerSecond | Self::PerSecond | Self::TokensPerSecond => Some(true),
            Self::Ms | Self::Bytes | Self::Usd | Self::Millijoules | Self::Watts | Self::Celsius => Some(false),
            Self::Count | Self::Ratio | Self::Tokens => None,
        }
    }

    /// So much of it, as people read it.
    pub fn say(self, value: f64) -> String {
        match self {
            _ if !value.is_finite() => say::UNKNOWN.to_owned(),
            Self::Ms => say::time(value),
            Self::Bytes => say::bytes(value),
            Self::BytesPerSecond => format!("{}/s", say::bytes(value)),
            Self::Count => say::count(value),
            Self::PerSecond => format!("{}/s", say::count(value)),
            Self::Tokens => format!("{} tok", say::count(value)),
            Self::TokensPerSecond => format!("{} tok/s", say::count(value)),
            Self::Ratio => say::percent(value),
            Self::Usd => say::usd(value),
            Self::Millijoules => format!("{} J", say::count(value / 1000.0)),
            Self::Watts => format!("{} W", say::digits(value)),
            Self::Celsius => format!("{} °C", say::digits(value)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_unit_is_said_as_people_do() {
        let said = [
            Unit::Ms.say(1234.0),
            Unit::BytesPerSecond.say(2_621_440.0),
            Unit::Ratio.say(0.794),
            Unit::Count.say(1257.0),
            Unit::Watts.say(12.34),
            Unit::Ms.say(f64::NAN),
        ];
        assert_eq!(said, ["1.23 s", "2.5 MiB/s", "79.4%", "1,257", "12.3 W", "unknown"]);
    }

    #[test]
    fn a_line_has_every_sample() {
        let mut measure = Measure::new("net.tls").label("host", "example.com");
        measure.sample("handshake_ms", Unit::Ms, 12.5);
        measure.sample("handshake_ms", Unit::Ms, 11.0);
        measure.failed("timed out");
        measure.failed("timed out");
        let text = serde_json::to_string(&measure).unwrap();
        assert_eq!(
            text,
            r#"{"v":1,"probe":"net.tls","labels":{"host":"example.com"},"metrics":{"handshake_ms":{"unit":"ms","samples":[12.5,11.0]}},"failures":{"timed out":2}}"#
        );
        assert_eq!(serde_json::from_str::<Measure>(&text).unwrap(), measure);
    }
}
