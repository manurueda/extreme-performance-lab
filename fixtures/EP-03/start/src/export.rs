//! The entries as CSV.

use crate::filter::Filter;
use crate::journal::Journal;

pub fn export(journal: &Journal, filter: &Filter) -> String {
    let mut text = String::from("date,from,to,minutes,project,tags,note\n");
    for entry in filter.of(journal) {
        let fields = [
            entry.date.to_string(),
            entry.span.from.to_string(),
            entry.span.to.to_string(),
            journal.minutes(entry).to_string(),
            field(&entry.project),
            field(&entry.tags.join(" ")),
            field(&entry.note),
        ];
        text.push_str(&fields.join(","));
        text.push('\n');
    }
    text
}

fn field(text: &str) -> String {
    if text.contains(',') { format!("\"{text}\"") } else { text.to_owned() }
}
