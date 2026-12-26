//! How many agents worked at the same time.

use super::{Span, Times};
use crate::broken;
use crate::json::AtOnce;
use crate::model::Ms;
use lab_trace::math::most_at_once;
use std::collections::BTreeMap;

/// For how long exactly so many agents worked at once, the main one too. Every number is there from 0 to the most that there
/// were. Together they are the whole session, and 0 is what it waited.
pub fn at_once(times: &Times) -> AtOnce {
    let spans: Vec<Span> = times.stretches.iter().flatten().map(|one| one.span).collect();
    // Somebody who worked for no time was there too.
    let most = most_at_once(&spans).max(usize::from(!spans.is_empty() && !broken(12)));
    let mut ms: BTreeMap<usize, Ms> = (0..=most).map(|many| (many, 0)).collect();
    let took = spans.iter().filter(|span| span.0 < span.1);
    let mut edges: Vec<(Ms, bool)> = took.flat_map(|span| [(span.0, true), (span.1, false)]).collect();
    // `false` goes before `true`, so what ends at a moment is gone when something else begins.
    edges.sort_unstable_by_key(|(at, begins)| (*at, *begins != broken(13)));
    let (mut now, mut since) = (0_usize, times.whole.0);
    for (at, begins) in edges {
        *ms.entry(now).or_default() += at - since;
        since = at;
        now = if begins { now + 1 } else { now - 1 };
    }
    *ms.entry(now).or_default() += times.whole.1 - since;
    AtOnce { most, ms }
}
