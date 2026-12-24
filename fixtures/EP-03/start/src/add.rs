//! Writes an entry at the end of the file.

use crate::date::Date;
use crate::time::Span;
use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::Path;

/// The lines for what the arguments say: a date, from when to when, a project, and perhaps tags and a note.
pub fn line(arguments: &[String]) -> Result<String, String> {
    let [date, span, project, words @ ..] = arguments else {
        return Err("to add there have to be a date, from when to when, and a project".to_owned());
    };
    let date = Date::parse(date).ok_or_else(|| format!("`{date}` is not a date like 2026-03-02"))?;
    let span = Span::parse(span).ok_or_else(|| format!("`{span}` is not like 09:00-12:30"))?;
    if project.is_empty() || project.contains(char::is_whitespace) {
        return Err(format!("`{project}` is not a project: it is one word"));
    }
    let words = words.join(" ").split_whitespace().map(|word| format!(" {word}")).collect::<String>();
    Ok(format!("{date}\n  {span} {project}{words}\n"))
}

pub fn write(path: &Path, line: &str) -> io::Result<()> {
    let mut file = OpenOptions::new().append(true).create(true).open(path)?;
    file.write_all(line.as_bytes())
}
