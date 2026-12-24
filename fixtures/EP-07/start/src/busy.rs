//! What happens at the same time.

use crate::{Booking, Busiest, Moment};
use std::collections::BTreeMap;

pub fn conflicts<M: Moment>(bookings: &[Booking<M>]) -> Vec<(u32, u64)> {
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

pub fn busiest<M: Moment>(bookings: &[Booking<M>]) -> Option<Busiest<M>> {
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
