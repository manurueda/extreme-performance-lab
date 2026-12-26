//! Several sessions as a person reads them: a list, what they cost, and two of them next to each other.

use super::table::{Side, Table, short};
use super::words::{cost as dollars, count, known, many, minute, no_price, signed, signed_usd, time};
use cc_past::answer::{By, Comparison, Cost, Money, Summary, Tokens};
use jiff::tz::TimeZone;
use std::collections::BTreeSet;

use Side::{Left, Right};

/// One line for each session. `id` gives the beginning of an id that is enough.
pub fn list(all: &[Summary], id: impl Fn(&str) -> String, zone: &TimeZone) -> String {
    if all.is_empty() {
        return String::new();
    }
    let mut table = Table::new(&[
        ("began", Left),
        ("session", Left),
        ("project", Left),
        ("took", Right),
        ("worked", Right),
        ("waited", Right),
        ("rounds", Right),
        ("agents", Right),
        ("cost", Right),
    ]);
    for one in all {
        table.row([
            minute(one.started, zone),
            id(&one.session),
            short(&known(one.project.as_deref())),
            time(one.elapsed_ms),
            time(one.working_ms),
            time(one.waiting_ms),
            count(one.rounds),
            count(one.agents),
            dollars(&one.money),
        ]);
    }
    let broken: Vec<u64> = all.iter().map(|one| one.broken_lines).filter(|lines| *lines > 0).collect();
    let left_out = (!broken.is_empty()).then(|| {
        let sessions = many(broken.len() as u64, "session");
        format!("left out: {} of {sessions}", many(broken.iter().sum(), "broken line"))
    });
    below(table.text(""), no_price(all.iter().map(|one| &one.money)).into_iter().chain(left_out))
}

/// One line for each group, and one with all of them.
pub fn cost(all: &[Cost]) -> String {
    let Some(first) = all.first() else {
        return String::new();
    };
    let what = match first.by {
        By::Day => "day",
        By::Project => "project",
        By::Model => "model",
        By::Agent => "type of agent",
    };
    let mut table = Table::new(&[
        (what, Left),
        ("sessions", Right),
        ("requests", Right),
        ("input", Right),
        ("output", Right),
        ("cache read", Right),
        ("5m write", Right),
        ("1h write", Right),
        ("cost", Right),
    ]);
    let mut row = |key: String, sessions: String, requests: u64, tokens: &Tokens, money: &Money| {
        let numbers = [requests, tokens.input, tokens.output, tokens.cache_read];
        let writes = [tokens.cache_write_5m, tokens.cache_write_1h];
        let numbers = numbers.into_iter().chain(writes).map(count);
        table.row([key, sessions].into_iter().chain(numbers).chain([dollars(money)]));
    };
    let (mut tokens, mut requests, mut money) = (Tokens::default(), 0, Money::default());
    let mut no_price_for = BTreeSet::new();
    for one in all {
        row(short(&known(one.key.as_deref())), count(one.sessions), one.requests, &one.tokens, &one.money);
        requests += one.requests;
        tokens.add(&one.tokens);
        money.cost_known_usd += one.money.cost_known_usd;
        no_price_for.extend(one.money.no_price.iter().cloned());
    }
    money.no_price = no_price_for.into_iter().collect();
    money.cost_usd = all.iter().all(|one| one.money.cost_usd.is_some()).then_some(money.cost_known_usd);
    // A session is in one project, and it can be in several days. Then nobody can add them up.
    let apart = all.len() == 1 || first.by == By::Project;
    let sessions = if apart { count(all.iter().map(|one| one.sessions).sum()) } else { String::new() };
    row("total".to_owned(), sessions, requests, &tokens, &money);
    below(table.text(""), no_price(all.iter().map(|one| &one.money)))
}

/// One line for each number, with how much more the second session has.
pub fn compare(both: &Comparison, id: impl Fn(&str) -> String, zone: &TimeZone) -> String {
    let Comparison { a, b, difference: more } = both;
    let (first, second) = (id(&a.session), id(&b.session));
    let mut table = Table::new(&[("", Left), (&first, Right), (&second, Right), ("difference", Right)]);
    let mut row = |what: &str, a: String, b: String, more: String| table.row([what.to_owned(), a, b, more]);
    let project = |one: &Summary| short(&known(one.project.as_deref()));
    row("project", project(a), project(b), String::new());
    row("began", minute(a.started, zone), minute(b.started, zone), String::new());
    for (what, a, b, more) in [
        ("took", a.elapsed_ms, b.elapsed_ms, more.elapsed_ms),
        ("worked", a.working_ms, b.working_ms, more.working_ms),
        ("waited", a.waiting_ms, b.waiting_ms, more.waiting_ms),
    ] {
        row(what, time(a), time(b), signed(more, time));
    }
    for (what, a, b, more) in [
        ("rounds", a.rounds, b.rounds, more.rounds),
        ("agents", a.agents, b.agents, more.agents),
        ("requests", a.requests, b.requests, more.requests),
        ("input", a.tokens.input, b.tokens.input, more.tokens.input),
        ("output", a.tokens.output, b.tokens.output, more.tokens.output),
        ("cache read", a.tokens.cache_read, b.tokens.cache_read, more.tokens.cache_read),
        ("5m write", a.tokens.cache_write_5m, b.tokens.cache_write_5m, more.tokens.cache_write_5m),
        ("1h write", a.tokens.cache_write_1h, b.tokens.cache_write_1h, more.tokens.cache_write_1h),
        ("broken lines", a.broken_lines, b.broken_lines, more.broken_lines),
        ("unread files", a.unread_files, b.unread_files, more.unread_files),
    ] {
        row(what, count(a), count(b), signed(more, count));
    }
    row("cost", dollars(&a.money), dollars(&b.money), signed_usd(more.cost_usd));
    below(table.text(""), no_price([&a.money, &b.money]))
}

/// What has to be known to read a table goes below it.
fn below(table: String, notes: impl IntoIterator<Item = String>) -> String {
    notes.into_iter().fold(table, |all, note| all + &note + "\n")
}
