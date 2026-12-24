//! Reads commands, one for each line, and prints the answers.

use crate::engine::{Engine, Reply};
use crate::{Error, lang};
use std::io::{self, BufRead, Write};

/// How it went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// Every command did what it had to.
    Good,
    /// At least one command answered with an error.
    SomeFailed,
}

/// Why it stopped before the end.
#[derive(Debug)]
pub enum Stop {
    /// The database cannot be used any more.
    Database(Error),
    /// Nobody can be read, or nobody listens.
    Terminal(io::Error),
}

pub fn run(engine: &mut Engine, input: impl BufRead, mut output: impl Write) -> Result<End, Stop> {
    let mut end = End::Good;
    for line in input.lines() {
        let line = line.map_err(Stop::Terminal)?;
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        match lang::parse(line).and_then(|command| engine.run(command)) {
            Ok(reply) => print(&reply, &mut output),
            Err(error) if error.is_fatal() => return Err(Stop::Database(error)),
            Err(error) => {
                end = End::SomeFailed;
                writeln!(output, "error: {error}")
            }
        }
        .and_then(|()| output.flush())
        .map_err(Stop::Terminal)?;
    }
    Ok(end)
}

fn print(reply: &Reply, output: &mut impl Write) -> io::Result<()> {
    match reply {
        Reply::Done => writeln!(output, "OK"),
        Reply::Nothing => writeln!(output, "(nil)"),
        Reply::Text(text) => writeln!(output, "{}", in_a_line(text)),
        Reply::Number(number) => writeln!(output, "{number}"),
        Reply::Rows(rows) if rows.is_empty() => writeln!(output, "(empty)"),
        Reply::Rows(rows) => rows.iter().try_for_each(|row| writeln!(output, "{}", in_a_line(row))),
    }
}

/// An answer never has a line break inside, so that whoever reads it knows where it ends.
fn in_a_line(text: &str) -> String {
    text.replace('\\', "\\\\").replace('\n', "\\n")
}
