//! How the provider behaved: failures, tries, waits, the cache, and how often the conversation was summarised.

use crate::math::{covered, ms, ns};
use crate::timeline::{Edge, Kind, Piece, Timeline, Who};
use lab_core::Observed;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What went wrong between Claude Code and the provider, and what had to be read again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Service {
    /// Requests to the model. All the tries of one are one.
    pub requests: Observed<f64>,
    /// Those that failed for good.
    pub failed: Observed<f64>,
    /// How many times one was tried again.
    pub retries: Observed<f64>,
    /// How many of those were for a limit: 429 or 529.
    pub throttled: Observed<f64>,
    /// All the tries that failed, by their status. `none` is without an answer.
    pub statuses: BTreeMap<String, u64>,
    /// The time in which some request waited before it was tried again.
    pub backoff_ms: Observed<f64>,
    /// How many times a conversation was summarised. One that failed left no summary.
    pub compactions: Observed<f64>,
    /// How long that took, also what failed.
    pub compaction_ms: Observed<f64>,
    /// Requests that did not find in the cache what the one before them had left there.
    pub cache_lost: Observed<Vec<CacheLoss>>,
}

/// A request that did not find in the cache what the one before, of the same agent and model, had read or written.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CacheLoss {
    /// Its piece in the timeline.
    pub piece: usize,
    /// Whose it is.
    pub who: Who,
    /// The tokens that were in the cache after the one before.
    pub expected: u64,
    /// The tokens that it read from the cache.
    pub read: u64,
    /// How long after the end of the one before it began. After some minutes, the cache forgets.
    pub idle_ms: f64,
    /// Whether the conversation was summarised in between, which changes what is in front.
    pub after_compaction: bool,
}

/// Counts it, if somebody tells of requests.
fn counted(timeline: &Timeline, tells: &Observed<()>, count: impl Fn(&crate::Request) -> f64) -> Observed<f64> {
    // The sum of nothing is a zero with a minus in front, which nobody wants to read.
    let sum = timeline.requests.iter().map(count).sum::<f64>() + 0.0;
    tells.clone().map(|()| sum)
}

/// Works it out. `tells` is how well the sources tell of requests, and `compactions` whether they would tell of those.
pub(crate) fn of(timeline: &Timeline, tells: &Observed<()>, compactions_told: bool) -> Service {
    let mut statuses = BTreeMap::new();
    for status in timeline.requests.iter().flat_map(|r| &r.statuses) {
        *statuses.entry(status.map_or_else(|| "none".to_owned(), |s| s.to_string())).or_insert(0) += 1;
    }
    let retries = counted(timeline, tells, |r| f64::from(r.retries));
    let mute = timeline.requests.iter().filter(|r| r.throttled.is_none()).count();
    let throttled = if mute > 0 {
        Observed::unknown(format!("of {mute} requests that were tried again, no source says why each try failed"))
    } else {
        counted(timeline, tells, |r| f64::from(r.throttled.unwrap_or(0)))
    };
    let waits: Vec<&Piece> = timeline.of(Kind::Backoff).map(|(_, p)| p).collect();
    let tried_again = timeline.requests.iter().filter(|r| r.retries > 0).count();
    let with_wait = timeline.requests.iter().filter(|r| r.retries > 0);
    let with_wait = with_wait.filter(|r| waits.iter().any(|w| w.parent == Some(r.piece))).count();
    let waited = ms(covered(waits.iter().map(|w| w.span()).collect()));
    let backoff_ms = match (tried_again, with_wait) {
        (all, some) if all == some => tells.clone().map(|()| waited),
        (all, 0) => {
            Observed::unknown(format!("{all} requests were tried again, and no source says how long they waited"))
        }
        (all, some) => {
            Observed::estimated(waited, format!("only {some} of {all} requests tried again say how long they waited"))
        }
    };

    let summaries: Vec<&Piece> = timeline.of(Kind::Compaction).map(|(_, p)| p).collect();
    let mute = summaries.iter().filter(|p| !p.begin_is.said()).count();
    let long = ms(covered(summaries.iter().map(|p| p.span()).collect()));
    let nobody = "no source tells when a conversation is summarised";
    let compactions = match (summaries.len(), compactions_told) {
        (0, false) => Observed::unknown(nobody),
        _ => Observed::Known(summaries.iter().filter(|p| p.ok != Some(false)).count() as f64),
    };
    let compaction_ms = match summaries.len() {
        0 if !compactions_told => Observed::unknown(nobody),
        n if n > 0 && mute == n => Observed::unknown("no source says how long it took"),
        n if mute > 0 => Observed::estimated(long, format!("{mute} of {n} do not say how long they took")),
        _ if summaries.iter().any(|p| p.end_is == Edge::Open) => {
            Observed::estimated(long, "nobody saw one of them end")
        }
        _ => Observed::Known(long),
    };
    Service {
        requests: counted(timeline, tells, |_| 1.0),
        failed: counted(timeline, tells, |r| f64::from(u8::from(r.failed))),
        retries,
        throttled,
        statuses,
        backoff_ms,
        compactions,
        compaction_ms,
        cache_lost: cache_lost(timeline),
    }
}

/// Compares each request with the one before of the same agent and model. What one reads or writes is there for the
/// next one, unless something in front changed or too much time went by. Up to a tenth less is not a loss: the cache is
/// kept in blocks.
fn cache_lost(timeline: &Timeline) -> Observed<Vec<CacheLoss>> {
    let mut before: BTreeMap<(&Who, &str), (u64, u64)> = BTreeMap::new();
    let mut lost = Vec::new();
    let mut told = false;
    for request in &timeline.requests {
        let piece = &timeline.pieces[request.piece];
        let Some(usage) = request.usage.filter(|u| u.all_input() > 0 && !request.failed) else { continue };
        told = true;
        if piece.who == Who::Unsaid {
            continue;
        }
        let key = (&piece.who, request.model.as_deref().unwrap_or_default());
        if let Some(&(expected, ended)) = before.get(&key)
            && usage.cache_read.saturating_mul(10) < expected.saturating_mul(9)
        {
            let after_compaction = timeline
                .of(Kind::Compaction)
                .any(|(_, c)| c.who == piece.who && c.end_ns >= ended && c.begin_ns <= piece.begin_ns);
            lost.push(CacheLoss {
                piece: request.piece,
                who: piece.who.clone(),
                expected,
                read: usage.cache_read,
                idle_ms: ms(piece.begin_ns.saturating_sub(ended)),
                after_compaction,
            });
        }
        before.insert(key, (usage.cache_read.saturating_add(usage.cache_write), piece.end_ns));
    }
    if told { Observed::Known(lost) } else { Observed::unknown("no source says what was read from the cache") }
}

/// How long the machine drew power, times how much, between these two moments. In millijoules.
pub(crate) fn energy(samples: &[(u64, f64)], from: u64, to: u64) -> Option<f64> {
    let inside: Vec<_> = samples.iter().filter(|(at, _)| (from..=to).contains(at)).collect();
    // Each sample says how it is until the next one.
    let joules = inside.windows(2).map(|pair| pair[0].1 * (pair[1].0 - pair[0].0) as f64 / 1e9).sum::<f64>();
    (inside.len() > 1 && ns(joules).is_some()).then_some(joules * 1000.0)
}
