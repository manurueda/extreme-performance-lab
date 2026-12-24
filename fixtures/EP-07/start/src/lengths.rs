//! How long bookings are.

use crate::{Booking, Moment};

pub fn typical<M: Moment>(bookings: &[Booking<M>], window: usize) -> Vec<M::Span> {
    let lengths: Vec<M::Span> = bookings.iter().map(|one| one.end.since(one.start)).collect();
    let median = |some: &[M::Span]| {
        let mut some = some.to_vec();
        some.sort();
        some[(window - 1) / 2]
    };
    lengths.windows(window).map(median).collect()
}
