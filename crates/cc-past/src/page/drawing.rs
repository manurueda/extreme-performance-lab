//! The drawing: a table whose middle column is a drawing of when each agent worked. Its places are in hundredths of the
//! width, so it is as wide as the screen and nobody has to run anything.
//!
//! Nothing in it is said only with a colour, and nothing is only in it: [`super::tables`] have each stretch, each wait, each
//! piece of the path and each round.

use super::scale::{DAY, MINUTE, SECOND, Scale, Wait};
use super::{Page, escape, nobody};
use crate::json::{ByAgent, Utc};
use crate::model::Ms;
use crate::say::together;
use crate::text::show::{Row, longest, number, several, took};
use lab_core::say::UNKNOWN;
use lab_trace::math::Span;
use std::collections::HashMap;
use std::fmt::Write as _;

/// From so many rows on, somebody may want to see only those of the path.
pub(super) const MANY: usize = 25;
/// How deep a row can go to the right. The style has a class for each step.
const DEEP: usize = 4;
/// What is nearer than this to the one before is seen as one with it, in hundredths of the width.
const NEAR: f64 = 0.05;
/// So wide is a stretch at least, so that it is seen.
const THIN: f64 = 0.2;
/// A wait has to be this wide for the mark that says that it was cut.
const MARK: f64 = 3.0;

/// The drawing for a wide screen, and the one for a telephone. The style shows one of them.
struct Size {
    class: &'static str,
    /// How many times fit in it, more or less.
    times: f64,
    /// How wide a letter is where it is narrowest, in hundredths of the width.
    letter: f64,
}

const SIZES: [Size; 2] =
    [Size { class: "large", times: 12.0, letter: 1.35 }, Size { class: "small", times: 6.0, letter: 2.4 }];

/// The whole section.
pub(super) fn section(page: &Page) -> String {
    let title = "<section aria-labelledby=\"timeline\">\n<h2 id=\"timeline\">Timeline by agent</h2>\n";
    let Some(scale) = &page.scale else {
        let why = match page.inside.rows.iter().any(|row| row.one.stretches > 0) {
            true => "All of it was in one moment",
            false if page.inside.all_read => "Nobody worked in this session",
            false => "Nobody knows when anybody worked",
        };
        return format!("{title}<p class=\"quiet\">{why}, so there is nothing to draw.</p>\n</section>");
    };
    let mut pieces: HashMap<&str, Vec<Span>> = HashMap::new();
    for piece in &page.inside.shown.path {
        let from = piece.started.0;
        pieces.entry(&piece.agent).or_default().push((from, from.saturating_add(piece.ms)));
    }
    let above = SIZES.map(|size| Above::of(page, scale, size));
    let mut rows = String::new();
    for row in &page.inside.rows {
        let path = pieces.get(row.one.agent.as_str()).map_or(&[][..], Vec::as_slice);
        let _ = writeln!(rows, "{}", lane(page, scale, row, path));
    }
    format!(
        "{title}<p class=\"quiet\">{about}</p>\n\
         <figure>\n\
         <a class=\"skip\" href=\"#agents\">Skip the drawing: the tables say the same</a>\n\
         <svg width=\"0\" height=\"0\" aria-hidden=\"true\" class=\"hidden\">{back}</svg>\n\
         <ul class=\"legend\">{legend}</ul>\n\
         {only}<table class=\"lanes\" role=\"table\" aria-labelledby=\"timeline\">\n\
         <thead role=\"rowgroup\"><tr role=\"row\"><th scope=\"col\" role=\"columnheader\" class=\"who\">\
         <span aria-hidden=\"true\">Round, or how long the wait was</span><span aria-hidden=\"true\">Time ({zone})</span>\
         <span class=\"hidden\">Agent</span></th>\n\
         <th scope=\"col\" role=\"columnheader\" class=\"when\"><span class=\"hidden\">When it worked</span>{head}</th>\
         <th scope=\"col\" role=\"columnheader\" class=\"took\"><span>Working</span></th></tr></thead>\n\
         <tbody role=\"rowgroup\">\n{rows}</tbody></table>\n\
         </figure>\n\
         </section>",
        about = about(page),
        back = back(scale, &above),
        legend = legend(page, scale),
        only = only(page),
        zone = page.zone(),
        head = head(&above),
    )
}

/// What to know before looking at it.
fn about(page: &Page) -> String {
    let rows = &page.inside.rows;
    if rows.len() == 1 {
        let only = if page.inside.alone() { "worked" } else { "can be read" };
        return format!("Only the main agent {only}. Its name leads to its row in the table.");
    }
    let mut said = String::from(
        "Each agent is below the one that launched it, and also works while it waits for one of its own. ",
    );
    let on: Vec<&Row> = rows.iter().filter(|row| row.one.path_ms > 0).collect();
    if !on.is_empty() {
        let mut most = longest(&on, 3, |row| row.one.path_ms).0;
        most.sort_by_key(|row| std::cmp::Reverse(row.one.path_ms));
        let long = |row: &Row| page.inside.path(row).unwrap_or_default();
        let most: Vec<String> = most.iter().map(|row| format!("{} ({})", page.link(row.one), long(row))).collect();
        let _ = write!(said, "The path is who the end was waiting for: most of all {}. ", together(&most, 0));
    }
    said + "A name leads to its row in the table."
}

/// To see only the agents of the path. Without anything that runs: the style looks at the box.
fn only(page: &Page) -> String {
    let rows = &page.inside.rows;
    let on = rows.iter().filter(|row| row.one.path_ms > 0).count();
    if rows.len() <= MANY || on == 0 || on == rows.len() {
        return String::new();
    }
    let who = several(on, "agent");
    format!(
        "<label class=\"only\"><input type=\"checkbox\" id=\"only\" autocomplete=\"off\"> \
         Show only the {who} of the path, here and in the next table</label>\n"
    )
}

/// The rounds that are inside of the session. The person can write before anybody works and after, and there is no drawing
/// of that.
fn rounds(page: &Page) -> impl Iterator<Item = (usize, Ms)> {
    let whole = &page.inside.shown.whole;
    let there = whole.started.0..=whole.ended.0;
    page.inside.shown.by_round.iter().map(|one| (one.n, one.started.0)).filter(move |(_, at)| there.contains(at))
}

/// What all the rows have behind. It is drawn once, in lines that are as thin however wide the drawing is, and each row uses
/// it: with hundreds of rounds and of agents, the browser has little to do.
fn back(scale: &Scale, above: &[Above]) -> String {
    let x = |at: f64| (at * 100.0).round() as u32;
    let line = |path: &mut String, at: f64| {
        let _ = write!(path, "M{} 0V1", x(at));
    };
    let (mut waits, mut marks) = (String::new(), String::new());
    for wait in &scale.waits {
        let (from, until) = (scale.x(wait.from), scale.x(wait.until));
        // What nobody could see is not there. There can be hundreds of thousands of those.
        if x(from) < x(until) {
            let _ = write!(waits, "M{from} 0H{until}V1H{from}z", from = x(from), until = x(until));
        }
        if wait.cut && until - from >= MARK {
            line(&mut marks, f64::midpoint(from, until));
        }
    }
    let mut all =
        String::from("<symbol id=\"back\" viewBox=\"0 0 10000 1\" preserveAspectRatio=\"none\" overflow=\"visible\">");
    let mut add = |class: &str, path: &str| {
        if !path.is_empty() {
            let _ = write!(all, "<path class=\"{class}\" d=\"{path}\"/>");
        }
    };
    add("wait", &waits);
    for one in above {
        for (class, places) in [("grid", &one.times), ("round", &one.rounds)] {
            let mut lines = String::new();
            places.iter().for_each(|at| line(&mut lines, *at));
            add(&format!("{class} {}", one.class), &lines);
        }
    }
    add("edge", &marks);
    add("cut", &marks);
    all + "</symbol>"
}

/// The words that are already in a line of the head, so that none goes over another.
struct Words {
    letter: f64,
    taken: Vec<(f64, f64)>,
    text: String,
}

impl Words {
    fn new(letter: f64) -> Self {
        Self { letter, taken: Vec::new(), text: String::new() }
    }

    /// Writes something there, if it fits.
    fn put(&mut self, x: f64, y: u32, class: &str, what: &str) -> bool {
        let wide = what.chars().count() as f64 * self.letter;
        // Beyond the drawing there is room for a letter, and no more.
        let (from, anchor) = if x - wide / 2.0 < -1.5 * self.letter {
            (x, "start")
        } else if x + wide / 2.0 > 100.0 + 1.5 * self.letter {
            (x - wide, "end")
        } else {
            (x - wide / 2.0, "middle")
        };
        let until = from + wide;
        if self.taken.iter().any(|taken| from < taken.1 + self.letter && taken.0 < until + self.letter) {
            return false;
        }
        self.taken.push((from, until));
        let _ = write!(self.text, "<text{class} x=\"{}%\" y=\"{y}\" text-anchor=\"{anchor}\">{what}</text>", places(x));
        true
    }
}

/// What is written above the drawing of one size, and where the lines go that come down from there.
struct Above {
    class: &'static str,
    text: String,
    rounds: Vec<f64>,
    times: Vec<f64>,
}

impl Above {
    /// The number of each round, how long each wait was, and the time.
    fn of(page: &Page, scale: &Scale, size: Size) -> Self {
        let mut words = Words::new(size.letter);
        let mut lines = Vec::new();
        for (n, at) in rounds(page) {
            if words.put(scale.x(at), 13, " class=\"n\"", &n.to_string()) {
                lines.push(scale.x(at));
            }
        }
        // A round without room for its number has a line, if that does not make a wall of them.
        for (_, at) in rounds(page) {
            let x = scale.x(at);
            if lines.iter().all(|line| (line - x).abs() >= size.letter) {
                lines.push(x);
            }
        }
        for wait in &scale.waits {
            let (from, until, long) = (scale.x(wait.from), scale.x(wait.until), took(wait.until - wait.from));
            if until - from >= (long.chars().count() + 1) as f64 * size.letter {
                words.put(f64::midpoint(from, until), 13, "", &long);
            }
        }
        let (clock, times) = times(page, scale, &size);
        Self { class: size.class, text: words.text + &clock, rounds: lines, times }
    }
}

/// As many times as fit, and where they are. Where the waits were cut the clock runs, so they are not all as far one from
/// the next: they can be closer, as long as few of them would go over another.
fn times(page: &Page, scale: &Scale, size: &Size) -> (String, Vec<f64>) {
    let (voice, whole) = (page.inside.voice, &page.inside.shown.whole);
    let year = |at: Utc| voice.minute(at)[..5].to_owned();
    let years = year(whole.started) != year(whole.ended);
    // Those that fit, and their places.
    let write = |step: Ms, all: &[Ms]| {
        let mut words = Words::new(size.letter);
        let mut before = None;
        let mut fit = Vec::new();
        for at in all {
            let clock = voice.clock(Utc(*at), true);
            let (day, time) = clock.split_once(' ').unwrap_or(("", &clock));
            let time = if step < MINUTE { time } else { time.get(..5).unwrap_or(time) };
            // The day goes only where it changes: beside each time it would leave room for few.
            let what = if years && step >= DAY {
                // All of them are at midnight, and nobody would know of which year.
                format!("{}{day}", year(Utc(*at)))
            } else if page.inside.days && before.as_deref() != Some(day) {
                format!("{day} {time}")
            } else {
                time.to_owned()
            };
            if words.put(scale.x(*at), 30, "", &what) {
                before = Some(day.to_owned());
                fit.push(scale.x(*at));
            }
        }
        (words.text, fit)
    };
    let mut best = (String::new(), Vec::new());
    for step in scale.steps(size.times) {
        let all = scale.times(&voice.zone, step);
        let some = write(step, &all);
        if !best.1.is_empty() && some.1.len() * 4 < all.len() * 3 {
            break;
        }
        best = some;
    }
    // In less than a second there may be no round time, and then it says when it began.
    if best.1.is_empty() { write(SECOND, &[scale.first()]) } else { best }
}

/// What is above the rows, for each size.
fn head(above: &[Above]) -> String {
    let all: Vec<String> = above.iter().map(|one| format!("<g class=\"{}\">{}</g>", one.class, one.text)).collect();
    format!("<svg class=\"track head\" aria-hidden=\"true\">{}</svg>", all.concat())
}

/// The row of an agent.
fn lane(page: &Page, scale: &Scale, row: &Row, path: &[Span]) -> String {
    let one = row.one;
    let mut drawn = String::from("<use href=\"#back\"/>");
    if let [first, .., last] = one.spans.as_slice() {
        let (from, until) = (places(scale.x(first.0)), places(scale.x(last.1)));
        let _ = write!(drawn, "<line class=\"life\" x1=\"{from}%\" x2=\"{until}%\" y1=\"9\" y2=\"9\"/>");
    }
    let class = if one.background == Some(true) { "back" } else { "work" };
    for (x, wide) in bars(scale, &one.spans) {
        let _ = write!(drawn, "<rect class=\"{class}\" x=\"{x}%\" y=\"4\" width=\"{wide}%\" height=\"10\" rx=\"2\"/>");
    }
    for (x, wide) in bars(scale, path) {
        let _ = write!(drawn, "<rect class=\"path\" x=\"{x}%\" y=\"17\" width=\"{wide}%\" height=\"3\"/>");
    }
    format!(
        "<tr role=\"row\" id=\"t{n}\" class=\"d{depth}{off}\"><th scope=\"row\" role=\"rowheader\" class=\"who\">\
         <a href=\"#a{n}\">{name}</a></th><td role=\"cell\" class=\"when\">\
         <svg class=\"track\" aria-hidden=\"true\">{drawn}</svg>{tip}</td>\
         <td role=\"cell\" class=\"took\">{working}</td></tr>",
        n = one.number,
        depth = row.depth.min(DEEP),
        off = if one.path_ms > 0 { "" } else { " off" },
        name = page.name(one),
        tip = tip(page, row),
        working = page.working(one),
    )
}

/// Where each one begins and how wide it is. Those that nobody could tell from the one before are one with it: the tables say
/// each one.
fn bars(scale: &Scale, spans: &[Span]) -> impl Iterator<Item = (String, String)> {
    let mut all: Vec<(f64, f64)> = Vec::new();
    for (from, until) in spans {
        let from = scale.x(*from).min(100.0 - THIN);
        let until = scale.x(*until).max(from + THIN);
        match all.last_mut() {
            Some(last) if from - last.1 < NEAR => last.1 = last.1.max(until),
            _ => all.push((from, until)),
        }
    }
    all.into_iter().map(|(from, until)| (places(from), places(until - from)))
}

/// What the drawing of a row says, in words: for whoever listens to the page, and for whoever points at the row.
fn tip(page: &Page, row: &Row) -> String {
    let (one, inside) = (row.one, &page.inside);
    let mut said = match (one.started, one.ended) {
        (Some(from), Some(until)) => {
            let times = if one.stretches > 1 { format!(", {} times", number(one.stretches)) } else { String::new() };
            let (working, from, until) = (page.working(one), inside.clock(from), inside.clock(until));
            format!("Worked {working}{times}, from {from} to {until}. ")
        }
        _ if one.unread => "Nobody knows when it worked. ".to_owned(),
        _ => "It did nothing. ".to_owned(),
    };
    if one.unread {
        said.push_str("Its file cannot be read, or not to its end. ");
    }
    match inside.path(row) {
        None if one.stretches > 0 => said.push_str("The end did not wait for it. "),
        None => {}
        Some(unknown) if unknown == UNKNOWN => said.push_str("Nobody knows whether the end waited for it. "),
        Some(ms) => said.push_str(&format!("The end waited {ms} for it. ")),
    }
    let back = if one.background == Some(true) { ", in the background" } else { "" };
    match (one.number, row.parent, &one.parent) {
        (0, ..) => {}
        (_, Some(parent), _) => said.push_str(&format!("Launched by {}{back}. ", page.name(parent))),
        (_, None, Some(id)) => said.push_str(&format!("Launched by {}{back}. ", nobody(id))),
        (_, None, None) => said.push_str(&format!("Nobody knows who launched it{back}. ")),
    }
    let (name, cost) = (page.name(one), page.cost(one));
    format!("<div class=\"tip\"><b aria-hidden=\"true\">{name}</b>{said}Cost: {cost}.</div>")
}

/// What each mark means. Only those that are there.
fn legend(page: &Page, scale: &Scale) -> String {
    let any = |has: fn(&ByAgent) -> bool| page.inside.rows.iter().any(|row| has(row.one));
    let wait = "<rect class=\"wait\" width=\"20\" height=\"14\"/>";
    let cut = scale.waits.iter().filter(|wait| wait.cut);
    let (narrow, wide): (Vec<&Wait>, Vec<&Wait>) =
        cut.partition(|wait| scale.x(wait.until) - scale.x(wait.from) < MARK);
    let mark = "<path class=\"edge\" d=\"M10 0V14\"/><path class=\"cut\" d=\"M10 0V14\"/>";
    // Where the mark does not fit, it says so here.
    let (mark, cut) = match (wide.len(), narrow.len()) {
        (0, 1) => ("", "1 of the waits is cut to fit".to_owned()),
        (0, some) => ("", format!("{} of the waits are cut to fit", number(some))),
        (_, 0) => (mark, "A long wait, cut to fit".to_owned()),
        (_, some) => (mark, format!("A long wait, cut to fit. {} more have no room for the mark", number(some))),
    };
    [
        (any(|one| one.stretches > 0), "<rect class=\"work\" y=\"2\" width=\"20\" height=\"10\" rx=\"2\"/>", "Works"),
        (
            any(|one| one.background == Some(true)),
            "<rect class=\"back\" x=\"1\" y=\"3\" width=\"18\" height=\"9\" rx=\"2\"/>",
            "Works in the background",
        ),
        (
            any(|one| one.path_ms > 0),
            "<rect class=\"path\" y=\"6\" width=\"20\" height=\"3\"/>",
            "The path: the end waited for this agent",
        ),
        (any(|one| one.stretches > 1), "<line class=\"life\" x2=\"20\" y1=\"7\" y2=\"7\"/>", "Idle between messages"),
        (
            !scale.waits.is_empty(),
            wait,
            if page.inside.all_read { "Waiting for the person" } else { "No agent that can be read worked" },
        ),
        (scale.waits.iter().any(|wait| wait.cut), &format!("{wait}{mark}"), &cut),
        (
            rounds(page).next().is_some(),
            "<path class=\"round\" d=\"M4 0V14\"/><text class=\"n\" x=\"8\" y=\"11\">1</text>",
            "A message of the person begins a round",
        ),
    ]
    .iter()
    .filter(|(there, ..)| *there)
    .map(|(_, mark, what)| {
        format!("<li><svg width=\"20\" height=\"14\" aria-hidden=\"true\">{mark}</svg>{}</li>", escape(what))
    })
    .collect()
}

/// A place in hundredths, with two decimals at most.
fn places(x: f64) -> String {
    let text = format!("{x:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}
