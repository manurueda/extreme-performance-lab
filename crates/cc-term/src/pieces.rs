//! Cuts what a program writes into text and sequences without saying what they mean, and without losing a byte.
//!
//! It is for whoever changes a recording. For whoever wants to know what is on the screen there is [`crate::screen`].

use std::ops::Range;

/// A part of what a program writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    /// Letters, for people.
    Text(Range<usize>),
    /// One control letter, such as a new line.
    Control(Range<usize>),
    /// A sequence that begins with ESC and is not one of the others.
    Escape(Range<usize>),
    /// A control sequence, `ESC [ … letter`.
    Csi(Range<usize>),
    /// A string: a title, a link, a picture. The second one is what is inside of it.
    String(Range<usize>, Range<usize>),
}

impl Piece {
    /// Where all of it is.
    pub fn range(&self) -> Range<usize> {
        match self {
            Self::Text(all) | Self::Control(all) | Self::Escape(all) | Self::Csi(all) | Self::String(all, _) => {
                all.clone()
            }
        }
    }
}

/// All the pieces of this text, one after another. The last one can be a sequence that was cut.
pub fn pieces(text: &str) -> impl Iterator<Item = Piece> + '_ {
    let mut at = 0;
    std::iter::from_fn(move || {
        let piece = next(text.as_bytes(), at)?;
        at = piece.range().end;
        Some(piece)
    })
}

fn next(bytes: &[u8], start: usize) -> Option<Piece> {
    let first = *bytes.get(start)?;
    // Where the first byte is that this says yes to, from here.
    let find = |from: usize, is: &dyn Fn(u8) -> bool| {
        bytes[from..].iter().position(|byte| is(*byte)).map_or(bytes.len(), |more| from + more)
    };
    let is_control = |byte: u8| byte < 0x20 || byte == 0x7f;
    if first != 0x1b {
        return Some(if is_control(first) {
            Piece::Control(start..start + 1)
        } else {
            Piece::Text(start..find(start, &is_control))
        });
    }
    let after = start + 1;
    match bytes.get(after) {
        None => Some(Piece::Escape(start..after)),
        Some(b'[') => {
            // A letter ends it. Another ESC or something that is not ASCII breaks it, and begins the next piece.
            let end = find(after + 1, &|byte| (0x40..=0x7e).contains(&byte) || byte == 0x1b || byte >= 0x80);
            let is_whole = bytes.get(end).is_some_and(|byte| (0x40..=0x7e).contains(byte));
            Some(Piece::Csi(start..end + usize::from(is_whole)))
        }
        Some(kind @ (b']' | b'P' | b'_' | b'^' | b'X')) => {
            let inside = after + 1;
            // Only OSC ends with a bell. CAN and SUB break all of them.
            let bell = *kind == b']';
            let end = find(inside, &|byte| matches!(byte, 0x1b | 0x18 | 0x1a) || (bell && byte == 0x07));
            let length = match (bytes.get(end), bytes.get(end + 1)) {
                (Some(0x1b), Some(b'\\')) => 2,
                (Some(0x07), _) => 1,
                _ => 0,
            };
            Some(Piece::String(start..end + length, inside..end))
        }
        Some(_) => {
            let last = find(after, &|byte| !(0x20..=0x2f).contains(&byte));
            // What cannot be a part of it is not taken, so that no letter is cut.
            let is_whole = bytes.get(last).is_some_and(|byte| (0x30..=0x7e).contains(byte));
            Some(Piece::Escape(start..last + usize::from(is_whole)))
        }
    }
}

/// Whether the terminal would answer to this. Whoever replays a recording does not want answers to old questions.
pub fn is_question(text: &str, piece: &Piece) -> bool {
    match piece {
        Piece::Csi(range) => {
            let inside = &text[range.clone()][2..];
            let Some(last) = inside.chars().last() else { return false };
            let numbers = &inside[..inside.len() - last.len_utf8()];
            match last {
                'c' | 'n' | 'x' => !numbers.starts_with('>') || last == 'c',
                'p' => numbers.ends_with('$'),
                'q' => numbers.starts_with('>'),
                'u' => numbers.starts_with('?'),
                'S' | 'm' => numbers.starts_with('?'),
                't' => numbers
                    .split(';')
                    .next()
                    .and_then(|first| first.parse().ok())
                    .is_some_and(|n: u32| (11..=21).contains(&n)),
                _ => false,
            }
        }
        Piece::String(range, inside) => {
            let (all, inside) = (&text[range.clone()], &text[inside.clone()]);
            match all.as_bytes()[1] {
                b']' => inside.split(';').any(|part| part == "?"),
                b'P' => inside.starts_with("$q") || inside.starts_with("+q") || inside.starts_with("+p"),
                // Pictures answer whether they arrived.
                b'_' => true,
                _ => false,
            }
        }
        Piece::Escape(range) => &text[range.clone()] == "\x1bZ",
        Piece::Text(_) | Piece::Control(_) => false,
    }
}

/// The same text without what asks the terminal for something.
pub fn without_questions(text: &str) -> String {
    pieces(text).filter(|piece| !is_question(text, piece)).map(|piece| &text[piece.range()]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;

    #[test]
    fn each_piece_is_what_it_is() {
        let text = "a字\r\x1b[1;31mb\x1b]0;title\x07\x1b]8;;x\x1b\\\x1b(0\x1b7\x1b[2\x1b[Kz\x1bPq#\x18.\x1b字";
        let found: Vec<(&str, &str)> = pieces(text)
            .map(|piece| {
                let kind = match piece {
                    Piece::Text(_) => "text",
                    Piece::Control(_) => "control",
                    Piece::Escape(_) => "escape",
                    Piece::Csi(_) => "csi",
                    Piece::String(..) => "string",
                };
                (kind, &text[piece.range()])
            })
            .collect();
        let expected = [
            ("text", "a字"),
            ("control", "\r"),
            ("csi", "\x1b[1;31m"),
            ("text", "b"),
            ("string", "\x1b]0;title\x07"),
            ("string", "\x1b]8;;x\x1b\\"),
            ("escape", "\x1b(0"),
            ("escape", "\x1b7"),
            ("csi", "\x1b[2"),
            ("csi", "\x1b[K"),
            ("text", "z"),
            ("string", "\x1bPq#"),
            ("control", "\x18"),
            ("text", "."),
            ("escape", "\x1b"),
            ("text", "字"),
        ];
        assert_eq!(found, expected);
    }

    #[test]
    fn no_byte_is_lost_and_no_letter_is_cut() {
        let letters =
            ["\x1b", "[", "]", "P", "字", "é", ";", "?", "\\", "\x07", "\x18", "m", "0", " ", "(", "\x7f", "\n"];
        let mut rng = Rng::new(3);
        for _ in 0..5000 {
            let text: String = (0..rng.between(0, 20)).map(|_| *rng.pick(&letters)).collect();
            let again: String = pieces(&text).map(|piece| text[piece.range()].to_owned()).collect();
            assert_eq!(again, text);
            without_questions(&text);
        }
    }

    #[test]
    fn questions_go_and_the_rest_stays() {
        let questions =
            "\x1b[6n\x1b[c\x1b[>c\x1b[?2026$p\x1b]11;?\x07\x1b]4;1;?\x1b\\\x1bP$qm\x1b\\\x1b[?u\x1b[>q\x1b[18t\x1b[>0q";
        let rest = "a\x1b[m\x1b[>1u\x1b]0;what?\x07\x1b[2 q\x1b[22;0t\x1b[>4;2m\x1b[?25hb";
        assert_eq!(without_questions(&format!("{questions}{rest}{questions}")), rest);
    }
}
