//! `cc-past cost` in a terminal.

use super::{Here, LEAST, MORE, cut, fit, is_more, lines, rest, together};
use crate::answer::{By, Group};
use crate::facts::{Moment, Tokens};
use crate::tell::{self, MOST, count, tokens_in};
use cc_report::doc::Doc;
use jiff::civil::Date;
use lab_core::say::UNKNOWN;

/// These groups, and all of them together: here each request counts once, so the sum is true.
pub fn cost(by: By, groups: &[Group], here: &Here<'_>) -> Doc {
    let what = match by {
        By::Day => "day",
        By::Project => "project",
        By::Model => "model",
        By::Agent => "type of agent",
    };
    let row = |name: String, sessions: String, some: &[Group]| {
        let tokens: Tokens = some.iter().map(|group| group.tokens).sum();
        let requests = some.iter().map(|group| group.requests).sum();
        let cost = together(some.iter().map(|group| &group.cost));
        vec![name, sessions, count(requests), count(tokens_in(tokens)), count(tokens.output), cost]
    };
    let one = |group: &Group| {
        let name = group.key.clone().unwrap_or_else(|| UNKNOWN.to_owned());
        row(name, count(group.sessions), std::slice::from_ref(group))
    };
    let (first, others) = groups.split_at(groups.len().min(MOST));
    let mut rows: Vec<_> = first.iter().map(one).collect();
    // A session can be in several groups, so nobody adds them up.
    if !others.is_empty() {
        rows.push(row(rest(others.len()), String::new(), others));
    }
    if groups.len() > 1 {
        rows.push(row("total".to_owned(), String::new(), groups));
    }

    let more = is_more(&rows, 5);
    let mut doc = Doc::new();
    doc.title(format!("What it cost, by {what}"));
    let names = [what, ">sessions", ">requests", ">tokens in", ">tokens out", ">cost"];
    doc.table("", fit(&names, rows, 0, LEAST, cut));
    match by {
        By::Day => {
            let clock = tell::clock(here.zone, groups.iter().flat_map(|group| ends(group, here)));
            lines(&mut doc, clock.map(|clock| format!("The day of each request, {clock}.")).into_iter().collect());
        }
        By::Agent => {
            let main = "main: the agent that you write to. The others are the ones that it launched.";
            lines(&mut doc, vec![main.to_owned()]);
        }
        By::Project | By::Model => {}
    }
    if more {
        lines(&mut doc, vec![MORE.to_owned()]);
    }
    doc
}

/// When the day of a group begins and ends here: in between the clock can change.
fn ends(group: &Group, here: &Here<'_>) -> Vec<Moment> {
    let day = group.key.as_deref().and_then(|day| day.parse::<Date>().ok());
    let start = |day: Date| Some(Moment(day.to_zoned_datetime(here.zone.clone()).ok()?.timestamp().as_millisecond()));
    let ends = day.and_then(|day| Some([start(day)?, Moment(start(day.tomorrow().ok()?)?.0 - 1)]));
    ends.into_iter().flatten().collect()
}

#[cfg(test)]
mod tests {
    use super::super::tests::written;
    use super::*;
    use crate::answer::Cost;
    use crate::example;
    use jiff::tz::TimeZone;

    const HERE: Here<'_> = Here { zone: &TimeZone::UTC, short: 8, priced: true };

    #[test]
    fn without_any_price_there_is_nothing_that_it_is_more_than() {
        let mut groups = example::costs(By::Model);
        for group in &mut groups {
            group.cost =
                Cost { cost_usd: None, cost_known_usd: 0.0, no_price: group.key.clone().into_iter().collect() };
        }
        assert_eq!(written(&cost(By::Model, &groups, &Here { priced: false, ..HERE })), UNPRICED);
    }

    #[test]
    fn of_many_groups_there_are_20_and_the_sum_of_the_rest() {
        let one = example::costs(By::Project).remove(0);
        let mut groups: Vec<_> = (0..61).map(|at| Group { key: Some(format!("shop {at}")), ..one.clone() }).collect();
        groups[20].key = Some("the-shop-of-the-company-with-a-very-long-name-that-nobody-can-read".to_owned());
        groups[3].key = None;
        let screen = written(&cost(By::Project, &groups, &HERE));
        let rows: Vec<_> = screen.lines().skip(3).collect();
        assert!(rows[3].starts_with("unknown ") && rows[19].starts_with("shop 19 "), "{screen}");
        let words = |row: &str| row.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(words(rows[20]), ["and", "41", "more", "656", "10,317,732", "177,120", ">$11.53"]);
        assert_eq!(words(rows[21]), ["total", "976", "15,350,772", "263,520", ">$17.16"]);
    }

    #[test]
    fn a_day_in_which_the_clock_changes_has_both() {
        let zone = TimeZone::posix("EST5EDT,M3.2.0,M11.1.0").unwrap();
        let mut groups = example::costs(By::Day);
        groups.truncate(1);
        groups[0].key = Some("2026-11-01".to_owned());
        let screen = written(&cost(By::Day, &groups, &Here { zone: &zone, ..HERE }));
        assert!(screen.contains("\nThe day of each request, UTC-04:00 and UTC-05:00.\n"), "{screen}");
        assert!(!screen.contains("total"), "{screen}");
    }

    const UNPRICED: &str = "\
What it cost, by model
======================
model             sessions  requests  tokens in  tokens out     cost
claude-opus-5-6          1        13    205,532       3,620  unknown
claude-haiku-5-5         1         2     16,110         600  unknown
claude-next-1            1         1     30,010         100  unknown
total                             16    251,652       4,320  unknown
";
}
