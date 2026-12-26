//! The little arithmetic that the rest needs: spans of time that overlap.

use crate::timeline::Phase;
use std::collections::BTreeMap;

/// From when until when. The end is not inside. Here in nanoseconds, and whoever else uses it chooses the unit.
pub type Span = (u64, u64);

/// Nanoseconds as milliseconds.
pub(crate) fn ms(ns: u64) -> f64 {
    ns as f64 / 1e6
}

/// Milliseconds that somebody else wrote as nanoseconds. What makes no sense is nothing, and no time is over 100 days.
pub(crate) fn ns(ms: f64) -> Option<u64> {
    (ms.is_finite() && ms >= 0.0).then(|| (ms.min(8.64e9) * 1e6).round() as u64)
}

/// The same time with nothing twice, in order.
pub fn union(mut spans: Vec<Span>) -> Vec<Span> {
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
pub fn covered(spans: Vec<Span>) -> u64 {
    union(spans).iter().map(|(begin, end)| end - begin).sum()
}

/// What is in `these` and not in `those`. Both have to come from [`union`], or to be as if they did.
pub fn without(these: &[Span], those: &[Span]) -> Vec<Span> {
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

/// For how long there was exactly one of them, exactly two, and so on. One that ends when another begins is not there at
/// the same time.
pub fn at_once(spans: &[Span]) -> BTreeMap<usize, u64> {
    let mut edges: Vec<(u64, bool)> =
        spans.iter().filter(|s| s.0 < s.1).flat_map(|s| [(s.0, true), (s.1, false)]).collect();
    edges.sort_unstable();
    let mut all = BTreeMap::new();
    let (mut now, mut since) = (0_usize, 0);
    for (time, begins) in edges {
        if now > 0 && time > since {
            *all.entry(now).or_default() += time - since;
        }
        since = time;
        // `false` goes before `true`, so what ends goes first.
        now = if begins { now + 1 } else { now - 1 };
    }
    all
}

/// The most of them that there are at once.
pub(crate) fn most_at_once(spans: &[Span]) -> usize {
    at_once(spans).last_key_value().map_or(0, |(most, _)| *most)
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
        assert_eq!(at_once(&[(0, 5), (5, 9), (4, 6), (7, 7), (20, 21)]), BTreeMap::from([(1, 8), (2, 2)]));
        assert_eq!((most_at_once(&[]), most_at_once(&[(3, 3)])), (0, 0));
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
    fn a_time_that_makes_no_sense_is_none() {
        assert_eq!(ns(1.5), Some(1_500_000));
        assert_eq!(ns(-1.0), None);
        assert_eq!(ns(f64::NAN), None);
        assert!(ns(f64::MAX).is_some());
    }
}
