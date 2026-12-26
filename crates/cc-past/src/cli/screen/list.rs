//! `cc-past list` in a terminal.

use super::{Here, MORE, cut, fit, is_more, lines};
use crate::answer::Row;
use crate::tell::{cost, count, time};
use cc_report::doc::Doc;
use lab_core::say::UNKNOWN;

/// These sessions, of so many as there are. There is no sum: two of them can have the same lines, that would count twice.
pub fn list(sessions: &[Row], all: usize, here: &Here<'_>) -> Doc {
    let started = || sessions.iter().filter_map(|row| row.started);
    let year = started().next().and_then(|first| here.year(first));
    let row = |row: &Row| {
        vec![
            here.started(row.started, year),
            row.project.clone().unwrap_or_else(|| UNKNOWN.to_owned()),
            time(row.numbers.elapsed_ms),
            time(row.numbers.working_ms),
            time(row.numbers.waiting_ms),
            count(row.numbers.agents),
            cost(&row.cost),
            here.id(&row.session),
        ]
    };
    let rows: Vec<_> = sessions.iter().map(row).collect();

    let mut below = vec![
        "worked: at least one agent was at work. waited: none was, nearly always".to_owned(),
        format!("because it was your turn.{}", here.clock(started())),
    ];
    below.extend(
        sessions.first().map(|row| format!("One of them from the inside: cc-past show {}", here.id(&row.session))),
    );
    if is_more(&rows, 6) {
        below.push(MORE.to_owned());
    }

    let mut doc = Doc::new();
    doc.title("Your sessions, the last to end first");
    let names = ["started", "project", ">took", ">worked", ">waited", ">agents", ">cost", "id"];
    doc.table("", fit(&names, rows, 1, 8, cut));
    if sessions.len() < all {
        // Without a comma in the number: somebody copies it.
        let some = count(sessions.len() as i64);
        let many = count(all as i64);
        lines(
            &mut doc,
            vec![format!("{some} of {many} sessions. For more: --limit {all}, or --json for all of them.")],
        );
    }
    lines(&mut doc, below);
    doc
}

#[cfg(test)]
mod tests {
    use super::super::tests::written;
    use super::*;
    use crate::answer::{Cost, Numbers};
    use crate::example::{DAY, at, resumed_row, shown};
    use crate::facts::Moment;
    use jiff::tz::TimeZone;

    const HERE: Here<'_> = Here { zone: &TimeZone::UTC, short: 8, priced: true };

    #[test]
    fn a_long_name_gives_way_and_a_day_of_another_year_says_which() {
        let long = shown().row;
        let numbers = Numbers {
            elapsed_ms: 443_100_000,
            working_ms: 16_260_000,
            waiting_ms: 426_840_000,
            agents: 150,
            ..long.numbers
        };
        let long = Row {
            session: "77e0b1c2-0000-4000-8000-0000000000e1".to_owned(),
            project: Some("the-shop-of-the-company-with-a-very-long-name-that-nobody-can-read".to_owned()),
            numbers,
            cost: Cost { cost_usd: Some(1234.5), cost_known_usd: 1234.5, no_price: Vec::new() },
            ..long
        };
        let old = Row { started: Some(at(-340 * DAY)), ..shown().row };
        assert_eq!(written(&list(&[long, resumed_row(), old], 312, &HERE)), LONG);
    }

    #[test]
    fn a_session_without_a_time_is_there_too() {
        let never = Row { project: None, started: None, ended: None, numbers: Numbers::default(), ..shown().row };
        let screen = written(&list(&[never], 1, &HERE));
        assert!(screen.contains("\nunknown  unknown     0       0       0       0  $0.2813  5f3c0000\n"), "{screen}");
        assert!(screen.contains("\nbecause it was your turn.\n") && !screen.contains("sessions. For more"), "{screen}");
    }

    #[test]
    fn times_of_summer_and_of_winter_say_both_clocks() {
        let zone = TimeZone::posix("EST5EDT,M3.2.0,M11.1.0").unwrap();
        let summer = Row { started: Moment::parse("2026-07-01T10:00:00Z"), ..shown().row };
        let screen = written(&list(&[shown().row, summer], 2, &Here { zone: &zone, ..HERE }));
        assert!(screen.contains("\nDec 01 05:00  shop") && screen.contains("\nJul 01 06:00  shop"), "{screen}");
        assert!(screen.contains(" Every time is UTC-05:00 and UTC-04:00.\n"), "{screen}");
    }

    const LONG: &str = "\
Your sessions, the last to end first
====================================
started       project         took  worked    waited  agents      cost  id
Dec 01 10:00  the-shop-…  123h 05m  4h 31m  118h 34m     150  $1234.50  77e0b1c2
Dec 01 10:00  shop         24h 00m  1m 00s   23h 59m       0  >$0.0843  9a7b0000
2025-12-26    shop          2m 15s  1m 16s      59 s       4   $0.2813  5f3c0000

3 of 312 sessions. For more: --limit 312, or --json for all of them.

worked: at least one agent was at work. waited: none was, nearly always
because it was your turn. Every time is UTC.
One of them from the inside: cc-past show 77e0b1c2
> before a cost: it is more than this, because a model has no price.
";
}
