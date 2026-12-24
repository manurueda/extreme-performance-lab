//! What the hours of a project cost.

use crate::date::Date;
use crate::filter::Filter;
use crate::journal::Journal;
use crate::time::hours;
use std::collections::BTreeMap;

/// The invoice of a project. Nothing if there is no rate for it.
pub fn invoice(journal: &Journal, project: &str, filter: &Filter) -> Option<String> {
    let rate = *journal.rates.get(project)?;
    let mut days: BTreeMap<Date, u32> = BTreeMap::new();
    let mut total = 0;
    for entry in filter.of(journal).into_iter().filter(|entry| entry.project == project) {
        let minutes = journal.minutes(entry);
        *days.entry(entry.date).or_default() += minutes;
        total += cost(minutes, rate);
    }
    let mut text = format!("Invoice for {project}\n\n");
    for (day, minutes) in &days {
        text.push_str(&format!("{day}  {:>6}\n", hours(*minutes)));
    }
    text.push_str(&format!(
        "\nHours   {}\nRate    {}\nTotal   {}\n",
        hours(days.values().sum()),
        money(rate),
        money(total)
    ));
    Some(text)
}

/// In cents, and half a cent goes up.
fn cost(minutes: u32, rate: u64) -> u64 {
    (u64::from(minutes) * rate + 30) / 60
}

fn money(cents: u64) -> String {
    format!("{}.{:02}", cents / 100, cents % 100)
}
