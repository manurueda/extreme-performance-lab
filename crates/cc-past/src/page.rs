//! A page to look at a session: its numbers, a drawing with a line for each agent, and the same in tables.
//!
//! It is one file without programs, and it asks nobody for anything. Pauses are drawn shorter than they are when they
//! would leave no room for the rest: somebody can go on with a session the next day.

use crate::detail::{Detail, Doer};
use crate::folder::home;
use crate::tell::{self, Clock};
use crate::when::Moment;
use anyhow::{Context, Result, anyhow, ensure};
use jiff::tz::TimeZone;
use lab_core::doc::{Table, plain};
use lab_trace::{Span, union};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// What is only of this page. What all of the lab have goes before.
const STYLE: &str = include_str!("page.css");
/// The width of the drawing, in its own units.
const WIDTH: f64 = 10_000.0;
/// The least that something takes of it, so that somebody can see it.
const LEAST: f64 = 15.0;
/// How much of the drawing pauses can take for each part of work.
const PAUSES: f64 = 0.3;
/// What is said if a page cannot be written. Where that was, whoever asked for it knows.
const WHERE: &str = "the page cannot be written where --out says";

/// Where the page goes, if that is not where Claude Code has its things. `from` is where the sessions are.
pub fn place(out: &Path, from: &Path) -> Result<PathBuf> {
    let name = out.file_name().with_context(|| format!("{WHERE}: it has no name"))?;
    let folder = out.parent().filter(|folder| !folder.as_os_str().is_empty()).unwrap_or(Path::new("."));
    // Whatever way somebody says it, it is one place.
    let folder = folder.canonicalize().map_err(|problem| anyhow!("{WHERE}: its folder: {}", problem.kind()))?;
    let out = folder.join(name);
    ensure!(!out.is_dir(), "{WHERE}: there is a folder with that name");
    for closed in [Some(from.to_owned()), home()].into_iter().flatten() {
        let Ok(closed) = closed.canonicalize() else { continue };
        let closed = closed.ancestors().find(|folder| folder.ends_with(".claude")).unwrap_or(&closed);
        ensure!(!out.starts_with(closed), "--out is in the folder of Claude Code, and nothing is ever written there");
    }
    Ok(out)
}

/// Writes it, whole or not at all.
pub fn write(out: &Path, page: &str) -> Result<()> {
    lab_core::jsonl::replace(out, page.as_bytes()).map_err(|problem| match problem {
        lab_core::Error::File { source, .. } => anyhow!("{WHERE}: {}", source.kind()),
        lab_core::Error::Content { .. } => anyhow!(WHERE),
    })
}

/// The page of a session.
pub fn page(one: &Detail, zone: &TimeZone) -> String {
    let clock = Clock::of(&one.summary, zone);
    let title = escape(&tell::title(&one.summary));
    let mut out = format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; \
         img-src data:; base-uri 'none'; form-action 'none'\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <link rel=\"icon\" href=\"data:,\">\n<title>{title}</title>\n<style>\n{}{STYLE}</style>\n</head>\n<body>\n\
         <header>\n<h1>{title}</h1>\n<p>{}</p>\n</header>\n<main>\n<dl class=\"numbers\">\n",
        lab_core::page::STYLE,
        escape(&tell::span(&one.summary, zone)),
    );
    for (name, value) in tell::numbers(&one.summary) {
        let _ = writeln!(out, "<div><dt>{}</dt><dd>{}</dd></div>", escape(name), escape(&value));
    }
    out.push_str("</dl>\n");
    for note in tell::notes(&one.summary) {
        let _ = writeln!(out, "<p class=\"note\">{}</p>", escape(&note));
    }
    timeline(&mut out, one, &clock);
    table(&mut out, "agents", "Agents: when they worked", &tell::times(one, &clock));
    table(&mut out, "spent", "Agents: what they cost", &tell::spent(one));
    table(&mut out, "rounds", "Rounds", &tell::rounds(one, &clock));
    table(&mut out, "tools", "Tools", &tell::tools(one));
    table(&mut out, "at-once", "How many agents worked at once", &tell::at_once(one));
    table(&mut out, "waited", "Who the end waited for", &tell::waited(one));
    table(&mut out, "path", "Who the end waited for, one after another", &tell::path(one, &clock));
    table(&mut out, "stretches", "Each time that each one worked", &tell::stretches(one, &clock));
    out.push_str("</main>\n</body>\n</html>\n");
    out
}

fn table(out: &mut String, id: &str, name: &str, table: &Table) {
    if table.rows.is_empty() {
        return;
    }
    let _ = write!(
        out,
        "<section>\n<h2 id=\"{id}-name\">{}</h2>\n\
         <div class=\"wide\" role=\"region\" aria-labelledby=\"{id}-name\" tabindex=\"0\">\n<table id=\"{id}\">\n<thead><tr>",
        escape(name),
    );
    let class = |number: bool| if number { " class=\"number\"" } else { "" };
    for (name, number) in &table.columns {
        let _ = write!(out, "<th scope=\"col\"{}>{}</th>", class(*number), escape(name));
    }
    out.push_str("</tr></thead>\n<tbody>\n");
    for row in &table.rows {
        out.push_str("<tr>");
        for (cell, (_, number)) in row.iter().zip(&table.columns) {
            let _ = write!(out, "<td{}>{}</td>", class(*number), escape(cell));
        }
        out.push_str("</tr>\n");
    }
    out.push_str("</tbody>\n</table>\n</div>\n</section>\n");
}

fn timeline(out: &mut String, one: &Detail, clock: &Clock<'_>) {
    let busy = union(one.by_agent.iter().flat_map(|agent| agent.spans.iter().copied()).collect());
    let Some(scale) = Scale::new(&busy) else { return };
    out.push_str(
        "<section>\n<h2>When each one worked</h2>\n<ul class=\"legend\">\n\
         <li><i class=\"worked\"></i>it worked</li>\n<li><i class=\"waited\"></i>it worked, and the end waited for it</li>\n\
         <li><i class=\"you\"></i>you wrote</li>\n",
    );
    if !scale.cut.is_empty() {
        out.push_str("<li><i class=\"pause\"></i>nobody worked, for longer than it is drawn</li>\n");
    }
    out.push_str(
        "</ul>\n<div id=\"timeline\" role=\"img\" aria-label=\"A line for each agent. The tables below say the same.\">\n",
    );
    out.push_str("<div class=\"axis\" aria-hidden=\"true\">");
    for part in [0.0, 0.25, 0.5, 0.75, 1.0] {
        let _ = write!(out, "<span>{}</span>", escape(&clock.brief(Moment(scale.time(part * WIDTH)))));
    }
    out.push_str("</div>\n<div class=\"lanes\">\n");
    let _ = write!(out, "<svg class=\"behind\" viewBox=\"0 0 {WIDTH} 1\" preserveAspectRatio=\"none\">");
    let _ = write!(out, "<path class=\"pause\" d=\"{}\"/>", bars(scale.cut.iter().copied(), 0, 1));
    out.push_str("<path class=\"you\" d=\"");
    for round in &one.by_round {
        let _ = write!(out, "M{:.0} 0V1", scale.place(round.started.0));
    }
    out.push_str("\"/></svg>\n");
    for agent in &one.by_agent {
        lane(out, agent, one, &scale);
    }
    out.push_str("</div>\n</div>\n</section>\n");
}

fn lane(out: &mut String, agent: &Doer, one: &Detail, scale: &Scale) {
    let who = agent.name.as_ref().unwrap_or(&agent.agent);
    let kind = agent.kind.as_ref().filter(|kind| *kind != who).map(String::as_str).unwrap_or_default();
    let drawn = |spans: &mut dyn Iterator<Item = Span>| {
        bars(spans.map(|(begin, end)| (scale.place(begin), scale.place(end))), 3, 14)
    };
    let waited = one.path.iter().filter(|step| step.agent == agent.agent);
    let _ = writeln!(
        out,
        "<div class=\"lane\"><span class=\"who\">{} <small>{}</small></span>\
         <svg viewBox=\"0 0 {WIDTH} 20\" preserveAspectRatio=\"none\">\
         <path class=\"worked\" d=\"{}\"/><path class=\"waited\" d=\"{}\"/></svg></div>",
        escape(who),
        escape(kind),
        drawn(&mut agent.spans.iter().copied()),
        drawn(&mut waited.map(|step| (step.started.0, step.started.0 + step.ms))),
    );
}

/// Rectangles from one place to another. Those that would be on top of the one before are not there twice.
fn bars(all: impl Iterator<Item = (f64, f64)>, top: u32, high: u32) -> String {
    let mut out = String::new();
    let mut last = 0;
    for (begin, end) in all {
        let begin = begin.min(WIDTH - LEAST);
        let (begin, end) = (begin.round() as u32, end.max(begin + LEAST).round() as u32);
        if end > last {
            let _ = write!(out, "M{begin} {top}H{end}V{}H{begin}Z", top + high);
            last = end;
        }
    }
    out
}

/// Where each moment is in the drawing.
struct Scale {
    /// Moments and their places. Between two of them both go at the same pace.
    known: Vec<(u64, f64)>,
    /// The pauses that are longer than they are drawn.
    cut: Vec<(f64, f64)>,
}

impl Scale {
    /// For when somebody worked, in order and without anything twice. Nothing if nobody did.
    fn new(busy: &[Span]) -> Option<Self> {
        let worked: u64 = busy.iter().map(|(begin, end)| end - begin).sum();
        let &(first, _) = busy.first()?;
        let longest = worked as f64 * PAUSES / (busy.len() as f64 - 1.0).max(1.0);
        let mut known = vec![(first, 0.0)];
        let mut cut = Vec::new();
        let mut at = 0.0;
        for &(begin, end) in busy {
            let pause = (begin - known[known.len() - 1].0) as f64;
            if pause > longest {
                cut.push((at, at + longest));
            }
            at += pause.min(longest);
            known.push((begin, at));
            at += (end - begin) as f64;
            known.push((end, at));
        }
        let fit = |place: f64| place * WIDTH / at;
        known.iter_mut().for_each(|(_, place)| *place = fit(*place));
        Some(Self { known, cut: cut.into_iter().map(|(begin, end)| (fit(begin), fit(end))).collect() })
    }

    fn place(&self, time: u64) -> f64 {
        let next = self.known.partition_point(|known| known.0 <= time);
        let (Some(&before), Some(&after)) = (self.known.get(next.wrapping_sub(1)), self.known.get(next)) else {
            // It is before the first one or after the last one.
            return if next == 0 { 0.0 } else { WIDTH };
        };
        let share = (time - before.0) as f64 / (after.0 - before.0) as f64;
        before.1 + share * (after.1 - before.1)
    }

    fn time(&self, place: f64) -> u64 {
        let next = self.known.partition_point(|known| known.1 <= place).min(self.known.len() - 1).max(1);
        let (before, after) = (self.known[next - 1], self.known[next]);
        let share = if after.1 > before.1 { ((place - before.1) / (after.1 - before.1)).clamp(0.0, 1.0) } else { 0.0 };
        before.0 + (share * (after.0 - before.0) as f64).round() as u64
    }
}

/// Words that mean nothing in HTML.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for one in plain(text).chars() {
        match one {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(one),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_pause_leaves_room_for_the_work() {
        // Ten seconds of work, a day, ten more, a second, and ten more.
        let day = 86_400_000;
        let busy = [(0, 10_000), (day, day + 10_000), (day + 11_000, day + 21_000)];
        let scale = Scale::new(&busy).unwrap();
        // Half of what pauses can take is of each one, and the short one does not need it.
        let whole = 30_000.0 + 4500.0 + 1000.0;
        let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-6, "{a} is not {b}");
        near(scale.place(10_000), WIDTH * 10_000.0 / whole);
        near(scale.place(day), WIDTH * 14_500.0 / whole);
        near(scale.place(day + 21_000), WIDTH);
        assert_eq!(scale.cut.len(), 1);
        for time in [0, 5000, 10_000, day, day + 10_500, day + 21_000] {
            assert_eq!(scale.time(scale.place(time)), time);
        }
        assert_eq!((scale.place(0), scale.place(day * 2)), (0.0, WIDTH));
        assert!(Scale::new(&[]).is_none());
    }

    #[test]
    fn nothing_that_somebody_wrote_means_anything_in_the_page() {
        assert_eq!(escape("<a href='x' b=\"y\">&\u{202e}\n"), "&lt;a href=&#39;x&#39; b=&quot;y&quot;&gt;&amp;  ");
    }

    #[test]
    fn what_is_too_little_to_see_is_seen() {
        assert_eq!(
            bars([(0.0, 1.0), (2.0, 3.0), (9_999.0, WIDTH)].into_iter(), 3, 14),
            "M0 3H15V17H0ZM2 3H17V17H2ZM9985 3H10000V17H9985Z"
        );
        assert_eq!(bars([(0.0, 100.0), (20.0, 50.0)].into_iter(), 0, 1), "M0 0H100V1H0Z");
    }
}
