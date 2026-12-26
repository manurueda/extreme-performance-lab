//! Cuts a file into lines, one at a time and in a single buffer.
//!
//! A file can have hundreds of megabytes in one line, or stop in the middle of a letter. Here nothing of that takes more
//! memory than the longest line that we accept.

use memchr::memchr;
use std::io::{self, BufRead, ErrorKind};

/// A line longer than this is not read. The longest ones that anybody has seen have 5 MB.
const LONGEST: usize = 32 << 20;
/// After a line longer than this, its memory goes back. Nearly all of them are much shorter.
const KEPT: usize = 1 << 20;

/// A line, without what ends it.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Line<'a> {
    /// All of it.
    Whole(&'a str),
    /// The last one, and nothing says that it has ended: somebody may be writing it.
    Last(&'a str),
    /// It was longer than anybody accepts, and it is gone.
    TooLong,
}

/// The lines of a file.
pub(super) struct Lines<R> {
    from: R,
    line: Vec<u8>,
}

impl<R: BufRead> Lines<R> {
    pub fn new(from: R) -> Self {
        Self { from, line: Vec::new() }
    }

    /// The next one. Nothing, at the end.
    pub fn next(&mut self) -> io::Result<Option<Line<'_>>> {
        self.line.clear();
        self.line.shrink_to(KEPT);
        let mut too_long = false;
        loop {
            let some = match self.from.fill_buf() {
                Err(problem) if problem.kind() == ErrorKind::Interrupted => continue,
                some => some?,
            };
            let end = memchr(b'\n', some);
            let (piece, over) = (&some[..end.unwrap_or(some.len())], some.is_empty());
            too_long |= self.line.len() + piece.len() > LONGEST;
            if too_long {
                self.line = Vec::new();
            } else {
                self.line.extend_from_slice(piece);
            }
            let read = piece.len() + usize::from(end.is_some());
            self.from.consume(read);
            if over {
                let nothing = too_long || self.line.is_empty();
                return Ok(if nothing { None } else { Some(Line::Last(text(&mut self.line))) });
            }
            if end.is_some() {
                return Ok(Some(if too_long { Line::TooLong } else { Line::Whole(text(&mut self.line)) }));
            }
        }
    }
}

/// The same bytes as a text. Those that are no letter are `?`, so a letter that was cut in two breaks nothing around it.
pub(super) fn text(bytes: &mut [u8]) -> &str {
    let mut good = 0;
    while let Err(problem) = std::str::from_utf8(&bytes[good..]) {
        let bad = good + problem.valid_up_to();
        good = problem.error_len().map_or(bytes.len(), |long| bad + long);
        bytes[bad..good].fill(b'?');
    }
    std::str::from_utf8(bytes).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufReader, Read};

    /// All the lines, reading so many bytes at a time.
    fn all(bytes: &[u8], at_a_time: usize) -> Vec<String> {
        let mut lines = Lines::new(BufReader::with_capacity(at_a_time, bytes));
        let mut all = Vec::new();
        while let Some(line) = lines.next().unwrap() {
            all.push(format!("{line:?}"));
        }
        all
    }

    #[test]
    fn a_file_is_its_lines_however_it_is_read() {
        let bytes = "one\n\ntwo é\r\nthree".as_bytes();
        for at_a_time in [1, 2, 3, 7, 100] {
            let expected = [r#"Whole("one")"#, r#"Whole("")"#, r#"Whole("two é\r")"#, r#"Last("three")"#];
            assert_eq!(all(bytes, at_a_time), expected);
        }
        assert_eq!(all(b"one\n", 2), [r#"Whole("one")"#]);
        assert!(all(b"", 2).is_empty());
    }

    #[test]
    fn what_is_no_letter_breaks_nothing_around_it() {
        for (bytes, said) in [
            (&b"a\xffb"[..], "a?b"),
            (b"\xe2\x82\"", "??\""),
            (b"\xe2\x82", "??"),
            (b"\xc3\xa9\xc3", "é?"),
            (b"\xff\xfe\xfd", "???"),
            (b"", ""),
        ] {
            assert_eq!(text(&mut bytes.to_vec()), said);
        }
    }

    #[test]
    fn a_line_without_an_end_takes_no_more_memory_than_the_longest_one() {
        let endless = std::io::repeat(b'a').take(2 * LONGEST as u64);
        let mut lines = Lines::new(BufReader::with_capacity(1 << 16, endless.chain(&b"\nshort\nlast"[..])));
        assert_eq!(lines.next().unwrap(), Some(Line::TooLong));
        assert_eq!(lines.line.capacity(), 0);
        assert_eq!(lines.next().unwrap(), Some(Line::Whole("short")));
        assert_eq!(lines.next().unwrap(), Some(Line::Last("last")));
        assert_eq!(lines.next().unwrap(), None);

        // The longest one is still good, and its memory goes back with the next one.
        let longest = std::io::repeat(b'a').take(LONGEST as u64);
        let mut lines = Lines::new(BufReader::with_capacity(1 << 16, longest.chain(&b"\nshort\n"[..])));
        assert!(matches!(lines.next().unwrap(), Some(Line::Whole(all)) if all.len() == LONGEST));
        assert_eq!(lines.next().unwrap(), Some(Line::Whole("short")));
        assert!(lines.line.capacity() <= KEPT);

        // Nor does one at the end that nobody has finished.
        let mut lines = Lines::new(BufReader::new(std::io::repeat(b'a').take(LONGEST as u64 + 1)));
        assert_eq!(lines.next().unwrap(), None);
    }
}
