//! The timeline: a row for each agent, with a bar for each stretch at its time.
//!
//! There is no script to ask how wide the page is. So a place is a part of the whole, and the browser stretches the
//! drawing without stretching its letters. Each row is a line of text with its own drawing next to it, or below it on a
//! phone, and what crosses all of them is behind.

use super::Known;
use super::hours::Hours;
use super::scale::{ends, ms};
use super::words::{name, name_alone, time};
use crate::answer::{Agent, Show};
use std::fmt::Write;

/// A place in the drawing, from 0 to 1, as SVG says it.
pub fn place(at: f64) -> String {
    format!("{:.3}%", at * 100.0)
}

/// How wide something is from one place to another. It is never nothing, because nobody draws the border of nothing, and
/// its border is what shows a second in a whole day.
fn wide(from: f64, to: f64) -> String {
    format!("{:.3}%", ((to - from) * 100.0).max(0.001))
}

/// The drawing, with what says how to read it.
pub fn timeline(show: &Show, known: &Known) -> String {
    let hours = Hours::of(&known.scale, &known.clock);
    let rows: String = show.by_agent.iter().map(|agent| row(agent, known)).collect();
    let cuts = known.scale.waits().iter().filter(|wait| wait.cut).count();
    let to_scale = match cuts {
        0 => "Time is to scale.".to_owned(),
        1 => "Time is to scale, but for a long wait that is drawn short.".to_owned(),
        _ => format!("Time is to scale, but for {cuts} long waits that are drawn short."),
    };
    format!(
        "<section>\n<h2>Timeline</h2>\n<p class=\"quiet\">A row for each agent, and a bar for each stretch of its work. {to_scale} \
         The tables below say the same.</p>\n<figure>\n{legend}<div class=\"frame\" role=\"img\" aria-label=\"Timeline of \
         the agents. The tables below say the same.\">\n{top}<svg class=\"behind\">{behind}</svg>\n<div class=\"rows\">\n\
         {rows}</div>\n</div>\n</figure>\n</section>\n",
        legend = legend(cuts > 0, !show.by_round.is_empty()),
        top = hours.top(&known.scale, &known.clock, &show.by_round),
        behind = behind(show, &hours, known),
    )
}

/// What each thing in the drawing is.
fn legend(cuts: bool, rounds: bool) -> String {
    let one = |drawing: &str, says: &str| {
        format!("<span><svg width=\"22\" height=\"16\" aria-hidden=\"true\">{drawing}</svg>{says}</span>")
    };
    let mut html = String::from("<div class=\"legend\">");
    html += &one("<g class=\"work\"><rect x=\"1\" y=\"3\" width=\"20\" height=\"10\"/></g>", "It works");
    html += &one(
        "<g class=\"path\"><rect x=\"1\" y=\"1\" width=\"20\" height=\"14\"/></g>",
        "It works, and the end was waiting for it: the path",
    );
    if rounds {
        html += &one(
            "<line class=\"round\" x1=\"11\" x2=\"11\" y2=\"16\"/>",
            "The person writes: a round begins, with its number",
        );
    }
    if cuts {
        html += &one(
            "<rect class=\"cut\" x=\"3\" y=\"1\" width=\"16\" height=\"14\"/>",
            "Nobody works for a long time, that is drawn short",
        );
    }
    html + "</div>\n"
}

/// What crosses all the rows: the hours, the cuts and the rounds.
fn behind(show: &Show, hours: &Hours, known: &Known) -> String {
    let Known { scale, clock, .. } = known;
    let mut html = String::new();
    // They begin a bit lower, so that what is above the rows hides their border.
    for cut in scale.waits().iter().filter(|wait| wait.cut) {
        let (from, to) = (scale.at(cut.from), scale.at(cut.to));
        let _ = write!(
            html,
            "<rect class=\"cut\" x=\"{}\" y=\"1\" width=\"{}\" height=\"100%\"><title>Nobody works for {}\n{} to {}</title></rect>",
            place(from),
            wide(from, to),
            time(cut.to.abs_diff(cut.from)),
            clock.hour(cut.from),
            clock.hour(cut.to),
        );
    }
    html += &hours.lines(scale);
    for round in &show.by_round {
        let at = ms(round.started);
        let (x, n, hour) = (place(scale.at(at)), round.n, clock.hour(at));
        let _ = write!(
            html,
            "<line class=\"round\" x1=\"{x}\" x2=\"{x}\" y2=\"100%\"><title>Round {n}\n{hour}</title></line>"
        );
    }
    html
}

/// An agent: its name, its stretches, and on top of them its part of the path.
fn row(agent: &Agent, known: &Known) -> String {
    let Known { scale, clock, names, path } = known;
    let called = names.get(&agent.agent);
    let mut work = String::new();
    for span in &agent.spans {
        let (from, to) = ends(span);
        let (begin, end) = (scale.at(from), scale.at(to));
        let _ = write!(
            work,
            "<rect x=\"{}\" y=\"6\" width=\"{}\" height=\"10\"><title>{}\n{} to {}\n{}, {} of it on the path</title></rect>",
            place(begin),
            wide(begin, end),
            name_alone(called),
            clock.hour(from),
            clock.hour(to),
            time(to.abs_diff(from)),
            time(path.between(&agent.agent, from, to)),
        );
    }
    let mut on_path = String::new();
    for (from, to) in path.pieces(&agent.agent) {
        let (from, to) = (scale.at(*from), scale.at(*to));
        let _ = write!(on_path, "<rect x=\"{}\" y=\"3\" width=\"{}\" height=\"16\"/>", place(from), wide(from, to));
    }
    // The type of the main one is its name.
    let kind = agent.kind.as_deref().filter(|kind| *kind != called);
    let kind = kind.map(|kind| format!(" <span>{}</span>", name(kind))).unwrap_or_default();
    format!(
        "<div class=\"row\"><div class=\"who\"><b>{}</b>{kind}</div><svg class=\"bars\" height=\"22\">\
         <g class=\"work\">{work}</g><g class=\"path\">{on_path}</g></svg></div>\n",
        name(called)
    )
}
