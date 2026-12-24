//! How long the tools of a server take when several ask at once, and what fails then.
//!
//! It only uses a tool that says that it changes nothing and that stays inside, and only if it needs no arguments. Any
//! other has to be in a file that the user writes, and to write it there is to allow it.

use crate::cases::{Case, Cases};
use crate::client::{Client, Problem, ms};
use crate::protocol::Tool;
use lab_core::measure::{Measure, Unit};
use serde_json::json;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// How to ask.
#[derive(Debug, Clone)]
pub struct Settings {
    /// How many at once, one after another.
    pub at_once: Vec<usize>,
    /// How many times in all for each of those.
    pub calls: u64,
    /// How long each one has.
    pub limit: Duration,
}

/// Which tools can be used, with what, and why the others cannot.
pub fn choose(tools: &[Tool], cases: &Cases) -> (Vec<(Tool, Case)>, Vec<String>) {
    let mut chosen = Vec::new();
    let mut left = Vec::new();
    for case in &cases.cases {
        match tools.iter().find(|tool| tool.name == case.tool) {
            Some(tool) => chosen.push((tool.clone(), case.clone())),
            None => left.push(format!("{}: there is no such tool", case.tool)),
        }
    }
    for tool in tools.iter().filter(|tool| !cases.cases.iter().any(|case| case.tool == tool.name)) {
        let effects = tool.effects();
        let why = if tool.only_as_a_task() {
            "it can only be used as a task"
        } else if !effects.read_only {
            "it does not say that it only reads"
        } else if effects.open_world {
            "it can go outside, and that can cost money or quota"
        } else if !tool.required().is_empty() {
            "it needs arguments"
        } else {
            let case = Case { tool: tool.name.clone(), arguments: json!({}), changes: Vec::new() };
            chosen.push((tool.clone(), case));
            continue;
        };
        left.push(format!("{}: {why}", tool.name));
    }
    (chosen, left)
}

/// How long a call took, and how large its answer was and whether the tool says that it failed.
type Done = (f64, Result<(u64, bool), Problem>);

/// Uses one tool so many times, with so many at once. If the server is lost, the rest is not asked.
pub async fn measure(
    server: &str,
    client: &Client,
    tool: &Tool,
    case: &Case,
    at_once: usize,
    settings: &Settings,
) -> Measure {
    let mut measure = Measure::new("mcp.load")
        .label("server", server)
        .label("tool", &tool.name)
        .label("era", client.hello.era.name())
        .label("at_once", at_once.to_string());
    let started = Instant::now();
    let one = || async {
        let started = Instant::now();
        let answer = client.call(tool, &case.arguments, settings.limit).await;
        let lost = matches!(answer, Err(Problem::Lost(_) | Problem::NotReached(_)));
        let done: Done = (ms(started), answer.map(|answer| (answer.bytes, answer.is_error)));
        (done, lost)
    };
    let all = many(settings.calls, at_once, one).await;
    let took = started.elapsed().as_secs_f64();
    let mut good = 0u32;
    for (time, answer) in all {
        match answer {
            Ok((bytes, false)) => {
                good += 1;
                measure.sample("call_ms", Unit::Ms, time);
                measure.sample("answer_bytes", Unit::Bytes, bytes as f64);
            }
            Ok((_, true)) => measure.failed("tool error"),
            Err(problem) => measure.failed(problem.kind()),
        }
    }
    measure.sample("calls_per_s", Unit::PerSecond, f64::from(good) / took.max(1e-9));
    measure
}

/// Does something so many times, with so many at once. Each time says whether the rest makes no sense any more, and then
/// nothing else begins.
pub(crate) async fn many<T, F: Future<Output = (T, bool)>>(times: u64, at_once: usize, one: impl Fn() -> F) -> Vec<T> {
    let left = AtomicU64::new(times);
    let some = || async {
        let mut done = Vec::new();
        while left.try_update(Ordering::Relaxed, Ordering::Relaxed, |left| left.checked_sub(1)).is_ok() {
            let (value, lost) = one().await;
            done.push(value);
            if lost {
                left.store(0, Ordering::Relaxed);
            }
        }
        done
    };
    // All of them in this task: what is measured is the server, and one task is enough for a client.
    let all = futures_util::future::join_all((0..at_once.max(1)).map(|_| some())).await;
    all.into_iter().flatten().collect()
}

/// The value that so many of a hundred are at most, if there are enough to say it: the largest one of a few is no p99.
pub fn percentile(samples: &[f64], percent: f64) -> Option<f64> {
    if samples.is_empty() || (samples.len() as f64) * (100.0 - percent) / 100.0 < 1.0 - 1e-9 {
        return None;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    let rank = (percent / 100.0 * sorted.len() as f64).ceil() as usize;
    sorted.get(rank.max(1) - 1).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentiles_need_samples() {
        let hundred: Vec<f64> = (1..=100).rev().map(f64::from).collect();
        assert_eq!(percentile(&hundred, 50.0), Some(50.0));
        assert_eq!(percentile(&hundred, 95.0), Some(95.0));
        assert_eq!(percentile(&hundred, 99.0), Some(99.0));
        assert_eq!(percentile(&hundred[..19], 95.0), None);
        assert!(percentile(&hundred[..20], 95.0).is_some());
        assert_eq!(percentile(&hundred[..99], 99.0), None);
        assert_eq!(percentile(&[], 50.0), None);
    }

    #[test]
    fn only_what_is_allowed_is_used() {
        let tools: Vec<Tool> = serde_json::from_value(json!([
            {"name": "now", "inputSchema": {}, "annotations": {"readOnlyHint": true, "openWorldHint": false}},
            {"name": "web", "inputSchema": {}, "annotations": {"readOnlyHint": true}},
            {"name": "read", "inputSchema": {"required": ["path"]}, "annotations": {"readOnlyHint": true, "openWorldHint": false}},
            {"name": "write", "inputSchema": {}},
            {"name": "task", "inputSchema": {}, "annotations": {"readOnlyHint": true, "openWorldHint": false}, "execution": {"taskSupport": "required"}},
        ]))
        .unwrap();
        let names = |cases: &str| {
            let (chosen, left) = choose(&tools, &toml::from_str(cases).unwrap());
            (chosen.into_iter().map(|(tool, _)| tool.name).collect::<Vec<_>>(), left.len())
        };
        assert_eq!(names(""), (vec!["now".to_owned()], 4));
        assert_eq!(
            names("[[case]]\ntool = 'read'\narguments = { path = 'a' }\n[[case]]\ntool = 'gone'"),
            (vec!["read".to_owned(), "now".to_owned()], 4)
        );
    }
}
