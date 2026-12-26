//! From the clock to a place in the drawing.
//!
//! A session that somebody left open until the next day is nearly all wait, and the work would be a line that nobody sees.
//! So all the waits together take no more of the drawing than the work: the longest ones are cut, and say how long they
//! were. What is left of the clock goes on as it was.

use crate::json::{Shown, Utc};
use crate::model::Ms;
use jiff::tz::TimeZone;
use lab_trace::math::union;

pub(super) const SECOND: Ms = 1000;
pub(super) const MINUTE: Ms = 60 * SECOND;
const HOUR: Ms = 60 * MINUTE;
pub(super) const DAY: Ms = 24 * HOUR;
/// How far one time can be from the next, so that all of them are round.
const STEPS: [Ms; 18] = [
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

/// So many more times than those that fit are too many to try whether they fit.
const LOT: f64 = 4.0;

/// When nobody worked.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Wait {
    pub(super) from: Ms,
    pub(super) until: Ms,
    /// It takes less of the drawing than it should.
    pub(super) cut: bool,
}

/// Where each moment is.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Scale {
    /// Where the clock changes its pace: the moment, and how much of the drawing there is before.
    points: Vec<(Ms, f64)>,
    whole: f64,
    /// How much of it is on the clock as it was: all but the waits that were cut.
    runs: Ms,
    /// All of them, in order.
    pub(super) waits: Vec<Wait>,
}

impl Scale {
    /// Nothing, if all of the session was in one moment: then there is nothing to draw.
    pub(super) fn of(shown: &Shown) -> Option<Self> {
        let (from, until) = (shown.whole.started.0, shown.whole.ended.0);
        if from >= until {
            return None;
        }
        let waits = waits(shown);
        let work = (until - from) - waits.iter().map(|(from, until)| until - from).sum::<Ms>();
        let most = fair(waits.iter().map(|(from, until)| until - from).collect(), work);
        let (mut points, mut whole, mut last) = (vec![(from, 0.0)], 0.0, from);
        let mut all = Vec::with_capacity(waits.len());
        for (from, until) in waits {
            let long = (until - from) as f64;
            whole += (from - last) as f64;
            points.push((from, whole));
            whole += most.map_or(long, |most| most.min(long));
            points.push((until, whole));
            last = until;
            all.push(Wait { from, until, cut: most.is_some_and(|most| most < long) });
        }
        whole += (until - last) as f64;
        points.push((until, whole));
        let cut = all.iter().filter(|wait| wait.cut).map(|wait| wait.until - wait.from).sum::<Ms>();
        Some(Self { points, whole, runs: until - from - cut, waits: all })
    }

    /// When it begins.
    pub(super) fn first(&self) -> Ms {
        self.points.first().map_or(0, |point| point.0)
    }

    /// Where a moment is, from 0 to 100.
    pub(super) fn x(&self, at: Ms) -> f64 {
        let next = self.points.partition_point(|point| point.0 < at);
        let there = match (next.checked_sub(1).and_then(|last| self.points.get(last)), self.points.get(next)) {
            (Some((from, x)), Some((until, y))) => x + (y - x) * (at - from) as f64 / (until - from) as f64,
            (None, _) => 0.0,
            (_, None) => self.whole,
        };
        100.0 * there / self.whole
    }

    /// How far one time can be from the next. First what leaves room for so many in the whole drawing, and then closer and
    /// closer: where most of it are waits that were cut, there is room for more. None of them gives many more times than
    /// that: with a line of a broken clock, one a day would be millions.
    pub(super) fn steps(&self, most: f64) -> impl Iterator<Item = Ms> {
        let far = (self.whole / most / DAY as f64).ceil() as Ms * DAY;
        let fits = STEPS.iter().position(|step| self.whole / *step as f64 <= most);
        let (first, closer) = fits.map_or((far, &STEPS[..]), |at| (STEPS[at], &STEPS[..at]));
        let lot = self.runs as f64 / (LOT * most);
        std::iter::once(first).chain(closer.iter().rev().copied()).take_while(move |step| *step as f64 >= lot)
    }

    /// Round times on the clock of whoever reads, so far one from the next. None is inside of a wait that was cut, because
    /// there the clock runs.
    pub(super) fn times(&self, zone: &TimeZone, step: Ms) -> Vec<Ms> {
        let mut all: Vec<Ms> = Vec::new();
        let mut from = self.first();
        let end = self.points.last().map_or(0, |point| point.0);
        let parts = self.waits.iter().filter(|wait| wait.cut).map(|wait| (wait.from, wait.until)).chain([(end, end)]);
        for (until, next) in parts {
            all.extend(round(from, until, step, zone));
            from = next;
        }
        all.dedup();
        all
    }
}

/// The holes between the stretches of all the agents.
fn waits(shown: &Shown) -> Vec<(Ms, Ms)> {
    let (from, until) = (shown.whole.started.0, shown.whole.ended.0);
    let stretches = shown.by_agent.iter().flat_map(|one| &one.spans);
    let work = union(stretches.map(|(begin, end)| ((*begin).max(from), (*end).min(until))).collect());
    let mut at = from;
    let mut all = Vec::new();
    for (begin, end) in work.into_iter().chain([(until, until)]) {
        if begin > at {
            all.push((at, begin));
        }
        at = end;
    }
    all
}

/// How much of a wait is drawn at most, so that all of them fit in as much as the work takes. Nothing: they fit as they are,
/// or there is no work to look after.
fn fair(mut waits: Vec<Ms>, work: Ms) -> Option<f64> {
    if work == 0 {
        return None;
    }
    waits.sort_unstable();
    let (many, mut left) = (waits.len(), work as f64);
    for (n, wait) in waits.into_iter().enumerate() {
        // What each one of those that are left could have.
        let each = left / (many - n) as f64;
        if wait as f64 > each {
            return Some(each);
        }
        left -= wait as f64;
    }
    None
}

/// The round times from one moment to another. If the clocks go back in between, the hour that they say twice is there
/// twice, and if they go forward, the one that they never say is not there.
fn round(from: Ms, until: Ms, step: Ms, zone: &TimeZone) -> Vec<Ms> {
    let whole = |ms: Ms| i64::try_from(ms).unwrap_or(i64::MAX / 4);
    let stamp = |ms: i64| Utc(u64::try_from(ms).unwrap_or(0)).stamp();
    let (mut from, until, step) = (whole(from), whole(until), whole(step).max(1));
    let mut all = Vec::new();
    let changes = zone.following(stamp(from)).map(|change| change.timestamp().as_millisecond());
    // From one change to the next, the clock is always as far from the real one.
    for change in changes.take_while(|at| *at <= until).chain([until + 1]) {
        let ahead = i64::from(zone.to_offset(stamp(from)).seconds()) * 1000;
        let mut at = (from + ahead + step - 1).div_euclid(step) * step - ahead;
        while at < change {
            all.extend(u64::try_from(at));
            at += step;
        }
        from = change;
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::{ByAgent, Listed};

    const START: Ms = 1_796_119_200_000;

    /// A session of one agent, that works from so many seconds to so many others.
    fn session(spans: &[(Ms, Ms)]) -> Shown {
        let spans: Vec<(Ms, Ms)> =
            spans.iter().map(|(from, until)| (START + from * SECOND, START + until * SECOND)).collect();
        let (started, ended) = (Utc(spans[0].0), Utc(spans[spans.len() - 1].1));
        let whole = Listed { started, ended, ..Listed::default() };
        Shown { whole, by_agent: vec![ByAgent { spans, ..ByAgent::default() }], ..Shown::default() }
    }

    fn places(scale: &Scale, seconds: &[Ms]) -> Vec<f64> {
        seconds.iter().map(|at| (scale.x(START + at * SECOND) * 100.0).round() / 100.0).collect()
    }

    #[test]
    fn what_fits_is_as_long_as_it_was() {
        let scale = Scale::of(&session(&[(0, 60), (80, 100)])).unwrap();
        assert_eq!(places(&scale, &[0, 30, 60, 70, 80, 100]), [0.0, 30.0, 60.0, 70.0, 80.0, 100.0]);
        // Whatever is outside goes to the end that is nearer.
        assert_eq!((scale.x(0), scale.x(START * 2)), (0.0, 100.0));
        assert!(scale.waits.iter().all(|wait| !wait.cut));
    }

    #[test]
    fn only_the_longest_waits_are_cut_and_together_they_take_as_much_as_the_work() {
        // 100 of work, and waits of 10, 5000 and 9000: the short one is whole, and the others have 45 each.
        let scale = Scale::of(&session(&[(0, 40), (50, 90), (5090, 5100), (14_100, 14_110)])).unwrap();
        assert_eq!(scale.waits.iter().map(|wait| wait.cut).collect::<Vec<_>>(), [false, true, true]);
        let marks = [0, 40, 50, 90, 5090, 5100, 14_100, 14_110];
        assert_eq!(places(&scale, &marks), [0.0, 20.0, 25.0, 45.0, 67.5, 72.5, 95.0, 100.0]);
    }

    #[test]
    fn a_session_without_time_or_without_work_does_not_break_it() {
        assert_eq!(Scale::of(&session(&[(5, 5)])), None);
        let scale = Scale::of(&session(&[(0, 0), (10, 10)])).unwrap();
        assert_eq!(places(&scale, &[0, 5, 10]), [0.0, 50.0, 100.0]);
        assert!(!scale.waits[0].cut);
    }

    #[test]
    fn times_are_round_where_whoever_reads_is_and_never_in_a_wait_that_was_cut() {
        let said = |spans: &[(Ms, Ms)], zone: &TimeZone, most| {
            let scale = Scale::of(&session(spans)).unwrap();
            let step = scale.steps(most).next().unwrap();
            let minute = |at: &Ms| crate::say::minute(Utc(*at), zone)[5..].to_owned();
            scale.times(zone, step).iter().map(minute).collect::<Vec<_>>()
        };
        // India is five hours and a half ahead.
        let india = TimeZone::posix("IST-5:30").unwrap();
        let hours = |all: &[&str]| all.iter().map(|one| (*one).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            said(&[(0, 5400)], &india, 4.0),
            hours(&["12-01 15:30", "12-01 16:00", "12-01 16:30", "12-01 17:00"])
        );
        assert_eq!(said(&[(0, 5400)], &TimeZone::UTC, 2.0), hours(&["12-01 10:00", "12-01 11:00"]));
        // An hour of work, three days, and another hour.
        let far = [(0, 3600), (262_800, 266_400)];
        let there = hours(&["12-01 10:00", "12-01 11:00", "12-04 11:00", "12-04 12:00"]);
        assert_eq!(said(&far, &TimeZone::UTC, 4.0), there);
        // More than a day between one and the next.
        assert_eq!(said(&[(0, 864_000)], &TimeZone::UTC, 3.0), hours(&["12-05 00:00", "12-09 00:00"]));
    }

    #[test]
    fn the_times_go_from_what_fits_to_what_is_closer() {
        let steps =
            |spans: &[(Ms, Ms)], most| Scale::of(&session(spans)).unwrap().steps(most).take(2).collect::<Vec<_>>();
        assert_eq!(steps(&[(0, 45)], 10.0), [5 * SECOND, 2 * SECOND]);
        assert_eq!(steps(&[(0, 5400)], 4.0), [30 * MINUTE, 15 * MINUTE]);
        // Ten days in three times: one every four days.
        assert_eq!(steps(&[(0, 864_000)], 3.0), [4 * DAY, DAY]);
        assert_eq!(steps(&[(0, 1)], 5.0), [SECOND]);
        // Eight thousand years have millions of days, and nobody tries them one by one.
        let day = DAY / SECOND;
        assert_eq!(steps(&[(0, 8000 * 365 * day)], 10.0), [292_000 * DAY]);
        // A wait that was cut is not on the clock, however long it is: the hours of the two days at its sides fit.
        assert_eq!(steps(&[(0, day), (9000 * day, 9001 * day)], 10.0), [12 * HOUR, 6 * HOUR]);
    }

    #[test]
    fn the_clocks_can_change_in_the_middle() {
        // In this invented place they go an hour back on the first of December, at noon.
        let zone = TimeZone::posix("AAA0BBB,M6.1.0,J335/12").unwrap();
        let scale = Scale::of(&session(&[(0, 8 * 3600)])).unwrap();
        let all = scale.times(&zone, 2 * HOUR);
        assert!(all.len() >= 3);
        for at in all {
            let there = zone.to_datetime(Utc(at).stamp());
            assert_eq!((there.hour() % 2, there.minute()), (0, 0), "{there}");
        }

        let said = |zone: &str, step| {
            let zone = TimeZone::posix(zone).unwrap();
            let all = Scale::of(&session(&[(0, 3 * 3600)])).unwrap().times(&zone, step);
            all.iter().map(|at| crate::say::minute(Utc(*at), &zone)[11..].to_owned()).collect::<Vec<_>>()
        };
        // Here at noon it is eleven again, and that hour has all of its times twice.
        let twice = ["11:00", "11:20", "11:40", "11:00", "11:20", "11:40", "12:00", "12:20", "12:40", "13:00"];
        assert_eq!(said("AAA0BBB,M6.1.0,J335/12", 20 * MINUTE), twice);
        // And here at noon it is one, so nobody has a clock that says ten past twelve.
        let never = ["10:00", "10:30", "11:00", "11:30", "13:00", "13:30", "14:00"];
        assert_eq!(said("AAA0BBB,J335/12,M6.1.0", 30 * MINUTE), never);
    }
}
