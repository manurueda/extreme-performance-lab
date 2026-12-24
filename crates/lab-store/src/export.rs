//! Tables for other programs: CSV for a spreadsheet, and JSON lines that have everything.
//!
//! ```
//! use lab_store::export::{Format, write};
//! let mut out = Vec::new();
//! write(Format::Csv, &[lab_core::run::example("A", 1200.0)], &mut out).unwrap();
//! let text = String::from_utf8(out).unwrap();
//! assert!(text.starts_with("run_id,dataset,experiment,arm,task,"));
//! assert!(text.contains(",demo,,A,,"));
//! ```

use crate::{MeasureRow, MetricRow, Point};
use lab_core::Observed;
use lab_core::event::Event;
use lab_core::experiment::Experiment;
use lab_core::run::RunRecord;
use serde::Serialize;
use std::borrow::Cow;
use std::io::{Result, Write};

/// How a table is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Format {
    /// One line for each row, and the names in the first one (RFC 4180). What has no place in a column is not there, and
    /// words that a spreadsheet would take for a formula have an apostrophe in front.
    Csv,
    /// One JSON object on each line, with everything.
    JsonLines,
}

/// Something that can be a table.
pub trait Table: Serialize {
    /// The names of the columns.
    const COLUMNS: &'static [&'static str];

    /// Its rows, each with as many cells as there are columns. Nothing in a cell means that it is not known.
    fn rows(&self) -> Vec<Vec<String>>;
}

/// Writes all of them.
pub fn write<'a, T: Table + 'a>(
    format: Format,
    all: impl IntoIterator<Item = &'a T>,
    out: &mut impl Write,
) -> Result<()> {
    if format == Format::Csv {
        line(T::COLUMNS.iter().copied(), out)?;
    }
    for one in all {
        match format {
            Format::Csv => {
                for row in one.rows() {
                    debug_assert_eq!(row.len(), T::COLUMNS.len());
                    line(row.iter().map(String::as_str), out)?;
                }
            }
            Format::JsonLines => {
                serde_json::to_writer(&mut *out, one)?;
                out.write_all(b"\n")?;
            }
        }
    }
    out.flush()
}

fn line<'a>(cells: impl Iterator<Item = &'a str>, out: &mut impl Write) -> Result<()> {
    for (at, cell) in cells.enumerate() {
        if at > 0 {
            out.write_all(b",")?;
        }
        let cell = tame(cell);
        if cell.contains(['"', ',', '\n', '\r']) || cell.trim() != cell {
            write!(out, "\"{}\"", cell.replace('"', "\"\""))?;
        } else {
            out.write_all(cell.as_bytes())?;
        }
    }
    out.write_all(b"\n")
}

/// A spreadsheet works out a cell that begins like a formula, and the name of an arm in a run that somebody sent can be
/// one. With an apostrophe in front it is only words. A number is no formula, whatever its sign.
fn tame(cell: &str) -> Cow<'_, str> {
    if cell.starts_with(['=', '+', '-', '@', '\t', '\r']) && cell.parse::<f64>().is_err() {
        Cow::Owned(format!("'{cell}"))
    } else {
        Cow::Borrowed(cell)
    }
}

fn text(value: &Option<impl ToString>) -> String {
    value.as_ref().map(ToString::to_string).unwrap_or_default()
}

/// How we know it, the number, and the words.
fn observed(value: &Observed<f64>) -> [String; 3] {
    match value {
        Observed::Known(value) => ["known".to_owned(), value.to_string(), String::new()],
        Observed::Estimated { value, method } => ["estimated".to_owned(), value.to_string(), method.clone()],
        Observed::Unknown(why) => ["unknown".to_owned(), String::new(), why.clone()],
    }
}

impl Table for RunRecord {
    const COLUMNS: &'static [&'static str] = &[
        "run_id",
        "dataset",
        "experiment",
        "arm",
        "task",
        "block",
        "repetition",
        "order",
        "cache",
        "copies",
        "started",
        "outcome",
        "valid",
        "horizon_ms",
        "tvc_ms",
        "first_delivery_ms",
        "validation_ms",
        "input_tokens",
        "output_tokens",
        "cache_read_tokens",
        "cache_write_tokens",
        "cost_usd",
        "claude_version",
        "problems",
    ];

    fn rows(&self) -> Vec<Vec<String>> {
        let usage = self.usage.value();
        let claude = self.environment.claude.as_ref();
        vec![vec![
            self.run_id.to_string(),
            self.dataset.to_string(),
            text(&self.experiment),
            self.arm.clone(),
            text(&self.task),
            self.block.to_string(),
            self.repetition.to_string(),
            self.order.to_string(),
            match self.cache {
                lab_core::run::Cache::Cold => "cold".to_owned(),
                lab_core::run::Cache::Warm => "warm".to_owned(),
            },
            self.copies.to_string(),
            self.started.utc.to_string(),
            self.outcome.word().to_owned(),
            self.valid().to_string(),
            self.horizon_ms.to_string(),
            // A time without an accepted result is not one.
            text(&self.tvc_ms.filter(|_| self.outcome.accepted())),
            text(&self.first_delivery_ms),
            text(&self.validation_ms),
            text(&usage.map(|usage| usage.input)),
            text(&usage.map(|usage| usage.output)),
            text(&usage.map(|usage| usage.cache_read)),
            text(&usage.map(|usage| usage.cache_write)),
            text(&self.cost_usd.value()),
            text(&claude.and_then(|claude| claude.version.as_ref())),
            self.problems.join("; "),
        ]]
    }
}

impl Table for Point {
    const COLUMNS: &'static [&'static str] = &[
        "run_id",
        "dataset",
        "at",
        "experiment",
        "arm",
        "task",
        "outcome",
        "valid",
        "state",
        "value",
        "words",
        "claude_version",
        "os",
        "cpu",
        "network",
        "isp",
    ];

    fn rows(&self) -> Vec<Vec<String>> {
        let mut row = vec![
            self.run_id.to_string(),
            self.dataset.to_string(),
            self.at.to_string(),
            text(&self.experiment),
            self.arm.clone(),
            text(&self.task),
            self.outcome.clone(),
            self.valid.to_string(),
        ];
        row.extend(observed(&self.value));
        let environment = &self.environment;
        row.extend([
            text(&self.claude),
            text(&environment.os),
            text(&environment.cpu),
            text(&environment.network),
            text(&environment.isp),
        ]);
        vec![row]
    }
}

impl Table for MetricRow {
    const COLUMNS: &'static [&'static str] =
        &["run_id", "dataset", "experiment", "arm", "task", "name", "state", "value", "words"];

    fn rows(&self) -> Vec<Vec<String>> {
        let mut row = vec![
            self.run_id.to_string(),
            self.dataset.to_string(),
            text(&self.experiment),
            self.arm.clone(),
            text(&self.task),
            self.name.clone(),
        ];
        row.extend(observed(&self.value));
        vec![row]
    }
}

impl Table for MeasureRow {
    const COLUMNS: &'static [&'static str] =
        &["run_id", "dataset", "arm", "probe", "labels", "metric", "unit", "sample", "value"];

    /// One for each sample. What went wrong is a row too, with how many times, so that nobody forgets it.
    fn rows(&self) -> Vec<Vec<String>> {
        let labels: Vec<_> = self.measure.labels.iter().map(|(name, value)| format!("{name}={value}")).collect();
        let labels = labels.join(" ");
        let row = |metric: &str, unit: String, sample: String, value: String| {
            let probe = self.measure.probe.clone();
            let run = [self.run_id.to_string(), self.dataset.to_string(), self.arm.clone(), probe, labels.clone()];
            run.into_iter().chain([metric.to_owned(), unit, sample, value]).collect::<Vec<_>>()
        };
        let mut rows = Vec::new();
        for (metric, series) in &self.measure.metrics {
            let unit = serde_json::to_value(series.unit).unwrap_or_default();
            let unit = unit.as_str().unwrap_or_default();
            for (at, value) in series.samples.iter().enumerate() {
                rows.push(row(metric, unit.to_owned(), at.to_string(), value.to_string()));
            }
        }
        for (what, times) in &self.measure.failures {
            rows.push(row(&format!("failed: {what}"), "count".to_owned(), String::new(), times.to_string()));
        }
        rows
    }
}

impl Table for Event {
    const COLUMNS: &'static [&'static str] = &[
        "utc",
        "mono_ns",
        "source",
        "kind",
        "run_id",
        "session_id",
        "agent_id",
        "parent_id",
        "request_id",
        "tool_call_id",
        "host_id",
        "rest",
    ];

    /// What only some kinds of events have goes together in the last one, as JSON.
    fn rows(&self) -> Vec<Vec<String>> {
        let mut fields = match serde_json::to_value(self) {
            Ok(serde_json::Value::Object(fields)) => fields,
            _ => return Vec::new(),
        };
        fields.remove("v");
        let last = Self::COLUMNS.len() - 1;
        let mut row: Vec<_> = Self::COLUMNS[..last]
            .iter()
            .map(|name| match fields.remove(*name) {
                Some(serde_json::Value::String(text)) => text,
                Some(other) => other.to_string(),
                None => String::new(),
            })
            .collect();
        row.push(if fields.is_empty() { String::new() } else { serde_json::Value::Object(fields).to_string() });
        vec![row]
    }
}

impl Table for Experiment {
    const COLUMNS: &'static [&'static str] =
        &["id", "title", "line", "impact", "owner", "hypothesis", "primary", "arms", "rollback"];

    fn rows(&self) -> Vec<Vec<String>> {
        let word = |value: serde_json::Result<serde_json::Value>| {
            value.ok().and_then(|value| value.as_str().map(str::to_owned)).unwrap_or_default()
        };
        vec![vec![
            self.id.to_string(),
            self.title.clone(),
            word(serde_json::to_value(self.line)),
            word(serde_json::to_value(self.impact)),
            self.owner.clone(),
            self.hypothesis.clone(),
            self.metrics.primary.clone(),
            self.arms.iter().map(|arm| arm.name.as_str()).collect::<Vec<_>>().join("; "),
            self.rollback.clone(),
        ]]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn csv<T: Table>(all: &[T]) -> String {
        let mut out = Vec::new();
        write(Format::Csv, all, &mut out).unwrap();
        String::from_utf8(out).unwrap()
    }

    /// Reads it as a spreadsheet does.
    fn read(text: &str) -> Vec<Vec<String>> {
        let (mut rows, mut row, mut cell, mut quoted) = (Vec::new(), Vec::new(), String::new(), false);
        let mut letters = text.chars().peekable();
        while let Some(letter) = letters.next() {
            match letter {
                '"' if quoted && letters.peek() == Some(&'"') => cell.extend(letters.next()),
                '"' => quoted = !quoted,
                ',' if !quoted => row.push(std::mem::take(&mut cell)),
                '\n' if !quoted => {
                    row.push(std::mem::take(&mut cell));
                    rows.push(std::mem::take(&mut row));
                }
                other => cell.push(other),
            }
        }
        rows
    }

    proptest::proptest! {
        #[test]
        fn whatever_is_in_a_cell_comes_back(cells in proptest::collection::vec("[ -~\n\r\u{e9}]{0,8}", 1..6)) {
            let mut out = Vec::new();
            line(cells.iter().map(String::as_str), &mut out).unwrap();
            let came: Vec<String> = cells.iter().map(|cell| tame(cell).into_owned()).collect();
            proptest::prop_assert_eq!(read(&String::from_utf8(out).unwrap()), [came]);
        }
    }

    #[test]
    fn no_words_are_a_formula_and_numbers_stay_numbers() {
        for (cell, safe) in [
            ("=HYPERLINK(\"http://example.com\")", "'=HYPERLINK(\"http://example.com\")"),
            ("@SUM(A1:A9)", "'@SUM(A1:A9)"),
            ("-fast", "'-fast"),
            ("+1 agent", "'+1 agent"),
            ("\tx", "'\tx"),
            ("-1.5e-7", "-1.5e-7"),
            ("+34", "+34"),
            ("a=b", "a=b"),
            ("", ""),
        ] {
            assert_eq!(tame(cell), safe);
        }
        let run = lab_core::run::example("=1+1", 10.0);
        assert_eq!(read(&csv(&[run]))[1][3], "'=1+1");
    }

    #[test]
    fn a_time_that_was_not_accepted_is_not_a_time() {
        let mut run = lab_core::run::example("a \"b\", c", 10.0);
        run.outcome = lab_core::run::Outcome::TimedOut;
        let rows = read(&csv(&[run]));
        let column = |name: &str| rows[0].iter().position(|one| one == name).unwrap();
        assert_eq!(rows[1][column("arm")], "a \"b\", c");
        assert_eq!(rows[1][column("tvc_ms")], "");
        assert_eq!(rows[1][column("cost_usd")], "");
        assert_eq!(rows[1][column("outcome")], "timed out");
    }

    #[test]
    fn failures_of_a_probe_are_rows() {
        let mut measure = lab_core::measure::Measure::new("net.tls").label("host", "example.com");
        measure.sample("wall_ms", lab_core::measure::Unit::Ms, 1.5);
        measure.failed("timed out");
        let row = MeasureRow { run_id: "r".into(), dataset: lab_core::run::Dataset::Real, arm: "A".into(), measure };
        assert_eq!(
            csv(&[row]).lines().skip(1).collect::<Vec<_>>(),
            [
                "r,real,A,net.tls,host=example.com,wall_ms,ms,0,1.5",
                "r,real,A,net.tls,host=example.com,failed: timed out,count,,1"
            ]
        );
    }
}
