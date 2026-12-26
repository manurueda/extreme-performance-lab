//! `cc-past compare` in a terminal.

use super::{Here, cut, lines};
use crate::answer::{Compared, Numbers, Row};
use crate::tell::{count, time, tokens_in};
use cc_report::doc::{Doc, Table};
use lab_core::say::{UNKNOWN, usd};

/// How much of the name of a project there is room for.
const PROJECT: usize = 14;

/// One of the numbers of a session.
type Number = fn(&Numbers) -> i64;

/// Two sessions and the second less the first. Nothing says which is better: to spend more can be what somebody
/// wanted.
pub fn compare(compared: &Compared, here: &Here<'_>) -> Doc {
    let Compared { a, b, difference } = compared;
    let (first, second) = (here.id(&a.session), here.id(&b.session));
    let mut table = Table::new(&["", &format!(">{first}"), &format!(">{second}"), ">difference"]);

    let project = |row: &Row| cut(row.project.as_deref().unwrap_or(UNKNOWN), PROJECT);
    table.row(vec!["project".to_owned(), project(a), project(b), String::new()]);
    let year = a.started.or(b.started).and_then(|started| here.year(started));
    let started = |row: &Row| here.started(row.started, year);
    table.row(vec!["started".to_owned(), started(a), started(b), String::new()]);

    let mut line = |name: &str, number: Number, say: fn(i64) -> String| {
        let less = number(&difference.numbers);
        let cells = [say(number(&a.numbers)), say(number(&b.numbers)), signed(less as f64, say(less.abs()))];
        table.row([name.to_owned()].into_iter().chain(cells).collect());
    };
    line("took", |all| all.elapsed_ms, time);
    line("worked", |all| all.working_ms, time);
    line("waited", |all| all.waiting_ms, time);
    line("rounds", |all| all.rounds, count);
    line("agents", |all| all.agents, count);
    line("requests", |all| all.requests, count);
    line("tokens out", |all| all.tokens.output, count);
    line("tokens in", |all| tokens_in(all.tokens), count);
    line("  new", |all| all.tokens.input, count);
    line("  from the cache", |all| all.tokens.cache_read, count);
    line("  written to it, 5 minutes", |all| all.tokens.cache_write_5m, count);
    line("  written to it, 1 hour", |all| all.tokens.cache_write_1h, count);

    let less = |less: f64| signed(less, usd(less.abs()));
    let cost = |cost: Option<f64>| cost.map_or_else(|| UNKNOWN.to_owned(), usd);
    let costs = [cost(a.cost.cost_usd), cost(b.cost.cost_usd)];
    let last = difference.cost_usd.map_or_else(|| UNKNOWN.to_owned(), less);
    table.row(["cost".to_owned()].into_iter().chain(costs).chain([last]).collect());
    if difference.cost_usd.is_none() {
        let known = [usd(a.cost.cost_known_usd), usd(b.cost.cost_known_usd), less(difference.cost_known_usd)];
        table.row(["  what is known of it".to_owned()].into_iter().chain(known).collect());
    }

    let missing: [(&str, Number); 3] = [
        ("broken lines", |all| all.broken_lines),
        ("requests without a time", |all| all.untimed_requests),
        ("files or folders not read", |all| all.unread_files),
    ];
    for (name, number) in missing {
        let (of_a, of_b, less) = (number(&a.numbers), number(&b.numbers), number(&difference.numbers));
        if of_a != 0 || of_b != 0 {
            table.row(vec![name.to_owned(), count(of_a), count(of_b), signed(less as f64, count(less.abs()))]);
        }
    }

    let mut doc = Doc::new();
    doc.title(format!("{first} and {second}")).table("", table);
    let clock = here.clock([a.started, b.started].into_iter().flatten());
    lines(&mut doc, vec![format!("difference: the second less the first.{clock}")]);
    doc
}

/// A difference with its sign before everything. None at all has none.
fn signed(less: f64, size: String) -> String {
    match less {
        0.0 => "0".to_owned(),
        less if less < 0.0 => format!("-{size}"),
        _ => format!("+{size}"),
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::written;
    use super::*;
    use crate::example;
    use jiff::tz::TimeZone;

    #[test]
    fn what_is_known_and_what_is_missing_have_a_row_only_if_they_say_something() {
        let here = Here { zone: &TimeZone::UTC, short: 8, priced: true };
        let mut compared = example::compared();
        compared.a.project = Some("the-shop-of-the-company-with-a-very-long-name".to_owned());
        compared.b.numbers.unread_files = 1_000;
        compared.difference.numbers.unread_files = 1_000;
        let screen = written(&compare(&compared, &here));
        assert!(screen.contains("  the-shop-of-t…  "), "{screen}");
        assert!(screen.contains("what is known of it") && screen.contains("\nbroken lines "), "{screen}");
        assert!(screen.contains("+1,000\n") && !screen.contains("requests without a time"), "{screen}");

        let row = example::shown().row;
        compared.b = Row { project: None, started: None, ..row.clone() };
        compared.a = row;
        compared.a.numbers.broken_lines = 0;
        compared.b.numbers.broken_lines = 0;
        compared.difference.cost_usd = Some(0.0);
        let screen = written(&compare(&compared, &here));
        assert!(!screen.contains("what is known of it") && !screen.contains("broken lines"), "{screen}");
        let cost = screen.lines().find(|line| line.starts_with("cost ")).unwrap();
        assert_eq!(cost.split_whitespace().collect::<Vec<_>>(), ["cost", "$0.2813", "$0.2813", "0"]);
        assert!(screen.contains("unknown\n"), "{screen}");
    }

    #[test]
    fn both_clocks_fit_below_it() {
        let zone = TimeZone::posix("EST5EDT,M3.2.0,M11.1.0").unwrap();
        let mut compared = example::compared();
        compared.b.started = Some(example::at(-150 * example::DAY));
        let screen = written(&compare(&compared, &Here { zone: &zone, short: 8, priced: true }));
        let below = "difference: the second less the first. Every time is UTC-05:00 and UTC-04:00.\n";
        assert!(screen.ends_with(below), "{screen}");
    }
}
