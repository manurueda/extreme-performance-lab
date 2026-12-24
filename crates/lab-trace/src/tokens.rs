//! Tokens and money, counted once, and how fast they came.

use crate::gather::Gathered;
use crate::thing::Channel;
use crate::timeline::{Kind, Timeline};
use lab_core::Observed;
use lab_core::event::{Source, Usage};
use lab_stats::{median, percentile};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What a run used, all its agents together.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Totals {
    /// Tokens without any help from the cache.
    pub input: Observed<f64>,
    /// Tokens that the model wrote.
    pub output: Observed<f64>,
    /// Tokens read from the cache.
    pub cache_read: Observed<f64>,
    /// Tokens written to the cache.
    pub cache_write: Observed<f64>,
    /// What it cost, as Claude Code estimates it.
    pub cost_usd: Observed<f64>,
    /// The four kinds of tokens together, for the record of the run. Unknown if one of them is.
    pub usage: Observed<Usage>,
    /// Of the tokens that the model wrote, those of its reasoning.
    pub thinking: Observed<f64>,
    /// What each one that counts says, so that whoever doubts can compare: `session`, `requests`, `counters`.
    pub said: BTreeMap<String, Usage>,
}

/// The total of the sessions, from whom we believe most. A session that goes on says more each time, so only its last
/// word counts.
fn sessions<T>(all: &Gathered, fact: impl Fn(&crate::gather::SessionTotal) -> Option<T>) -> Option<Vec<T>> {
    let of = |channel: &Channel| all.sessions[channel].values().filter_map(&fact).collect::<Vec<T>>();
    all.sessions.keys().rev().map(of).find(|found| !found.is_empty())
}

/// Counts the tokens and the money.
pub(crate) fn totals(all: &Gathered, timeline: &Timeline) -> Totals {
    let session = sessions(all, |s| s.usage).map(|found| found.into_iter().sum::<Usage>());
    let (counters, counted_cost) = all.counted();
    let done = timeline.requests.iter().filter(|r| !r.failed && timeline.pieces[r.piece].end_is.said()).count();
    let open = timeline.requests.iter().filter(|r| !timeline.pieces[r.piece].end_is.said()).count();
    let counted: Vec<Usage> = timeline.requests.iter().filter(|r| r.output_counted).filter_map(|r| r.usage).collect();
    let requests = (!counted.is_empty()).then(|| counted.iter().copied().sum::<Usage>());

    let mut said = BTreeMap::new();
    for (name, usage) in [("session", session), ("requests", requests), ("counters", counters)] {
        said.extend(usage.map(|usage| (name.to_owned(), usage)));
    }
    let whole = counted.len() >= done && open == 0;
    // Whoever is ended before saying it again, such as a run whose time is over, has spent more than its last word says.
    let went_on =
        all.last_word.is_some_and(|at| timeline.requests.iter().any(|r| timeline.pieces[r.piece].begin_ns > at));
    let after = "there were requests after the last time that the session said it, so this is at least what there was";
    let usage = match (session, requests, counters) {
        (Some(session), _, _) if went_on => {
            let of_all = |usage: &Usage| usage.all_input() + usage.output;
            let most = [requests, counters]
                .into_iter()
                .flatten()
                .fold(session, |most, one| if of_all(&one) > of_all(&most) { one } else { most });
            Observed::estimated(most, after)
        }
        (Some(usage), _, _) => Observed::Known(usage),
        (None, Some(usage), _) if whole => Observed::Known(usage),
        (None, _, Some(usage)) => Observed::Known(usage),
        (None, Some(usage), None) => {
            let count = timeline.requests.len();
            Observed::estimated(
                usage,
                format!("the sum of the {} requests of {count} that were counted", counted.len()),
            )
        }
        (None, None, None) => Observed::unknown("no source counts the tokens that were written"),
    };
    // The stream does not count what is written until its end, but it says what was in front of the model.
    let front: Usage = timeline.requests.iter().filter_map(|r| r.usage).sum();
    let part = |of: fn(&Usage) -> u64| match &usage {
        Observed::Unknown(_) if front.all_input() > 0 => {
            Observed::estimated(of(&front) as f64, "the sum of the requests that the stream shows")
        }
        Observed::Unknown(_) => Observed::unknown("no source counts the tokens"),
        known => known.clone().map(|u| of(&u) as f64),
    };

    let costs: Vec<f64> = timeline.requests.iter().filter_map(|r| r.cost_usd).collect();
    let cost_usd = if let Some(found) = sessions(all, |s| s.cost) {
        let said = found.into_iter().sum::<f64>();
        if went_on {
            Observed::estimated(said.max(costs.iter().sum()).max(counted_cost.unwrap_or(0.0)), after)
        } else {
            Observed::Known(said)
        }
    } else if !costs.is_empty() && costs.len() >= done && open == 0 {
        Observed::Known(costs.iter().sum())
    } else if let Some(cost) = counted_cost {
        Observed::Known(cost)
    } else if !costs.is_empty() {
        let count = timeline.requests.len();
        Observed::estimated(
            costs.iter().sum(),
            format!("the sum of the {} requests of {count} with a cost", costs.len()),
        )
    } else {
        Observed::unknown("no source says what it cost")
    };
    let thinking = sessions(all, |s| s.thinking).map(|found| found.into_iter().sum::<u64>() as f64);
    Totals {
        thinking: Observed::from_option(thinking, "no source counts the reasoning apart from the rest"),
        input: part(|u| u.input),
        output: usage.clone().map(|u| u.output as f64),
        cache_read: part(|u| u.cache_read),
        cache_write: part(|u| u.cache_write),
        cost_usd,
        usage,
        said,
    }
}

/// Tokens in time: when, and how many.
pub(crate) struct Flow {
    pub(crate) points: Vec<(u64, f64)>,
    /// Why the times cannot be trusted, if they cannot.
    pub(crate) doubt: Option<String>,
}

/// Whether the pieces of one answer came one by one, and not many of them at once from some buffer.
fn one_by_one(chunks: &[(u64, u64)]) -> bool {
    let moments = chunks.windows(2).filter(|pair| pair[0].0 != pair[1].0).count() + 1;
    chunks.len() > 1 && moments * 10 >= chunks.len() * 8
}

/// Shares the tokens of each request among the pieces of its answer, by their size. Nobody says how many tokens there
/// are in a piece, so this is an estimate even when the times are good.
pub(crate) fn flow(timeline: &Timeline) -> Flow {
    let mut points = Vec::new();
    let (mut all, mut good, mut uncounted) = (0_u64, 0_u64, 0_usize);
    for request in &timeline.requests {
        let piece = &timeline.pieces[request.piece];
        let Some(usage) = request.usage.filter(|_| request.output_counted) else {
            uncounted += usize::from(!request.failed);
            continue;
        };
        all += usage.output;
        let bytes: u64 = request.chunks.iter().map(|c| c.1).sum();
        if bytes > 0 && one_by_one(&request.chunks) {
            good += usage.output;
            let share = usage.output as f64 / bytes as f64;
            points.extend(request.chunks.iter().map(|&(at, bytes)| (at, bytes as f64 * share)));
        } else if let Some(first) = request.first_ns.filter(|first| *first < piece.end_ns) {
            // Evenly, one point for each tenth of a second. Good to draw it, and not to look for a peak.
            let steps = ((piece.end_ns - first) / 100_000_000).clamp(1, 36_000);
            let step = (piece.end_ns - first) as f64 / steps as f64;
            let each = usage.output as f64 / steps as f64;
            points.extend((0..steps).map(|n| (first + (step * (n as f64 + 0.5)) as u64, each)));
        }
    }
    points.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let doubt = if all == 0 || uncounted > 0 {
        Some("not all the requests say how many tokens were written".to_owned())
    } else if good * 10 < all * 9 {
        Some(format!("only {good} of {all} tokens came in pieces with times that can be trusted"))
    } else {
        None
    };
    Flow { points, doubt }
}

/// The most tokens for each second in any window of this length.
pub(crate) fn peak(flow: &Flow, seconds: u64) -> Observed<f64> {
    if let Some(doubt) = &flow.doubt {
        return Observed::unknown(doubt.clone());
    }
    let window = seconds * 1_000_000_000;
    let (mut sum, mut most, mut first) = (0.0_f64, 0.0_f64, 0);
    for &(at, tokens) in &flow.points {
        sum += tokens;
        while at - flow.points[first].0 >= window {
            sum -= flow.points[first].1;
            first += 1;
        }
        most = most.max(sum);
    }
    Observed::estimated(most / seconds as f64, "the tokens of each request, shared among its pieces by their size")
}

/// The most that there was in any window of one minute. The points do not need any order.
fn busiest_minute(mut points: Vec<(u64, f64)>) -> f64 {
    points.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let (mut sum, mut most, mut first) = (0.0_f64, 0.0_f64, 0);
    for &(at, size) in &points {
        sum += size;
        while at - points[first].0 >= 60_000_000_000 {
            sum -= points[first].1;
            first += 1;
        }
        most = most.max(sum);
    }
    most
}

/// Requests, tokens that they brought and tokens that came back, in their busiest minute: what the limits of a service
/// are about. What comes from the cache is not among the tokens that they brought. `told` is how well the sources tell
/// of requests.
pub(crate) fn minutes(timeline: &Timeline, told: &Observed<f64>) -> [Observed<f64>; 3] {
    let all = || timeline.requests.iter().map(|request| (request, &timeline.pieces[request.piece]));
    // Each try is a request for whoever counts them.
    let requests = busiest_minute(all().map(|(r, p)| (p.begin_ns, f64::from(r.retries) + 1.0)).collect());
    let silent = all().filter(|(r, _)| !r.failed && r.usage.is_none()).count();
    let uncounted = all().filter(|(r, _)| !r.failed && !(r.usage.is_some() && r.output_counted)).count();
    let brought = all().filter_map(|(r, p)| Some((p.begin_ns, r.usage?)));
    let input = busiest_minute(brought.map(|(at, usage)| (at, (usage.input + usage.cache_write) as f64)).collect());
    let wrote = all().filter(|(r, _)| r.output_counted).filter_map(|(r, p)| Some((p.end_ns, r.usage?)));
    let output = busiest_minute(wrote.map(|(at, usage)| (at, usage.output as f64)).collect());
    let unless = |missing: usize, value: f64| {
        if missing > 0 && told.value().is_some() {
            Observed::unknown(format!("{missing} requests do not say how many tokens they had"))
        } else {
            told.clone().map(|_| value)
        }
    };
    [told.clone().map(|_| requests), unless(silent, input), unless(uncounted, output)]
}

/// The gaps between two pieces of the same answer, in milliseconds.
pub(crate) fn gaps(timeline: &Timeline) -> Vec<f64> {
    let chunks = timeline.requests.iter().flat_map(|r| r.chunks.windows(2));
    chunks.map(|pair| crate::math::ms(pair[1].0 - pair[0].0)).collect()
}

/// The median or p95 of samples that were measured, or that the CLI measured for us.
pub(crate) fn spread(samples: &[f64], share: f64, estimate: Option<&str>, nobody: &str) -> Observed<f64> {
    let found = match samples {
        [] => Observed::unknown(nobody),
        // One sample has a middle. The others need something beyond them.
        _ if share == 0.5 => Observed::from_option(median(samples), nobody),
        _ => percentile(samples, share),
    };
    match (found, estimate) {
        (Observed::Known(value), Some(how)) => Observed::estimated(value, how),
        (found, _) => found,
    }
}

/// The time to the first event of each request, and whether it is only what the CLI saw.
pub(crate) fn first_events(timeline: &Timeline) -> (Vec<f64>, Option<&'static str>) {
    let said: Vec<(f64, Source)> = timeline.requests.iter().filter_map(|r| r.ttft_ms).collect();
    let by_cli = said.iter().any(|(_, source)| matches!(source, Source::Cli | Source::Transcript));
    (said.iter().map(|s| s.0).collect(), by_cli.then_some("observed by the CLI"))
}

/// Tokens in front of the model for each second until the first event, of the requests that say both.
pub(crate) fn input_speed(timeline: &Timeline) -> Observed<f64> {
    let both = timeline.requests.iter().filter_map(|r| Some((r.usage?.all_input(), r.ttft_ms?.0)));
    let (tokens, time) =
        both.filter(|(tokens, _)| *tokens > 0).fold((0, 0.0), |sum, one| (sum.0 + one.0, sum.1 + one.1));
    if time <= 0.0 {
        return Observed::unknown("no request says both what was in front of the model and when its answer began");
    }
    let speed = tokens as f64 / (time / 1000.0);
    match first_events(timeline).1 {
        None => Observed::Known(speed),
        Some(how) => Observed::estimated(speed, format!("time to the first event {how}")),
    }
}

/// How many requests there are, for whoever only needs that.
pub(crate) fn any(timeline: &Timeline) -> bool {
    timeline.of(Kind::Request).next().is_some()
}
