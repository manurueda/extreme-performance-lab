//! The picture: a row for each agent below the same clock. Nothing in it is only a colour, and whoever cannot see it has
//! the tables.

use super::axis::{Axis, LEAST, Piece, Tick, place};
use super::html::{name, part, short};
use super::{Drawn, MOST, View, many, split};
use crate::tell::{self, Member};
use lab_core::say;
use std::fmt::Write;

/// What a letter takes, in units: of the number of a round, and of how long a wait was.
const ROUND_LETTER: f64 = 26.6;
const WAIT_LETTER: f64 = 20.0;
/// How far to the right an agent goes for each one above it, in points, and how often.
const DEEPER: usize = 12;
const DEEPEST: usize = 4;

pub(super) fn section(view: &View<'_>, drawn: &Drawn) -> String {
    let axis = &drawn.axis;
    let ticks = axis.ticks(view.zone);
    let agents: Vec<_> = view.members.iter().zip(&drawn.pieces).collect();
    let rows = split(
        &agents,
        |at| view.members[at].first,
        |some| chart(view, drawn, &ticks, some),
        |rest| format!("The other {}: the end waited less for them", many(rest, "agent")),
    );
    let cut = if axis.cuts.is_empty() { "" } else { "<span><i class=\"k cut\"></i>a long wait, cut short</span>" };
    let legend = [
        "<p class=\"legend\"><span><i class=\"k work\"></i>worked</span>",
        "<span><i class=\"k end\"></i>the end was waiting for this agent</span>",
        "<span><i class=\"k calm\"></i>nobody was working</span>",
        cut,
        "<span><i class=\"k round\"></i>a round starts</span></p>",
    ];
    format!(
        "<section><h2>When each agent worked</h2>\n<p class=\"quiet\">{}</p>\n<figure>{}{rows}</figure></section>\n",
        about(view, drawn),
        legend.concat()
    )
}

/// What somebody has to know to read it: from when until when, and what is not to scale.
fn about(view: &View<'_>, drawn: &Drawn) -> String {
    let axis = &drawn.axis;
    let near = say::time(axis.near());
    let mut all =
        vec![format!("The picture goes from {} to {}.", view.when(axis.all.start()), view.when(axis.all.end()))];
    if !axis.cuts.is_empty() {
        let cuts = axis.cuts.len() as i64;
        let ms =
            |of: &dyn Fn(&&crate::facts::Span) -> bool| axis.cuts.iter().filter(of).map(|cut| cut.ms()).sum::<i64>();
        let (in_all, are) = if cuts == 1 { ("", "is") } else { (" in all", "are") };
        all.push(format!(
            "{} of {}{in_all} {are} cut short, so {} fill the rest.",
            many(cuts, "long wait"),
            tell::time(ms(&|_| true)),
            tell::time(axis.to_scale)
        ));
        let outside = ms(&|cut| axis.waits.binary_search(cut).is_err());
        if outside > 0 {
            all.push(format!(
                "{} of that are before the first answer or after the last one, next to a message that nothing came of, \
                 and do not count as waited.",
                tell::time(outside)
            ));
        }
    }
    if drawn.pieces.iter().flatten().flatten().any(|piece| piece.many > 1) {
        all.push(format!("What is less than {near} apart is drawn as one piece, and it is one row in the tables."));
    }
    let (short, ms) = drawn.too_short();
    if short > 0 {
        let are = if short == 1 { "is" } else { "are" };
        all.push(format!("{} of less than {near} {are} not drawn: {} in all.", many(short, "wait"), tell::time(ms)));
    }
    all.push("The number next to each name is how long it worked.".to_owned());
    let first = view.members.iter().filter(|one| one.first).count();
    if first < view.members.len() {
        all.push(format!("It has the {first} agents that matter most for the end."));
    }
    all.join(" ")
}

type Row<'a> = (&'a Member<'a>, &'a [Vec<Piece>; 2]);

fn chart(view: &View<'_>, drawn: &Drawn, ticks: &[Tick], agents: &[&Row<'_>]) -> String {
    let axis = &drawn.axis;
    let mut out = "<div class=\"chart\">".to_owned();
    behind(&mut out, view, drawn, ticks);

    let mut clock = String::new();
    for tick in ticks {
        let day = tick.day.as_ref().map(|day| format!("<small>{day}</small>")).unwrap_or_default();
        let _ = write!(clock, "<span style=\"{}\">{}{day}</span>", label_at(tick.x), tick.clock);
    }
    row(&mut out, "clock", 0, "Time", view.clock.as_deref().unwrap_or_default(), &clock);
    row(&mut out, "rounds", 0, "Rounds", &tell::count(view.shown.by_round.len() as i64), &rounds(view, axis));
    row(&mut out, "waiting", 0, "Nobody working", &tell::time(view.shown.row.numbers.waiting_ms), &waits(drawn));
    for (one, [work, end]) in agents {
        let svg = format!(
            "<svg viewBox=\"0 0 1000 18\" preserveAspectRatio=\"none\" aria-hidden=\"true\"><path class=\"work\" \
             d=\"{}\"/><path class=\"end\" d=\"{}\"/></svg>",
            bars(work, 1, 10),
            bars(end, 13, 4)
        );
        row(&mut out, "agent", one.deep, &name(one.agent.called()), &tell::time(one.agent.working_ms), &svg);
    }
    out.push_str("</div>");
    out
}

/// What goes through all the rows.
fn behind(out: &mut String, view: &View<'_>, drawn: &Drawn, ticks: &[Tick]) {
    let axis = &drawn.axis;
    out.push_str("<div class=\"behind\" aria-hidden=\"true\">");
    for tick in ticks {
        let _ = write!(out, "<i class=\"grid\" style=\"left:{}\"></i>", part(tick.x));
    }
    for gap in &drawn.gaps {
        let _ = write!(out, "<i class=\"calm\" style=\"{}\"></i>", from_to(gap.left, gap.right));
    }
    for cut in &axis.cuts {
        let left = axis.x(cut.start());
        let _ = write!(out, "<i class=\"cut\" style=\"{}\"></i>", from_to(left, left + axis.cut));
    }
    if view.shown.by_round.len() <= MOST {
        for round in &view.shown.by_round {
            let _ = write!(out, "<i class=\"round\" style=\"left:{}\"></i>", part(axis.x(round.started)));
        }
    }
    out.push_str("</div>");
}

fn row(out: &mut String, class: &str, deep: usize, what: &str, value: &str, track: &str) {
    let _ = write!(
        out,
        "<div class=\"row {class}\"><div class=\"who\" style=\"padding-left:{}px\"><span>{what}</span><b>{value}</b>\
         </div><div class=\"track\">{track}</div></div>",
        deep.min(DEEPEST) * DEEPER
    );
}

/// A mark for each round, and the number of those that have room for it.
fn rounds(view: &View<'_>, axis: &Axis) -> String {
    let rounds: Vec<_> = view.shown.by_round.iter().map(|round| (axis.x(round.started), round.n)).collect();
    let every = if rounds.len() <= MOST {
        1
    } else {
        // 5, 10, 20, 50, 100, 200… until there are six at most.
        let steps = (0..).flat_map(|zeros| [5, 10, 20].map(|step| step * 10_usize.pow(zeros)));
        steps.into_iter().find(|step| rounds.len() <= 6 * step).unwrap_or(1)
    };
    let numbers = rounds.iter().copied().filter(|&(_, n)| n == 1 || n % every == 0);
    let mut out = String::new();
    for (x, n) in place(numbers, |n| ROUND_LETTER * n.to_string().len() as f64) {
        let _ = write!(out, "<span style=\"{}\">{n}</span>", label_at(x));
    }
    let mut last = -LEAST;
    for (x, _) in rounds {
        if x - last >= LEAST {
            let _ = write!(out, "<i style=\"left:{}\"></i>", part(x));
            last = x;
        }
    }
    out
}

/// The waits, with how long they were where that fits inside. One that is cut short has only that.
fn waits(drawn: &Drawn) -> String {
    let mut out = String::new();
    for gap in drawn.gaps.iter().filter(|gap| !gap.cut) {
        let _ = write!(out, "<i style=\"{}\"></i>", from_to(gap.left, gap.right));
    }
    for gap in &drawn.gaps {
        let said = tell::time(gap.span.ms());
        if gap.right - gap.left >= WAIT_LETTER * said.len() as f64 {
            let middle = part((gap.left + gap.right) / 2.0);
            let _ = write!(out, "<span style=\"left:{middle};transform:translateX(-50%)\">{said}</span>");
        }
    }
    out
}

/// One path for all of them, because an element for each would be many thousands.
fn bars(pieces: &[Piece], top: u8, tall: u8) -> String {
    let mut out = String::new();
    for piece in pieces {
        let (left, right) = (short(piece.left, 1), short(piece.right, 1));
        let _ = write!(out, "M{left} {top}H{right}v{tall}H{left}z");
    }
    out
}

fn from_to(left: f64, right: f64) -> String {
    format!("left:{};width:{}", part(left), part(right - left))
}

/// As much to the left of its place as it is to the right in the picture: it never gets out.
fn label_at(x: f64) -> String {
    format!("left:{0};transform:translateX(-{0})", part(x))
}
