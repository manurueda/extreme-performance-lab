//! The latest results as Prometheus reads them, with the names that the dashboards of `deploy/` ask for.
//!
//! Times are in seconds and names end as Prometheus wants. Only one dataset gets out each time, because a question that
//! adds everything up would mix real numbers with others.

use crate::experiment::ExperimentReport;
use lab_core::Observed;
use lab_core::run::{Dataset, RunRecord};
use lab_stats::{Answer, Interval};
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Metrics by their name: what they are, their type, and a line for each of their labels.
#[derive(Debug, Default)]
struct Families(BTreeMap<String, (&'static str, &'static str, Vec<String>)>);

impl Families {
    fn add(&mut self, name: &str, kind: &'static str, help: &'static str, labels: &[(&str, &str)], value: f64) {
        if !value.is_finite() {
            return;
        }
        let labels: Vec<String> = labels.iter().map(|(name, value)| format!("{name}=\"{}\"", escape(value))).collect();
        let line = format!("{name}{{{}}} {value}", labels.join(","));
        self.0.entry(name.to_owned()).or_insert_with(|| (help, kind, Vec::new())).2.push(line);
    }

    fn write(self) -> String {
        let mut out = String::new();
        for (name, (help, kind, lines)) in self.0 {
            let _ = writeln!(out, "# HELP {name} {help}\n# TYPE {name} {kind}\n{}", lines.join("\n"));
        }
        out
    }
}

/// The value of a label.
fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n")
}

/// The name of a metric of ours in Prometheus, and how many of its units one of ours is.
fn converted(metric: &str) -> (String, f64) {
    let safe: String =
        metric.chars().map(|one| if one.is_ascii_alphanumeric() { one.to_ascii_lowercase() } else { '_' }).collect();
    let words: Vec<&str> = safe.split('_').collect();
    let instead = |old: &str, new: &str| {
        words.iter().map(|one| if *one == old { new } else { one }).collect::<Vec<_>>().join("_")
    };
    if words.contains(&"ms") {
        (instead("ms", "seconds"), 1e-3)
    } else if words.contains(&"mj") {
        (instead("mj", "joules"), 1e-3)
    } else {
        (safe, 1.0)
    }
}

/// Every run and every experiment of this dataset.
pub fn metrics(dataset: Dataset, runs: &[RunRecord], reports: &[ExperimentReport]) -> String {
    let mut all = Families::default();
    let from = dataset.to_string();
    let from = ("dataset", from.as_str());

    let tasks: Vec<&RunRecord> = runs.iter().filter(|run| run.dataset == dataset && run.task.is_some()).collect();
    let mut outcomes = BTreeMap::<String, u32>::new();
    for run in &tasks {
        *outcomes.entry(run.outcome.word().replace(' ', "_")).or_default() += 1;
    }
    for (outcome, count) in &outcomes {
        let labels = [from, ("outcome", outcome.as_str())];
        all.add("cc_lab_tasks_total", "counter", "Tasks that ended.", &labels, f64::from(*count));
    }
    let costs: Vec<f64> = tasks.iter().filter_map(|run| run.cost_usd.value().copied()).collect();
    if !costs.is_empty() {
        let help = "What they cost, failures too, as Claude Code estimates it.";
        all.add("cc_lab_tasks_cost_usd_total", "counter", help, &[from], costs.iter().sum());
    }
    let silent = tasks.len() - costs.len();
    let help = "Tasks that do not say what they cost, and so are not in the cost.";
    all.add("cc_lab_tasks_without_cost", "gauge", help, &[from], silent as f64);

    for report in reports.iter().filter(|one| one.dataset == dataset) {
        for arm in &report.arms {
            let id = [from, ("experiment", report.id.as_str()), ("arm", arm.name.as_str())];
            let mut gauge = |name: &str, help, value: f64| all.add(name, "gauge", help, &id, value);
            gauge("cc_lab_result_runs", "Runs that count.", arm.side.runs as f64);
            gauge("cc_lab_result_accepted", "Runs that count and were accepted.", arm.side.accepted as f64);
            gauge(
                "cc_lab_result_left_out",
                "Runs that count for nothing.",
                (arm.side.invalid + arm.side.stopped) as f64,
            );
            let mut maybe = |name, help, value: &Observed<f64>, times: f64| {
                if let Some(value) = value.value() {
                    gauge(name, help, value * times);
                }
            };
            let cost = &arm.side.cost_per_accepted_usd;
            maybe("cc_lab_result_cost_per_accepted_usd", "What an accepted run costs, failures too.", cost, 1.0);
            let tokens = &arm.tokens_per_accepted;
            maybe("cc_lab_result_tokens_per_accepted", "Tokens for each accepted run, failures too.", tokens, 1.0);
            let help = "Mean time to a right result, with the failures inside.";
            maybe("cc_lab_result_rmst_seconds", help, &arm.rmst_ms, 1e-3);
            let last = report.results.iter().filter(|run| run.arm == arm.name).map(|run| run.at.as_second()).max();
            if let Some(last) = last {
                gauge("cc_lab_result_last_run_timestamp_seconds", "When its last run began.", last as f64);
            }
            let mut bounds = |name: &str, help, found: Option<&Interval>, times: f64| {
                let Some(found) = found else { return };
                for (bound, value) in [("estimate", found.estimate), ("low", found.low), ("high", found.high)] {
                    all.add(name, "gauge", help, &[id[0], id[1], id[2], ("bound", bound)], value * times);
                }
            };
            let help = "Accepted runs, of those that count, with its interval.";
            bounds("cc_lab_result_success_ratio", help, arm.side.success.as_ref(), 1.0);
            let (name, times) = converted(&report.metric);
            let help = "The median in accepted runs of what decides, with its interval.";
            bounds(&format!("cc_lab_result_median_{name}"), help, arm.side.median.as_ref(), times);
            let against = report.against.iter().find(|one| one.arm == arm.name);
            if let Some(verdict) = against.and_then(|one| one.verdict.as_ref()) {
                let help = "How many times better than the baseline, with its interval.";
                bounds("cc_lab_result_speedup_ratio", help, verdict.comparison.speedup.as_ref(), 1.0);
                for (answer, word) in
                    [(Answer::Adopt, "adopt"), (Answer::Reject, "reject"), (Answer::NotEnough, "not_enough")]
                {
                    let holds = f64::from(u8::from(verdict.answer == answer));
                    let labels = [id[0], id[1], id[2], ("answer", word)];
                    all.add("cc_lab_result_answer", "gauge", "What to do with it: 1 is the answer.", &labels, holds);
                }
            }
        }
    }
    all.write()
}

#[cfg(test)]
mod tests {
    use super::*;
    use lab_core::run::example;

    #[test]
    fn names_have_the_units_of_prometheus() {
        assert_eq!(converted("tvc_ms"), ("tvc_seconds".to_owned(), 1e-3));
        assert_eq!(converted("ttft_ms_p95"), ("ttft_seconds_p95".to_owned(), 1e-3));
        assert_eq!(converted("odd name{}\n"), ("odd_name___".to_owned(), 1.0));
    }

    #[test]
    fn only_the_dataset_that_was_asked_gets_out() {
        let mut real = example("A", 1.0);
        real.dataset = Dataset::Real;
        real.task = Some("EP-01".into());
        real.cost_usd = Observed::Known(2.5);
        let mut late = real.clone();
        late.outcome = lab_core::run::Outcome::TimedOut;
        let mut demo = real.clone();
        demo.dataset = Dataset::Demo;
        let text = metrics(Dataset::Real, &[real, late, demo], &[]);
        assert!(text.contains("cc_lab_tasks_total{dataset=\"real\",outcome=\"accepted\"} 1\n"), "{text}");
        assert!(text.contains("cc_lab_tasks_total{dataset=\"real\",outcome=\"timed_out\"} 1\n"), "{text}");
        assert!(text.contains("cc_lab_tasks_cost_usd_total{dataset=\"real\"} 5\n"), "{text}");
        assert!(!text.contains("demo"));
    }

    #[test]
    fn a_label_stays_inside_of_its_quotes() {
        assert_eq!(escape("a\"b\\c\nd"), "a\\\"b\\\\c\\nd");
    }
}
