//! Each entry in a line.

use crate::filter::Filter;
use crate::journal::Journal;
use crate::time::hours;

/// Longer notes are cut.
const NOTE: usize = 32;

pub fn show(journal: &Journal, filter: &Filter) -> String {
    let rows: Vec<[String; 5]> = filter
        .of(journal)
        .into_iter()
        .map(|entry| {
            [
                format!("{} {}", entry.date, entry.span),
                hours(journal.minutes(entry)),
                entry.project.clone(),
                shorten(&entry.note),
                entry.tags.iter().map(|tag| format!("#{tag}")).collect::<Vec<_>>().join(" "),
            ]
        })
        .collect();
    let widths: [usize; 5] =
        std::array::from_fn(|column| rows.iter().map(|row| row[column].len()).max().unwrap_or_default());
    let mut text = String::new();
    for row in &rows {
        let mut line = String::new();
        for (cell, width) in row.iter().zip(widths) {
            line.push_str(cell);
            line.push_str(&" ".repeat(width - cell.len() + 2));
        }
        text.push_str(line.trim_end());
        text.push('\n');
    }
    text
}

fn shorten(note: &str) -> String {
    if note.len() <= NOTE { note.to_owned() } else { format!("{}…", &note[..NOTE - 1]) }
}
