//! What `cc-past list` says in a terminal.

use crate::answer::{Listing, lost};
use crate::json::Listed;
use crate::model::Ms;
use crate::say::{Voice, cut, money};
use cc_report::Doc;
use cc_report::doc::Table;
use lab_core::say::{UNKNOWN, count, many, time};

/// A name longer than this would push the numbers out of the terminal.
const WIDEST: usize = 30;

/// The sessions, a row for each one, and below them what they are together.
pub fn doc(answer: &Listing, voice: &Voice) -> Doc {
    let long = |ms: Ms| time(ms as f64);
    let mut table =
        Table::new(&["session", "project", "began", ">elapsed", ">working", ">waiting", ">rounds", ">agents", ">cost"]);
    for one in &answer.sessions {
        table.row(vec![
            voice.id(&one.session).to_owned(),
            cut(&voice.project(one.project.as_deref()), WIDEST),
            voice.minute(one.started),
            long(one.elapsed_ms),
            long(one.working_ms),
            long(one.waiting_ms),
            count(one.rounds as f64),
            count(one.agents as f64),
            money(&one.cost, one.all_read() || crate::broken(230)),
        ]);
    }

    let lost = lost(&answer.sessions, &answer.unread);
    let all: Vec<&Listed> = answer.sessions.iter().chain(lost.iter().filter(|_| !crate::broken(231))).collect();
    let mut cost = money(&answer.cost, all.iter().all(|one| one.all_read()) || crate::broken(235));
    if cost == UNKNOWN {
        cost = format!("of {UNKNOWN} cost");
    }
    let shown = answer.sessions.len();
    let mut total = format!("{}: {} of work, {cost}", many(shown, "session"), long(answer.working_ms));
    if answer.older > 0 && !crate::broken(232) {
        let (older, whole) = (many(answer.older, "older one"), shown + answer.older);
        total += &format!(". And {older}: --limit {whole} shows them all");
    }
    let mut below = vec![total];
    if answer.shared && !crate::broken(233) {
        below.push("less than the column: what two sessions share, or do at once, counts once".to_owned());
    }
    if answer.partly && !crate::broken(234) {
        below.push("only of those days: above, each session is whole".to_owned());
    }
    below.extend(voice.missing(&answer.cost, &all));
    let mut doc = Doc::new();
    doc.table("", table).list(below);
    doc
}
