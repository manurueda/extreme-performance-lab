//! What the terminal has in the end has to be what it would have without us. Who says what a terminal does is not only our
//! own [`Screen`], but the one of Alacritty too, that nobody here wrote.

use super::*;
use crate::rng::Rng;
use alacritty_terminal::event::VoidListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::{Config, Term, TermMode, cell::Flags};
use alacritty_terminal::vte::ansi::{Color as TheirColor, NamedColor, Processor};
use std::fmt::Write as _;

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.rows.into()
    }
    fn screen_lines(&self) -> usize {
        self.rows.into()
    }
    fn columns(&self) -> usize {
        self.cols.into()
    }
}

struct Alacritty {
    term: Term<VoidListener>,
    parser: Processor,
}

/// How a cell looks, for whoever looks at it.
#[derive(Debug, Clone, PartialEq, Default)]
struct Look {
    ch: char,
    fg: Color,
    bg: Color,
    attrs: u16,
    wide: Wide,
    marks: String,
    underline: Color,
    link: Option<String>,
}

impl Look {
    /// Without what is not seen.
    fn seen(self) -> Self {
        let cell = Cell { ch: self.ch, attrs: Attrs(self.attrs), wide: self.wide, ..Cell::default() };
        if cell.is_plain_space() && self.marks.is_empty() {
            return Self { ch: ' ', bg: self.bg, link: self.link, ..Self::default() };
        }
        self
    }

    fn of(cell: &Cell) -> Self {
        // Alacritty does not keep these, so they are looked at in tests of their own.
        let ignored = Attrs::BLINK | Attrs::FAST_BLINK | Attrs::OVERLINE;
        Self {
            ch: cell.ch,
            fg: cell.fg,
            bg: cell.bg,
            attrs: cell.attrs.0 & !ignored,
            wide: cell.wide,
            marks: cell.marks().to_owned(),
            underline: cell.underline_color(),
            link: cell.link().map(|link| {
                let link = String::from_utf8_lossy(link).into_owned();
                link.split_once(';').map(|(_, uri)| uri.to_owned()).unwrap_or(link)
            }),
        }
        .seen()
    }
}

impl Alacritty {
    fn new(size: Size) -> Self {
        Self { term: Term::new(Config::default(), &size, VoidListener), parser: Processor::new() }
    }

    fn feed(&mut self, bytes: &[u8]) {
        self.parser.advance(&mut self.term, bytes);
    }

    fn line(&self, line: i32) -> Vec<Look> {
        let color = |color: TheirColor| match color {
            TheirColor::Named(NamedColor::Foreground | NamedColor::Background) => Color::Default,
            TheirColor::Named(name) => Color::Named(name as usize as u8),
            TheirColor::Indexed(n) => Color::Indexed(n),
            TheirColor::Spec(rgb) => Color::Rgb(rgb.r, rgb.g, rgb.b),
        };
        let row = &self.term.grid()[Line(line)];
        let cells = (0..self.term.columns()).map(|col| {
            let cell = &row[Column(col)];
            let bits = [
                (Flags::UNDERLINE, 1),
                (Flags::DOUBLE_UNDERLINE, 2),
                (Flags::UNDERCURL, 3),
                (Flags::DOTTED_UNDERLINE, 4),
                (Flags::DASHED_UNDERLINE, 5),
                (Flags::BOLD, Attrs::BOLD),
                (Flags::DIM, Attrs::DIM),
                (Flags::ITALIC, Attrs::ITALIC),
                (Flags::INVERSE, Attrs::INVERSE),
                (Flags::HIDDEN, Attrs::HIDDEN),
                (Flags::STRIKEOUT, Attrs::STRIKE),
            ];
            let wide = if cell.flags.contains(Flags::WIDE_CHAR) {
                Wide::Lead
            } else if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                Wide::Tail
            } else {
                Wide::Single
            };
            Look {
                // It leaves the tabs in the cells, and draws nothing there.
                ch: if cell.c == '\t' { ' ' } else { cell.c },
                fg: color(cell.fg),
                bg: color(cell.bg),
                attrs: bits.iter().filter(|(flag, _)| cell.flags.contains(*flag)).map(|(_, bit)| bit).sum(),
                wide,
                marks: cell.zerowidth().unwrap_or_default().iter().collect(),
                underline: cell.underline_color().map_or(Color::Default, color),
                link: cell.hyperlink().map(|link| link.uri().to_owned()),
            }
            .seen()
        });
        cells.collect()
    }

    fn looks(&self) -> Vec<Vec<Look>> {
        (0..self.term.screen_lines() as i32).map(|line| self.line(line)).collect()
    }

    fn history(&self) -> Vec<Vec<Look>> {
        let lines = self.term.grid().total_lines() - self.term.screen_lines();
        (1..=lines as i32).rev().map(|line| self.line(-line)).collect()
    }

    fn cursor(&self) -> (usize, usize) {
        let point = self.term.grid().cursor.point;
        (point.line.0 as usize, point.column.0)
    }

    /// Whether some wide letter lost one of its halves. It leaves them like that, and no terminal can be made to show it.
    fn has_halves(&self) -> bool {
        self.looks().iter().any(|line| {
            (0..line.len()).any(|at| match line[at].wide {
                Wide::Single => false,
                Wide::Lead => line.get(at + 1).is_none_or(|next| next.wide != Wide::Tail),
                Wide::Tail => at == 0 || line[at - 1].wide != Wide::Lead,
            })
        })
    }
}

fn looks(screen: &Screen) -> Vec<Vec<Look>> {
    (0..screen.size().rows.into()).map(|row| screen.line(row).iter().map(Look::of).collect()).collect()
}

/// Gives it to a renderer, cut anywhere and at any time, and says what came out for the terminal.
fn rendered(size: Size, bytes: &[u8], options: Options, rng: &mut Rng) -> (Vec<u8>, Renderer) {
    let mut renderer = Renderer::new(size, Start::Blank, options);
    let (mut now, mut out) = (Instant::now(), Vec::new());
    let longest = *rng.pick(&[1, 7, 100, 5000]);
    let mut left = bytes;
    while !left.is_empty() {
        let (piece, rest) = left.split_at(rng.between(1, longest).min(left.len()));
        left = rest;
        renderer.feed(piece, now, &mut out);
        now += Duration::from_micros(rng.below(4000) as u64);
        if renderer.due().is_some_and(|due| due <= now) {
            renderer.draw(now, &mut out);
        }
    }
    renderer.finish(now, &mut out);
    assert_eq!(renderer.due(), None);
    (out, renderer)
}

const WORDS: [&str; 12] =
    ["a", "fn", "cargo", "error[E0308]", "  ", "    ", "├──", "✻", "0123456789", "x", "-", "consectetur"];
const WIDE: [&str; 6] = ["字", "漢字かな", "한", "🚀", "✅", "Ａ"];

/// One thing that a program does. In a `common` one, all terminals do the same.
struct Program<'a> {
    rng: &'a mut Rng,
    size: Size,
    common: bool,
    whole_region: bool,
    insert: bool,
}

impl Program<'_> {
    fn text(&mut self) -> String {
        let mut text = String::new();
        for _ in 0..self.rng.between(1, 8) {
            match self.rng.below(12) {
                0..=6 => text.push_str(self.rng.pick::<&str>(&WORDS)),
                7 | 8 if !self.insert => text.push_str(self.rng.pick::<&str>(&WIDE)),
                9 => text.push_str(self.rng.pick::<&str>(&["e\u{301}", "\u{308}", "o\u{302}\u{323}", "\u{200d}"])),
                10 => text.push('\t'),
                _ => text.push_str("\r\n"),
            }
        }
        text
    }

    fn look(&mut self) -> String {
        let mut numbers: Vec<String> = Vec::new();
        for _ in 0..self.rng.between(1, 3) {
            numbers.push(match self.rng.below(12) {
                0 | 1 => "0".into(),
                2 => self.rng.pick::<&str>(&["1", "2", "3", "7", "8", "9"]).to_string(),
                3 => self.rng.pick::<&str>(&["22", "23", "24", "27", "28", "29", "39", "49", "59"]).to_string(),
                4 => self.rng.pick::<&str>(&["4", "4:0", "4:2", "4:3", "4:4", "4:5"]).to_string(),
                5 | 6 => (self.rng.pick::<usize>(&[30, 40, 90, 100]) + self.rng.below(8)).to_string(),
                7 => format!("{};5;{}", self.rng.pick(&[38, 48, 58]), self.rng.below(256)),
                8 => format!("{}:5:{}", self.rng.pick(&[38, 48, 58]), self.rng.below(256)),
                9 => format!("{};2;{};20;30", self.rng.pick(&[38, 48, 58]), self.rng.below(256)),
                10 => format!("{}:2::{}:20:30", self.rng.pick(&[38, 48, 58]), self.rng.below(256)),
                _ if self.common => "1".into(),
                _ => self.rng.pick::<&str>(&["5", "6", "21", "25", "53", "55"]).to_string(),
            });
        }
        format!("\x1b[{}m", numbers.join(";"))
    }

    /// Where the cursor is matters for two mistakes of Alacritty 0.26.0: if there are many letters to delete, it deletes
    /// some before the cursor too, and to erase until the second line leaves the first one. And from the second half of a
    /// wide letter, it can put the first half of one next to the second half of another.
    fn next(&mut self, (row, col): (usize, usize), on_half: bool) -> String {
        let (cols, rows) = (usize::from(self.size.cols), usize::from(self.size.rows));
        let few = self.rng.between(1, 4);
        let many = self.rng.between(0, cols.max(rows) + 3);
        match self.rng.below(if self.common { 40 } else { 50 }) {
            0..=9 if self.insert => self.rng.pick::<&str>(&["a", "b", "-", "\r\n", "é"]).to_string(),
            0..=9 => self.text(),
            10..=13 => self.look(),
            14 | 15 => format!("\x1b[{};{}H", self.rng.between(0, rows + 1), self.rng.between(0, cols + 1)),
            16 if self.whole_region || !self.common => {
                format!("\x1b[{many}{}", self.rng.pick(&['A', 'B', 'E', 'F']))
            }
            16..=18 => format!("\x1b[{many}{}", self.rng.pick(&['C', 'D', 'G', 'd', 'a', '`'])),
            19 => self.rng.pick::<&str>(&["\r", "\n", "\x08", "\x1bM", "\x1bD", "\x1bE", "\x0b"]).to_string(),
            20 | 21 => format!("\x1b[{}K", self.rng.below(3)),
            22 if self.common && row == 1 => "\x1b[J".into(),
            22 => format!("\x1b[{}J", self.rng.below(4)),
            23 => format!("\x1b[{many}X"),
            24 => format!("\x1b[{many}@"),
            25 if !self.common => format!("\x1b[{many}P"),
            25 if col + 1 < cols && !on_half => format!("\x1b[{}P", self.rng.between(1, cols - 1 - col)),
            26 | 27 => format!("\x1b[{few}{}", self.rng.pick(&['L', 'M'])),
            28 => format!("\x1b[{few}{}", self.rng.pick(&['S', 'T'])),
            29 | 30 => {
                self.whole_region = self.rng.chance(40) || rows < 3;
                if self.whole_region {
                    return "\x1b[r".into();
                }
                let top = self.rng.between(1, rows - 1);
                self.whole_region = false;
                format!("\x1b[{top};{}r", self.rng.between(top + 1, rows))
            }
            31 => {
                // Alone, because what others do in this mode with the ways to move is not the same.
                let (row, col) = (self.rng.between(1, rows + 1), self.rng.between(1, cols));
                format!("\x1b[?6h\x1b[{row};{col}Hin\x1b[{row}dregion\x1b[?6l\x1b[{row};{col}H")
            }
            32 => {
                self.insert = !self.insert && self.rng.chance(50);
                // Alacritty moves halves of wide letters in this mode, so there are none.
                let mode = if self.insert { "\x1b[4h\x1b[2J" } else { "\x1b[4l" };
                mode.into()
            }
            // The other screen can have wide letters, and it moves halves of those in insert mode.
            33 if !self.insert => self.rng.pick::<&str>(&["\x1b[?1049h", "\x1b[?1049l", "\x1b[?1049l"]).to_string(),
            34 => self.rng.pick::<&str>(&["\x1b7", "\x1b8", "\x1b[s", "\x1b[u"]).to_string(),
            35 => self.rng.pick::<&str>(&["\x1b(0lqqk\x1b(B", "\x1b)0\x0ex\x0f", "\x1b(0", "\x1b(B"]).to_string(),
            36 => self.rng.pick::<&str>(&["\x1b[?7l", "\x1b[?7h", "\x1b[?7h", "\x1b[?25l", "\x1b[?25h"]).to_string(),
            37 => {
                let link = self.rng.pick::<&str>(&["https://example.com/a", "file:///b;c", ""]);
                format!("\x1b]8;;{link}\x1b\\")
            }
            38 => self.rng.pick::<&str>(&["\x1b[2I", "\x1b[Z", "\x1b[g", "\x1bH", "\x1b[3g"]).to_string(),
            39 if self.rng.chance(20) => {
                (self.whole_region, self.insert) = (true, false);
                "\x1bc".into()
            }
            39 if !self.insert => format!("{}\x1b[{few}b", self.rng.pick::<&str>(&["=", "字", "─"])),
            _ if self.common && self.insert => "a".into(),
            // From here on terminals do not agree, but we have to agree with ourselves.
            40 => self.rng.pick::<&str>(&["\x1b[?6h", "\x1b[?6l", "\x1b[20h", "\x1b[20l", "\x1b[!p"]).to_string(),
            41 => self.rng.pick::<&str>(&["\x1b#8", "\x1b[?47h", "\x1b[?1047l", "\x1b[?1048h"]).to_string(),
            42 => format!("\x1b]{};title {many}\x07", self.rng.below(3)),
            43 => self.rng.pick::<&str>(&["\x1b[?2026h", "\x1b[?2026l", "\x07", "\x1b[3 q", "\x1b[22t"]).to_string(),
            44 => self.rng.pick::<&str>(&["\x1b[6n", "\x1b[c", "\x1b]11;?\x07", "\x1b[?u", "\x1b[>1u"]).to_string(),
            45 | 46 => (0..self.rng.between(1, 9)).map(|_| self.rng.below(256) as u8 as char).collect(),
            47 => "\x1b[4h".into(),
            _ => self.text(),
        }
    }
}

fn any_size(rng: &mut Rng, least: usize) -> Size {
    Size::new(rng.between(least, 40) as u16, rng.between(least, 12) as u16)
}

fn tell(bytes: &[u8]) -> String {
    let mut text = String::new();
    let _ = write!(text, "{:?}", String::from_utf8_lossy(bytes));
    text.chars().rev().take(3000).collect::<Vec<_>>().into_iter().rev().collect()
}

#[test]
fn a_real_terminal_ends_the_same_with_us_and_without_us() {
    for seed in 0..3000 {
        let mut rng = Rng::new(seed);
        let size = any_size(&mut rng, 2);
        let (mut without, mut ours, mut bytes) = (Alacritty::new(size), Screen::new(size), Vec::new());
        let steps = rng.between(1, 120);
        let mut program = Program { rng: &mut rng, size, common: true, whole_region: true, insert: false };
        for step in 0..steps {
            let (row, col) = without.cursor();
            let on_half = without.line(row as i32)[col].wide == Wide::Tail;
            let mut piece = program.next((row, col), on_half);
            without.feed(piece.as_bytes());
            if without.has_halves() {
                without.feed(b"\x1b[2J");
                piece.push_str("\x1b[2J");
            }
            ours.feed(piece.as_bytes());
            bytes.extend(piece.as_bytes());
            // The screen that we keep is the one of a terminal, after every step.
            if looks(&ours) != without.looks() || ours.cursor() != without.cursor() {
                panic!(
                    "seed {seed} step {step} {size}: {piece:?}\nours   {:?}\ntheirs {:?}\nafter {}",
                    (ours.cursor(), first_difference(&looks(&ours), &without.looks())),
                    (without.cursor(), first_difference(&without.looks(), &looks(&ours))),
                    tell(&bytes)
                );
            }
        }
        let role = *rng.pick(&[Role::Between, Role::Filter]);
        let options = Options { frames_per_second: rng.between(1, 500) as u32, history: rng.below(50), role };
        let (out, _) = rendered(size, &bytes, options, &mut rng);
        let mut with = Alacritty::new(size);
        with.feed(&out);
        assert!(
            with.looks() == without.looks() && with.cursor() == without.cursor(),
            "seed {seed} {size}: {:?} {:?}\nis {:?}\nnot {:?}\nfrom {}\nsent {}",
            with.cursor(),
            without.cursor(),
            first_difference(&with.looks(), &without.looks()),
            first_difference(&without.looks(), &with.looks()),
            tell(&bytes),
            tell(&out)
        );
        // How it writes is ours, and the terminal is left as it was.
        let for_us = TermMode::INSERT | TermMode::LINE_WRAP | TermMode::ORIGIN;
        let modes = |term: &Alacritty| *term.term.mode() - for_us;
        assert_eq!(modes(&with), modes(&without), "seed {seed}: {}", tell(&bytes));
    }
}

fn first_difference(one: &[Vec<Look>], other: &[Vec<Look>]) -> Option<(usize, usize, Look)> {
    one.iter().zip(other).enumerate().find_map(|(row, (one, other))| {
        let col = one.iter().zip(other).position(|(one, other)| one != other)?;
        Some((row, col, one[col].clone()))
    })
}

#[test]
fn whatever_a_program_writes_our_own_screen_ends_the_same() {
    for seed in 0..4000 {
        let mut rng = Rng::new(seed + 1_000_000);
        let size = any_size(&mut rng, 1);
        let steps = rng.between(1, 150);
        let mut program = Program { rng: &mut rng, size, common: false, whole_region: true, insert: false };
        let mut bytes: Vec<u8> = Vec::new();
        for _ in 0..steps {
            let piece = program.next((0, 0), false);
            // Some of them are cut before their end, and then comes the next one.
            let end = if program.rng.chance(5) { program.rng.below(piece.len()) } else { piece.len() };
            bytes.extend(&piece.as_bytes()[..end]);
        }
        let mut without = Screen::new(size);
        without.feed(&bytes);
        let options = Options {
            frames_per_second: rng.between(1, 500) as u32,
            history: rng.below(50),
            role: *rng.pick(&[Role::Between, Role::Filter]),
        };
        let (out, renderer) = rendered(size, &bytes, options, &mut rng);
        let mut with = Screen::new(size);
        with.feed(&out);
        let exact = |screen: &Screen| {
            let cells = (0..usize::from(size.rows)).flat_map(|row| screen.line(row).to_vec());
            let attrs: Vec<_> = cells.map(|cell| cell.attrs.0 * u16::from(!cell.is_plain_space())).collect();
            (looks(screen), attrs, screen.cursor(), screen.cursor_is_visible(), screen.is_alternate())
        };
        assert!(
            exact(&with) == exact(&without) && looks(renderer.screen()) == looks(&without),
            "seed {seed} {size}: {:?} {:?}\nis {:?}\nnot {:?}\nfrom {}\nsent {}",
            with.cursor(),
            without.cursor(),
            first_difference(&looks(&with), &looks(&without)),
            first_difference(&looks(&without), &looks(&with)),
            tell(&bytes),
            tell(&out)
        );
    }
}

#[test]
fn lines_that_scroll_away_are_in_the_history_of_the_terminal() {
    let size = Size::new(30, 8);
    for seed in 0..100 {
        let mut rng = Rng::new(seed);
        let mut bytes = Vec::new();
        for line in 0..rng.between(1, 400) {
            bytes.extend(format!("\x1b[3{}m{line}\x1b[m {}\r\n", line % 8, rng.pick(&WORDS)).bytes());
            if rng.chance(10) {
                // A line that is drawn again and again below, as a spinner.
                bytes.extend(b"working\r\x1b[Kworking.\r\x1b[K");
            }
        }
        let mut without = Alacritty::new(size);
        without.feed(&bytes);
        let (out, renderer) = rendered(size, &bytes, Options::default(), &mut rng);
        let mut with = Alacritty::new(size);
        with.feed(&out);
        assert_eq!(renderer.lost_lines(), 0);
        assert!(with.looks() == without.looks() && with.history() == without.history(), "seed {seed}");
    }
}

#[test]
fn if_there_are_too_many_lines_the_last_ones_are_kept_and_it_says_so() {
    let size = Size::new(20, 4);
    let bytes: String = (0..100).map(|n| format!("{n}\r\n")).collect();
    let options = Options { history: 10, ..Options::default() };
    let mut renderer = Renderer::new(size, Start::Blank, options);
    let (now, mut out) = (Instant::now(), Vec::new());
    renderer.feed(bytes.as_bytes(), now, &mut out);
    renderer.finish(now, &mut out);
    assert_eq!(renderer.lost_lines(), 97 - 10);
    let mut with = Alacritty::new(size);
    with.feed(&out);
    let history: Vec<String> = with.history().iter().map(|line| line.iter().map(|look| look.ch).collect()).collect();
    assert_eq!(
        history.iter().map(|line| line.trim()).collect::<Vec<_>>(),
        (87..97).map(|n| n.to_string()).collect::<Vec<_>>()
    );
}

#[test]
fn a_spinner_costs_a_letter_and_what_undoes_itself_costs_nothing() {
    let start = Instant::now();
    let mut renderer = Renderer::new(Size::USUAL, Start::Blank, Options::default());
    let mut out = Vec::new();
    let page: String = (0..30).map(|n| format!("line {n} of what does not change\r\n")).collect();
    let frame = |letter: char| format!("\x1b[H\x1b[2J{page}{letter} Working");
    renderer.feed(frame('|').as_bytes(), start, &mut out);
    renderer.draw(start, &mut out);
    out.clear();
    renderer.feed(frame('/').as_bytes(), start, &mut out);
    renderer.draw(start, &mut out);
    let frame_marks = b"\x1b[?2026h\x1b[?2026l".len();
    assert!(out.len() < frame_marks + 20, "{}", tell(&out));
    out.clear();
    let before = renderer.counts();
    renderer.feed(b"\x1b[2J\x1b[H", start, &mut out);
    renderer.feed(frame('/').as_bytes(), start, &mut out);
    renderer.draw(start, &mut out);
    assert_eq!((tell(&out), renderer.counts().frames), (tell(b""), before.frames));
}

#[test]
fn there_are_not_more_frames_than_asked_for() {
    let start = Instant::now();
    let mut renderer =
        Renderer::new(Size::USUAL, Start::Blank, Options { frames_per_second: 30, ..Options::default() });
    let mut out = Vec::new();
    // Two seconds of a program that writes every tenth of a millisecond.
    for step in 0..20_000u32 {
        let now = start + Duration::from_micros(100) * step;
        renderer.feed(format!("\r{step}").as_bytes(), now, &mut out);
        if renderer.due().is_some_and(|due| due <= now) {
            renderer.draw(now, &mut out);
        }
    }
    let frames = renderer.counts().frames;
    assert!((55..=61).contains(&frames), "{frames}");
}

#[test]
fn the_first_letter_after_a_silence_does_not_wait_for_a_frame() {
    let start = Instant::now();
    let mut renderer = Renderer::new(Size::USUAL, Start::Blank, Options { frames_per_second: 1, ..Options::default() });
    renderer.feed(b"a", start, &mut Vec::new());
    assert_eq!(renderer.due(), Some(start + QUIET));
    renderer.draw(start + QUIET, &mut Vec::new());
    renderer.feed(b"b", start + QUIET * 2, &mut Vec::new());
    assert_eq!(renderer.due(), Some(start + QUIET + Duration::from_secs(1)));
}

#[test]
fn a_program_can_say_when_a_picture_is_whole_but_not_for_ever() {
    let start = Instant::now();
    let mut renderer = Renderer::new(Size::USUAL, Start::Blank, Options::default());
    let mut out = Vec::new();
    renderer.feed(b"\x1b[?2026hhalf", start, &mut out);
    assert!(out.is_empty());
    assert_eq!(renderer.due(), Some(start + LONGEST_HOLD));
    renderer.feed(b" whole\x1b[?2026l", start + QUIET * 9, &mut out);
    assert!(String::from_utf8_lossy(&out).contains("half whole"), "{}", tell(&out));
    assert_eq!(renderer.due(), None);
}

#[test]
fn questions_go_out_in_order_and_ours_are_answered_here() {
    let now = Instant::now();
    let mut between = Renderer::new(Size::USUAL, Start::Blank, Options::default());
    let mut out = Vec::new();
    between.feed(b"abc\x1b[6n\x1b]11;?\x07\x1b[c\x1b[?1004h", now, &mut out);
    assert_eq!(between.take_answers(), b"\x1b[1;4R");
    assert_eq!(between.due(), Some(now), "a question does not wait");
    between.draw(now, &mut out);
    assert!(String::from_utf8_lossy(&out).contains("\x1b]11;?\x1b\\\x1b[c\x1b[?1004h"), "{}", tell(&out));

    // Without a way back, it is asked when the terminal has drawn exactly what is before the question.
    let mut filter = Renderer::new(Size::USUAL, Start::Blank, Options { role: Role::Filter, ..Options::default() });
    let mut out = Vec::new();
    filter.feed(b"abc\x1b[6ndef", now, &mut out);
    let mut terminal = Screen::new(Size::USUAL);
    terminal.feed(&out);
    assert_eq!((terminal.text().as_str(), terminal.take_answers()), ("abc", b"\x1b[1;4R".to_vec()));
}

#[test]
fn what_was_in_the_terminal_before_us_stays() {
    let size = Size::new(12, 5);
    let mut without = Alacritty::new(size);
    without.feed(b"$ old\r\n$ older\r\n");
    let mut with = Alacritty::new(size);
    with.feed(b"$ old\r\n$ older\r\n");
    let program = b"one\r\ntwo\r\nthree\r\nfour\r\n\x1b[Hx";
    let (now, mut out) = (Instant::now(), Vec::new());
    let mut renderer = Renderer::new(size, Start::Below(2), Options::default());
    renderer.feed(program, now, &mut out);
    renderer.finish(now, &mut out);
    without.feed(program);
    with.feed(&out);
    assert_eq!(first_difference(&with.looks(), &without.looks()), None, "{}", tell(&out));
    assert_eq!(with.history(), without.history());
}

#[test]
fn after_a_new_size_everything_is_drawn_again() {
    for seed in 0..300 {
        let mut rng = Rng::new(seed);
        let sizes = [any_size(&mut rng, 2), any_size(&mut rng, 2)];
        let (now, mut out) = (Instant::now(), Vec::new());
        let mut renderer = Renderer::new(sizes[0], Start::Clean, Options::default());
        let mut terminal = Screen::new(sizes[0]);
        terminal.feed(b"rubbish");
        for size in sizes {
            renderer.resize(size, now);
            terminal.resize(size);
            let mut program = Program { rng: &mut rng, size, common: true, whole_region: true, insert: false };
            for _ in 0..30 {
                let piece = program.next((0, 0), false);
                renderer.feed(piece.as_bytes(), now, &mut out);
            }
            renderer.draw(now, &mut out);
            terminal.feed(&std::mem::take(&mut out));
            assert_eq!(first_difference(&looks(&terminal), &looks(renderer.screen())), None, "seed {seed}");
            assert_eq!(terminal.cursor(), renderer.screen().cursor());
        }
    }
}

#[test]
fn only_the_last_title_is_sent_and_what_restores_them_comes_in_order() {
    let now = Instant::now();
    let mut renderer = Renderer::new(Size::USUAL, Start::Blank, Options::default());
    let mut out = Vec::new();
    renderer.feed(b"\x1b]0;one\x07\x1b]0;two\x07\x1b[22;0t\x1b]0;three\x07\x1b]0;four\x07", now, &mut out);
    renderer.draw(now, &mut out);
    let text = String::from_utf8(out).unwrap();
    assert_eq!(text, "\x1b]0;two\x1b\\\x1b[22;0t\x1b]0;four\x1b\\");
}
