//! Who the end waited for: the time that a session worked, shared out among its agents without holes and without
//! overlaps.
//!
//! While an agent does something itself, the time is its own. While it waits for others, the time is of the one of them
//! that ends last. If that one waits for others too, it is the same inside of it. Whoever has called some and has no answer
//! yet waits for those, and not for another one that works behind. Whoever has nothing to do waits for all.

use lab_trace::{Span, union, without};
use std::collections::VecDeque;

/// What this has to know of an agent.
#[derive(Debug, Clone, Default)]
pub(crate) struct Lane {
    /// Who launched it. Nothing if nobody knows, and for the main one, which is the first of all.
    pub parent: Option<usize>,
    /// When it worked, as [`union`] gives it.
    pub spans: Vec<Span>,
    /// While it worked and only waited for an agent, in the same way.
    pub waits: Vec<Span>,
    /// From when until when whoever launched it had no answer. Nothing if it works behind, and always if nobody knows.
    pub called: Span,
}

/// What [`Lane::called`] is if nobody knows when that was.
pub(crate) const ALWAYS: Span = (0, u64::MAX);

/// A piece of the time, and whose it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Piece {
    pub agent: usize,
    pub span: Span,
}

/// Shares out the time in which somebody works. The main one is the first, and whoever has no parent is of it.
pub(crate) fn path(lanes: &[Lane]) -> Vec<Piece> {
    let (children, order) = tree(lanes);
    // What each one does itself, and when it or anybody below it works.
    let own: Vec<_> = lanes.iter().map(|lane| without(&lane.spans, &lane.waits)).collect();
    let mut active: Vec<Vec<Span>> = lanes.iter().map(|lane| lane.spans.clone()).collect();
    for &one in order.iter().rev() {
        let below = children[one].iter().flat_map(|&child| active[child].clone());
        let all = active[one].iter().copied().chain(below).collect();
        active[one] = union(all);
    }

    // Between two of these moments nothing changes.
    let called = lanes.iter().map(|lane| &lane.called);
    let mut edges: Vec<u64> =
        own.iter().chain(&active).flatten().chain(called).flat_map(|span| [span.0, span.1]).collect();
    edges.sort_unstable();
    edges.dedup();

    let whose = |at: u64| {
        let mut one = 0;
        loop {
            if during(&own[one], at).is_some() {
                return Some(one);
            }
            let held = during(&lanes[one].spans, at).is_some();
            let waited = |child: usize| !held || (lanes[child].called.0..lanes[child].called.1).contains(&at);
            let ends =
                |&child: &usize| during(&active[child], at).filter(|_| waited(child)).map(|span| (span.1, child));
            // Of two that end at once, the first one.
            match children[one].iter().filter_map(ends).max_by_key(|(end, child)| (*end, usize::MAX - child)) {
                Some((_, child)) => one = child,
                // It waits, and whoever it waits for has not begun yet or has ended already.
                None => return during(&lanes[one].spans, at).map(|_| one),
            }
        }
    };
    let mut pieces: Vec<Piece> = Vec::new();
    for pair in edges.windows(2) {
        let Some(agent) = whose(pair[0]) else { continue };
        match pieces.last_mut() {
            Some(last) if last.agent == agent && last.span.1 == pair[0] => last.span.1 = pair[1],
            _ => pieces.push(Piece { agent, span: (pair[0], pair[1]) }),
        }
    }
    pieces
}

/// The one that goes on at this moment.
fn during(spans: &[Span], at: u64) -> Option<Span> {
    let next = spans.partition_point(|span| span.0 <= at);
    spans[..next].last().copied().filter(|span| at < span.1)
}

/// Whoever each one launched, and all of them with each one before those that it launched. Files can say that two have
/// launched each other, and then one of them is of the main one.
fn tree(lanes: &[Lane]) -> (Vec<Vec<usize>>, Vec<usize>) {
    if lanes.is_empty() {
        return Default::default();
    }
    let mut children = vec![Vec::new(); lanes.len()];
    let mut loose = Vec::new();
    for (one, lane) in lanes.iter().enumerate().skip(1) {
        match lane.parent.filter(|&parent| parent != one && parent < lanes.len()) {
            Some(parent) => children[parent].push(one),
            None => loose.push(one),
        }
    }
    let mut order = Vec::with_capacity(lanes.len());
    let mut reached = vec![false; lanes.len()];
    let mut walk = |from: usize, children: &mut [Vec<usize>]| {
        let mut left = VecDeque::from([from]);
        reached[from] = true;
        while let Some(one) = left.pop_front() {
            order.push(one);
            children[one].retain(|&child| !std::mem::replace(&mut reached[child], true));
            left.extend(&children[one]);
        }
        reached.iter().position(|one| !one)
    };
    children[0].extend(loose);
    let mut next = walk(0, &mut children);
    while let Some(one) = next {
        next = walk(one, &mut children);
        children[0].push(one);
    }
    (children, order)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lab_trace::covered;
    use proptest::prelude::*;

    fn lane(parent: Option<usize>, spans: &[Span], waits: &[Span]) -> Lane {
        Lane { parent, spans: spans.to_vec(), waits: waits.to_vec(), called: ALWAYS }
    }

    fn said(lanes: &[Lane]) -> Vec<(usize, u64, u64)> {
        path(lanes).iter().map(|piece| (piece.agent, piece.span.0, piece.span.1)).collect()
    }

    #[test]
    fn whoever_ends_last_has_the_wait_of_all() {
        let main = lane(None, &[(0, 100)], &[(10, 80)]);
        let lanes = [
            main,
            lane(Some(0), &[(10, 40)], &[]),
            lane(Some(0), &[(12, 80)], &[(20, 60)]),
            lane(Some(2), &[(20, 60)], &[]),
        ];
        // Until the second one begins, the first one is alone.
        assert_eq!(said(&lanes), [(0, 0, 10), (1, 10, 12), (2, 12, 20), (3, 20, 60), (2, 60, 80), (0, 80, 100)]);
    }

    #[test]
    fn whoever_does_something_waits_for_nobody() {
        // The second one works behind. Only when the main one has nothing to do is the time of it.
        let lanes = [lane(None, &[(0, 30), (50, 60)], &[]), lane(None, &[(10, 50)], &[])];
        assert_eq!(said(&lanes), [(0, 0, 30), (1, 30, 50), (0, 50, 60)]);
    }

    #[test]
    fn whoever_waits_for_an_answer_does_not_wait_for_who_works_behind() {
        let main = lane(None, &[(0, 60), (90, 100)], &[(10, 50)]);
        let behind = Lane { called: (0, 0), ..lane(Some(0), &[(5, 90)], &[]) };
        let called = Lane { called: (10, 50), ..lane(Some(0), &[(12, 50)], &[]) };
        // Until the one that it called begins, nobody has it. When it has nothing to do, it waits for the other one.
        let said = said(&[main, behind, called]);
        assert_eq!(said, [(0, 0, 12), (2, 12, 50), (0, 50, 60), (1, 60, 90), (0, 90, 100)]);
    }

    #[test]
    fn where_nobody_works_there_is_nothing() {
        let lanes = [lane(None, &[(0, 10), (20, 30)], &[(5, 10)]), lane(Some(0), &[], &[])];
        assert_eq!(said(&lanes), [(0, 0, 10), (0, 20, 30)]);
        assert_eq!(said(&[Lane::default()]), []);
        assert_eq!(said(&[]), []);
    }

    #[test]
    fn those_that_launched_each_other_are_walked_once() {
        let lanes = [
            lane(None, &[(0, 10)], &[]),
            lane(Some(2), &[(10, 20)], &[]),
            lane(Some(1), &[(20, 30)], &[]),
            lane(Some(3), &[(30, 40)], &[]),
        ];
        assert_eq!(said(&lanes), [(0, 0, 10), (1, 10, 20), (2, 20, 30), (3, 30, 40)]);
    }

    fn spans() -> impl Strategy<Value = Vec<Span>> {
        prop::collection::vec((0..200_u64, 0..60_u64), 0..5)
            .prop_map(|all| union(all.into_iter().map(|(begin, long)| (begin, begin + long)).collect()))
    }

    proptest! {
        #[test]
        fn each_moment_of_work_is_of_one_that_works(
            lanes in prop::collection::vec((prop::option::of(0..8_usize), spans(), spans(), spans()), 1..8)
        ) {
            let lane = |(parent, spans, waits, called): (_, _, _, Vec<Span>)| {
                Lane { parent, spans, waits, called: called.first().copied().unwrap_or(ALWAYS) }
            };
            let lanes: Vec<Lane> = lanes.into_iter().map(lane).collect();
            let pieces = path(&lanes);
            for pair in pieces.windows(2) {
                prop_assert!(pair[0].span.1 <= pair[1].span.0);
            }
            let all: Vec<Span> = lanes.iter().flat_map(|lane| lane.spans.clone()).collect();
            let shared: Vec<Span> = pieces.iter().map(|piece| piece.span).collect();
            prop_assert_eq!(union(shared), union(all.clone()));
            prop_assert_eq!(pieces.iter().map(|piece| piece.span.1 - piece.span.0).sum::<u64>(), covered(all));
            for Piece { agent, span } in pieces {
                prop_assert_eq!(during(&lanes[agent].spans, span.0).is_some(), true);
            }
        }
    }
}
