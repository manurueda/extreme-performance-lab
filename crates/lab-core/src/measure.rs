//! What a probe found out.
//!
//! Every program of the lab that measures something prints one [`Measure`] for each thing that it looked at, as a line
//! of JSON, with all the samples and not only their summary. So `cc-bench` can repeat, mix and compare any of them
//! without knowing what they do, and a program that is not ours can join by printing the same.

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

    /// How people write it after the number.
    pub fn suffix(self) -> &'static str {
        match self {
            Self::Ms => " ms",
            Self::Bytes => " B",
            Self::BytesPerSecond => " B/s",
            Self::Count | Self::Ratio => "",
            Self::PerSecond => "/s",
            Self::Tokens => " tok",
            Self::TokensPerSecond => " tok/s",
            Self::Usd => " USD",
            Self::Millijoules => " mJ",
            Self::Watts => " W",
            Self::Celsius => " °C",
        }
    }
}

/// Milliseconds, in what people would say: `0.39 ms`, `46.5 s`, `12m 40s` or `1h 05m`.
pub fn time(ms: f64) -> String {
    if ms < 0.0 {
        return format!("-{}", time(-ms));
    }
    // What would be rounded up to the next unit is said in it.
    if ms < 999.5 {
        return format!("{} ms", digits(ms));
    }
    if ms < 59_950.0 {
        return format!("{} s", digits(ms / 1000.0));
    }
    let seconds = (ms / 1000.0).round() as u64;
    if seconds < 3600 {
        format!("{}m {:02}s", seconds / 60, seconds % 60)
    } else {
        let minutes = (ms / 60_000.0).round() as u64;
        format!("{}h {:02}m", minutes / 60, minutes % 60)
    }
}

/// Three digits that mean something, without zeros at the end.
pub fn digits(value: f64) -> String {
    let size = value.abs();
    let places = if size >= 99.95 {
        0
    } else if size >= 9.995 {
        1
    } else if size >= 0.9995 || size == 0.0 {
        2
    } else {
        3
    };
    let text = format!("{value:.places$}");
    if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_owned() } else { text }
}

/// How much memory or disk, as people say it.
pub fn bytes(mut value: f64) -> String {
    for unit in ["B", "KiB", "MiB", "GiB"] {
        if value.abs() < 1023.5 {
            return format!("{} {unit}", digits(value));
        }
        value /= 1024.0;
    }
    format!("{} TiB", digits(value))
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn times_are_said_as_people_say_them() {
        for (ms, said) in [
            (0.0, "0 ms"),
            (0.39, "0.39 ms"),
            (999.4, "999 ms"),
            (999.6, "1 s"),
            (59_960.0, "1m 00s"),
            (760_000.0, "12m 40s"),
            (3_599_600.0, "1h 00m"),
            (-46_500.0, "-46.5 s"),
        ] {
            assert_eq!(time(ms), said, "{ms}");
        }
    }

    #[test]
    fn sizes_are_said_as_people_say_them() {
        for (size, said) in [
            (0.0, "0 B"),
            (1023.0, "1023 B"),
            (1536.0, "1.5 KiB"),
            (80_647_499_776.0, "75.1 GiB"),
            (3_298_534_883_328.0, "3 TiB"),
        ] {
            assert_eq!(bytes(size), said, "{size}");
        }
    }
}
