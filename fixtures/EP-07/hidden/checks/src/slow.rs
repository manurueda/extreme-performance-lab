//! The report as it was at the beginning: slow, and right by definition.

use dayplan::{Booking, Busiest, Gap, Moment, Report};
use std::collections::{BTreeMap, BTreeSet};

pub fn report<M: Moment>(bookings: &[Booking<M>], window: usize) -> Report<M> {
    Report {
        conflicts: conflicts(bookings),
        busiest: busiest(bookings),
        gaps: longest(bookings),
        previous: previous(bookings),
        twins: twins(bookings),
        typical: typical(bookings, window.max(1)),
    }
}

fn conflicts<M: Moment>(bookings: &[Booking<M>]) -> Vec<(u32, u64)> {
    let mut pairs = BTreeMap::new();
    for (at, one) in bookings.iter().enumerate() {
        let count = pairs.entry(one.resource).or_insert(0);
        for other in &bookings[..at] {
            if other.resource == one.resource && other.start < one.end && one.start < other.end {
                *count += 1;
            }
        }
    }
    pairs.into_iter().collect()
}

fn busiest<M: Moment>(bookings: &[Booking<M>]) -> Option<Busiest<M>> {
    let mut best: Option<Busiest<M>> = None;
    // The load only goes up when something begins.
    for one in bookings {
        let at = one.start;
        let load = bookings.iter().filter(|other| other.start <= at && at < other.end).map(|other| other.load).sum();
        let is_better = match best {
            None => true,
            Some(best) => load > best.load || (load == best.load && at < best.at),
        };
        if is_better {
            best = Some(Busiest { at, load });
        }
    }
    best
}

fn longest<M: Moment>(bookings: &[Booking<M>]) -> Vec<(u32, Option<Gap<M>>)> {
    let resources: BTreeSet<u32> = bookings.iter().map(|one| one.resource).collect();
    resources.into_iter().map(|resource| (resource, longest_of(bookings, resource))).collect()
}

fn longest_of<M: Moment>(bookings: &[Booking<M>], resource: u32) -> Option<Gap<M>> {
    let ours = || bookings.iter().filter(|one| one.resource == resource);
    let mut best: Option<Gap<M>> = None;
    for from in ours().map(|one| one.end) {
        if ours().any(|one| one.start <= from && from < one.end) {
            continue;
        }
        let Some(to) = ours().map(|one| one.start).filter(|start| *start > from).min() else { continue };
        let is_better = match best {
            None => true,
            Some(best) => {
                let (new, old) = (to.since(from), best.to.since(best.from));
                new > old || (new == old && from < best.from)
            }
        };
        if is_better {
            best = Some(Gap { from, to });
        }
    }
    best
}

fn previous<M: Moment>(bookings: &[Booking<M>]) -> Vec<Option<usize>> {
    let before = |one: &Booking<M>| {
        let mut last: Option<usize> = None;
        for (at, other) in bookings.iter().enumerate() {
            if other.resource == one.resource
                && other.end <= one.start
                && last.is_none_or(|last| other.end > bookings[last].end)
            {
                last = Some(at);
            }
        }
        last
    };
    bookings.iter().map(before).collect()
}

fn twins<M>(bookings: &[Booking<M>]) -> Vec<Vec<usize>> {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (at, one) in bookings.iter().enumerate() {
        match groups.iter_mut().find(|group| plain(&bookings[group[0]].label) == plain(&one.label)) {
            Some(group) => group.push(at),
            None => groups.push(vec![at]),
        }
    }
    groups.retain(|group| group.len() > 1);
    groups
}

/// The words of a label, whoever wrote them.
fn plain(label: &str) -> String {
    let label = label.to_lowercase().replace(['-', '_'], " ");
    label.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn typical<M: Moment>(bookings: &[Booking<M>], window: usize) -> Vec<M::Span> {
    let lengths: Vec<M::Span> = bookings.iter().map(|one| one.end.since(one.start)).collect();
    let median = |some: &[M::Span]| {
        let mut some = some.to_vec();
        some.sort();
        some[(window - 1) / 2]
    };
    lengths.windows(window).map(median).collect()
}
