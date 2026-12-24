//! How often hooks run and how long Claude waits for them, from the events of the lab.

use crate::hooks::Hook;
use lab_core::event::{Body, Source};
use lab_core::{Event, Observed};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What the events say of the hooks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cost {
    /// In how many sessions.
    pub sessions: usize,
    /// How long Claude waited for hooks in all of them. What ran at the same time counts once.
    pub waited_ms: Observed<f64>,
    /// Each kind of hook, the one that took longest first.
    pub hooks: Vec<HookCost>,
    /// How many lines of the file were not events.
    pub broken_lines: u64,
}

/// What the events say of the hooks for one thing. Claude Code runs them together, so their time is one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HookCost {
    /// When they run, such as `PreToolUse`.
    pub event: String,
    /// Which ones, if the source says so.
    pub name: Option<String>,
    /// How many times they ran.
    pub runs: usize,
    /// How many times in each session, on average.
    pub runs_per_session: f64,
    /// Half of the times took less than this.
    pub ms_p50: Observed<f64>,
    /// 19 of 20 took less than this. Only from 20 on.
    pub ms_p95: Observed<f64>,
    /// The longest.
    pub ms_max: Observed<f64>,
    /// How many times one of them failed.
    pub failed: usize,
    /// How many times one of them stopped something.
    pub blocked: usize,
    /// Whether some hook that is configured now is for this event.
    pub configured: bool,
}

#[derive(Default)]
struct Runs {
    times: Vec<f64>,
    runs: usize,
    failed: usize,
    blocked: usize,
}

/// Adds up the events of hooks. If several sources saw the same session, only the one that we believe most counts.
pub fn cost(events: &[Event], broken_lines: u64, configured: &[Hook]) -> Cost {
    let session = |event: &Event| {
        let run = event.run_id.as_ref().map(|run| run.as_str());
        let session = event.session_id.as_ref().map(|session| session.as_str());
        session.or(run).unwrap_or_default().to_owned()
    };
    let mut sources: BTreeMap<String, Source> = BTreeMap::new();
    for event in events.iter().filter(|event| matches!(event.body, Body::HookFinished { .. })) {
        let best = sources.entry(session(event)).or_insert(event.source);
        if event.source.trust() > best.trust() {
            *best = event.source;
        }
    }
    // Hooks that already run behind Claude do not make it wait.
    let on = || configured.iter().filter(|hook| hook.off.is_none());
    let behind =
        |event: &str| on().any(|hook| hook.event == event) && on().all(|hook| hook.event != event || !hook.waits);

    let mut open: BTreeMap<_, Vec<u64>> = BTreeMap::new();
    let mut all: BTreeMap<(String, Option<String>), Runs> = BTreeMap::new();
    let mut waits: BTreeMap<String, Vec<(u64, u64)>> = BTreeMap::new();
    for event in events {
        let own = session(event);
        if sources.get(&own) != Some(&event.source) {
            continue;
        }
        let same = |hook: &str, name: &Option<String>| {
            (own.clone(), event.agent_id.clone(), event.tool_call_id.clone(), hook.to_owned(), name.clone())
        };
        match &event.body {
            Body::HookStarted { hook_event, name } => {
                open.entry(same(hook_event, name)).or_default().push(event.at.mono_ns);
            }
            Body::HookFinished { hook_event, name, duration_ms, ok, blocked } => {
                let began = open.get_mut(&same(hook_event, name)).and_then(Vec::pop);
                let end = event.at.mono_ns;
                let took = duration_ms.filter(|took| took.is_finite() && *took >= 0.0);
                let took = took.or_else(|| Some(end.checked_sub(began?)? as f64 / 1e6));
                let runs = all.entry((hook_event.clone(), name.clone())).or_default();
                runs.runs += 1;
                runs.failed += usize::from(*ok == Some(false));
                runs.blocked += usize::from(*blocked == Some(true));
                if let Some(took) = took {
                    runs.times.push(took);
                    if !behind(hook_event) {
                        waits.entry(own).or_default().push((end.saturating_sub((took * 1e6) as u64), end));
                    }
                }
            }
            _ => {}
        }
    }

    let sessions = sources.len();
    let nobody = "no event says how long they took";
    let mut hooks: Vec<_> = all
        .into_iter()
        .map(|((event, name), mut runs)| {
            runs.times.sort_by(f64::total_cmp);
            let few = format!("a p95 needs 20 of them, and there are {}", runs.times.len());
            let p95 = (runs.times.len() >= 20).then(|| at(&runs.times, 0.95)).flatten();
            HookCost {
                configured: on().any(|hook| hook.event == event),
                event: crate::clean::text(&event),
                name: name.as_deref().map(crate::clean::text),
                runs: runs.runs,
                runs_per_session: runs.runs as f64 / sessions.max(1) as f64,
                ms_p50: Observed::from_option(at(&runs.times, 0.5), nobody),
                ms_p95: Observed::from_option(p95, few),
                ms_max: Observed::from_option(runs.times.last().copied(), nobody),
                failed: runs.failed,
                blocked: runs.blocked,
            }
        })
        .collect();
    let total = |one: &HookCost| one.ms_p50.value().copied().unwrap_or(0.0) * one.runs as f64;
    hooks.sort_by(|one, other| total(other).total_cmp(&total(one)).then_with(|| one.event.cmp(&other.event)));
    let waited: u64 = waits.into_values().map(union).sum();
    let waited_ms = if hooks.iter().any(|one| one.ms_p50.value().is_some()) {
        let method = "each run ends when its event says, and what overlaps counts once";
        Observed::estimated(waited as f64 / 1e6, method)
    } else {
        Observed::unknown(nobody)
    };
    Cost { sessions, waited_ms, hooks, broken_lines }
}

/// The value that this part of them does not pass, between two if it falls there. They come in order.
fn at(sorted: &[f64], part: f64) -> Option<f64> {
    let place = part * sorted.len().checked_sub(1)? as f64;
    let (low, high) = (sorted[place.floor() as usize], sorted[place.ceil() as usize]);
    Some(low + (high - low) * place.fract())
}

/// How much all of these cover together.
fn union(mut spans: Vec<(u64, u64)>) -> u64 {
    spans.sort_unstable();
    let (mut covered, mut until) = (0, 0);
    for (from, to) in spans {
        covered += to.saturating_sub(from.max(until));
        until = until.max(to);
    }
    covered
}

#[cfg(test)]
mod tests {
    use super::*;
    use lab_core::clock::{Clock, ManualClock};
    use std::time::Duration;

    fn finished(event: &str, source: Source, at_ms: u64, took: Option<f64>) -> Event {
        let body = Body::HookFinished {
            hook_event: event.to_owned(),
            name: None,
            duration_ms: took,
            ok: Some(true),
            blocked: Some(false),
        };
        let mut event = Event::new(ManualClock::new().now().plus(Duration::from_millis(at_ms)), source, body);
        event.session_id = Some("s".into());
        event
    }

    #[test]
    fn what_runs_at_once_is_waited_for_once() {
        let events = [
            finished("PreToolUse", Source::Otel, 100, Some(100.0)),
            finished("PreToolUse", Source::Otel, 120, Some(60.0)),
            finished("PostToolUse", Source::Otel, 500, Some(10.0)),
            // The same ones, seen by somebody whom we believe less.
            finished("PreToolUse", Source::Cli, 101, Some(900.0)),
        ];
        let cost = cost(&events, 0, &[]);
        assert_eq!(cost.sessions, 1);
        assert_eq!(cost.waited_ms.value(), Some(&130.0));
        assert_eq!((cost.hooks[0].event.as_str(), cost.hooks[0].runs), ("PreToolUse", 2));
        assert_eq!(cost.hooks[0].ms_p50, Observed::Known(80.0));
        assert!(cost.hooks[0].ms_p95.value().is_none());
    }

    #[test]
    fn without_a_duration_the_beginning_says_it() {
        let mut begun = finished("Stop", Source::Hook, 10, None);
        begun.body = Body::HookStarted { hook_event: "Stop".to_owned(), name: None };
        let seen = cost(&[begun, finished("Stop", Source::Hook, 35, None)], 2, &[]);
        assert_eq!(seen.hooks[0].ms_max, Observed::Known(25.0));
        let alone = cost(&[finished("Stop", Source::Hook, 35, None)], 0, &[]);
        assert!(alone.waited_ms.value().is_none() && alone.hooks[0].ms_p50.value().is_none());
        assert_eq!(cost(&[], 0, &[]).sessions, 0);
    }

    #[test]
    fn percentiles_fall_between_two() {
        let all: Vec<f64> = (1..=21).map(f64::from).collect();
        assert_eq!(at(&all, 0.5), Some(11.0));
        assert_eq!(at(&all, 0.95), Some(20.0));
        assert_eq!(at(&[1.0, 2.0], 0.5), Some(1.5));
        assert_eq!(at(&[], 0.5), None);
    }
}
