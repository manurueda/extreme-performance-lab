//! Where each moment goes in the drawing. Time is to scale, but a session is often open for days with a few hours of
//! work: a wait that would take the room of the work is cut, and all cuts are equally wide.

use crate::answer::{Show, Span};
use jiff::Timestamp;

/// All the waits together take at most this part of the room that the work takes.
const WAITS: f64 = 0.25;
/// And one cut at most this one.
const CUT: f64 = 0.0625;

/// A time in which nobody worked, in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wait {
    pub from: i64,
    pub to: i64,
    /// Whether it is drawn shorter than it was.
    pub cut: bool,
}

/// A time that is drawn evenly: a cut, or all that is between two of them.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Part {
    from: i64,
    to: i64,
    cut: bool,
    /// Where it begins and how wide it is, in milliseconds of those that are to scale.
    at: f64,
    room: f64,
}

/// From moments to places.
#[derive(Debug, Clone, PartialEq)]
pub struct Scale {
    /// In order, without holes.
    parts: Vec<Part>,
    waits: Vec<Wait>,
    room: f64,
}

impl Scale {
    /// The one for everything that this session has, also what a person wrote after the last answer.
    pub fn of(show: &Show) -> Self {
        let spans = show.by_agent.iter().flat_map(|agent| agent.spans.iter().map(ends));
        let rounds = show.by_round.iter().map(|round| (ms(round.started), ms(round.started)));
        let mut busy: Vec<(i64, i64)> = spans.chain(rounds).collect();
        busy.sort_unstable();
        Self::between(&busy)
    }

    /// The same for these times of work, which are in order.
    fn between(busy: &[(i64, i64)]) -> Self {
        let begin = busy.first().map_or(0, |(from, _)| *from);
        let (mut work, mut waits, mut reached) = (0, Vec::new(), begin);
        for (from, to) in busy {
            if *from > reached {
                waits.push(Wait { from: reached, to: *from, cut: false });
                reached = *from;
            }
            work += (to - reached).max(0);
            reached = reached.max(*to);
        }
        let mut scale = Self { parts: Vec::new(), waits: Vec::new(), room: 0.0 };
        let mut from = begin;
        if let Some(most) = longest(&waits, work as f64) {
            for wait in waits.iter_mut().filter(|wait| wait.long() > most) {
                wait.cut = true;
                scale.add(from, wait.from, false, (wait.from - from) as f64);
                scale.add(wait.from, wait.to, true, most);
                from = wait.to;
            }
        }
        scale.add(from, reached, false, (reached - from) as f64);
        Self { waits, ..scale }
    }

    fn add(&mut self, from: i64, to: i64, cut: bool, room: f64) {
        self.parts.push(Part { from, to, cut, at: self.room, room });
        self.room += room;
    }

    /// Where a moment is, from 0 to 1.
    pub fn at(&self, moment: i64) -> f64 {
        let nth = self.parts.partition_point(|part| part.from <= moment).saturating_sub(1);
        let Some(part) = self.parts.get(nth).filter(|_| self.room > 0.0) else { return 0.0 };
        let long = (part.to - part.from) as f64;
        let inside = if long > 0.0 { ((moment - part.from) as f64 / long).clamp(0.0, 1.0) } else { 0.0 };
        ((part.at + part.room * inside) / self.room).clamp(0.0, 1.0)
    }

    /// From when to when everything is.
    pub fn whole(&self) -> (i64, i64) {
        (self.parts.first().map_or(0, |part| part.from), self.parts.last().map_or(0, |part| part.to))
    }

    /// The times in which nobody worked, in order.
    pub fn waits(&self) -> &[Wait] {
        &self.waits
    }

    /// What is to scale, in order: from when to when.
    pub fn even(&self) -> impl Iterator<Item = (i64, i64)> {
        self.parts.iter().filter(|part| !part.cut).map(|part| (part.from, part.to))
    }

    /// How many milliseconds to scale would be as wide as the drawing.
    pub fn room(&self) -> f64 {
        self.room
    }
}

impl Wait {
    /// How many milliseconds it took.
    pub fn long(&self) -> f64 {
        (self.to - self.from) as f64
    }
}

/// How long a wait may be without a cut, or nothing if there is room for all of them.
fn longest(waits: &[Wait], work: f64) -> Option<f64> {
    if work <= 0.0 {
        return None;
    }
    let mut long: Vec<f64> = waits.iter().map(Wait::long).collect();
    long.sort_unstable_by(f64::total_cmp);
    // The short ones take what they need, and what they leave is shared among the others.
    let mut left = work * WAITS;
    for (nth, wait) in long.iter().enumerate() {
        let share = left / (long.len() - nth) as f64;
        if *wait > share {
            return Some(share.min(work * CUT));
        }
        left -= wait;
    }
    None
}

/// A stretch in milliseconds.
pub fn ends(span: &Span) -> (i64, i64) {
    (ms(span.started), ms(span.ended))
}

/// A moment in milliseconds.
pub fn ms(moment: Timestamp) -> i64 {
    moment.as_millisecond()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn cuts(scale: &Scale) -> Vec<(i64, i64)> {
        scale.waits().iter().filter(|wait| wait.cut).map(|wait| (wait.from, wait.to)).collect()
    }

    #[test]
    fn without_waits_time_is_to_scale() {
        let scale = Scale::between(&[(1000, 2000), (1500, 5000)]);
        assert_eq!(scale.waits(), []);
        assert_eq!([1000, 2000, 3000, 5000].map(|moment| scale.at(moment)), [0.0, 0.25, 0.5, 1.0]);
    }

    #[test]
    fn a_short_wait_is_to_scale_too() {
        let scale = Scale::between(&[(0, 80), (100, 180)]);
        assert_eq!(scale.waits(), [Wait { from: 80, to: 100, cut: false }]);
        assert_eq!((scale.at(90), scale.at(180)), (0.5, 1.0));
    }

    #[test]
    fn a_long_wait_leaves_the_room_to_the_work() {
        // A minute of work, a day, and another minute.
        let scale = Scale::between(&[(0, 60_000), (86_460_000, 86_520_000)]);
        assert_eq!(cuts(&scale), [(60_000, 86_460_000)]);
        // The cut takes a sixteenth of the work, so all of it is 17 sixteenths.
        assert_eq!(scale.room(), 127_500.0);
        assert!((scale.at(60_000) - 8.0 / 17.0).abs() < 1e-9 && (scale.at(86_460_000) - 9.0 / 17.0).abs() < 1e-9);
        assert_eq!(scale.even().collect::<Vec<_>>(), [(0, 60_000), (86_460_000, 86_520_000)]);
    }

    #[test]
    fn many_waits_share_the_room_and_the_short_ones_keep_theirs() {
        // Ten times 100 of work, with eight waits of 200 and one of 10.
        let begins = [0, 300, 600, 900, 1200, 1500, 1610, 1910, 2210, 2510];
        let scale = Scale::between(&begins.map(|from| (from, from + 100)));
        assert_eq!(cuts(&scale).len(), 8);
        // Of the 250 that waits may take, 10 are for the short one, and 30 for each of the others.
        assert!((scale.room() - 1250.0).abs() < 1e-6, "{}", scale.room());
    }

    #[test]
    fn a_session_without_length_does_not_divide_by_nothing() {
        let one = Scale::between(&[(5, 5)]);
        assert_eq!((one.at(4), one.at(5), one.at(6)), (0.0, 0.0, 0.0));
        let two = Scale::between(&[(0, 0), (3_600_000, 3_600_000)]);
        assert_eq!((two.at(0), two.at(1_800_000), two.at(3_600_000)), (0.0, 0.5, 1.0));
        assert_eq!(Scale::between(&[]).at(7), 0.0);
    }

    proptest! {
        #[test]
        fn later_is_never_further_left(mut busy in prop::collection::vec((0_i64..1_000_000, 1_i64..5_000), 1..40)) {
            busy.iter_mut().for_each(|(from, to)| *to += *from);
            busy.sort_unstable();
            let scale = Scale::between(&busy);
            let mut moments: Vec<i64> = busy.iter().flat_map(|(from, to)| [*from, *to]).collect();
            moments.sort_unstable();
            let places: Vec<f64> = moments.iter().map(|moment| scale.at(*moment)).collect();
            prop_assert!(places.is_sorted_by(|one, next| *one <= next + 1e-12), "{places:?}");
            let wide = |wait: &Wait| scale.room() * (scale.at(wait.to) - scale.at(wait.from));
            let waits: f64 = scale.waits().iter().map(wide).sum();
            prop_assert!(waits <= (scale.room() - waits) * WAITS + 1.0, "{waits} of {}", scale.room());
        }
    }
}
