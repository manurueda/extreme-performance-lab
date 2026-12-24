//! What people read of a number: the number, how sure it is, between which two it is, and whether somebody measured it.

use lab_core::Observed;
use lab_core::run::Dataset;
pub use lab_core::say::*;
use lab_stats::Interval;

/// A number that somebody measured, estimated or does not know. An estimate begins with `~`.
pub fn observed(metric: &str, value: &Observed<f64>) -> String {
    match value {
        Observed::Known(value) => number(metric, *value),
        Observed::Estimated { value, .. } => format!("~{}", number(metric, *value)),
        Observed::Unknown(_) => UNKNOWN.to_owned(),
    }
}

/// How we know a number: nothing if it was measured.
pub fn how<T>(value: &Observed<T>) -> String {
    match value {
        Observed::Known(_) => String::new(),
        Observed::Estimated { method, .. } => format!("estimated: {method}"),
        Observed::Unknown(why) => why.clone(),
    }
}

/// A number with the two between which it is.
pub fn interval(value: Option<&Interval>, show: impl Fn(f64) -> String) -> String {
    value.map_or_else(
        || UNKNOWN.to_owned(),
        |one| format!("{} [{} to {}]", show(one.estimate), show(one.low), show(one.high)),
    )
}

/// What nobody may miss about where the numbers come from. Real ones need no warning.
pub fn warning(dataset: Dataset) -> Option<&'static str> {
    match dataset {
        Dataset::Real => None,
        Dataset::Simulated => Some(
            "SIMULATED: our own provider answered in the place of the model. This says nothing about the quality of \
             the work or the speed of the model.",
        ),
        Dataset::Demo => Some(
            "DEMO: these numbers are invented, to show what a report looks like. Nobody measured anything, and they \
             promise nothing.",
        ),
    }
}

/// The name of a table, with where its numbers come from if they are not real.
pub fn heading(dataset: Dataset, text: &str) -> String {
    match dataset {
        Dataset::Real => text.to_owned(),
        Dataset::Simulated => format!("[SIMULATED] {text}"),
        Dataset::Demo => format!("[DEMO, INVENTED] {text}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_nobody_knows_is_no_number() {
        assert_eq!(number("tvc_ms", f64::NAN), "unknown");
        assert_eq!(observed("tvc_ms", &Observed::estimated(1000.0, "a guess")), "~1 s");
        assert_eq!(observed("tvc_ms", &Observed::unknown("no")), "unknown");
        assert_eq!(how(&Observed::<f64>::unknown("no")), "no");
    }
}
