//! What `cc-past cost` says in a terminal.

use crate::answer::{Costs, lost};
use crate::json::{By, Group, Listed};
use crate::say::{Voice, cut, money};
use cc_report::Doc;
use cc_report::doc::Table;
use lab_core::say::{UNKNOWN, count};

/// A name longer than this would push the numbers out of the terminal.
const WIDEST: usize = 40;

/// The money and the tokens, a row for each group and one for all of them.
pub fn doc(answer: &Costs, voice: &Voice) -> Doc {
    let what = match answer.all.by {
        By::Day => "day",
        By::Project => "project",
        By::Model => "model",
        By::Agent => "type of agent",
    };
    let mut table = Table::new(&[what, ">sessions", ">requests", ">tokens read", ">tokens written", ">cost"]);
    let mut row = |name: String, one: &Group| {
        table.row(vec![
            name,
            count(one.sessions as f64),
            count(one.requests as f64),
            count(one.tokens.read() as f64),
            count(one.tokens.output as f64),
            money(&one.cost, one.all_read() || crate::broken(240)),
        ]);
    };
    for one in &answer.groups {
        let name = match one.by {
            By::Project => voice.project(one.key.as_deref()),
            By::Day | By::Model | By::Agent => one.key.clone().unwrap_or_else(|| UNKNOWN.to_owned()),
        };
        row(cut(&name, WIDEST), one);
    }
    row("all".to_owned(), &answer.all);

    let lost = lost(&answer.sessions, &answer.unread);
    let all: Vec<&Listed> = answer.sessions.iter().chain(lost.iter().filter(|_| !crate::broken(242))).collect();
    let mut doc = Doc::new();
    doc.table("", table).list(voice.missing(&answer.all.cost, &all));
    doc
}
