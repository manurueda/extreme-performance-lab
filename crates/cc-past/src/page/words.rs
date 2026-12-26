//! How names, hours and money are written in the page. Whatever comes from a file goes through here.

use crate::answer::{Money, Show};
use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::TimeZone;
use lab_core::say;
use std::collections::HashMap;

/// A text that is only text, wherever it goes: without a tag, and without the marks that turn what is around it.
pub fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for one in text.chars() {
        match one {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '\u{200e}' | '\u{200f}' | '\u{61c}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => {}
            _ => out.push(one),
        }
    }
    out
}

/// A name between other things. If its letters go from right to left, only they do.
pub fn name(text: &str) -> String {
    format!("<bdi>{}</bdi>", plain(text))
}

/// The same where there can be no tags, such as in what a bar says.
pub fn name_alone(text: &str) -> String {
    format!("\u{2068}{}\u{2069}", plain(text))
}

/// What some requests cost. What is known of it is the least that it can be.
pub fn cost(money: &Money) -> String {
    match money.cost_usd {
        Some(all) => say::usd(all),
        None if money.cost_known_usd > 0.0 => format!("at least {}", say::usd(money.cost_known_usd)),
        None => say::UNKNOWN.to_owned(),
    }
}

/// How long something took.
pub fn time(ms: u64) -> String {
    say::time(ms as f64)
}

/// How many there are.
pub fn count(many: u64) -> String {
    say::count(many as f64)
}

/// Which part of a whole it is. Of nothing, nobody can say.
pub fn share(part: u64, whole: u64) -> String {
    if whole == 0 { say::UNKNOWN.to_owned() } else { say::percent(part as f64 / whole as f64) }
}

/// The hours of a place.
pub struct Clock<'a> {
    zone: &'a TimeZone,
    /// Whether an hour alone does not say when something was.
    days: bool,
}

impl<'a> Clock<'a> {
    /// For what happened between these two moments.
    pub fn new(zone: &'a TimeZone, from: i64, to: i64) -> Self {
        let mut clock = Self { zone, days: false };
        clock.days = clock.local(from).date() != clock.local(to).date();
        clock
    }

    /// What the clock on the wall said at this moment, in milliseconds.
    pub fn local(&self, moment: i64) -> DateTime {
        self.zone.to_datetime(moment_of(moment))
    }

    /// How far the wall is from UTC at this moment, in milliseconds.
    pub fn shift(&self, moment: i64) -> i64 {
        i64::from(self.zone.to_offset(moment_of(moment)).seconds()) * 1000
    }

    /// The hour with its seconds, and with the day if there are several.
    pub fn hour(&self, moment: i64) -> String {
        self.say(moment, if self.days { "%-d %b %H:%M:%S" } else { "%H:%M:%S" })
    }

    /// The moment written so.
    pub fn say(&self, moment: i64, how: &str) -> String {
        self.local(moment).strftime(how).to_string()
    }

    /// What the zone is called, or how far it is from UTC if it has no name.
    pub fn zone(&self, moment: i64) -> String {
        let far = || {
            let shift = self.shift(moment);
            let minutes = shift.abs() / 60_000;
            format!("UTC{}{:02}:{:02}", if shift < 0 { '-' } else { '+' }, minutes / 60, minutes % 60)
        };
        self.zone.iana_name().map_or_else(far, str::to_owned)
    }
}

/// The moment of these milliseconds. All of them come from a moment, so there is one.
fn moment_of(ms: i64) -> Timestamp {
    Timestamp::from_millisecond(ms).unwrap_or_default()
}

/// How each agent is called: by what it was for, and by its id too if there is another one for the same.
pub struct Names<'a> {
    all: HashMap<&'a str, String>,
}

impl<'a> Names<'a> {
    /// Those of a session.
    pub fn of(show: &'a Show) -> Self {
        let named = || show.by_agent.iter().map(|agent| (&*agent.agent, agent.name.as_deref().unwrap_or(&agent.agent)));
        let mut times: HashMap<&str, usize> = HashMap::new();
        named().for_each(|(_, name)| *times.entry(name).or_default() += 1);
        let one = |(id, name): (&'a str, &'a str)| {
            let alone = id == name || times.get(name) == Some(&1);
            (id, if alone { name.to_owned() } else { format!("{name} ({id})") })
        };
        Self { all: named().map(one).collect() }
    }

    /// That of the agent with this id, as it is.
    pub fn get<'b>(&'b self, id: &'b str) -> &'b str {
        self.all.get(id).map_or(id, String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::super::scale::ms;
    use super::*;

    fn at(text: &str) -> i64 {
        ms(text.parse().unwrap())
    }

    #[test]
    fn a_text_is_only_text() {
        assert_eq!(plain(r#"<b a="1" b='2'>&amp;"#), "&lt;b a=&quot;1&quot; b=&#39;2&#39;&gt;&amp;amp;");
        assert_eq!(plain("a\u{202e}b\u{2066}c\u{2069}d ñ"), "abcd ñ");
    }

    #[test]
    fn what_is_known_of_a_cost_is_the_least_that_it_is() {
        let money = |cost_usd, cost_known_usd| Money { cost_usd, cost_known_usd, no_price: Vec::new() };
        assert_eq!(cost(&money(Some(0.0), 0.0)), "$0.00");
        assert_eq!(cost(&money(Some(1.2), 1.2)), "$1.20");
        assert_eq!(cost(&money(None, 1.2)), "at least $1.20");
        assert_eq!(cost(&money(None, 0.0)), "unknown");
    }

    #[test]
    fn an_hour_has_its_day_only_if_there_are_several() {
        let (from, to) = (at("2026-12-01T22:59:00Z"), at("2026-12-01T23:01:00Z"));
        assert_eq!(Clock::new(&TimeZone::UTC, from, to).hour(from), "22:59:00");
        let east = TimeZone::posix("<+01>-1").unwrap();
        let clock = Clock::new(&east, from, to);
        assert_eq!((clock.hour(from), clock.hour(to)), ("1 Dec 23:59:00".into(), "2 Dec 00:01:00".into()));
        assert_eq!(clock.shift(from), 3_600_000);
        assert_eq!(
            (clock.zone(from), Clock::new(&TimeZone::UTC, from, to).zone(from)),
            ("UTC+01:00".into(), "UTC".into())
        );
    }

    #[test]
    fn nothing_is_no_part_of_nothing() {
        assert_eq!((share(1, 4).as_str(), share(0, 0).as_str()), ("25%", "unknown"));
    }
}
