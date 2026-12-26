//! How a cost, a moment, a project and an agent are called in front of people. Numbers go through [`lab_core::say`], as in
//! the rest of the lab.

use crate::json::{ByAgent, Cost, Listed, Utc};
use crate::model::{MAIN, Which};
use jiff::tz::TimeZone;
use lab_core::say::{UNKNOWN, many, usd};

/// Where the prices of an answer come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Priced {
    /// The file of `--prices`.
    File,
    /// The `prices.toml` of the lab.
    Lab,
    /// There are none.
    Nowhere,
}

/// How to say things to whoever asked.
#[derive(Debug, Clone)]
pub struct Voice {
    /// Projects and agents have their names. Without them, each one is a number.
    pub names: bool,
    /// The clock of whoever reads.
    pub zone: TimeZone,
    /// How many letters of an id tell it from the others: 8, or more.
    pub letters: usize,
    /// Where the prices come from.
    pub prices: Priced,
}

impl Voice {
    /// The beginning of the id of a session, as `show` takes it.
    pub fn id<'a>(&self, id: &'a str) -> &'a str {
        id.get(..self.letters).unwrap_or(id)
    }

    /// `shop`, `project 3` or `unknown`.
    pub fn project(&self, project: Option<&str>) -> String {
        match project {
            None => UNKNOWN.to_owned(),
            Some(name) if self.names => name.to_owned(),
            Some(number) => format!("project {number}"),
        }
    }

    /// `main`, its name, `agent 3`, or `agent a1b2c3` if it has no name.
    pub fn agent(&self, one: &ByAgent) -> String {
        if one.number == 0 {
            MAIN.to_owned()
        } else if self.names {
            one.name.clone().unwrap_or_else(|| format!("agent {}", one.agent))
        } else {
            format!("agent {}", one.number)
        }
    }

    /// `2026-12-01 11:41`.
    pub fn minute(&self, at: Utc) -> String {
        minute(at, &self.zone)
    }

    /// `11:41:12`, or `12-02 11:41:12` for a session that is not of one day.
    pub fn clock(&self, at: Utc, with_day: bool) -> String {
        let at = self.zone.to_datetime(at.stamp());
        let time = format!("{:02}:{:02}:{:02}", at.hour(), at.minute(), at.second());
        if with_day { format!("{:02}-{:02} {time}", at.month(), at.day()) } else { time }
    }

    /// What goes beside a cost, to know what it was worked out with: `with the prices of the lab`.
    pub fn priced(&self) -> &'static str {
        match self.prices {
            Priced::File => "with the prices of a file",
            Priced::Lab => "with the prices of the lab",
            Priced::Nowhere => "without any prices",
        }
    }

    /// Why a cost has a `+` or is unknown, and what is not counted, one thing in each line. `cost` is that of all of these
    /// sessions together. A session alone needs nobody to say which one it is.
    pub fn missing(&self, cost: &Cost, sessions: &[&Listed]) -> Vec<String> {
        let mut lines = Vec::new();
        if money(cost, sessions.iter().all(|one| one.all_read())).ends_with('+') {
            lines.push("+: at least that much".to_owned());
        }
        if self.prices == Priced::Nowhere && cost.cost_usd.is_none() {
            lines.push(NO_PRICES.to_owned());
        } else if !cost.no_price.is_empty() {
            let (some, more) = cost.no_price.split_at(cost.no_price.len().min(SOME));
            let have = if cost.no_price.len() == 1 { "has" } else { "have" };
            lines.push(format!("{} {have} no price: see --prices", together(some, more.len())));
        }
        match cost.no_tokens {
            0 => {}
            1 => lines.push("1 request does not say its tokens, and nobody knows what it cost".to_owned()),
            some => {
                let some = many(some, "request");
                lines.push(format!("{some} do not say their tokens, and nobody knows what they cost"));
            }
        }
        let of = |one: &Listed, folder: bool| {
            let some = one.unread.iter().filter(|file| file.what.has_work());
            some.filter(|file| (file.what == Which::Agents) == folder).count()
        };
        self.each(
            sessions,
            |one| of(one, true),
            |count| format!("{} with agents cannot be read, and what they did is not counted", many(count, "folder")),
            &mut lines,
        );
        self.each(
            sessions,
            |one| of(one, false),
            |count| {
                let what = if count == 1 { "it says" } else { "they say" };
                format!("{} cannot be read, and what {what} is not counted", many(count, "file"))
            },
            &mut lines,
        );
        let broken = |one: &Listed| usize::try_from(one.broken_lines).unwrap_or(usize::MAX);
        self.each(sessions, broken, |count| format!("{}, not counted", many(count, "broken line")), &mut lines);
        lines
    }

    /// A line for each session that has some of something. If there are many, one line for all of them.
    fn each(
        &self,
        sessions: &[&Listed],
        count: impl Fn(&Listed) -> usize,
        say: impl Fn(usize) -> String,
        lines: &mut Vec<String>,
    ) {
        let some: Vec<(&str, usize)> =
            sessions.iter().map(|one| (self.id(&one.session), count(one))).filter(|(_, count)| *count > 0).collect();
        match some.as_slice() {
            [(_, count)] if sessions.len() == 1 => lines.push(say(*count)),
            few if few.len() <= SOME => lines.extend(few.iter().map(|(id, count)| format!("{id}: {}", say(*count)))),
            lot => {
                let all = lot.iter().fold(0_usize, |sum, (_, count)| sum.saturating_add(*count));
                lines.push(format!("{} sessions: {}", lot.len(), say(all)));
            }
        }
    }
}

/// `2026-12-01 11:41`, on this clock.
pub fn minute(at: Utc, zone: &TimeZone) -> String {
    let at = zone.to_datetime(at.stamp());
    format!("{:04}-{:02}-{:02} {:02}:{:02}", at.year(), at.month(), at.day(), at.hour(), at.minute())
}

/// Outside of the lab this is the first thing that happens to anybody, so it says both ways out.
const NO_PRICES: &str =
    "there are no prices, so nobody knows what it cost: --prices says a file with them, --lab a lab";

/// So many things of a kind are said one by one. More are counted.
const SOME: usize = 5;

/// `a`, `a and b`, or `a, b and 3 more` if there are so many besides.
pub(crate) fn together(some: &[String], more: usize) -> String {
    let more = (more > 0).then(|| format!("{more} more"));
    let mut all: Vec<&str> = some.iter().map(String::as_str).chain(more.as_deref()).collect();
    match all.pop() {
        None => String::new(),
        Some(only) if all.is_empty() => only.to_owned(),
        Some(last) => format!("{} and {last}", all.join(", ")),
    }
}

/// `$24.32`, `$115.27+` if that is only a part, and `unknown` if nothing is known. `all_read`: of every session in it, all
/// that may have requests was read.
pub fn money(cost: &Cost, all_read: bool) -> String {
    match cost.cost_usd {
        Some(all) if all_read => usd(all),
        _ if cost.cost_known_usd > 0.0 => format!("{}+", usd(cost.cost_known_usd)),
        _ => UNKNOWN.to_owned(),
    }
}

/// The same words in so many letters at most, with `…` at the end if some are gone.
pub fn cut(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_owned();
    }
    let some: String = text.chars().take(most.saturating_sub(1)).collect();
    format!("{}…", some.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Unread;
    use std::io::ErrorKind;

    #[test]
    fn a_cost_that_is_only_a_part_says_so() {
        let cost = |cost_usd, cost_known_usd, no_price: &[&str]| Cost {
            cost_usd,
            cost_known_usd,
            no_price: no_price.iter().map(|name| (*name).to_owned()).collect(),
            no_tokens: 0,
        };
        let whole = cost(Some(24.321), 24.321, &[]);
        let part = cost(None, 115.27, &["claude-haiku-5-5"]);
        let nothing = cost(None, 0.0, &["claude-haiku-5-5"]);
        assert_eq!([money(&whole, true), money(&whole, false)], ["$24.32", "$24.32+"]);
        assert_eq!([money(&part, true), money(&nothing, true)], ["$115.27+", "unknown"]);
        // Nobody asked the model for anything, and that is free. If a file is missing, who knows.
        let free = cost(Some(0.0), 0.0, &[]);
        assert_eq!([money(&free, true), money(&free, false)], ["$0.00", "unknown"]);

        let mut voice = Voice { names: true, zone: TimeZone::UTC, letters: 8, prices: Priced::Lab };
        let all = Listed { session: "5f3c2a1b-1".to_owned(), ..Listed::default() };
        let broken = Listed { session: "c41d09e7-2".to_owned(), broken_lines: 3, ..Listed::default() };
        let why = ErrorKind::PermissionDenied;
        let file = |what| Unread { session: "08d6e3fa-3".to_owned(), what, why };
        let lost = |files| Listed { session: "08d6e3fa-3".to_owned(), unread: files, ..Listed::default() };
        let unread = lost(vec![file(Which::Main)]);
        assert_eq!(voice.priced(), "with the prices of the lab");
        assert!(voice.missing(&whole, &[&all]).is_empty());
        assert_eq!(
            voice.missing(&part, &[&broken, &unread, &all]),
            [
                "+: at least that much",
                "claude-haiku-5-5 has no price: see --prices",
                "08d6e3fa: 1 file cannot be read, and what it says is not counted",
                "c41d09e7: 3 broken lines, not counted",
            ]
        );
        assert_eq!(voice.missing(&whole, &[&broken]), ["3 broken lines, not counted"]);
        // A folder can have any number of agents in it, and a name has no work.
        let of = |id: &str| id.to_owned();
        let more = [Which::Agents, Which::Agent(of("a1")), Which::Agent(of("b2")), Which::NameOf(of("c3"))];
        assert_eq!(
            voice.missing(&whole, &[&lost(more.map(file).into())]),
            [
                "+: at least that much",
                "1 folder with agents cannot be read, and what they did is not counted",
                "2 files cannot be read, and what they say is not counted",
            ]
        );
        assert!(voice.missing(&whole, &[&lost(vec![file(Which::NameOf(of("c3")))])]).is_empty());
        assert_eq!(voice.missing(&whole, &[&broken; 6]), ["6 sessions: 18 broken lines, not counted"]);
        for (no_tokens, said) in [
            (1, "1 request does not say its tokens, and nobody knows what it cost"),
            (2, "2 requests do not say their tokens, and nobody knows what they cost"),
        ] {
            let some = Cost { no_tokens, ..cost(None, 1.5, &[]) };
            assert_eq!(voice.missing(&some, &[&all]), ["+: at least that much", said]);
        }
        voice.prices = Priced::Nowhere;
        let nobody = "there are no prices, so nobody knows what it cost: --prices says a file with them, --lab a lab";
        assert_eq!(voice.missing(&nothing, &[&all]), [nobody]);
    }
}
