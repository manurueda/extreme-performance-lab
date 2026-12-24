//! What the arguments ask for.

use crate::date::Date;
use crate::filter::Filter;
use crate::journal::{Journal, Mistake};
use crate::report::{self, By};
use crate::{add, export, invoice, show};
use std::fmt;
use std::path::Path;

/// Why there is no answer.
#[derive(Debug)]
pub enum Problem {
    /// The arguments are wrong.
    Usage(String),
    /// Something in the file is wrong.
    Journal(Mistake),
    /// The file cannot be read or written.
    File(std::io::Error),
}

impl Problem {
    pub fn code(&self) -> u8 {
        if matches!(self, Self::Usage(_)) { 2 } else { 1 }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage(what) => write!(f, "{what}"),
            Self::Journal(mistake) => write!(f, "line {}: {}", mistake.line, mistake.what),
            Self::File(error) => write!(f, "{error}"),
        }
    }
}

const USAGE: &str = "usage: hours FILE report|show|invoice|export|add ...";

fn usage(what: impl Into<String>) -> Problem {
    Problem::Usage(what.into())
}

/// Does what the arguments say, and gives what to print.
pub fn run(arguments: &[String]) -> Result<String, Problem> {
    let [file, command, rest @ ..] = arguments else { return Err(usage(USAGE)) };
    let path = Path::new(file);
    if command == "add" {
        let line = add::line(rest).map_err(Problem::Usage)?;
        add::write(path, &line).map_err(Problem::File)?;
        return Ok(String::new());
    }
    let options = Options::read(rest)?;
    let read = || {
        let text = std::fs::read_to_string(path).map_err(Problem::File)?;
        Journal::parse(&text).map_err(Problem::Journal)
    };
    match (command.as_str(), options.words.as_slice()) {
        ("report", []) => Ok(report::report(&read()?, &options.filter, options.by.unwrap_or(By::Project))),
        ("show", []) => Ok(show::show(&read()?, &options.filter)),
        ("export", []) => Ok(export::export(&read()?, &options.filter)),
        ("invoice", [project]) => invoice::invoice(&read()?, project, &options.filter)
            .ok_or_else(|| usage(format!("nobody says what an hour of `{project}` costs"))),
        ("invoice", _) => Err(usage("an invoice is for one project")),
        ("report" | "show" | "export", [word, ..]) => Err(usage(format!("nobody knows what `{word}` is for"))),
        _ => Err(usage(USAGE)),
    }
}

#[derive(Default)]
struct Options {
    filter: Filter,
    by: Option<By>,
    words: Vec<String>,
}

impl Options {
    fn read(arguments: &[String]) -> Result<Self, Problem> {
        let mut options = Self::default();
        let mut arguments = arguments.iter();
        while let Some(argument) = arguments.next() {
            if !argument.starts_with("--") {
                options.words.push(argument.clone());
                continue;
            }
            let value = arguments.next().ok_or_else(|| usage(format!("`{argument}` wants something after it")))?;
            let date = || Date::parse(value).ok_or_else(|| usage(format!("`{value}` is not a date like 2026-03-02")));
            match argument.as_str() {
                "--from" => options.filter.from = Some(date()?),
                "--to" => options.filter.to = Some(date()?),
                "--tag" => options.filter.tag = Some(value.trim_start_matches('#').to_lowercase()),
                "--by" => {
                    options.by = Some(match value.as_str() {
                        "project" => By::Project,
                        "tag" => By::Tag,
                        "day" => By::Day,
                        "week" => By::Week,
                        other => return Err(usage(format!("nobody can report by `{other}`"))),
                    });
                }
                other => return Err(usage(format!("there is no option `{other}`"))),
            }
        }
        Ok(options)
    }
}
