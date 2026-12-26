//! The answers in a terminal of 80 columns.
//!
//! Only names are cut, and never a number. What nobody knows says so, and why is next to it or below.

mod compare;
mod cost;
mod list;
mod show;

pub use compare::compare;
pub use cost::cost;
pub use list::list;
pub use show::show;

use crate::answer::Cost;
use crate::facts::Moment;
use crate::tell;
use cc_report::doc::{Block, Doc, Table};
use jiff::tz::TimeZone;
use lab_core::say::UNKNOWN;

/// How many columns a terminal has.
const WIDE: usize = 80;
/// The least that is left of a name.
const LEAST: usize = 12;
/// What `>` means.
const MORE: &str = "> before a cost: it is more than this, because a model has no price.";

/// What a screen knows apart from the answer.
#[derive(Debug, Clone, Copy)]
pub struct Here<'a> {
    /// The clock on the wall.
    pub zone: &'a TimeZone,
    /// How many letters of an id are enough.
    pub short: usize,
    /// Whether somebody has said what models cost.
    pub priced: bool,
}

impl Here<'_> {
    /// As much of an id as `show` needs.
    fn id(&self, id: &str) -> String {
        id.chars().take(self.short).collect()
    }

    /// When something was, cut to the second.
    fn when(&self, moment: Moment, format: &str) -> String {
        moment.there(self.zone).strftime(format).to_string()
    }

    /// Minutes are enough to tell a session from another, and if it is not of this year, the day.
    fn started(&self, moment: Option<Moment>, year: Option<i16>) -> String {
        let format = |moment: Moment| if self.year(moment) == year { "%b %d %H:%M" } else { "%Y-%m-%d" };
        moment.map_or_else(|| UNKNOWN.to_owned(), |moment| self.when(moment, format(moment)))
    }

    fn year(&self, moment: Moment) -> Option<i16> {
        Some(moment.there(self.zone).year())
    }

    /// Which clock the times of a screen are of, as a sentence. Nothing if it has none.
    fn clock(&self, moments: impl IntoIterator<Item = Moment>) -> String {
        tell::clock(self.zone, moments).map(|clock| format!(" Every time is {clock}.")).unwrap_or_default()
    }
}

/// The beginning of a text, if there is no room for all of it.
fn cut(text: &str, room: usize) -> String {
    if text.chars().count() <= room {
        return text.to_owned();
    }
    let kept: String = text.chars().take(room.saturating_sub(1)).collect();
    format!("{}…", kept.trim_end())
}

/// Both ends of a text. What tells a tool of a server from another is at its end.
fn middle(text: &str, room: usize) -> String {
    let many = text.chars().count();
    if many <= room {
        return text.to_owned();
    }
    let left = room.saturating_sub(1);
    let head: String = text.chars().take(left / 2).collect();
    let tail: String = text.chars().skip(many - (left - left / 2)).collect();
    format!("{head}…{tail}")
}

/// A table where only this column gives way, with `cut`, to what the others need of the terminal.
fn fit(names: &[&str], mut rows: Vec<Vec<String>>, at: usize, least: usize, cut: fn(&str, usize) -> String) -> Table {
    let mut table = Table::new(names);
    let width = |column: usize| {
        let cells = rows.iter().map(|row| row[column].chars().count());
        cells.max().unwrap_or(0).max(table.columns[column].0.chars().count()) + 2
    };
    let others: usize = (0..names.len()).filter(|&column| column != at).map(width).sum();
    let room = WIDE.saturating_sub(others).max(least);
    rows.iter_mut().for_each(|row| row[at] = cut(&row[at], room));
    rows.into_iter().for_each(|row| table.row(row));
    table
}

/// Lines that are as they have to be.
fn lines(doc: &mut Doc, lines: Vec<String>) {
    if !lines.is_empty() {
        doc.push(Block::Drawing(lines));
    }
}

/// What the rest of a list is, in its last row.
fn rest(many: usize) -> String {
    format!("and {} more", tell::count(many as i64))
}

/// What several things cost together.
fn together<'a>(costs: impl IntoIterator<Item = &'a Cost>) -> String {
    let mut all = Cost { cost_usd: Some(0.0), cost_known_usd: 0.0, no_price: Vec::new() };
    for cost in costs {
        all.cost_usd = all.cost_usd.zip(cost.cost_usd).map(|(all, one)| all + one);
        all.cost_known_usd += cost.cost_known_usd;
    }
    tell::cost(&all)
}

/// Whether a column says of some cost that it is more.
fn is_more(rows: &[Vec<String>], column: usize) -> bool {
    rows.iter().any(|row| row[column].starts_with('>'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use cc_report::doc::Style;

    /// What a terminal shows, with no line that is too long.
    #[track_caller]
    pub fn written(doc: &Doc) -> String {
        let text = doc.write(Style::Terminal);
        for line in text.lines() {
            assert!(line.chars().count() <= WIDE, "{} columns: {line}", line.chars().count());
        }
        text
    }

    #[test]
    fn a_name_is_cut_where_it_says_the_least() {
        assert_eq!(cut("Look for the errors of the network", 27), "Look for the errors of the…");
        assert_eq!(cut("café", 4), "café");
        assert_eq!(cut("ñandú ñandú", 7), "ñandú…");
        assert_eq!(middle("mcp__design-of-the-shop__find_the_components_of_a_page", 24), "mcp__design…ts_of_a_page");
        assert_eq!(middle("Bash", 4), "Bash");
    }

    #[test]
    fn a_number_is_never_cut() {
        let row = vec!["a name that is long".to_owned(), "1".repeat(75)];
        let table = fit(&["name", ">number"], vec![row], 0, LEAST, cut);
        assert_eq!(table.rows[0], ["a name that…".to_owned(), "1".repeat(75)]);
    }
}
