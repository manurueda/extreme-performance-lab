//! What each sequence means. The parser cuts what a program writes into letters, controls and sequences, and here each
//! one changes the screen, goes to the terminal outside, is answered, or is counted as something that we do not do.

use super::{Color, Cursor, Pass, Role, State, Stop, cell::Attrs};
use std::fmt::Write as _;
use std::sync::Arc;
use vte::{Params, Perform};

/// The longest question of the kind DCS that goes to the terminal outside.
const LONGEST_QUESTION: usize = 4096;

/// The longest link that a cell keeps.
const LONGEST_LINK: usize = 8192;

/// A device control string that is arriving, if it is one for the terminal outside.
pub(super) struct Dcs(Vec<u8>);

/// Whether a mode is on, as DECRPM says it.
fn mode(on: bool) -> u8 {
    if on { 1 } else { 2 }
}

/// The first number of the parameter at this place, or this one if it is not there or is zero.
fn number(params: &Params, at: usize, or: u16) -> u16 {
    params.iter().nth(at).and_then(|param| param.first().copied()).filter(|number| *number != 0).unwrap_or(or)
}

/// The sequence as it was, or one that means the same.
fn control(params: &Params, intermediates: &[u8], action: char) -> Vec<u8> {
    let (private, others): (Vec<u8>, Vec<u8>) =
        intermediates.iter().copied().partition(|byte| (0x3c..=0x3f).contains(byte));
    let mut bytes = b"\x1b[".to_vec();
    bytes.extend(private);
    // One zero alone is what is there when nobody says anything.
    if !(params.len() == 1 && number(params, 0, 0) == 0) {
        let all: Vec<String> =
            params.iter().map(|param| param.iter().map(u16::to_string).collect::<Vec<_>>().join(":")).collect();
        bytes.extend(all.join(";").bytes());
    }
    bytes.extend(others);
    bytes.push(action as u8);
    bytes
}

impl State {
    /// Something that only the terminal outside can answer. It should not wait for the next frame.
    fn ask_outside(&mut self, bytes: &[u8]) {
        if !self.role.answers_all() {
            self.pass(bytes);
            self.urgent = true;
        }
    }

    fn private_mode(&mut self, number: u16, on: bool) {
        match number {
            6 => {
                self.origin = on;
                self.go_from_origin(0, 0);
            }
            7 => self.autowrap = on,
            25 => self.visible = on,
            47 | 1047 | 1049 => self.go_alternate(on),
            1048 if on => self.save(),
            1048 => self.restore(),
            2026 => {
                self.hold = on;
                self.stop = Some(if on { Stop::Hold } else { Stop::Release });
            }
            // Another number of columns, margins at the sides, and letters of any width: the screen would not be the one
            // that we have here.
            3 | 40 | 45 | 69 | 2027 => self.drop_it(&format!("mode ?{number}")),
            _ => self.pass(format!("\x1b[?{number}{}", if on { 'h' } else { 'l' }).as_bytes()),
        }
    }

    fn answer_private_mode(&mut self, number: u16) {
        let state = match number {
            6 => mode(self.origin),
            7 => mode(self.autowrap),
            25 => mode(self.visible),
            47 | 1047 | 1049 => mode(self.alternate),
            2026 => mode(self.hold),
            3 | 40 | 45 | 69 | 2027 => 0,
            _ if self.role.answers_all() => 0,
            _ => return self.ask_outside(format!("\x1b[?{number}$p").as_bytes()),
        };
        self.answer(&format!("\x1b[?{number};{state}$y"));
    }

    fn answer_status(&mut self, private: bool, what: u16) {
        match (private, what) {
            (false, 5) => self.answer("\x1b[0n"),
            (_, 6) => {
                let Cursor { row, col, .. } = self.grid.cursor;
                let row = if self.origin { row.saturating_sub(self.top) } else { row };
                let mark = if private { "?" } else { "" };
                self.answer(&format!("\x1b[{mark}{};{}R", row + 1, col + 1));
            }
            _ => self.ask_outside(format!("\x1b[{}{what}n", if private { "?" } else { "" }).as_bytes()),
        }
    }

    fn save(&mut self) {
        self.grid.saved = self.grid.cursor.clone();
    }

    fn restore(&mut self) {
        self.grid.cursor = self.grid.saved.clone();
    }

    fn region(&mut self, top: u16, bottom: u16) {
        let rows = self.grid.rows.len();
        let bottom = if bottom == 0 { rows } else { usize::from(bottom).min(rows) };
        let top = usize::from(top.max(1)) - 1;
        // A region has two lines or more.
        if top + 1 < bottom {
            (self.top, self.bottom) = (top, bottom);
            self.go_from_origin(0, 0);
        }
    }

    fn soft_reset(&mut self) {
        (self.origin, self.autowrap, self.insert, self.visible) = (false, true, false, true);
        (self.top, self.bottom) = (0, self.grid.rows.len());
        self.set = 0;
        self.grid.cursor.pen = Default::default();
        self.grid.cursor.drawing = [false; 4];
        self.grid.saved = Cursor::default();
        // What it means for the keyboard, that we do not have here.
        self.pass(b"\x1b[?1l\x1b>");
    }

    fn look(&mut self, params: &Params) {
        let mut params = params.iter();
        while let Some(param) = params.next() {
            let pen = &mut self.grid.cursor.pen;
            match *param {
                [0] => {
                    (pen.fg, pen.bg, pen.attrs) = Default::default();
                    if pen.extra.is_some() {
                        pen.change_extra(|extra| extra.underline = Color::Default);
                    }
                }
                [1] => pen.attrs.add(Attrs::BOLD),
                [2] => pen.attrs.add(Attrs::DIM),
                [3] => pen.attrs.add(Attrs::ITALIC),
                [4, kind @ 0..=5] => pen.attrs.set_underline(kind),
                [4, ..] => pen.attrs.set_underline(1),
                [5] => pen.attrs.add(Attrs::BLINK),
                [6] => pen.attrs.add(Attrs::FAST_BLINK),
                [7] => pen.attrs.add(Attrs::INVERSE),
                [8] => pen.attrs.add(Attrs::HIDDEN),
                [9] => pen.attrs.add(Attrs::STRIKE),
                [21] => pen.attrs.set_underline(2),
                [22] => pen.attrs.remove(Attrs::BOLD | Attrs::DIM),
                [23] => pen.attrs.remove(Attrs::ITALIC),
                [24] => pen.attrs.set_underline(0),
                [25] => pen.attrs.remove(Attrs::BLINK | Attrs::FAST_BLINK),
                [27] => pen.attrs.remove(Attrs::INVERSE),
                [28] => pen.attrs.remove(Attrs::HIDDEN),
                [29] => pen.attrs.remove(Attrs::STRIKE),
                [53] => pen.attrs.add(Attrs::OVERLINE),
                [55] => pen.attrs.remove(Attrs::OVERLINE),
                [n @ 30..=37] => pen.fg = Color::Named(n as u8 - 30),
                [n @ 90..=97] => pen.fg = Color::Named(n as u8 - 90 + 8),
                [39] => pen.fg = Color::Default,
                [n @ 40..=47] => pen.bg = Color::Named(n as u8 - 40),
                [n @ 100..=107] => pen.bg = Color::Named(n as u8 - 100 + 8),
                [49] => pen.bg = Color::Default,
                [59] => pen.change_extra(|extra| extra.underline = Color::Default),
                [what @ (38 | 48 | 58), ref rest @ ..] => {
                    let color = if rest.is_empty() {
                        color(&mut params.by_ref().map(|param| param[0]))
                    } else {
                        // With colons there can be a colour space between the kind and the numbers.
                        let skip = if rest.len() > 4 { 2 } else { 1 };
                        color(&mut rest.iter().take(1).chain(&rest[skip..]).copied())
                    };
                    match (color, what) {
                        (Some(color), 38) => pen.fg = color,
                        (Some(color), 48) => pen.bg = color,
                        (Some(color), _) => pen.change_extra(|extra| extra.underline = color),
                        (None, _) => {}
                    }
                }
                _ => {}
            }
        }
    }

    fn window(&mut self, params: &Params, as_it_was: &[u8]) {
        match number(params, 0, 0) {
            18 if self.role.answers_all() => {
                self.answer(&format!("\x1b[8;{};{}t", self.size.rows, self.size.cols));
            }
            // It keeps the title or brings the last one back, so the title that it has has to be the right one.
            22 | 23 => {
                self.pass_titles();
                self.pass(as_it_was);
            }
            11..=21 => self.ask_outside(as_it_was),
            _ => self.pass(as_it_was),
        }
    }

    fn link(&mut self, params: &[&[u8]]) {
        let link = params[1..].join(&b';');
        let is_none = params.len() < 3 || params[2..].iter().all(|part| part.is_empty());
        // Whoever closes the string with something strange does not get it into another one of ours.
        let is_good = link.len() <= LONGEST_LINK && !link.iter().any(u8::is_ascii_control);
        let link: Option<Arc<[u8]>> = (!is_none && is_good).then(|| link.into());
        let pen = &mut self.grid.cursor.pen;
        if pen.link() != link.as_ref() {
            pen.change_extra(|extra| extra.link = link);
        }
    }
}

/// A colour as 38, 48 and 58 say it.
fn color(numbers: &mut dyn Iterator<Item = u16>) -> Option<Color> {
    let byte = |numbers: &mut dyn Iterator<Item = u16>| u8::try_from(numbers.next()?).ok();
    match numbers.next()? {
        2 => Some(Color::Rgb(byte(numbers)?, byte(numbers)?, byte(numbers)?)),
        5 => Some(Color::Indexed(byte(numbers)?)),
        _ => None,
    }
}

impl Perform for State {
    fn print(&mut self, ch: char) {
        self.events += 1;
        self.put(ch);
        self.last = Some(ch);
    }

    fn execute(&mut self, byte: u8) {
        self.events += 1;
        match byte {
            0x07 => self.pass(b"\x07"),
            0x08 if self.grid.cursor.col > 0 => {
                self.grid.cursor.col -= 1;
                self.grid.cursor.wrap = false;
            }
            b'\t' => self.tab(),
            b'\n' | 0x0b | 0x0c => {
                self.line_feed();
                if self.newline {
                    self.grid.cursor.col = 0;
                    self.grid.cursor.wrap = false;
                }
            }
            b'\r' => {
                self.grid.cursor.col = 0;
                self.grid.cursor.wrap = false;
            }
            0x0e => self.set = 1,
            0x0f => self.set = 0,
            _ => {}
        }
    }

    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], ignore: bool, action: char) {
        self.events += 1;
        if ignore {
            return self.drop_it("a sequence with too much in it");
        }
        let first = number(params, 0, 0);
        let count = usize::from(first.max(1));
        match (intermediates, action) {
            ([], 'm') => self.look(params),
            ([], 'H' | 'f') => {
                self.go_from_origin(count - 1, usize::from(number(params, 1, 1)) - 1);
            }
            ([], 'A') => self.up(count),
            ([], 'B' | 'e') => self.down(count),
            ([], 'C' | 'a') => {
                let Cursor { row, col, .. } = self.grid.cursor;
                self.go(row, col + count);
            }
            ([], 'D') => {
                let Cursor { row, col, .. } = self.grid.cursor;
                self.go(row, col.saturating_sub(count));
            }
            ([], 'E') => {
                self.down(count);
                self.grid.cursor.col = 0;
            }
            ([], 'F') => {
                self.up(count);
                self.grid.cursor.col = 0;
            }
            ([], 'G' | '`') => self.go(self.grid.cursor.row, count - 1),
            ([], 'd') => self.go_from_origin(count - 1, self.grid.cursor.col),
            ([], 'J') => self.erase_in_screen(first),
            ([], 'K') => self.erase_in_line(first),
            ([], 'X') => {
                let col = self.grid.cursor.col;
                self.erase(col, col + count);
            }
            ([], '@') => self.insert_blanks(count),
            ([], 'P') => self.delete_cells(count),
            ([], 'L') => self.insert_lines(count),
            ([], 'M') => self.delete_lines(count),
            ([], 'S') => self.scroll_up(self.top, count, true),
            ([], 'T') => self.scroll_down(self.top, count),
            ([], 'I') => self.tabs_forward(count),
            ([], 'Z') => self.tabs_back(count),
            ([], 'b') => {
                if let Some(last) = self.last {
                    (0..count).for_each(|_| self.put(last));
                }
            }
            ([], 'g') if first == 0 => {
                let col = self.grid.cursor.col;
                self.tabs[col] = false;
            }
            ([], 'g') if first == 3 => self.tabs.fill(false),
            ([b'?'], 'W') if first == 5 => self.tabs = super::usual_tabs(self.size),
            ([], 'r') => self.region(first, number(params, 1, 0)),
            ([], 's') => self.save(),
            ([], 'u') => self.restore(),
            ([], 'h' | 'l') => {
                for param in params {
                    match param[0] {
                        4 => self.insert = action == 'h',
                        20 => self.newline = action == 'h',
                        other => self.drop_it(&format!("mode {other}")),
                    }
                }
            }
            ([b'?'], 'h' | 'l') => params.iter().for_each(|param| self.private_mode(param[0], action == 'h')),
            ([b' '], 'q') => self.style = first.min(6),
            ([b'!'], 'p') => self.soft_reset(),
            ([], 't') => self.window(params, &control(params, intermediates, action)),
            // From here on they are questions, or for the keyboard and the mouse of the terminal outside.
            ([] | [b'?'], 'n') if self.role != Role::Filter => {
                self.answer_status(!intermediates.is_empty(), first);
            }
            ([] | [b'?'], 'n') => {
                self.question = control(params, intermediates, action);
                self.stop = Some(Stop::Question);
            }
            ([b'?', b'$'], 'p') if self.role != Role::Filter => self.answer_private_mode(first),
            ([b'$'], 'p') if self.role != Role::Filter => {
                let state = match first {
                    4 => mode(self.insert),
                    20 => mode(self.newline),
                    _ => 0,
                };
                self.answer(&format!("\x1b[{first};{state}$y"));
            }
            ([], 'c') if self.role.answers_all() => self.answer("\x1b[?62;22c"),
            ([b'>'], 'c') if self.role.answers_all() => self.answer("\x1b[>1;10;0c"),
            ([] | [b'>'] | [b'='], 'c') | ([b'>'], 'q') | ([b'?'], 'u' | 'm' | 'S') | ([b'?', b'$'] | [b'$'], 'p') => {
                self.ask_outside(&control(params, intermediates, action))
            }
            ([b'>'], 'm' | 'n') | ([b'>' | b'<' | b'='], 'u') => {
                self.pass(&control(params, intermediates, action));
            }
            _ => {
                let intermediates = String::from_utf8_lossy(intermediates);
                self.drop_it(&format!("CSI {intermediates}{action}"));
            }
        }
    }

    fn esc_dispatch(&mut self, intermediates: &[u8], _ignore: bool, byte: u8) {
        self.events += 1;
        match (intermediates, byte) {
            ([], b'7') => self.save(),
            ([], b'8') => self.restore(),
            ([], b'D') => self.line_feed(),
            ([], b'E') => {
                self.line_feed();
                self.grid.cursor.col = 0;
                self.grid.cursor.wrap = false;
            }
            ([], b'H') => {
                let col = self.grid.cursor.col;
                self.tabs[col] = true;
            }
            ([], b'M') => self.reverse_line_feed(),
            ([], b'c') => self.reset(),
            ([], b'Z') if self.role.answers_all() => self.answer("\x1b[?62;22c"),
            ([], b'Z') => self.ask_outside(b"\x1b[c"),
            ([], b'n') => self.set = 2,
            ([], b'o') => self.set = 3,
            ([], b'=' | b'>') => self.pass(&[0x1b, byte]),
            ([], b'\\') => {}
            ([b'#'], b'8') => self.fill_with_e(),
            ([set @ (b'(' | b')' | b'*' | b'+')], _) => {
                self.grid.cursor.drawing[usize::from(set - b'(')] = byte == b'0';
            }
            // It is always UTF-8.
            ([b'%'], b'G') => {}
            _ => {
                let intermediates = String::from_utf8_lossy(intermediates);
                self.drop_it(&format!("ESC {intermediates}{}", char::from(byte)));
            }
        }
    }

    fn osc_dispatch(&mut self, params: &[&[u8]], _bell: bool) {
        self.events += 1;
        let Some(first) = params.first().filter(|first| !first.is_empty()) else { return };
        match *first {
            b"0" | b"1" | b"2" => self.titles[usize::from(first[0] - b'0')] = Some(params.join(&b';')),
            b"8" => self.link(params),
            // Marks of where a command begins and ends are for a line of the screen, that will be somewhere else.
            b"133" | b"633" => self.drop_it("OSC marks of a prompt"),
            b"1337"
                if params.get(1).is_some_and(|what| what.starts_with(b"File=") || what.starts_with(b"Multipart")) =>
            {
                self.drop_it("OSC 1337 pictures");
            }
            _ => {
                let mut bytes = b"\x1b]".to_vec();
                bytes.extend(params.join(&b';'));
                bytes.extend(b"\x1b\\");
                if params.last() == Some(&&b"?"[..]) {
                    self.ask_outside(&bytes);
                } else {
                    self.pass(&bytes);
                }
            }
        }
    }

    fn hook(&mut self, params: &Params, intermediates: &[u8], ignore: bool, action: char) {
        self.events += 1;
        if !ignore && matches!((intermediates, action), ([b'$' | b'+'], 'q') | ([b'+'], 'p')) {
            let mut bytes = control(params, intermediates, action);
            bytes[1] = b'P';
            self.string = Some(Dcs(bytes));
        } else {
            let mut what = String::from("DCS ");
            let _ = write!(what, "{}{action}", String::from_utf8_lossy(intermediates));
            self.drop_it(&what);
        }
    }

    fn put(&mut self, byte: u8) {
        self.events += 1;
        if let Some(Dcs(bytes)) = &mut self.string {
            bytes.push(byte);
            if bytes.len() > LONGEST_QUESTION {
                self.string = None;
                self.drop_it("a DCS question that is too long");
            }
        }
    }

    fn unhook(&mut self) {
        self.events += 1;
        if let Some(Dcs(mut bytes)) = self.string.take() {
            bytes.extend(b"\x1b\\");
            self.ask_outside(&bytes);
        }
    }

    fn terminated(&self) -> bool {
        self.stop.is_some()
    }
}

/// The numbers that say this colour, from 30 for text and from 40 for the background.
pub(crate) fn color_numbers(color: Color, base: u16) -> String {
    match color {
        Color::Default => (base + 9).to_string(),
        Color::Named(n @ 0..=7) => (base + u16::from(n)).to_string(),
        Color::Named(n) => (base + 60 + u16::from(n) - 8).to_string(),
        Color::Indexed(n) => format!("{};5;{n}", base + 8),
        Color::Rgb(r, g, b) => format!("{};2;{r};{g};{b}", base + 8),
    }
}

impl Pass {
    /// What the terminal outside understands.
    pub(crate) fn bytes(&self) -> &[u8] {
        match self {
            Self::Bytes(bytes) => bytes,
            Self::Alternate(true) => b"\x1b[?1049h",
            Self::Alternate(false) => b"\x1b[?1049l",
            Self::Reset => b"\x1bc",
        }
    }
}
