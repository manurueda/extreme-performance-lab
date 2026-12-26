//! Which moment goes where in the picture, that is 1000 units wide on any screen.
//!
//! A session that goes on the next day is nearly all wait, and to scale nobody would see the work. So the longest waits
//! are cut short, until what is left of them is no more than twice the work.

use crate::answer::Shown;
use crate::facts::{Moment, Span, union};
use jiff::tz::TimeZone;
use std::cmp::Reverse;

/// How wide the picture is.
pub(super) const WIDE: f64 = 1000.0;
/// No piece is narrower, which is a point on a telephone, and two that are nearer than this are one.
pub(super) const LEAST: f64 = 3.0;
/// What a wait that is cut short takes, and the most that all of them take.
const CUT: f64 = 160.0;
const CUTS: f64 = 480.0;
const MOST_CUTS: usize = 48;
/// What a time takes in the picture, with seconds and without them, and what is free between two.
const WITH_SECONDS: f64 = 150.0;
const WITHOUT: f64 = 112.0;
const BETWEEN: f64 = 8.0;

const SECOND: i64 = 1000;
const MINUTE: i64 = 60 * SECOND;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;
/// How far apart the times can be. After the last one, whole days.
const STEPS: [i64; 18] = [
    SECOND,
    2 * SECOND,
    5 * SECOND,
    10 * SECOND,
    15 * SECOND,
    30 * SECOND,
    MINUTE,
    2 * MINUTE,
    5 * MINUTE,
    10 * MINUTE,
    15 * MINUTE,
    30 * MINUTE,
    HOUR,
    2 * HOUR,
    3 * HOUR,
    6 * HOUR,
    12 * HOUR,
    DAY,
];

/// From when until when the picture goes, and what is cut short in it.
#[derive(Debug)]
pub(super) struct Axis {
    /// The whole of it. The last message can be after the end of the session, if nothing came of it.
    pub all: Span,
    /// When nobody was working, from the start of the session until its end. They add up to `waiting_ms`.
    pub waits: Vec<Span>,
    /// What is cut short, by the clock.
    pub cuts: Vec<Span>,
    /// How long all the rest is.
    pub to_scale: i64,
    /// How wide each cut is.
    pub cut: f64,
    /// How wide a millisecond of the rest is.
    unit: f64,
}

/// What is drawn as one: a piece of work, or of the time that the end was waiting for somebody.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Piece {
    pub left: f64,
    pub right: f64,
    pub span: Span,
    /// How long what is inside takes, without what is between.
    pub ms: i64,
    /// How many there are inside.
    pub many: i64,
}

/// A wait that can be seen.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Gap {
    pub left: f64,
    pub right: f64,
    pub span: Span,
    pub cut: bool,
}

/// A time that is written above the picture.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Tick {
    pub x: f64,
    pub at: Moment,
    pub clock: String,
    /// Only the first one of each day has it.
    pub day: Option<String>,
}

impl Axis {
    /// Nothing if nobody knows when any agent worked.
    pub fn new(shown: &Shown) -> Option<Self> {
        let spans: Vec<Span> = shown.by_agent.iter().flat_map(|agent| agent.spans.iter().copied()).collect();
        let started = spans.iter().map(|span| span.start()).min()?;
        let ended = spans.iter().map(|span| span.end()).max()?;
        let rounds = || shown.by_round.iter().map(|round| round.started);
        let all = Span::new(rounds().fold(started, Ord::min), rounds().fold(ended, Ord::max));

        let busy = union(spans);
        let work: i64 = busy.iter().map(|span| span.ms()).sum();
        let mut empty = Vec::with_capacity(busy.len() + 1);
        let mut at = all.start();
        for span in &busy {
            empty.push(Span::new(at, span.start()));
            at = span.end();
        }
        empty.push(Span::new(at, all.end()));
        empty.retain(|span| span.ms() > 0);
        let mut left: i64 = empty.iter().map(|span| span.ms()).sum();
        let waits = empty.iter().copied().filter(|span| started <= span.start() && span.end() <= ended).collect();

        empty.sort_by_key(|span| (Reverse(span.ms()), span.start()));
        let mut cuts = Vec::new();
        for span in empty {
            // Without any work there is nothing to make room for.
            if work == 0 || left <= 2 * work || cuts.len() == MOST_CUTS {
                break;
            }
            left -= span.ms();
            cuts.push(span);
        }
        cuts.sort_unstable();
        let cut = if cuts.is_empty() { 0.0 } else { CUT.min(CUTS / cuts.len() as f64) };
        let to_scale = all.ms() - cuts.iter().map(|span| span.ms()).sum::<i64>();
        let unit = (WIDE - cut * cuts.len() as f64) / to_scale.max(1) as f64;
        Some(Self { all, waits, cuts, to_scale, cut, unit })
    }

    /// Where this moment is. Inside of a cut, in proportion to how wide the cut is.
    pub fn x(&self, moment: Moment) -> f64 {
        let wide = |from: Moment, to: Moment| (to.0 - from.0) as f64 * self.unit;
        let (mut x, mut at) = (0.0, self.all.start());
        for cut in &self.cuts {
            if moment <= cut.start() {
                break;
            }
            x += wide(at, cut.start());
            if moment < cut.end() {
                return x + self.cut * (moment.0 - cut.start().0) as f64 / cut.ms() as f64;
            }
            x += self.cut;
            at = cut.end();
        }
        x + wide(at, moment)
    }

    /// What is less than this apart, in milliseconds, is drawn as one.
    pub fn near(&self) -> f64 {
        LEAST / self.unit
    }

    /// The pieces that are drawn for these. Those that are too near are one, but never through a cut.
    pub fn join(&self, mut spans: Vec<Span>) -> Vec<Piece> {
        spans.sort_unstable();
        let mut all: Vec<Piece> = Vec::new();
        for span in spans {
            let left = self.x(span.start());
            let mut piece = Piece { left, right: self.x(span.end()).max(left + LEAST), span, ms: span.ms(), many: 1 };
            if piece.right > WIDE {
                (piece.left, piece.right) = (left.min(WIDE - LEAST), WIDE);
            }
            match all.last_mut() {
                Some(last) if piece.left - last.right < LEAST && !self.cut_between(last.span, span) => {
                    last.right = last.right.max(piece.right);
                    last.span = Span::new(last.span.start(), last.span.end().max(span.end()));
                    last.ms += span.ms();
                    last.many += 1;
                }
                _ => all.push(piece),
            }
        }
        all
    }

    fn cut_between(&self, one: Span, next: Span) -> bool {
        self.cuts.iter().any(|cut| one.end() <= cut.start() && cut.end() <= next.start())
    }

    /// The waits that can be seen. They are never joined and never made wider: there is work between them.
    pub fn gaps(&self) -> Vec<Gap> {
        let gap = |&span: &Span| {
            let cut = self.cuts.binary_search(&span).is_ok();
            Gap { left: self.x(span.start()), right: self.x(span.end()), span, cut }
        };
        self.waits.iter().map(gap).filter(|gap| gap.right - gap.left >= LEAST).collect()
    }

    /// The times above the picture: the start, where each cut ends, and round ones of this zone where there is room.
    pub fn ticks(&self, zone: &TimeZone) -> Vec<Tick> {
        let step = STEPS.into_iter().find(|&step| self.to_scale as f64 / step as f64 <= 5.2);
        let step = step.unwrap_or_else(|| (self.to_scale + 5 * DAY - 1) / (5 * DAY) * DAY);
        let seconds = step < MINUTE || self.to_scale < 5 * MINUTE;

        let mut all = vec![(self.all.start(), true)];
        all.extend(self.cuts.iter().map(|cut| (cut.end(), true)));
        let first = all.len();
        let mut at = round(zone, self.all.start(), step);
        while at <= self.all.end() {
            // A cut can be of years, so nobody looks at each step of it.
            let next = match self.cuts.iter().find(|cut| cut.start() < at && at < cut.end()) {
                Some(cut) => cut.end(),
                None => {
                    if !all[..first].iter().any(|&(one, _)| one == at) {
                        all.push((at, seconds));
                    }
                    Moment(at.0 + 1)
                }
            };
            at = round(zone, next, step);
        }

        let labels = all.into_iter().map(|(at, seconds)| (self.x(at), (at, seconds)));
        let mut shown = place(labels, |&(_, seconds)| if seconds { WITH_SECONDS } else { WITHOUT });
        shown.sort_by_key(|&(_, (at, _))| at);
        let mut day = None;
        let tick = |(x, (at, seconds)): (f64, (Moment, bool))| {
            let there = at.there(zone);
            let new = day.replace(there.date()) != Some(there.date());
            Tick {
                x,
                at,
                clock: there.strftime(if seconds { "%H:%M:%S" } else { "%H:%M" }).to_string(),
                day: new.then(|| there.strftime("%b %d").to_string()),
            }
        };
        shown.into_iter().map(tick).collect()
    }
}

/// The first moment from this one on when the clock of the zone shows a whole number of steps.
fn round(zone: &TimeZone, from: Moment, step: i64) -> Moment {
    let offset = |at: Moment| i64::from(zone.to_offset(at.timestamp()).seconds()) * SECOND;
    let mut at = from;
    // Where the clock changes for the summer, the time that comes next may not be there. The one after that is.
    for _ in 0..4 {
        let there = (at.0 + offset(at)).div_euclid(step) * step;
        let there = if there < at.0 + offset(at) { there + step } else { there };
        let next = Moment(there - offset(at));
        if (next.0 + offset(next)).rem_euclid(step) == 0 {
            return next;
        }
        let other = Moment(there - offset(next));
        if other >= from && offset(other) == offset(next) {
            return other;
        }
        at = Moment(next.0 + 1);
    }
    Moment(at.0 + step)
}

/// Puts each label, in this order, where no other one is. One is moved to the left by as much of its width as it is to
/// the right in the picture, so none gets out of it.
pub(super) fn place<T>(labels: impl IntoIterator<Item = (f64, T)>, wide: impl Fn(&T) -> f64) -> Vec<(f64, T)> {
    let (mut taken, mut out): (Vec<(f64, f64)>, _) = (Vec::new(), Vec::new());
    for (x, label) in labels {
        let wide = wide(&label);
        let left = x - wide * x / WIDE;
        if taken.iter().all(|&(from, to)| left >= to + BETWEEN || left + wide <= from - BETWEEN) {
            taken.push((left, left + wide));
            out.push((x, label));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::example::{self, DAY, at};

    fn span(from: i64, to: i64) -> Span {
        Span::new(at(from), at(to))
    }

    /// The main agent alone, with these stretches, and with messages at these times.
    fn worked(spans: &[(i64, i64)], rounds: &[i64]) -> Axis {
        let mut shown = example::shown();
        shown.by_agent.truncate(1);
        shown.by_agent[0].spans = spans.iter().map(|&(from, to)| span(from, to)).collect();
        let round = shown.by_round[0].clone();
        shown.by_round = rounds.iter().map(|&ms| crate::answer::Round { started: at(ms), ..round.clone() }).collect();
        Axis::new(&shown).unwrap()
    }

    fn clocks(axis: &Axis, zone: &TimeZone) -> Vec<String> {
        axis.ticks(zone).into_iter().map(|one| [one.clock, one.day.unwrap_or_default()].join(" ")).collect()
    }

    #[test]
    fn a_long_wait_is_cut_and_the_work_can_be_seen() {
        // The session of the example that goes on a day later: 60 s of work, and waits of 55 s, 25 s and nearly a day.
        let spans = [(0, 45_000), (100_000, 106_000), (131_000, 135_000), (DAY, DAY + 5_000)];
        let axis = worked(&spans, &[0, 100_000, 140_000, DAY]);
        assert_eq!(axis.cuts, [span(135_000, DAY)]);
        assert_eq!((axis.to_scale, axis.cut), (140_000, 160.0));
        assert!((axis.x(at(135_000)) - 810.0).abs() < 1e-9 && (axis.x(at(DAY)) - 970.0).abs() < 1e-9);
        assert!(axis.x(at(140_000)) > 810.0, "a round inside of the cut has its place there");
        assert!((axis.x(at(DAY + 5_000)) - WIDE).abs() < 1e-9);
        assert_eq!(axis.gaps().iter().map(|gap| gap.cut).collect::<Vec<_>>(), [false, false, true]);
        assert_eq!(axis.waits.iter().map(|span| span.ms()).sum::<i64>(), 86_345_000);
    }

    #[test]
    fn a_message_after_the_end_is_in_the_picture_and_is_no_wait() {
        let axis = worked(&[(0, 45_000)], &[-10_000, 0, DAY]);
        assert_eq!(axis.all, span(-10_000, DAY));
        assert_eq!((axis.waits.len(), axis.cuts.as_slice()), (0, [span(45_000, DAY)].as_slice()));
    }

    #[test]
    fn work_that_takes_no_time_is_drawn_and_nothing_is_cut() {
        let axis = worked(&[(5, 5)], &[]);
        assert_eq!((axis.cuts.len(), axis.join(vec![span(5, 5)]).len()), (0, 1));
        let axis = worked(&[(0, 0), (DAY, DAY)], &[]);
        let last = axis.join(vec![span(0, 0), span(DAY, DAY)]).pop().unwrap();
        assert_eq!((axis.cuts.len(), last.left, last.right, last.many), (0, 997.0, WIDE, 1));
    }

    #[test]
    fn what_is_too_near_is_one_piece_but_never_through_a_cut() {
        let axis = worked(&[(0, 1_000_000)], &[]);
        let pieces = axis.join(vec![span(500_000, 500_100), span(0, 10_000), span(12_000, 20_000)]);
        assert_eq!((pieces[0].span, pieces[0].ms, pieces[0].many), (span(0, 20_000), 18_000, 2));
        assert_eq!((pieces[1].left, pieces[1].right, pieces.len()), (500.0, 503.0, 2));
        // 48 cuts take 10 units each. With a narrow one, both sides would touch if nobody looked.
        let axis = Axis { cut: 1.0, ..worked(&[(0, 10_000), (DAY, DAY + 10_000)], &[]) };
        assert_eq!(axis.join(vec![span(0, 10_000), span(DAY, DAY + 10_000)]).len(), 2);
    }

    #[test]
    fn there_are_never_more_cuts_than_these() {
        let spans: Vec<_> = (0..200).map(|n| (n * DAY, n * DAY + 1_000)).collect();
        let axis = worked(&spans, &[]);
        assert_eq!((axis.cuts.len(), axis.cut), (MOST_CUTS, 10.0));
        assert!((axis.x(axis.all.end()) - WIDE).abs() < 1e-6);
        assert!(axis.ticks(&TimeZone::UTC).len() < 12);
    }

    #[test]
    fn the_times_are_round_ones_of_the_zone() {
        let axis = worked(&[(0, 135_000)], &[140_000]);
        assert_eq!(
            clocks(&axis, &TimeZone::UTC),
            ["10:00:00 Dec 01", "10:00:30 ", "10:01:00 ", "10:01:30 ", "10:02:00 "]
        );
        let axis = worked(&[(0, 5 * 3_600_000)], &[]);
        let far = TimeZone::posix("<+0545>-5:45").unwrap();
        assert_eq!(clocks(&axis, &far), ["15:45:00 Dec 01", "17:00 ", "18:00 ", "19:00 ", "20:00 "]);
        // A year, that nobody cuts.
        let axis = worked(&[(0, 365 * DAY)], &[]);
        assert_eq!(axis.ticks(&TimeZone::UTC).len(), 5);
    }

    #[test]
    fn the_times_are_round_also_when_the_clock_changes() {
        let zone = TimeZone::posix("CET-1CEST,M3.5.0,M10.5.0/3").unwrap();
        for (day, hours) in [("2026-03-28T20:00:00Z", 12), ("2026-10-24T20:00:00Z", 12)] {
            let from = Moment::parse(day).unwrap();
            for step in [HOUR, 2 * HOUR, 6 * HOUR] {
                let (mut at, mut times) = (from, 0);
                while at.0 < from.0 + hours * HOUR {
                    let next = round(&zone, at, step);
                    let clock = next.there(&zone);
                    assert!(next >= at && next.0 - at.0 <= step + HOUR, "{day} {step}: {at} and then {next}");
                    assert_eq!(
                        (i64::from(clock.hour()) * HOUR % step, clock.minute()),
                        (0, 0),
                        "{day} {step}: {clock}"
                    );
                    (at, times) = (Moment(next.0 + 1), times + 1);
                }
                assert!(times >= hours * HOUR / step - 1, "{day} {step}: {times}");
            }
        }
    }

    #[test]
    fn a_label_goes_only_where_there_is_room() {
        let shown = place([(0.0, 'a'), (100.0, 'b'), (500.0, 'c'), (1000.0, 'd')], |_| 150.0);
        assert_eq!(shown.iter().map(|&(_, one)| one).collect::<String>(), "acd");
    }
}
