//! What happens in between.

use crate::{Booking, Gap, Moment};
use std::collections::BTreeSet;

pub fn longest<M: Moment>(bookings: &[Booking<M>]) -> Vec<(u32, Option<Gap<M>>)> {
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

pub fn previous<M: Moment>(bookings: &[Booking<M>]) -> Vec<Option<usize>> {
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
