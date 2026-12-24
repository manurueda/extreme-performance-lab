//! The little arithmetic that the rest needs: spans of time that overlap, and quantiles.

use crate::timeline::Phase;

/// From when until when, in nanoseconds. The end is not inside.
pub(crate) type Span = (u64, u64);

/// Nanoseconds as milliseconds.
pub(crate) fn ms(ns: u64) -> f64 {
    ns as f64 / 1e6
}

/// Milliseconds that somebody else wrote as nanoseconds. What makes no sense is nothing, and no time is over 100 days.
pub(crate) fn ns(ms: f64) -> Option<u64> {
    (ms.is_finite() && ms >= 0.0).then(|| (ms.min(8.64e9) * 1e6).round() as u64)
}

/// The same time with nothing twice, in order.
pub(crate) fn union(mut spans: Vec<Span>) -> Vec<Span> {
    spans.retain(|(begin, end)| begin < end);
    spans.sort_unstable();
    let mut all: Vec<Span> = Vec::with_capacity(spans.len());
    for (begin, end) in spans {
        match all.last_mut() {
            Some(last) if begin <= last.1 => last.1 = last.1.max(end),
            _ => all.push((begin, end)),
        }
    }
    all
}

/// How long all of them last together, when nothing is counted twice.
pub(crate) fn covered(spans: Vec<Span>) -> u64 {
    union(spans).iter().map(|(begin, end)| end - begin).sum()
}

/// What is in `these` and not in `those`. Both come from [`union`].
pub(crate) fn without(these: &[Span], those: &[Span]) -> Vec<Span> {
    let mut left = Vec::new();
    let mut next = 0;
    for &(begin, end) in these {
        let mut from = begin;
        while next < those.len() && those[next].1 <= from {
            next += 1;
        }
        let mut at = next;
        while at < those.len() && those[at].0 < end {
            if those[at].0 > from {
                left.push((from, those[at].0));
            }
            from = from.max(those[at].1);
            at += 1;
        }
        if from < end {
            left.push((from, end));
        }
    }
    left
}

/// The most of them that there are at once. One that ends when another begins is not there at the same time.
pub(crate) fn most_at_once(spans: &[Span]) -> usize {
    let mut edges: Vec<(u64, bool)> =
        spans.iter().filter(|s| s.0 < s.1).flat_map(|s| [(s.0, true), (s.1, false)]).collect();
    // `false` goes before `true`, so what ends goes first.
    edges.sort_unstable();
    let (mut now, mut most) = (0_usize, 0);
    for (_, begins) in edges {
        now = if begins { now + 1 } else { now - 1 };
        most = most.max(now);
    }
    most
}

/// Gives each instant between `from` and `to` to one phase: the first in the order of [`Phase`] of those that go on
/// then, or `otherwise`. The answer has no holes and nothing overlaps.
pub(crate) fn share_out(from: u64, to: u64, items: &[(Span, Phase)], otherwise: Phase) -> Vec<(Span, Phase)> {
    if from >= to {
        return Vec::new();
    }
    let mut edges = Vec::with_capacity(items.len() * 2);
    for &((begin, end), phase) in items {
        let (begin, end) = (begin.max(from), end.min(to));
        if begin < end {
            edges.push((begin, true, phase));
            edges.push((end, false, phase));
        }
    }
    edges.sort_unstable();
    let mut open = [0_usize; Phase::ALL.len()];
    let mut parts: Vec<(Span, Phase)> = Vec::new();
    let mut at = from;
    let mut put = |begin: u64, end: u64, open: &[usize; Phase::ALL.len()]| {
        if begin < end {
            let phase = Phase::ALL.into_iter().find(|p| open[*p as usize] > 0).unwrap_or(otherwise);
            match parts.last_mut() {
                Some(last) if last.1 == phase => last.0.1 = end,
                _ => parts.push(((begin, end), phase)),
            }
        }
    };
    for (time, begins, phase) in edges {
        put(at, time, &open);
        at = time;
        let count = &mut open[phase as usize];
        *count = if begins { *count + 1 } else { count.saturating_sub(1) };
    }
    put(at, to, &open);
    parts
}

/// The value below which this share of the samples are, between the two nearest ones. Nothing if there are none.
pub(crate) fn quantile(samples: &[f64], share: f64) -> Option<f64> {
    let mut sorted: Vec<f64> = samples.iter().copied().filter(|x| x.is_finite()).collect();
    sorted.sort_unstable_by(f64::total_cmp);
    let place = share.clamp(0.0, 1.0) * sorted.len().checked_sub(1)? as f64;
    let (low, high) = (sorted[place.floor() as usize], sorted[place.ceil() as usize]);
    Some(low + (high - low) * place.fract())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_counted_twice() {
        assert_eq!(union(vec![(5, 9), (0, 3), (2, 4), (9, 10), (7, 7)]), [(0, 4), (5, 10)]);
        assert_eq!(covered(vec![(0, 10), (5, 15), (20, 21)]), 16);
        assert_eq!(without(&[(0, 10), (12, 20)], &[(2, 3), (9, 13), (30, 40)]), [(0, 2), (3, 9), (13, 20)]);
        assert_eq!(without(&[(0, 4), (5, 9)], &[(0, 9)]), []);
        assert_eq!(most_at_once(&[(0, 5), (5, 9), (4, 6), (7, 7)]), 2);
    }

    #[test]
    fn each_instant_has_one_owner() {
        let items = [((0, 10), Phase::Generation), ((0, 4), Phase::Waiting), ((3, 6), Phase::Permission)];
        assert_eq!(
            share_out(0, 12, &items, Phase::Runtime),
            [
                ((0, 3), Phase::Waiting),
                ((3, 6), Phase::Permission),
                ((6, 10), Phase::Generation),
                ((10, 12), Phase::Runtime),
            ]
        );
        assert_eq!(share_out(5, 5, &items, Phase::Runtime), []);
    }

    #[test]
    fn quantiles_go_between_the_nearest() {
        assert_eq!(quantile(&[4.0, 1.0, 3.0, 2.0], 0.5), Some(2.5));
        assert_eq!(quantile(&[7.0], 0.95), Some(7.0));
        assert_eq!(quantile(&[], 0.5), None);
    }

    #[test]
    fn a_time_that_makes_no_sense_is_none() {
        assert_eq!(ns(1.5), Some(1_500_000));
        assert_eq!(ns(-1.0), None);
        assert_eq!(ns(f64::NAN), None);
        assert!(ns(f64::MAX).is_some());
    }
}
