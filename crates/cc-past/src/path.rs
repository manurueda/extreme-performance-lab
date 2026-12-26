//! Who the end waited for: the time that a session worked, shared out among its agents without holes and without
//! overlaps.
//!
//! While an agent does something itself, the time is its own. While it waits for the answer of agents that it has called,
//! the time is of the one of those that ends last, and others that work behind have nothing to do with it. When it has
//! nothing to do until somebody tells it something, any agent that it has launched can be the one that it waits for, and
//! again it is the one that ends last. If that one waits for others too, it is the same inside of it.

use lab_trace::{Span, union, without};
use std::cmp::Reverse;
use std::collections::VecDeque;

/// What this has to know of an agent.
#[derive(Debug, Clone, Default)]
pub(crate) struct Lane {
    /// Who launched it. Nothing if nobody knows, and for the main one, which is the first of all.
    pub parent: Option<usize>,
    /// When it worked, as [`union`] gives it.
    pub spans: Vec<Span>,
    /// While it worked and did nothing itself but wait for a tool, in the same way.
    pub idle: Vec<Span>,
    /// The agents whose answer it waited for.
    pub calls: Vec<Call>,
}

/// An agent that another one waited for.
#[derive(Debug, Clone)]
pub(crate) struct Call {
    /// From when it was called until it answered.
    pub span: Span,
    /// Which one it is. There can be several if nobody knows, and none.
    pub agents: Vec<usize>,
}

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
    let own: Vec<_> = lanes.iter().map(Lane::own).collect();
    let mut active: Vec<Vec<Span>> = lanes.iter().map(|lane| lane.spans.clone()).collect();
    for &one in order.iter().rev() {
        let below = children[one].iter().flat_map(|&child| active[child].clone());
        let all = active[one].iter().copied().chain(below).collect();
        active[one] = union(all);
    }
    // Between two of these moments nothing changes.
    let spans = lanes.iter().flat_map(|lane| &lane.spans).chain(own.iter().flatten()).chain(active.iter().flatten());
    let calls = lanes.iter().flat_map(|lane| &lane.calls).map(|call| call.span);
    let spans = spans.copied().chain(calls);
    let mut edges: Vec<u64> = spans.flat_map(|span| [span.0, span.1]).collect();
    edges.sort_unstable();
    edges.dedup();

    // The one of these that ends last, and of two that end at once the first one.
    let last = |all: &mut dyn Iterator<Item = (u64, usize)>| all.max_by_key(|&(end, one)| (end, Reverse(one)));
    let whose = |at: u64| {
        let mut one = 0;
        loop {
            if during(&own[one], at).is_some() {
                return Some(one);
            }
            let busy = during(&lanes[one].spans, at).is_some();
            let mut working = children[one].iter().filter_map(|&child| Some((during(&active[child], at)?.1, child)));
            // One that was called is waited for until the last thing that it does itself before it answers. What it does
            // later is behind, and so is what others go on with that it launched.
            let open = lanes[one].calls.iter().filter(|call| call.span.0 <= at && at < call.span.1);
            let answers =
                |child| open.clone().filter(move |call| call.agents.contains(&child)).map(|call| call.span.1).max();
            let ends = |(_, child): (u64, usize)| Some((end(&lanes[child].spans, answers(child)?), child));
            let mut waited = working.clone().filter_map(ends).filter(|(end, _)| at < *end);
            match last(&mut waited).or_else(|| if busy { None } else { last(&mut working) }) {
                Some((_, child)) => one = child,
                // It waits, and whoever it waits for has not begun yet or has ended already.
                None => return busy.then_some(one),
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

impl Lane {
    /// When it did something itself, or waited for something that is no agent.
    fn own(&self) -> Vec<Span> {
        let calls = union(self.calls.iter().map(|call| call.span).collect());
        // What is in both.
        let waits = without(&self.idle, &without(&self.idle, &calls));
        without(&self.spans, &waits)
    }
}

/// The last moment of these before this one.
fn end(spans: &[Span], before: u64) -> u64 {
    let next = spans.partition_point(|span| span.0 < before);
    spans[..next].last().map_or(0, |span| span.1.min(before))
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

    /// The calls are from when until when, and of which agent.
    fn lane(parent: Option<usize>, spans: &[Span], calls: &[(u64, u64, usize)]) -> Lane {
        let calls = calls.iter().map(|&(begin, end, agent)| Call { span: (begin, end), agents: vec![agent] });
        let calls: Vec<Call> = calls.collect();
        let idle = union(calls.iter().map(|call| call.span).collect());
        Lane { parent, spans: spans.to_vec(), idle, calls }
    }

    fn said(lanes: &[Lane]) -> Vec<(usize, u64, u64)> {
        path(lanes).iter().map(|piece| (piece.agent, piece.span.0, piece.span.1)).collect()
    }

    #[test]
    fn whoever_ends_last_has_the_wait_of_all() {
        let lanes = [
            lane(None, &[(0, 100)], &[(10, 40, 1), (10, 80, 2)]),
            lane(Some(0), &[(10, 40)], &[]),
            lane(Some(0), &[(12, 80)], &[(20, 60, 3)]),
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
    fn what_somebody_still_does_after_a_call_is_its_own() {
        // The first one goes on with its answer until 15, and the other one works since 10.
        let mut main = lane(None, &[(0, 65)], &[(10, 60, 1)]);
        main.idle = vec![(15, 60)];
        assert_eq!(said(&[main, lane(Some(0), &[(10, 60)], &[])]), [(0, 0, 15), (1, 15, 60), (0, 60, 65)]);
    }

    #[test]
    fn whoever_works_behind_has_nothing_of_the_wait_for_another() {
        // Two behind, one of them for longer than anybody, and one in front.
        let lanes = [
            lane(None, &[(0, 80)], &[(10, 70, 3)]),
            lane(Some(0), &[(5, 300)], &[]),
            lane(Some(0), &[(5, 600)], &[]),
            lane(Some(0), &[(10, 70)], &[]),
        ];
        assert_eq!(said(&lanes), [(0, 0, 10), (3, 10, 70), (0, 70, 80), (2, 80, 600)]);
    }

    #[test]
    fn what_an_agent_leaves_behind_does_not_make_it_the_last_one() {
        // The first one ends at 40, and what it launched goes on until 100. The second one ends at 70.
        let lanes = [
            lane(None, &[(0, 120)], &[(10, 40, 1), (10, 70, 2)]),
            lane(Some(0), &[(10, 40)], &[]),
            lane(Some(0), &[(10, 70)], &[]),
            lane(Some(1), &[(20, 100)], &[]),
        ];
        assert_eq!(said(&lanes), [(0, 0, 10), (2, 10, 70), (0, 70, 120)]);
        // And inside of one it is the same: the third one is behind, and the second one is waited for.
        let lanes = [
            lane(None, &[(0, 110)], &[(10, 100, 1)]),
            lane(Some(0), &[(10, 100)], &[(20, 60, 2)]),
            lane(Some(1), &[(20, 60)], &[]),
            lane(Some(1), &[(15, 90)], &[]),
        ];
        assert_eq!(said(&lanes), [(0, 0, 10), (1, 10, 20), (2, 20, 60), (1, 60, 100), (0, 100, 110)]);
    }

    #[test]
    fn answers_that_come_together_do_not_say_who_ended_last() {
        // Both answers are written when the last one ends, and that of the first one goes later.
        let lanes = [
            lane(None, &[(0, 80)], &[(10, 72, 1), (10, 71, 2)]),
            lane(Some(0), &[(10, 30)], &[]),
            lane(Some(0), &[(10, 20), (35, 70)], &[]),
        ];
        assert_eq!(said(&lanes), [(0, 0, 10), (2, 10, 20), (1, 20, 30), (0, 30, 35), (2, 35, 70), (0, 70, 80)]);
    }

    #[test]
    fn a_call_can_be_of_any_of_several() {
        let mut main = lane(None, &[(0, 80)], &[(10, 70, 1)]);
        main.calls[0].agents.push(2);
        let lanes = [main, lane(Some(0), &[(10, 40)], &[]), lane(None, &[(12, 70)], &[])];
        assert_eq!(said(&lanes), [(0, 0, 10), (1, 10, 12), (2, 12, 70), (0, 70, 80)]);
        // One that nobody knows is a wait for nobody.
        let mut main = lane(None, &[(0, 80)], &[(10, 70, 1)]);
        main.calls[0].agents.clear();
        assert_eq!(said(&[main, lane(Some(0), &[(10, 40)], &[])]), [(0, 0, 80)]);
    }

    #[test]
    fn where_nobody_works_there_is_nothing() {
        let lanes = [lane(None, &[(0, 10), (20, 30)], &[(5, 10, 1)]), lane(Some(0), &[], &[])];
        assert_eq!(said(&lanes), [(0, 0, 10), (0, 20, 30)]);
        assert_eq!(said(&[Lane::default()]), []);
        assert_eq!(said(&[]), []);
    }

    #[test]
    fn those_that_launched_each_other_are_walked_once() {
        let lanes = [
            lane(None, &[(0, 10)], &[]),
            lane(Some(2), &[(10, 20)], &[(12, 18, 2)]),
            lane(Some(1), &[(20, 30)], &[(22, 28, 1)]),
            lane(Some(3), &[(30, 40)], &[(32, 38, 3)]),
        ];
        assert_eq!(said(&lanes), [(0, 0, 10), (1, 10, 20), (2, 20, 30), (3, 30, 40)]);
    }

    fn spans() -> impl Strategy<Value = Vec<Span>> {
        prop::collection::vec((0..200_u64, 0..60_u64), 0..5)
            .prop_map(|all| union(all.into_iter().map(|(begin, long)| (begin, begin + long)).collect()))
    }

    fn calls() -> impl Strategy<Value = Vec<Call>> {
        let call = (0..200_u64, 0..60_u64, prop::collection::vec(0..9_usize, 0..3));
        let call = call.prop_map(|(begin, long, agents)| Call { span: (begin, begin + long), agents });
        prop::collection::vec(call, 0..4)
    }

    proptest! {
        #[test]
        fn each_moment_of_work_is_of_one_that_works(
            lanes in prop::collection::vec((prop::option::of(0..8_usize), spans(), spans(), calls()), 1..8)
        ) {
            let lane = |(parent, spans, idle, calls)| Lane { parent, spans, idle, calls };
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
