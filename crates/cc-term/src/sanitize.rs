//! Takes what a recording says out of it, and leaves how it is.
//!
//! Every letter and every number is replaced by another one that takes the same cells and the same bytes. Colours, times,
//! sizes, spaces, lines and signs stay, and so a terminal works as much with one as with the other.
//!
//! The same word is replaced by the same letters in all the recording, because a program that draws the same line again
//! has to go on doing it. What a word is replaced by depends on a key that is made each time and that nobody keeps. So
//! from the result one can see which words are the same, how long they are and where they are, and not what they are.
//! If a very common word can be guessed from that, it says nothing about the others.

use crate::pieces::{Piece, pieces};
use crate::recording::{Moment, Origin, Recording, What};
use lab_core::private::Sealer;
use std::collections::HashMap;
use std::io::{self, Read};
use unicode_width::UnicodeWidthChar;

/// What is between two strings that we remember. After this many, we begin again, and only lose time.
const MOST_WORDS: usize = 1 << 16;

/// Replaces letters with a key.
pub struct Sanitizer {
    sealer: Sealer,
    words: HashMap<String, String>,
}

impl Sanitizer {
    /// With a new key, that is lost with it.
    pub fn new() -> io::Result<Self> {
        let mut key = [0; 32];
        std::fs::File::open("/dev/urandom")?.read_exact(&mut key)?;
        Ok(Self::with_key(key))
    }

    fn with_key(key: [u8; 32]) -> Self {
        Self { sealer: Sealer::new(key), words: HashMap::new() }
    }

    /// The same recording with other letters.
    pub fn recording(&mut self, recording: &Recording) -> Recording {
        // A sequence or a word can be cut between two moments, so all are looked at together, and cut again at the same
        // bytes.
        let output = self.text(&recording.text());
        let typed: String = recording.moments.iter().filter_map(|moment| typed(&moment.what)).collect();
        let typed_again = self.text(&typed);
        let (mut output, mut typed_again) = (output.as_str(), typed_again.as_str());
        let cut = |rest: &mut &str, length: usize| {
            let (first, others) = rest.split_at(length);
            *rest = others;
            first.to_owned()
        };
        let moments = recording
            .moments
            .iter()
            .map(|moment| Moment {
                at: moment.at,
                what: match &moment.what {
                    What::Output(text) => What::Output(cut(&mut output, text.len())),
                    What::Input(text) => What::Input(cut(&mut typed_again, text.len())),
                    What::Marker(text) => What::Marker(self.words(text)),
                    What::Resize(size) => What::Resize(*size),
                },
            })
            .collect();
        Recording { size: recording.size, origin: Some(Origin::Replaced), moments }
    }

    /// What a program writes, with other letters and the same sequences.
    pub fn text(&mut self, text: &str) -> String {
        let mut again = String::with_capacity(text.len());
        for piece in pieces(text) {
            let range = piece.range();
            match piece {
                Piece::Text(range) => again.push_str(&self.words(&text[range])),
                Piece::String(all, inside) => {
                    again.push_str(&text[all.start..inside.start]);
                    let is_osc = text[all.clone()].starts_with("\x1b]");
                    again.push_str(&self.string(&text[inside.clone()], is_osc));
                    again.push_str(&text[inside.end..all.end]);
                }
                // Their numbers are places and colours.
                Piece::Csi(_) | Piece::Control(_) | Piece::Escape(_) => again.push_str(&text[range]),
            }
        }
        debug_assert_eq!(again.len(), text.len());
        again
    }

    /// What is inside of a string. Colours stay, because they are part of how it looks.
    fn string(&mut self, inside: &str, is_osc: bool) -> String {
        if !is_osc {
            return self.words(inside);
        }
        let (number, rest) = inside.split_at(inside.find(';').unwrap_or(inside.len()));
        let keeps_all = match number {
            "4" | "5" | "10" | "11" | "12" | "13" | "14" | "17" | "19" | "104" | "105" | "110" | "111" | "112" => {
                rest.split(';').all(is_color)
            }
            // How far something is: `9;4;state;percent`.
            "9" => rest.starts_with(";4;") && rest.bytes().all(|byte| byte.is_ascii_digit() || byte == b';'),
            _ => false,
        };
        let is_number = !number.is_empty() && number.len() <= 4 && number.bytes().all(|byte| byte.is_ascii_digit());
        match (keeps_all, is_number) {
            (true, _) => inside.to_owned(),
            (false, true) => number.to_owned() + &self.words(rest),
            (false, false) => self.words(inside),
        }
    }

    /// Text for people, with every word replaced.
    fn words(&mut self, text: &str) -> String {
        let mut again = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(start) = rest.find(char::is_alphanumeric) {
            again.push_str(&rest[..start]);
            let word = &rest[start..];
            let end = word.find(|letter: char| !letter.is_alphanumeric()).unwrap_or(word.len());
            again.push_str(&self.word(&word[..end]));
            rest = &word[end..];
        }
        again + rest
    }

    fn word(&mut self, word: &str) -> String {
        if let Some(known) = self.words.get(word) {
            return known.clone();
        }
        let mut numbers = Numbers { sealer: &self.sealer, word, round: 0, ready: Vec::new() };
        let again: String = word.chars().map(|letter| replace(letter, &mut numbers)).collect();
        if self.words.len() >= MOST_WORDS {
            self.words.clear();
        }
        self.words.insert(word.to_owned(), again.clone());
        again
    }
}

fn typed(what: &What) -> Option<&str> {
    match what {
        What::Input(text) => Some(text),
        _ => None,
    }
}

/// A colour as X11 writes it, a number of one, a question about it, or nothing.
fn is_color(text: &str) -> bool {
    let hexadecimal = |text: &str| text.len() <= 12 && text.bytes().all(|byte| byte.is_ascii_hexdigit());
    text == "?"
        || (text.len() <= 3 && text.bytes().all(|byte| byte.is_ascii_digit()))
        || text.strip_prefix('#').is_some_and(hexadecimal)
        || ["rgb:", "rgba:"]
            .iter()
            .any(|start| text.strip_prefix(start).is_some_and(|rest| rest.split('/').all(hexadecimal)))
}

/// Numbers that only depend on a word and on the key, as many as it has letters.
struct Numbers<'a> {
    sealer: &'a Sealer,
    word: &'a str,
    round: u32,
    ready: Vec<u16>,
}

impl Numbers<'_> {
    fn below(&mut self, end: u32) -> u32 {
        if self.ready.is_empty() {
            let print = self.sealer.fingerprint(format!("{}\0{}", self.round, self.word).as_bytes());
            self.round += 1;
            // Four digits each: 65,536 of them, so that no letter comes much more often than the others.
            self.ready = (0..print.len() / 4)
                .filter_map(|at| u16::from_str_radix(&print[at * 4..at * 4 + 4], 16).ok())
                .collect();
        }
        u32::from(self.ready.pop().unwrap_or(0)) % end
    }
}

/// Another letter of the same kind, with the same bytes and in the same cells.
fn replace(letter: char, numbers: &mut Numbers<'_>) -> char {
    // From these on, there are so many that are all alike in that.
    let (first, count) = match (letter.len_utf8(), letter.width()) {
        (1, _) if letter.is_ascii_digit() => (u32::from('0'), 10),
        (1, _) if letter.is_ascii_uppercase() => (u32::from('A'), 26),
        (1, _) => (u32::from('a'), 26),
        // Letters with accents: those of Latin Extended-A.
        (2, Some(1)) => (0x100, 0x30),
        (3, Some(1)) => (0x1e00, 0x90),
        (3, Some(2)) => (0x4e00, 0x5000),
        (4, Some(1)) => (0x1d400, 0x50),
        (4, Some(2)) => (0x20000, 0x8000),
        // It takes no cell of its own, so it goes over another one. Not to leave it as it was, all are the same.
        (2, _) => (0x301, 1),
        (3, _) => (0x20d0, 1),
        _ => (0xe0100, 1),
    };
    char::from_u32(first + numbers.below(count)).unwrap_or(letter)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Size;
    use crate::screen::Screen;
    use std::time::Duration;

    fn ours() -> Sanitizer {
        Sanitizer::with_key([7; 32])
    }

    fn moment(at: u64, text: &str) -> Moment {
        Moment { at: Duration::from_millis(at), what: What::Output(text.into()) }
    }

    #[test]
    fn nothing_that_it_said_is_left_and_everything_looks_the_same() {
        let secret = "Password: hunter2 at /srv/projects/Zanahoria für 漢字 user@example.com ½ Ωmega";
        let before = format!(
            "\x1b[1;31m{secret}\x1b[m\r\n\x1b]0;Zanahoria\x07\x1b]8;id=Zanahoria;https://example.com/Zanahoria\x1b\\link\x1b]8;;\x1b\\├── {secret}\x1b_GZanahoria\x1b\\"
        );
        let after = ours().text(&before);
        assert_eq!(after.len(), before.len());
        for word in ["Password", "hunter2", "Zanahoria", "example", "漢字", "projects", "mega", "user", "½"] {
            assert!(!after.contains(word), "{word}: {after:?}");
        }
        let shape = |text: &str| {
            let mut screen = Screen::new(Size::new(60, 6));
            screen.feed(text.as_bytes());
            let cells: Vec<_> = (0..6).flat_map(|row| screen.line(row).to_vec()).collect();
            let look = cells
                .iter()
                .map(|cell| (cell.fg, cell.attrs, cell.wide, cell.ch.is_alphanumeric(), cell.link().is_some()));
            (look.collect::<Vec<_>>(), screen.cursor())
        };
        assert_eq!(shape(&before), shape(&after));
        assert!(after.starts_with("\x1b[1;31m"));
        assert!(after.contains("├── "));
    }

    #[test]
    fn a_word_is_always_the_same_and_only_with_the_same_key() {
        let after = ours().text("again again. AGAIN");
        let words: Vec<&str> = after.split([' ', '.']).filter(|word| !word.is_empty()).collect();
        assert_eq!(words[0], words[1]);
        assert_ne!(words[0].to_uppercase(), words[2]);
        assert_ne!(after, Sanitizer::with_key([8; 32]).text("again again. AGAIN"));
        assert_ne!(Sanitizer::new().unwrap().text("consectetur"), Sanitizer::new().unwrap().text("consectetur"));
        let long = "x".repeat(500);
        let after = ours().text(&long);
        assert!(after.bytes().collect::<std::collections::BTreeSet<_>>().len() > 20, "{after}");
    }

    #[test]
    fn a_word_or_a_sequence_that_is_cut_between_two_moments_is_not_left_out() {
        let recording = Recording {
            size: Size::USUAL,
            origin: Some(Origin::AsItWas),
            moments: vec![
                moment(1, "hun"),
                Moment { at: Duration::from_millis(2), what: What::Input("hunter2".into()) },
                moment(3, "ter2 \x1b[3"),
                moment(4, "1mred\x1b]0;hun"),
                moment(5, "ter2\x07"),
                Moment { at: Duration::from_millis(6), what: What::Marker("hunter2".into()) },
            ],
        };
        let after = ours().recording(&recording);
        assert_eq!(after.origin, Some(Origin::Replaced));
        assert_eq!(after.moments.len(), 6);
        let word = ours().text("hunter2");
        let text = after.text();
        assert!(text.starts_with(&format!("{word} \x1b[31m")), "{text:?} {word}");
        assert!(text.ends_with(&format!("\x1b]0;{word}\x07")), "{text:?} {word}");
        assert_eq!(after.moments[1].what, What::Input(word.clone()));
        assert_eq!(after.moments[5].what, What::Marker(word));
        for (one, other) in recording.moments.iter().zip(&after.moments) {
            assert_eq!(one.at, other.at);
        }
        assert_eq!(after.output().map(|(_, text)| text.len()).collect::<Vec<_>>(), [3, 8, 12, 5]);
    }

    #[test]
    fn colours_stay_but_only_if_they_are_colours() {
        for same in ["\x1b]11;rgb:1e1e/1e1e/2e2e\x07", "\x1b]4;1;#ff0000;2;?\x07", "\x1b]104\x07", "\x1b]9;4;1;50\x07"]
        {
            assert_eq!(ours().text(same), same);
        }
        for text in ["\x1b]11;hunter\x07", "\x1b]9;hunter is done\x07", "\x1b]4;1;hunter\x07", "\x1b]hunter\x07"] {
            assert!(!ours().text(text).contains("hunter"));
        }
    }
}
