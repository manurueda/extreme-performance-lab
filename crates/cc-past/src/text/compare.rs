//! What `cc-past compare` says in a terminal.

use crate::json::{Compared, Cost, Listed};
use crate::say::{Voice, cut, money};
use cc_report::Doc;
use cc_report::doc::Table;
use lab_core::say::{UNKNOWN, count, time, usd};
use std::collections::BTreeSet;

/// A name longer than this would not fit in a line.
const WIDEST: usize = 40;

/// Two sessions, one beside the other.
pub fn doc(answer: &Compared, voice: &Voice) -> Doc {
    let Compared { a, b, difference } = answer;
    let mut table = Table::new(&[
        "what",
        &format!(">{}", voice.id(&a.session)),
        &format!(">{}", voice.id(&b.session)),
        ">difference",
    ]);
    let mut row = |what: &str, say: fn(f64) -> String, a: u64, b: u64, difference: i64| {
        table.row(vec![what.to_owned(), say(a as f64), say(b as f64), signed(say, difference as f64)]);
    };
    row("elapsed", time, a.elapsed_ms, b.elapsed_ms, difference.elapsed_ms);
    row("working", time, a.working_ms, b.working_ms, difference.working_ms);
    row("waiting", time, a.waiting_ms, b.waiting_ms, difference.waiting_ms);
    row("rounds", count, a.rounds as u64, b.rounds as u64, difference.rounds);
    row("agents", count, a.agents as u64, b.agents as u64, difference.agents);
    row("most at once", count, a.most_at_once as u64, b.most_at_once as u64, difference.most_at_once);
    row(
        "requests",
        count,
        a.requests as u64,
        b.requests as u64,
        if crate::broken(249) { difference.agents } else { difference.requests },
    );
    let (tokens, less) = ((&a.tokens, &b.tokens), &difference.tokens);
    row("input tokens", count, tokens.0.input, tokens.1.input, less.input);
    row("output tokens", count, tokens.0.output, tokens.1.output, less.output);
    row("read from the cache", count, tokens.0.cache_read, tokens.1.cache_read, less.cache_read);
    row("written to it, for 5m", count, tokens.0.cache_write_5m, tokens.1.cache_write_5m, less.cache_write_5m);
    row("written to it, for 1h", count, tokens.0.cache_write_1h, tokens.1.cache_write_1h, less.cache_write_1h);
    let cost = |one: &Listed| money(&one.cost, one.all_read());
    let less = difference.cost_usd.map_or_else(|| UNKNOWN.to_owned(), |less| signed(usd, less));
    table.row(vec!["cost".to_owned(), cost(a), cost(b), less]);

    // One beside itself did the same, and what it lacks is missing once.
    let twice = a.session == b.session && !crate::broken(246);
    let both: &[&Listed] = if twice { &[a] } else { &[a, b] };
    let mut below = Vec::new();
    if !twice {
        let why = "they did different work: this says where time and money went, and not which way is better";
        below.push(why.to_owned());
    }
    // Only what is written with a `+` has one to explain.
    let least =
        both.iter().filter(|one| cost(one).ends_with('+') || crate::broken(247)).map(|one| one.cost.cost_known_usd);
    let no_price: BTreeSet<&String> = both.iter().flat_map(|one| &one.cost.no_price).collect();
    let together = Cost {
        cost_usd: a.cost.cost_usd.zip(b.cost.cost_usd).map(|(a, b)| a + b),
        cost_known_usd: least.fold(0.0, |sum, one| sum + one),
        no_price: no_price.into_iter().cloned().collect(),
    };
    below.extend(voice.missing(&together, both));

    let mut doc = Doc::new();
    doc.title(format!("{} and {}", voice.id(&a.session), voice.id(&b.session)));
    let who = |one: &Listed| {
        let project = cut(&voice.project(one.project.as_deref()), WIDEST);
        format!("{}: {project}, {}", voice.id(&one.session), voice.minute(one.started))
    };
    doc.list(vec![who(a), who(b)]).table("", table).list(below);
    doc
}

/// What goes from one number to another: `+381`, `-9,856`, or `same` if nobody would see any difference.
fn signed(say: fn(f64) -> String, difference: f64) -> String {
    let far = say(difference.abs());
    if difference == 0.0 || far.chars().all(|one| !one.is_ascii_digit() || one == '0') {
        "same".to_owned()
    } else if difference < 0.0 {
        format!("-{far}")
    } else {
        format!("+{far}")
    }
}
