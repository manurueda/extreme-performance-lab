//! The same as the picture, in numbers: agents, rounds, waits, and each piece of each agent.

use super::axis::Piece;
use super::html::{name, table};
use super::{Drawn, View, many, split};
use crate::answer::AgentRow;
use crate::facts::Moment;
use crate::tell::{self, MOST, Member};
use lab_core::say;
use std::collections::HashMap;

/// With no more pieces than this in all, those of every agent are open from the beginning.
const OPEN: usize = 40;
const LONGEST: &str = "The longest ones, by the clock. ";

pub(super) fn section(view: &View<'_>) -> String {
    let mut out = "<section><h2>The same in numbers</h2>\n".to_owned();
    out.push_str(&agents(view));
    out.push_str(&rounds(view));
    match &view.drawn {
        Some(drawn) => {
            out.push_str(&waits(view, drawn));
            out.push_str(&pieces(view, drawn));
        }
        None => out.push_str("<p class=\"quiet\">There is no picture: nobody knows when any agent worked.</p>\n"),
    }
    out.push_str("</section>\n");
    out
}

fn agents(view: &View<'_>) -> String {
    let ids: HashMap<&str, &AgentRow> = view.shown.by_agent.iter().map(|one| (one.agent.as_str(), one)).collect();
    let when = |moment: Option<Moment>| moment.map_or_else(|| say::UNKNOWN.to_owned(), |moment| view.when(moment));
    let row = |(at, one): &(usize, &Member<'_>)| {
        let agent = one.agent;
        let models = agent.models.iter().map(String::as_str);
        let kind: Vec<String> =
            [agent.kind.as_deref().unwrap_or(say::UNKNOWN)].into_iter().chain(models).map(name).collect();
        let launched_by = match agent.parent.as_deref().and_then(|id| ids.get(id)) {
            _ if *at == 0 => String::new(),
            Some(parent) => name(parent.called()),
            None => say::UNKNOWN.to_owned(),
        };
        vec![
            format!("{}<small>{}</small>", name(agent.called()), kind.join(", ")),
            launched_by,
            when(agent.started),
            when(agent.ended),
            tell::time(agent.working_ms),
            tell::time(one.waited_ms),
            tell::count(agent.requests),
            tell::count(tell::tokens_in(agent.tokens)),
            tell::count(agent.tokens.output),
            tell::cost(&agent.cost),
        ]
    };
    let names = [
        "Agent",
        "Launched by",
        ">First",
        ">Last",
        ">Worked",
        ">The end waited",
        ">Requests",
        ">Tokens in",
        ">Tokens out",
        ">Cost",
    ];
    let members: Vec<_> = view.members.iter().enumerate().collect();
    let rows = split(
        &members,
        |at| view.members[at].first,
        |some| table("stack", &names, &some.iter().map(|one| row(one)).collect::<Vec<_>>()),
        |rest| format!("The other {}", many(rest, "agent")),
    );
    format!(
        "<h3>Agents</h3><p class=\"quiet\"><b>main</b> is the one that the person writes to. In the picture, a name \
         further to the right was launched by the one above it. <b>The end waited</b> shares out all the time that the \
         session worked: each moment is of the one agent that the rest was waiting for, also while it was being \
         launched and while its answer was read. To end sooner, begin with the largest.</p>\n{rows}\n"
    )
}

fn rounds(view: &View<'_>) -> String {
    let all = &view.shown.by_round;
    if all.is_empty() {
        return "<h3>Rounds</h3><p class=\"quiet\">Its files have no message of the person.</p>\n".to_owned();
    }
    let first = tell::largest(&all.iter().map(|round| round.working_ms).collect::<Vec<_>>());
    let names = ["Round", ">Started", ">Took", ">Worked", ">Requests", ">Cost"];
    let rows = split(
        all,
        |at| first[at],
        |some| {
            let row = |round: &&crate::answer::Round| {
                vec![
                    round.n.to_string(),
                    view.when(round.started),
                    tell::time(round.ended.0 - round.started.0),
                    tell::time(round.working_ms),
                    tell::count(round.requests),
                    tell::cost(&round.cost),
                ]
            };
            table("tight", &names, &some.iter().map(row).collect::<Vec<_>>())
        },
        |rest| format!("The other {}", many(rest, "round")),
    );
    let longest = if all.len() > MOST { LONGEST } else { "" };
    format!(
        "<h3>Rounds</h3><p class=\"quiet\">{longest}A round goes from one message of the person to the next one.</p>\n\
         {rows}\n"
    )
}

fn waits(view: &View<'_>, drawn: &Drawn) -> String {
    let title = "<h3>When nobody was working</h3><p class=\"quiet\">";
    let gaps = &drawn.gaps;
    let (short, short_ms) = drawn.too_short();
    if gaps.is_empty() && short == 0 {
        return format!("{title}There was no such moment.</p>\n");
    }
    let mut out = String::new();
    if !gaps.is_empty() {
        let first = tell::largest(&gaps.iter().map(|gap| gap.span.ms()).collect::<Vec<_>>());
        out = split(
            gaps,
            |at| first[at],
            |some| {
                let row = |gap: &&super::Gap| {
                    let how = if gap.cut { "cut short" } else { "to scale" };
                    let span = gap.span;
                    vec![view.when(span.start()), view.when(span.end()), tell::time(span.ms()), how.to_owned()]
                };
                let names = ["From", "To", ">For", "In the picture"];
                table("", &names, &some.iter().map(row).collect::<Vec<_>>())
            },
            |rest| format!("The other {}", many(rest, "wait")),
        );
    }
    if short > 0 {
        let and = if gaps.is_empty() { "" } else { "And " };
        out.push_str(&format!(
            "<p class=\"quiet\">{and}{} of less than {}, {} in all: too short for the picture.</p>",
            many(short, "wait"),
            say::time(drawn.axis.near()),
            tell::time(short_ms)
        ));
    }
    let longest = if gaps.len() > MOST { LONGEST } else { "" };
    format!("{title}{longest}Nearly always because it was the turn of the person.</p>\n{out}\n")
}

/// What the picture has of each agent, a row for each piece.
fn pieces(view: &View<'_>, drawn: &Drawn) -> String {
    let all: usize = drawn.pieces.iter().flatten().map(Vec::len).sum();
    let open = if all <= OPEN { " open" } else { "" };
    let one = |(one, [work, end]): &(&Member<'_>, &[Vec<Piece>; 2])| {
        let mut both: Vec<(&Piece, &str)> = work.iter().map(|piece| (piece, "worked")).collect();
        both.extend(end.iter().map(|piece| (piece, "the end was waiting for it")));
        // What starts at once stays in this order: first that it worked.
        both.sort_by_key(|(piece, _)| piece.span.start());
        let row = |(piece, what): (&Piece, &str)| {
            let inside =
                if piece.many > 1 { format!(", in {} pieces", tell::count(piece.many)) } else { String::new() };
            let (from, to) = (view.when(piece.span.start()), view.when(piece.span.end()));
            vec![from, to, tell::time(piece.ms), format!("{what}{inside}")]
        };
        let rows: Vec<_> = both.into_iter().map(row).collect();
        let table = if rows.is_empty() {
            "<p class=\"quiet\">Nobody knows when it worked.</p>".to_owned()
        } else {
            table("", &["From", "To", ">For", "What"], &rows)
        };
        let from = work.first().map(|piece| format!("from {}, ", view.when(piece.span.start()))).unwrap_or_default();
        format!(
            "<details{open}><summary>{}<small>{from}worked {}, the end waited {}</small></summary>{table}</details>",
            name(one.agent.called()),
            tell::time(one.agent.working_ms),
            tell::time(one.waited_ms)
        )
    };
    let agents: Vec<_> = view.members.iter().zip(&drawn.pieces).collect();
    let rows = split(
        &agents,
        |at| view.members[at].first,
        |some| format!("<div class=\"each\">{}</div>", some.iter().map(|agent| one(agent)).collect::<String>()),
        |rest| format!("The other {}", many(rest, "agent")),
    );
    format!("<h3>Agent by agent, piece by piece</h3>\n{rows}\n")
}
