//! Which entries somebody wants.

use crate::date::Date;
use crate::journal::{Entry, Journal};

#[derive(Debug, Default, Clone)]
pub struct Filter {
    pub from: Option<Date>,
    pub to: Option<Date>,
    /// In small letters and without `#`.
    pub tag: Option<String>,
}

impl Filter {
    fn wants(&self, entry: &Entry) -> bool {
        self.from.is_none_or(|from| entry.date >= from)
            && self.to.is_none_or(|to| entry.date <= to)
            && self.tag.as_ref().is_none_or(|tag| entry.tags.iter().any(|one| one.to_lowercase().starts_with(tag)))
    }

    /// The entries that it wants, by day and by when they begin.
    pub fn of<'a>(&self, journal: &'a Journal) -> Vec<&'a Entry> {
        let mut entries: Vec<_> = journal.entries.iter().filter(|entry| self.wants(entry)).collect();
        entries.sort_by_key(|entry| (entry.date, entry.span.from));
        entries
    }
}
