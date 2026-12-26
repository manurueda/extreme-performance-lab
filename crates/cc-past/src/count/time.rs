//! Lengths of time, without adding up twice what overlaps.

use crate::answer::AtOnce;
use crate::read::transcript::Span;
use jiff::Timestamp;
use std::collections::BTreeMap;

/// The moment as others see it.
pub fn date(ms: i64) -> Timestamp {
    // Each one was a `Timestamp` when it was read, so it is one now.
    Timestamp::from_millisecond(ms).unwrap_or_default()
}

/// How long it is.
pub fn length(span: Span) -> u64 {
    u64::try_from(span.to.saturating_sub(span.from)).unwrap_or(0)
}

/// How long all of them are.
pub fn total(spans: &[Span]) -> u64 {
    spans.iter().copied().map(length).sum()
}

/// The time that is in any of them: in order, without touching each other, and without those that have no length.
pub fn union(spans: impl IntoIterator<Item = Span>) -> Vec<Span> {
    let mut spans: Vec<Span> = spans.into_iter().filter(|span| span.from < span.to).collect();
    spans.sort_by_key(|span| span.from);
    let mut all: Vec<Span> = Vec::new();
    for span in spans {
        match all.last_mut() {
            Some(last) if span.from <= last.to => last.to = last.to.max(span.to),
            _ => all.push(span),
        }
    }
    all
}

/// How much of a union is inside of this.
pub fn inside(union: &[Span], part: Span) -> u64 {
    let first = union.partition_point(|span| span.to <= part.from);
    let these = union[first..].iter().take_while(|span| span.from < part.to);
    these.map(|span| length(Span { from: span.from.max(part.from), to: span.to.min(part.to) })).sum()
}

/// For how long exactly so many worked at once, from the beginning to the end of the whole. Each one comes with its union,
/// so nobody is there twice.
pub fn at_once<'a>(each: impl Iterator<Item = &'a [Span]>, whole: Span) -> AtOnce {
    let mut edges: Vec<(i64, i64)> = each.flatten().flat_map(|span| [(span.from, 1), (span.to, -1)]).collect();
    // Whoever ends goes before whoever begins at that moment.
    edges.sort_unstable();
    // Somebody worked, even if it took no time.
    let mut ms = BTreeMap::from([(0, 0), (1, 0)]);
    let (mut at, mut working) = (whole.from, 0_i64);
    for (time, change) in edges.into_iter().chain([(whole.to, 0)]) {
        *ms.entry(working.unsigned_abs()).or_default() += length(Span { from: at, to: time });
        (at, working) = (time, working + change);
    }
    // They begin one after another, so there is no hole.
    AtOnce { most: ms.last_key_value().map_or(0, |(most, _)| *most), ms }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spans(all: &[(i64, i64)]) -> Vec<Span> {
        all.iter().map(|(from, to)| Span { from: *from, to: *to }).collect()
    }

    #[test]
    fn what_overlaps_counts_once() {
        let all = union(spans(&[(20, 30), (0, 10), (5, 12), (12, 13), (40, 40), (21, 22)]));
        assert_eq!(all, spans(&[(0, 13), (20, 30)]));
        assert_eq!(total(&all), 23);
        for ((from, to), expected) in
            [((0, 100), 23), ((5, 25), 13), ((13, 20), 0), ((12, 21), 2), ((22, 23), 1), ((5, 5), 0)]
        {
            assert_eq!(inside(&all, Span { from, to }), expected, "{from} to {to}");
        }
    }

    fn at_once_of(all: &[&[(i64, i64)]], whole: (i64, i64)) -> (u64, Vec<(u64, u64)>) {
        let each: Vec<Vec<Span>> = all.iter().map(|one| union(spans(one))).collect();
        let found = at_once(each.iter().map(Vec::as_slice), Span { from: whole.0, to: whole.1 });
        (found.most, found.ms.into_iter().collect())
    }

    #[test]
    fn whoever_ends_when_another_begins_was_not_there_at_once() {
        assert_eq!(at_once_of(&[&[(0, 10)], &[(10, 20)]], (0, 20)), (1, vec![(0, 0), (1, 20)]));
        assert_eq!(at_once_of(&[&[(0, 10), (30, 40)], &[(5, 20)]], (0, 40)), (2, vec![(0, 10), (1, 25), (2, 5)]));
    }

    #[test]
    fn there_is_no_hole_between_none_and_the_most() {
        let three = [(0, 10)].as_slice();
        assert_eq!(at_once_of(&[three, three, three], (0, 10)), (3, vec![(0, 0), (1, 0), (2, 0), (3, 10)]));
        // An answer in the same moment as its message.
        assert_eq!(at_once_of(&[&[(7, 7)]], (7, 7)), (1, vec![(0, 0), (1, 0)]));
        assert_eq!(at_once_of(&[&[(0, 5)]], (0, 9)), (1, vec![(0, 4), (1, 5)]));
    }
}
