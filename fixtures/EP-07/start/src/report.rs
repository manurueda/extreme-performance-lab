//! The whole report.

use crate::{Moment, busy, gaps, labels, lengths};

/// Somebody has something from `start` until just before `end`, which is always later.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Booking<M> {
    /// What is booked.
    pub resource: u32,
    /// When it begins.
    pub start: M,
    /// When it is free again.
    pub end: M,
    /// How much power it draws.
    pub load: u64,
    /// What it is for.
    pub label: String,
}

/// The moment with the highest load.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Busiest<M> {
    /// The first moment when it is that high.
    pub at: M,
    /// The load of all the bookings that go on then, of every resource.
    pub load: u64,
}

/// Time between bookings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gap<M> {
    /// When the last booking before it ends.
    pub from: M,
    /// When the next one begins.
    pub to: M,
}

/// What stands out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report<M: Moment> {
    /// For each resource, in order, how many pairs of its bookings are at the same time for a while. One that begins
    /// when another ends is not.
    pub conflicts: Vec<(u32, u64)>,
    /// Nothing if there are no bookings.
    pub busiest: Option<Busiest<M>>,
    /// For each resource, in order, the longest time between bookings in which nobody has it, and the first one of
    /// those that are as long. Nothing if there is none.
    pub gaps: Vec<(u32, Option<Gap<M>>)>,
    /// For each booking, as they were given, the one of the same resource that ends last of those that have ended when
    /// it begins, and the first given of those that end at once.
    pub previous: Vec<Option<usize>>,
    /// Bookings for the same thing: their labels differ only in capitals, and in how many spaces, hyphens and
    /// underscores there are between words and around them. Groups of two or more, by their first booking.
    pub twins: Vec<Vec<usize>>,
    /// The median length of each booking and the `window - 1` that were given before it, from the first one that has
    /// so many. With an even window, the lower of the two in the middle.
    pub typical: Vec<M::Span>,
}

/// Looks at the bookings. A window of nothing counts as one of 1.
pub fn report<M: Moment>(bookings: &[Booking<M>], window: usize) -> Report<M> {
    Report {
        conflicts: busy::conflicts(bookings),
        busiest: busy::busiest(bookings),
        gaps: gaps::longest(bookings),
        previous: gaps::previous(bookings),
        twins: labels::twins(bookings),
        typical: lengths::typical(bookings, window.max(1)),
    }
}
