//! Hours for each project, tag, day or week.

use crate::date::Date;
use crate::filter::Filter;
use crate::journal::{Entry, Journal};
use crate::time::hours;
use std::collections::{BTreeMap, HashMap};

/// What there is a line for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum By {
    Project,
    Tag,
    Day,
    Week,
}

pub fn report(journal: &Journal, filter: &Filter, by: By) -> String {
    let entries = filter.of(journal);
    let lines = match by {
        By::Project => largest_first(journal, &entries, |entry| vec![entry.project.clone()]),
        By::Tag => largest_first(journal, &entries, |entry| {
            if entry.tags.is_empty() { vec!["(none)".to_owned()] } else { entry.tags.clone() }
        }),
        By::Day => every_day(journal, &entries, filter),
        By::Week => {
            let mut weeks = BTreeMap::new();
            for entry in &entries {
                *weeks.entry(entry.date.week()).or_insert(0) += journal.minutes(entry);
            }
            weeks.into_iter().map(|(week, minutes)| (week.to_string(), minutes)).collect()
        }
    };
    let total = entries.iter().map(|entry| journal.minutes(entry)).sum();
    let mut text = String::new();
    for (name, minutes) in lines.iter().map(|(name, minutes)| (name.as_str(), *minutes)).chain([("total", total)]) {
        text.push_str(&format!("{:>8}  {name}\n", hours(minutes)));
    }
    text
}

fn largest_first(journal: &Journal, entries: &[&Entry], names: impl Fn(&Entry) -> Vec<String>) -> Vec<(String, u32)> {
    let mut sums: HashMap<String, u32> = HashMap::new();
    for entry in entries {
        for name in names(entry) {
            *sums.entry(name).or_default() += journal.minutes(entry);
        }
    }
    let mut lines: Vec<_> = sums.into_iter().collect();
    lines.sort_by_key(|line| std::cmp::Reverse(line.1));
    lines
}

/// All the days, also those without hours.
fn every_day(journal: &Journal, entries: &[&Entry], filter: &Filter) -> Vec<(String, u32)> {
    let first = filter.from.or(entries.first().map(|entry| entry.date));
    let last = filter.to.or(entries.last().map(|entry| entry.date));
    let (Some(first), Some(last)) = (first, last) else { return Vec::new() };
    let mut sums: BTreeMap<Date, u32> = BTreeMap::new();
    for entry in entries {
        *sums.entry(entry.date).or_default() += journal.minutes(entry);
    }
    let mut days = Vec::new();
    let mut day = first;
    loop {
        days.push((day.to_string(), sums.get(&day).copied().unwrap_or(0)));
        if day == last {
            return days;
        }
        day = day.next();
    }
}
