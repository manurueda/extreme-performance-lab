//! What is above the rows of the timeline: the days, the hours, how long each cut was and the number of each round.
//!
//! A label that has no room is left out, because over another one nobody could read either of them. Its line is still
//! there, and all of it is in the tables.

use super::drawing::place;
use super::scale::{Scale, ms};
use super::words::{Clock, time};
use crate::answer::Round;
use std::cmp::Reverse;
use std::fmt::Write;

/// How wide the drawing is at least: on a phone of 360 points, and where the names have a column of their own. The style
/// says from where on they have it.
const NARROW: f64 = 300.0;
const WIDE: f64 = 600.0;
/// As wide as a letter can be, and what is between a line and its label.
const LETTER: f64 = 7.0;
const GAP: f64 = 3.0;
/// How tall a line of labels is, and where its letters stand in it.
const LINE: usize = 15;
const BASE: usize = 11;

const DAY: i64 = 86_400_000;
/// What can be between two hours of a clock, in seconds.
const STEPS: [i64; 17] = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200, 10_800, 21_600, 43_200];
/// As many hours as the drawing has at most, without those at which a part begins.
const HOURS: f64 = 12.0;

/// The labels of one line. It knows which room is taken.
struct Labels {
    /// The first one is 0.
    line: usize,
    html: String,
    narrow: Vec<(f64, f64)>,
    wide: Vec<(f64, f64)>,
}

impl Labels {
    fn new(line: usize) -> Self {
        Self { line, html: String::new(), narrow: Vec::new(), wide: Vec::new() }
    }

    /// Writes a label next to its place if there is room: to the right of it, or to the left near the end.
    fn put(&mut self, at: f64, text: &str) {
        let long = GAP + text.chars().count() as f64 * LETTER;
        let left = at * NARROW + long > NARROW;
        let room = |wide: f64| if left { (at * wide - long, at * wide) } else { (at * wide, at * wide + long) };
        let free = |taken: &[(f64, f64)], (from, to): (f64, f64)| {
            from >= 0.0 && taken.iter().all(|(begin, end)| to < *begin || *end < from)
        };
        let (narrow, broad) = (room(NARROW), room(WIDE));
        if !free(&self.wide, broad) {
            return;
        }
        self.wide.push(broad);
        let mut class = " class=\"wide\"";
        if free(&self.narrow, narrow) {
            self.narrow.push(narrow);
            class = "";
        }
        let side = if left { "dx=\"-3\" text-anchor=\"end\"" } else { "dx=\"3\"" };
        let y = self.line * LINE + BASE;
        let _ = write!(self.html, "<text{class} x=\"{}\" y=\"{y}\" {side}>{text}</text>", place(at));
    }
}

/// The hours that have a line, in order, and whether a part begins at each one: nobody can guess those from the others.
pub struct Hours {
    all: Vec<(i64, bool)>,
    /// Whether they are said with their seconds.
    seconds: bool,
}

impl Hours {
    /// Round ones, and the one at which each part begins.
    pub fn of(scale: &Scale, clock: &Clock) -> Self {
        let step = step(scale.room());
        let mut all = Vec::new();
        for (from, to) in scale.even() {
            all.push((from, true));
            // Round on the wall, and not in UTC.
            let shift = clock.shift(from);
            let mut next = ((from + shift).div_euclid(step) + 1) * step - shift;
            while next < to {
                all.push((next, false));
                next += step;
            }
        }
        Self { all, seconds: step < 60_000 }
    }

    /// A line for each one, as tall as the drawing.
    pub fn lines(&self, scale: &Scale) -> String {
        let mut html = String::new();
        for (at, _) in &self.all {
            let x = place(scale.at(*at));
            let _ = write!(html, "<line class=\"grid\" x1=\"{x}\" x2=\"{x}\" y2=\"100%\"/>");
        }
        html
    }

    /// Everything that is above the rows.
    pub fn top(&self, scale: &Scale, clock: &Clock, rounds: &[Round]) -> String {
        // The longest one first: where there is no room for all of them, that is the one that somebody asks about.
        let mut cuts: Vec<_> = scale.waits().iter().filter(|wait| wait.cut).collect();
        cuts.sort_by_key(|cut| Reverse(cut.to.abs_diff(cut.from)));
        let mut names = vec!["Day", "Hour"];
        names.extend((!cuts.is_empty()).then_some("Waited"));
        names.extend((!rounds.is_empty()).then_some("Round"));
        let tall = names.len() * LINE;

        let mut days = Labels::new(0);
        let mut day = None;
        for (at, _) in &self.all {
            let date = clock.local(*at).date();
            if day.replace(date) != Some(date) {
                days.put(scale.at(*at), &clock.say(*at, "%a %-d %b"));
            }
        }

        let mut hours = Labels::new(1);
        for first in [true, false] {
            for (at, _) in self.all.iter().filter(|(_, begins)| *begins == first) {
                hours.put(scale.at(*at), &clock.say(*at, if self.seconds { "%H:%M:%S" } else { "%H:%M" }));
            }
        }

        let mut waited = Labels::new(2);
        for cut in cuts {
            waited.put(scale.at(cut.from), &time(cut.to.abs_diff(cut.from)));
        }

        let mut lines = String::new();
        let mut numbers = Labels::new(names.len() - 1);
        for round in rounds {
            let at = scale.at(ms(round.started));
            let (x, y) = (place(at), numbers.line * LINE);
            let _ = write!(lines, "<line class=\"round\" x1=\"{x}\" x2=\"{x}\" y1=\"{y}\" y2=\"{tall}\"/>");
            numbers.put(at, &round.n.to_string());
        }

        let names: String = names.iter().map(|name| format!("<span>{name}</span>")).collect();
        let labels = [days, hours, waited, numbers].map(|labels| labels.html).concat();
        format!("<div class=\"top\"><div>{names}</div><svg height=\"{tall}\">{lines}{labels}</svg></div>\n")
    }
}

/// How far the hours are from each other when so many milliseconds are as wide as the drawing.
fn step(room: f64) -> i64 {
    let least = (room / HOURS).ceil() as i64;
    let days = || ((least - 1) / DAY + 1) * DAY;
    STEPS.into_iter().map(|seconds| seconds * 1000).find(|step| *step >= least).unwrap_or_else(days)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hours_are_as_far_from_each_other_as_a_clock_says_them() {
        for (room, seconds) in [(0.0, 1), (12_000.0, 1), (100_000.0, 10), (3_600_000.0, 300), (43_200_000.0, 3600)] {
            assert_eq!(step(room), seconds * 1000, "{room}");
        }
        // Weeks without a wait, and what a broken clock makes of a session.
        assert_eq!(step(12.0 * 86_400_000.0), DAY);
        assert_eq!(step(12.5 * 86_400_000.0), 2 * DAY);
        assert_eq!(step(12_000.0 * 86_400_000.0), 1000 * DAY);
    }

    #[test]
    fn a_label_without_room_is_left_out_and_near_the_end_it_goes_to_the_left() {
        let mut labels = Labels::new(0);
        labels.put(0.0, "10:00");
        // There is room for it only where the drawing is wide.
        labels.put(0.1, "10:05");
        labels.put(0.11, "10:06");
        labels.put(1.0, "11:00");
        assert_eq!(
            labels.html,
            "<text x=\"0.000%\" y=\"11\" dx=\"3\">10:00</text>\
             <text class=\"wide\" x=\"10.000%\" y=\"11\" dx=\"3\">10:05</text>\
             <text x=\"100.000%\" y=\"11\" dx=\"-3\" text-anchor=\"end\">11:00</text>"
        );
    }
}
