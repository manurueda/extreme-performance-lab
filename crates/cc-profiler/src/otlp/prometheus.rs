//! The numbers of Claude Code added up, for Prometheus.

use lab_core::event::{Body, Event};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// How many different series we keep. A label with a new value every time would fill the memory.
const MOST: usize = 10_000;

/// What `/metrics` answers with.
pub const CONTENT_TYPE: &str = "text/plain; version=0.0.4; charset=utf-8";

type Series = (String, String);

/// The sums, since this program began.
#[derive(Debug, Default)]
pub struct Totals {
    /// By name and labels.
    sums: BTreeMap<Series, f64>,
    /// The last value of each counter that says all since its beginning, by session.
    last: BTreeMap<(Series, String), f64>,
    /// How many did not fit.
    pub lost: u64,
}

impl Totals {
    /// Adds what these events say.
    pub fn add(&mut self, events: &[Event]) {
        for event in events {
            let Body::Metric(metric) = &event.body else { continue };
            let labels = labels(&metric.attributes);
            let series = (counter(&metric.name, metric.unit.as_deref()), labels);
            let more = if metric.delta {
                metric.value
            } else {
                let session = event.session_id.as_ref().map(ToString::to_string).unwrap_or_default();
                let key = (series.clone(), session);
                if self.last.len() >= MOST && !self.last.contains_key(&key) {
                    self.lost += 1;
                    continue;
                }
                let before = self.last.insert(key, metric.value).unwrap_or(0.0);
                // Less than before is a counter that began again.
                if metric.value >= before { metric.value - before } else { metric.value }
            };
            if more < 0.0 {
                continue;
            }
            if self.sums.len() >= MOST && !self.sums.contains_key(&series) {
                self.lost += 1;
                continue;
            }
            *self.sums.entry(series).or_default() += more;
        }
    }

    /// As Prometheus reads it.
    pub fn write(&self, out: &mut String) {
        let mut before = "";
        for ((name, labels), value) in &self.sums {
            if name != before {
                let _ = writeln!(
                    out,
                    "# HELP {name} What Claude Code counts, since cc-profiler began.\n# TYPE {name} counter"
                );
                before = name;
            }
            let _ = writeln!(out, "{name}{labels} {value}");
        }
    }
}

/// The name of a counter as the OpenTelemetry Collector writes it, so that one dashboard is good for both.
fn counter(name: &str, unit: Option<&str>) -> String {
    let mut name: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == ':' { c } else { '_' }).collect();
    if name.starts_with(|first: char| first.is_ascii_digit()) {
        name.insert(0, '_');
    }
    let unit = match unit {
        Some("s") => "seconds",
        Some("ms") => "milliseconds",
        Some("By") => "bytes",
        Some(unit) if !unit.is_empty() && unit.bytes().all(|byte| byte.is_ascii_alphabetic()) => unit,
        _ => "",
    };
    // `active_time.total` is a total already.
    let name = name.strip_suffix("_total").unwrap_or(&name).to_owned();
    if unit.is_empty() || name.ends_with(unit) { format!("{name}_total") } else { format!("{name}_{unit}_total") }
}

fn labels(attributes: &BTreeMap<String, Value>) -> String {
    let mut out = String::new();
    for (name, value) in attributes {
        // One of each prompt would be a series of each prompt.
        if name == "prompt.id" {
            continue;
        }
        let value = match value {
            Value::String(text) => text.clone(),
            Value::Bool(_) | Value::Number(_) => value.to_string(),
            _ => continue,
        };
        out.push(if out.is_empty() { '{' } else { ',' });
        let name: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
        let _ = write!(out, "{name}=\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n"));
    }
    if !out.is_empty() {
        out.push('}');
    }
    out
}

/// One number of ours.
pub fn own(out: &mut String, name: &str, kind: &str, help: &str, values: &[(&str, u64)]) {
    let _ = writeln!(out, "# HELP {name} {help}\n# TYPE {name} {kind}");
    for (labels, value) in values {
        let _ = writeln!(out, "{name}{labels} {value}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lab_core::Clock;
    use lab_core::clock::ManualClock;
    use lab_core::event::{Metric, Source};

    fn metric(name: &str, unit: &str, value: f64, delta: bool, label: (&str, &str)) -> Event {
        let attributes = [(label.0.to_owned(), Value::from(label.1))].into();
        let metric = Metric { name: name.into(), unit: Some(unit.into()), value, delta, attributes };
        Event::new(ManualClock::new().now(), Source::Otel, Body::Metric(metric))
    }

    fn written(totals: &Totals) -> String {
        let mut out = String::new();
        totals.write(&mut out);
        out
    }

    #[test]
    fn deltas_are_added_and_totals_are_not_added_twice() {
        let mut totals = Totals::default();
        let tokens = |value| metric("claude_code.token.usage", "tokens", value, true, ("type", "input"));
        totals.add(&[tokens(3.0), tokens(4.0)]);
        let time = |value| metric("claude_code.active_time.total", "s", value, false, ("type", "a\"b"));
        totals.add(&[time(5.0), time(7.0), time(1.0)]);
        assert_eq!(
            written(&totals),
            "# HELP claude_code_active_time_seconds_total What Claude Code counts, since cc-profiler began.\n\
             # TYPE claude_code_active_time_seconds_total counter\n\
             claude_code_active_time_seconds_total{type=\"a\\\"b\"} 8\n\
             # HELP claude_code_token_usage_tokens_total What Claude Code counts, since cc-profiler began.\n\
             # TYPE claude_code_token_usage_tokens_total counter\n\
             claude_code_token_usage_tokens_total{type=\"input\"} 7\n"
        );
    }

    #[test]
    fn a_label_that_always_changes_does_not_fill_the_memory() {
        let mut totals = Totals::default();
        for number in 0..MOST + 5 {
            totals.add(&[metric("a", "", 1.0, true, ("n", &number.to_string()))]);
        }
        assert_eq!((totals.sums.len(), totals.lost), (MOST, 5));
    }
}
