//! The file where the hours are.

use crate::date::Date;
use crate::time::Span;
use std::collections::BTreeMap;

/// Some time that somebody worked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub date: Date,
    pub span: Span,
    pub project: String,
    /// Without `#`, as they were written.
    pub tags: Vec<String>,
    pub note: String,
}

/// All that is in the file.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Journal {
    pub entries: Vec<Entry>,
    /// Cents for each hour of a project.
    pub rates: BTreeMap<String, u64>,
    /// To how many minutes the entries of a project are rounded.
    pub rounding: BTreeMap<String, u32>,
}

/// A line that nobody understands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mistake {
    pub line: usize,
    pub what: String,
}

impl Journal {
    pub fn parse(text: &str) -> Result<Self, Mistake> {
        let mut journal = Self::default();
        let mut date = None;
        let lines = text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#'));
        for (index, line) in lines.enumerate() {
            journal.line(line, &mut date).map_err(|what| Mistake { line: index + 1, what })?;
        }
        Ok(journal)
    }

    fn line(&mut self, line: &str, date: &mut Option<Date>) -> Result<(), String> {
        let mut words = line.split_whitespace();
        let first = words.next().unwrap_or_default();
        if let Some(new) = Date::parse(line) {
            *date = Some(new);
        } else if first == "rate" || first == "round" {
            let (Some(project), Some(value), None) = (words.next(), words.next(), words.next()) else {
                return Err(format!("after `{first}` come a project and a number"));
            };
            let wrong = || format!("`{value}` is not good for `{first}`");
            if first == "rate" {
                self.rates.insert(project.to_owned(), cents(value).ok_or_else(wrong)?);
            } else {
                let minutes = value.parse().ok().filter(|minutes| (1..=480).contains(minutes)).ok_or_else(wrong)?;
                self.rounding.insert(project.to_owned(), minutes);
            }
        } else {
            let span = Span::parse(first).ok_or_else(|| format!("`{first}` is not a date, nor from when to when"))?;
            let project = words.next().ok_or("it has no project")?.to_owned();
            let date = date.ok_or("there is no date before it")?;
            let words: Vec<&str> = words.collect();
            let count = words.iter().take_while(|word| word.len() > 1 && word.starts_with('#')).count();
            let tags = words[..count].iter().map(|tag| tag[1..].to_owned()).collect();
            self.entries.push(Entry { date, span, project, tags, note: words[count..].join(" ") });
        }
        Ok(())
    }

    /// The minutes that count for an entry: rounded up, if its project says so.
    pub fn minutes(&self, entry: &Entry) -> u32 {
        let step = self.rounding.get(&entry.project).copied().unwrap_or(1);
        entry.span.minutes().next_multiple_of(step)
    }
}

/// Reads an amount such as `75`, `75.5` or `75.50`.
fn cents(text: &str) -> Option<u64> {
    let (whole, part) = text.split_once('.').unwrap_or((text, "0"));
    let digits = |text: &str| !text.is_empty() && text.len() <= 7 && text.bytes().all(|byte| byte.is_ascii_digit());
    if !digits(whole) || !digits(part) || part.len() > 2 {
        return None;
    }
    let part: u64 = format!("{part:0<2}").parse().ok()?;
    Some(whole.parse::<u64>().ok()? * 100 + part)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_whole_file() {
        let journal =
            Journal::parse("rate acme 75.5\nround acme 15\n2026-03-02\n 9:00-9:20 acme #a #b Some #note\n").unwrap();
        let entry = &journal.entries[0];
        assert_eq!(
            (entry.tags.join("+"), entry.note.as_str(), journal.minutes(entry)),
            ("a+b".into(), "Some #note", 30)
        );
        assert_eq!(journal.rates["acme"], 7550);
    }

    #[test]
    fn what_nobody_understands() {
        for text in [
            "9:00-10:00 acme",
            "2026-03-02\n9:00 acme",
            "2026-03-02\n9:00-10:00",
            "rate acme 1.234",
            "round acme 0",
            "rate acme",
        ] {
            assert!(Journal::parse(text).is_err(), "{text}");
        }
    }
}
