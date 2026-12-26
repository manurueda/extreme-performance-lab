//! The lines of a file, one at a time and always in the same piece of memory.
//!
//! `lab_core::jsonl` makes a value of each line and forgets where it was. Here a line can have megabytes, and whoever
//! reads has to know whether the last one is still being written.

use std::io::{self, BufRead, ErrorKind};

/// The longest line that anybody reads. What Claude Code writes in one is far below.
pub const LONGEST: usize = 64 << 20;

/// What comes next in a file.
pub enum Next<'a> {
    /// A line, without its line break.
    Line {
        /// What it says.
        bytes: &'a [u8],
        /// Whether it has a line break. The last one may have none, because somebody is writing it.
        ended: bool,
    },
    /// A line that is longer than [`LONGEST`]. Nobody kept it.
    TooLong,
}

/// Reads line by line.
pub struct Lines<R> {
    from: R,
    line: Vec<u8>,
}

impl<R: BufRead> Lines<R> {
    /// The lines of this.
    pub fn of(from: R) -> Self {
        Self { from, line: Vec::new() }
    }

    /// The next line, or nothing at the end.
    pub fn read_next(&mut self) -> io::Result<Option<Next<'_>>> {
        self.line.clear();
        let (mut any, mut long) = (false, false);
        loop {
            let part = match self.from.fill_buf() {
                Ok(part) => part,
                Err(problem) if problem.kind() == ErrorKind::Interrupted => continue,
                Err(problem) => return Err(problem),
            };
            if part.is_empty() {
                return Ok(match (any, long) {
                    (false, _) => None,
                    (true, true) => Some(Next::TooLong),
                    (true, false) => Some(Next::Line { bytes: &self.line, ended: false }),
                });
            }
            any = true;
            let end = memchr::memchr(b'\n', part);
            let taken = &part[..end.unwrap_or(part.len())];
            long |= self.line.len() + taken.len() > LONGEST;
            if !long {
                self.line.extend_from_slice(taken);
            }
            let used = taken.len() + usize::from(end.is_some());
            self.from.consume(used);
            if end.is_some() {
                return Ok(Some(if long { Next::TooLong } else { Next::Line { bytes: &self.line, ended: true } }));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufReader;

    #[test]
    fn a_line_is_whole_however_small_the_pieces_in_which_it_comes() {
        for size in [1, 2, 3, 100] {
            let mut lines = Lines::of(BufReader::with_capacity(size, "one\n\nthree\nfo".as_bytes()));
            let mut all = Vec::new();
            while let Some(next) = lines.read_next().unwrap() {
                let Next::Line { bytes, ended } = next else { panic!("none is so long") };
                all.push((String::from_utf8(bytes.to_vec()).unwrap(), ended));
            }
            let expected = [("one", true), ("", true), ("three", true), ("fo", false)];
            assert_eq!(all, expected.map(|(line, ended)| (line.to_owned(), ended)), "{size}");
        }
    }
}
