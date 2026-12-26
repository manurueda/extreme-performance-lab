//! A file line by line, with only one of them in memory.

use std::io::{BufRead, BufReader, Read, Result};

/// How much is asked of the disk at once.
const PIECE: usize = 256 << 10;

/// One line of a file.
#[derive(Debug, PartialEq, Eq)]
pub enum Line<'a> {
    /// A line, without its end.
    Whole(&'a [u8]),
    /// The last one, if nothing ends it. Somebody can be writing it.
    Last(&'a [u8]),
    /// One that is longer than anybody believes. What it says is not kept.
    TooLong,
}

/// The lines of a file, always in the same piece of memory.
pub struct Lines<R> {
    from: BufReader<R>,
    longest: usize,
    line: Vec<u8>,
}

impl<R: Read> Lines<R> {
    /// Those of this file. One with more bytes than `longest` is too long.
    pub fn of(from: R, longest: usize) -> Self {
        Self { from: BufReader::with_capacity(PIECE, from), longest, line: Vec::new() }
    }

    /// The next one. Nothing: there are no more.
    pub fn next_line(&mut self) -> Result<Option<Line<'_>>> {
        self.line.clear();
        let most = self.longest as u64 + 1;
        if self.from.by_ref().take(most).read_until(b'\n', &mut self.line)? == 0 {
            return Ok(None);
        }
        if self.line.last() == Some(&b'\n') {
            self.line.pop();
            return Ok(Some(Line::Whole(&self.line)));
        }
        if self.line.len() <= self.longest {
            return Ok(Some(Line::Last(&self.line)));
        }
        Ok(if self.pass()? { Some(Line::TooLong) } else { None })
    }

    /// Goes on until the end of this line, and says whether it has one.
    fn pass(&mut self) -> Result<bool> {
        loop {
            self.line.clear();
            if self.from.by_ref().take(PIECE as u64).read_until(b'\n', &mut self.line)? == 0 {
                return Ok(false);
            }
            if self.line.last() == Some(&b'\n') {
                return Ok(true);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_too_long_only_if_it_ends() {
        let all = |text: &str| {
            let (mut lines, mut all) = (Lines::of(text.as_bytes(), 4), Vec::new());
            while let Some(line) = lines.next_line().unwrap() {
                all.push(match line {
                    Line::Whole(line) => format!("whole {}", String::from_utf8_lossy(line)),
                    Line::Last(line) => format!("last {}", String::from_utf8_lossy(line)),
                    Line::TooLong => "too long".to_owned(),
                });
            }
            all
        };
        assert_eq!(all(""), [""; 0]);
        assert_eq!(all("a\n\nb"), ["whole a", "whole ", "last b"]);
        assert_eq!(all("1234\n1234"), ["whole 1234", "last 1234"]);
        assert_eq!(all("12345\nb\n"), ["too long", "whole b"]);
        assert_eq!(all(&format!("{}\nb\n", "x".repeat(PIECE * 2))), ["too long", "whole b"]);
        assert_eq!(all("a\n12345"), ["whole a"]);
    }
}
