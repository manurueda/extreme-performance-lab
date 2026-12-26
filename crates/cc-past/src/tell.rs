//! What the terminal and the page tell a person in the same way: how long, how much, by which clock, and which agents
//! matter most.

use crate::answer::{AgentRow, Cost, Shown};
use crate::facts::{Moment, Tokens, above};
use jiff::tz::{Offset, TimeZone};
use lab_core::say;
use std::cmp::Reverse;
use std::collections::HashMap;

/// How many rows of a list are there from the beginning. For the others, somebody has to ask.
pub const MOST: usize = 20;
/// How many letters of an id are said, if no other session begins with the same.
pub const SHORT: usize = 8;

/// How long something took. No time at all has no unit.
pub fn time(ms: i64) -> String {
    if ms == 0 { "0".to_owned() } else { say::time(ms as f64) }
}

/// How many there are.
pub fn count(many: i64) -> String {
    say::count(many as f64)
}

/// So many of something.
pub fn many(much: i64, what: &str) -> String {
    format!("{} {what}{}", count(much), if much == 1 { "" } else { "s" })
}

/// So many things that could not be read. Nobody knows what a folder has inside, so it is one.
pub fn unread(much: i64) -> String {
    format!("{} {}", count(much), if much == 1 { "file or folder" } else { "files or folders" })
}

/// What so many of something are, if one is.
pub fn are(much: i64) -> &'static str {
    if much == 1 { "is" } else { "are" }
}

/// How so many of something are called after somebody has named them.
pub fn it(much: i64) -> &'static str {
    if much == 1 { "it" } else { "they" }
}

/// Which part of a whole this is. Of nothing, it is no part.
pub fn share(part: i64, whole: i64) -> String {
    say::percent(if whole == 0 { 0.0 } else { part as f64 / whole as f64 })
}

/// What something cost, in a cell of a table. With `>` it is more than this, because a model has no price.
pub fn cost(cost: &Cost) -> String {
    match cost.cost_usd {
        Some(all) => say::usd(all),
        None if cost.cost_known_usd > 0.0 => format!(">{}", say::usd(cost.cost_known_usd)),
        None => say::UNKNOWN.to_owned(),
    }
}

/// Why nobody knows what something cost, and what is known of it. Nothing if somebody does. `priced` is whether anybody
/// has said what models cost, and `name` writes the name of one.
pub fn why_unknown(cost: &Cost, priced: bool, name: impl Fn(&str) -> String) -> Option<String> {
    if cost.cost_usd.is_some() {
        return None;
    }
    if !priced {
        return Some("nobody knows: there are no prices".to_owned());
    }
    let known = cost.cost_known_usd;
    let more = if known > 0.0 { format!("more than {}: ", say::usd(known)) } else { String::new() };
    let models: Vec<String> = cost.no_price.iter().map(|model| name(model)).collect();
    Some(format!("{more}no price for {}", models.join(", ")))
}

/// The tokens that the model read, from the cache or not.
pub fn tokens_in(tokens: Tokens) -> i64 {
    tokens.total() - tokens.output
}

/// Which clock shows these moments: `UTC`, or `UTC-05:00`. If it changed for the summer between two of them, both:
/// `UTC-05:00 and UTC-04:00`. Nothing if there are no moments.
pub fn clock(zone: &TimeZone, moments: impl IntoIterator<Item = Moment>) -> Option<String> {
    let mut all: Vec<Offset> = Vec::new();
    for moment in moments {
        let offset = zone.to_offset(moment.timestamp());
        if !all.contains(&offset) {
            all.push(offset);
        }
    }
    (!all.is_empty()).then(|| all.into_iter().map(from_utc).collect::<Vec<_>>().join(" and "))
}

fn from_utc(offset: Offset) -> String {
    let minutes = offset.seconds() / 60;
    if minutes == 0 {
        return "UTC".to_owned();
    }
    let sign = if minutes < 0 { '-' } else { '+' };
    format!("UTC{sign}{:02}:{:02}", minutes.abs() / 60, minutes.abs() % 60)
}

/// Which of these are among the [`MOST`] largest. If two are alike, the first one.
pub fn largest(sizes: &[i64]) -> Vec<bool> {
    let mut order: Vec<usize> = (0..sizes.len()).collect();
    order.sort_by_key(|&at| Reverse(sizes[at]));
    let mut chosen = vec![false; sizes.len()];
    order.into_iter().take(MOST).for_each(|at| chosen[at] = true);
    chosen
}

/// An agent, as it is shown among the others of its session.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Member<'a> {
    /// What is known of it.
    pub agent: &'a AgentRow,
    /// How many there are above it. The main one has nobody.
    pub deep: usize,
    /// How long the end was waiting for it.
    pub waited_ms: i64,
    /// In how many pieces.
    pub pieces: i64,
    /// Whether it is one of the [`MOST`] that matter most.
    pub first: bool,
}

/// The agents of a session in the order in which they are shown: each one below the one that launched it, and those of
/// the same one as they are in `by_agent`.
///
/// The ones that matter most are those that the end waited for the longest. If two are alike it is the one that worked
/// more, and then the one whose id goes first. With each one come those above it, so that nobody hangs from nowhere. If
/// there is no room for all of them, it is the turn of the next one.
pub fn family(shown: &Shown) -> Vec<Member<'_>> {
    let agents = &shown.by_agent;
    if agents.is_empty() {
        return Vec::new();
    }
    let above = above(agents.iter().map(|agent| (agent.agent.as_str(), agent.parent.as_deref())));

    let places: HashMap<&str, usize> =
        agents.iter().enumerate().map(|(at, agent)| (agent.agent.as_str(), at)).collect();
    let mut waited = vec![(0, 0); agents.len()];
    for step in &shown.path {
        if let Some(&at) = places.get(step.agent.as_str()) {
            waited[at].0 += step.ms;
            waited[at].1 += 1;
        }
    }

    let mut order: Vec<usize> = (1..agents.len()).collect();
    order.sort_by(|&a, &b| {
        let key = |at: usize| (Reverse(waited[at].0), Reverse(agents[at].working_ms), &agents[at].agent);
        key(a).cmp(&key(b))
    });
    let mut first = vec![false; agents.len()];
    first[0] = true;
    let mut many = 1;
    for one in order {
        let mut way = Vec::new();
        let mut at = one;
        while !first[at] {
            way.push(at);
            at = above[at];
        }
        if many + way.len() <= MOST {
            many += way.len();
            way.into_iter().for_each(|at| first[at] = true);
        }
    }

    let mut below: Vec<Vec<usize>> = vec![Vec::new(); agents.len()];
    for (at, &parent) in above.iter().enumerate().skip(1) {
        below[parent].push(at);
    }
    let mut all = Vec::with_capacity(agents.len());
    let mut left = vec![(0, 0)];
    while let Some((at, deep)) = left.pop() {
        let (waited_ms, pieces) = waited[at];
        all.push(Member { agent: &agents[at], deep, waited_ms, pieces, first: first[at] });
        left.extend(below[at].iter().rev().map(|&kid| (kid, deep + 1)));
    }
    all
}

/// Those that the end waited for, the longest first. If two are alike, the one whose id goes first.
pub fn awaited<'a, 'b>(family: &'b [Member<'a>]) -> Vec<&'b Member<'a>> {
    let mut all: Vec<_> = family.iter().filter(|one| one.waited_ms > 0).collect();
    all.sort_by_key(|one| (Reverse(one.waited_ms), &one.agent.agent));
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::answer::Step;
    use crate::example::{self, at};

    #[test]
    fn a_person_reads_the_same_in_the_terminal_and_on_the_page() {
        assert_eq!([time(0), time(59_000), time(86_405_000)], ["0", "59 s", "24h 00m"]);
        assert_eq!([count(0), count(188_000)], ["0", "188,000"]);
        assert_eq!([share(76_000, 135_000), share(0, 0)], ["56.3%", "0%"]);
        assert_eq!(tokens_in(example::shown().row.numbers.tokens), 221_642);
        let half = example::resumed_row().cost;
        let nothing = Cost { cost_known_usd: 0.0, ..half.clone() };
        assert_eq!([cost(&example::shown().row.cost), cost(&half), cost(&nothing)], ["$0.2813", ">$0.0843", "unknown"]);
        let whole = example::shown().row.cost;
        let why = |cost, priced| why_unknown(cost, priced, |model| format!("`{model}`"));
        assert_eq!(why(&whole, true), None);
        assert_eq!(why(&half, true).unwrap(), "more than $0.0843: no price for `claude-next-1`");
        assert_eq!(why(&nothing, true).unwrap(), "no price for `claude-next-1`");
        assert_eq!(why(&nothing, false).unwrap(), "nobody knows: there are no prices");
        assert_eq!([many(1, "wait"), many(1_200, "wait")], ["1 wait", "1,200 waits"]);
        assert_eq!([unread(1), unread(1_200)], ["1 file or folder", "1,200 files or folders"]);
    }

    #[test]
    fn a_clock_says_how_far_from_utc_it_is() {
        let summer = Moment::parse("2026-07-01T10:00:00Z").unwrap();
        let zone = TimeZone::posix("EST5EDT,M3.2.0,M11.1.0").unwrap();
        assert_eq!(clock(&TimeZone::UTC, [at(0), summer]).unwrap(), "UTC");
        assert_eq!(clock(&zone, [at(0), at(1)]).unwrap(), "UTC-05:00");
        assert_eq!(clock(&zone, [summer, at(0), summer]).unwrap(), "UTC-04:00 and UTC-05:00");
        assert_eq!(clock(&TimeZone::posix("<+0545>-5:45").unwrap(), [summer]).unwrap(), "UTC+05:45");
        assert_eq!(clock(&zone, []), None);
    }

    #[test]
    fn each_agent_is_below_the_one_that_launched_it() {
        let shown = example::shown();
        let all: Vec<_> = family(&shown)
            .into_iter()
            .map(|one| (one.agent.agent.as_str(), one.deep, one.waited_ms, one.pieces, one.first))
            .collect();
        let wanted = [
            ("main", 0, 25_000, 4, true),
            ("a1", 1, 0, 0, true),
            ("b2", 1, 14_000, 2, true),
            ("d4", 2, 16_000, 1, true),
            ("c3", 1, 21_000, 2, true),
        ];
        assert_eq!(all, wanted);

        let ids = |shown: &Shown| -> Vec<String> {
            awaited(&family(shown)).iter().map(|one| one.agent.agent.clone()).collect()
        };
        assert_eq!(ids(&shown), ["main", "c3", "d4", "b2"]);
        // `b2` had 14 s, and `c3` 21.
        let mut alike = shown.clone();
        alike.path.push(Step { agent: "b2".to_owned(), started: at(0), ms: 7_000 });
        assert_eq!(ids(&alike), ["main", "b2", "c3", "d4"]);
    }

    /// A main one, `c01` to `c25` each one launched by the one before, and `s01` to `s30` launched by the main one.
    fn crowd() -> Shown {
        let mut shown = example::shown();
        let main = shown.by_agent[0].clone();
        let agent = |id: String, parent: String| AgentRow { agent: id, parent: Some(parent), ..main.clone() };
        shown.by_agent.truncate(1);
        for at in 1..=25 {
            let parent = if at == 1 { "main".to_owned() } else { format!("c{:02}", at - 1) };
            shown.by_agent.push(agent(format!("c{at:02}"), parent));
        }
        shown.by_agent.extend((1..=30).map(|at| agent(format!("s{at:02}"), "main".to_owned())));
        shown
    }

    #[test]
    fn the_ones_that_matter_most_come_with_those_above_them() {
        let mut shown = crowd();
        let step = |agent: &str, ms| Step { agent: agent.to_owned(), started: at(0), ms };
        // There is no room for `c25` with the 24 above it. There is for `c03`, and then for 16 more.
        shown.path = vec![step("c25", 9_000), step("c03", 5_000), step("s30", 1_000), step("s30", 1_000)];
        // Nobody waited for this one, that worked more than the others.
        shown.by_agent[32].working_ms += 1;
        let all = family(&shown);
        assert_eq!((all.len(), all[25].agent.agent.as_str(), all[25].deep), (56, "c25", 25));
        let first: Vec<_> = all.iter().filter(|one| one.first).map(|one| one.agent.agent.as_str()).collect();
        assert_eq!(first.len(), MOST);
        for id in ["main", "c01", "c02", "c03", "s07", "c04", "s30"] {
            assert!(first.contains(&id), "{id} is not in {first:?}");
        }
        assert!(!first.contains(&"c25") && !first.contains(&"s01"));
    }

    #[test]
    fn the_largest_are_the_first_ones_if_they_are_alike() {
        assert_eq!(largest(&[3, 1]), [true, true]);
        let mut sizes = vec![5; MOST + 2];
        sizes[MOST + 1] = 6;
        let chosen = largest(&sizes);
        assert_eq!((chosen[MOST - 2], chosen[MOST - 1], chosen[MOST], chosen[MOST + 1]), (true, false, false, true));
    }
}
