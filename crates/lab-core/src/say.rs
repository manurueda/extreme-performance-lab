//! Numbers as people read them. The page of `cc-report` does the same for the dashboard, and a test keeps both together.

/// What stands in the place of a number that nobody knows. The reason goes next to it or below.
pub const UNKNOWN: &str = "unknown";

/// What a metric counts, by its name in `docs/metrics.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unit {
    Ms,
    Bytes,
    Usd,
    Share,
    PerSecond,
    PerHour,
    Millijoules,
    Celsius,
    /// One of these words, from the best to the worst.
    Level(&'static [&'static str]),
    Count,
}

/// How short of memory the system says it is: [`crate::event::Pressure`], in its order.
const PRESSURE: &[&str] = &["normal", "warning", "critical"];
/// How hot the system says it is: [`crate::event::Thermal`], in its order.
const HEAT: &[&str] = &["nominal", "fair", "serious", "critical"];

fn unit(metric: &str) -> Unit {
    let words: Vec<&str> = metric.split('_').collect();
    let has = |word: &str| words.contains(&word);
    if has("tps") || metric.ends_with("_per_s") {
        Unit::PerSecond
    } else if metric.ends_with("_per_h") {
        Unit::PerHour
    } else if has("ms") {
        Unit::Ms
    } else if has("bytes") {
        Unit::Bytes
    } else if has("usd") {
        Unit::Usd
    } else if has("mj") {
        Unit::Millijoules
    } else if has("ratio") || has("share") || has("rate") {
        Unit::Share
    } else if metric.starts_with("memory_pressure") {
        Unit::Level(PRESSURE)
    } else if metric.starts_with("thermal") {
        Unit::Level(HEAT)
    } else if metric.ends_with("_c") {
        Unit::Celsius
    } else {
        Unit::Count
    }
}

/// A number of this metric, with its unit.
pub fn number(metric: &str, value: f64) -> String {
    if !value.is_finite() {
        return UNKNOWN.to_owned();
    }
    match unit(metric) {
        Unit::Ms => time(value),
        Unit::Bytes => bytes(value),
        Unit::Usd => usd(value),
        Unit::Share => percent(value),
        Unit::PerSecond => format!("{}/s", count(value)),
        Unit::PerHour => format!("{}/h", count(value)),
        Unit::Millijoules => format!("{} J", count(value / 1000.0)),
        Unit::Celsius => format!("{} °C", digits(value)),
        Unit::Level(words) => level(words, value),
        Unit::Count => count(value),
    }
}

/// The word of a level. The median of some runs can be between two.
fn level(words: &[&str], value: f64) -> String {
    let word = |at: f64| (at >= 0.0).then(|| words.get(at as usize)).flatten();
    match (word(value.floor()), word(value.ceil())) {
        (Some(low), Some(high)) if low == high => (*low).to_owned(),
        (Some(low), Some(high)) => format!("{low} to {high}"),
        _ => count(value),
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

/// Dollars.
pub fn usd(value: f64) -> String {
    if value < 0.0 {
        return format!("-{}", usd(-value));
    }
    // It would be rounded to nothing, and it is not.
    if value > 0.0 && value < 0.000_05 {
        return "<$0.0001".to_owned();
    }
    if value == 0.0 || value >= 1.0 { format!("${value:.2}") } else { format!("${value:.4}") }
}

/// A part of a whole.
pub fn percent(share: f64) -> String {
    let text = format!("{:.1}", share * 100.0);
    format!("{}%", text.strip_suffix(".0").unwrap_or(&text))
}

/// How many times.
pub fn times(value: f64) -> String {
    format!("{value:.2}x")
}

/// How many there are of something: whole ones with commas, and three digits of what is not whole.
pub fn count(value: f64) -> String {
    if value.abs() < 999.5 {
        return digits(value);
    }
    let whole = format!("{:.0}", value.abs());
    let mut text = String::new();
    for (place, digit) in whole.chars().enumerate() {
        if place > 0 && (whole.len() - place) % 3 == 0 {
            text.push(',');
        }
        text.push(digit);
    }
    if value < 0.0 { format!("-{text}") } else { text }
}

/// So many of something, whose name takes an `s` when it is not one.
pub fn many(count: usize, what: &str) -> String {
    format!("{count} {what}{}", if count == 1 { "" } else { "s" })
}

/// Numbers and how they are said. The tests hold this module and the page to them.
pub const EXAMPLES: &[(&str, f64, &str)] = &[
    ("tvc_ms", 0.0, "0 ms"),
    ("tvc_ms", 0.4567, "0.457 ms"),
    ("wall_ms", 12.34, "12.3 ms"),
    ("wall_ms", 999.4, "999 ms"),
    ("wall_ms", 999.6, "1 s"),
    ("ttft_ms_p95", 1234.0, "1.23 s"),
    ("tvc_ms", 59_960.0, "1m 00s"),
    ("tvc_ms", 760_000.0, "12m 40s"),
    ("tvc_ms", 1_860_000.0, "31m 00s"),
    ("tvc_ms", 3_599_600.0, "1h 00m"),
    ("tvc_ms", 7_260_000.0, "2h 01m"),
    ("max_rss_bytes", 1536.0, "1.5 KiB"),
    ("memory_used_bytes", 17_179_869_184.0, "16 GiB"),
    ("cost_usd", 0.0123, "$0.0123"),
    ("cost_usd", 12.0, "$12.00"),
    ("cost_usd", -0.5, "-$0.5000"),
    ("cost_usd", 0.000_01, "<$0.0001"),
    ("cache_share", 0.905, "90.5%"),
    ("cpu_ratio", 1.0, "100%"),
    ("tps_task", 2840.0, "2,840/s"),
    ("tps_active", 71.26, "71.3/s"),
    ("goodput_per_h", 4.5, "4.5/h"),
    ("energy_mj", 1500.0, "1.5 J"),
    ("agents_peak", 48.0, "48"),
    ("temperature_c", 91.53, "91.5 °C"),
    ("memory_pressure_worst", 1.0, "warning"),
    ("memory_pressure_worst", 0.5, "normal to warning"),
    ("memory_pressure_ratio", 0.125, "12.5%"),
    ("thermal_worst", 3.0, "critical"),
    ("thermal_level", 4.0, "4"),
    ("output_tokens", 1_234_567.0, "1,234,567"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_said_as_people_say_them() {
        for (metric, value, said) in EXAMPLES {
            assert_eq!(number(metric, *value), *said, "{metric} {value}");
        }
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
