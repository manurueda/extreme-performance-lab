//! A light renderer: between a program and a terminal, it keeps what the program draws and gives the terminal only what
//! changed, so many times a second at most.
//!
//! What a program does in one of these moments and undoes before the next one is never sent. What is sent is worked out
//! from two screens: the one that the program has made ([`Screen`]), and the one that the terminal has after everything
//! that we sent. When it is done, both are the same.
//!
//! Lines that scroll away are not only for the screen, because the terminal keeps them to go back. They are sent too, in
//! order, up to a limit.

use crate::Size;
use crate::screen::{Attrs, Cell, Color, FOREIGN, Pass, Role, Screen, Stop, Wide, color_numbers, split_at};
use std::io::Write as _;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long a program can ask us to show nothing (mode 2026). Alacritty and others wait the same.
const LONGEST_HOLD: Duration = Duration::from_millis(150);

/// A program writes one picture in several pieces. We wait this long for the next one before we draw.
const QUIET: Duration = Duration::from_millis(1);

/// But not longer than this if they do not stop coming.
const NOT_QUIET: Duration = Duration::from_millis(5);

/// What has fewer bytes than this arrives at the terminal in one piece, so nobody has to say where it begins and ends.
const SMALL: usize = 256;

/// How it draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    /// The most times that it draws in a second. A question of the program that only the terminal can answer does not wait.
    pub frames_per_second: u32,
    /// How many lines that scroll away between two drawings are sent to the history of the terminal. If there are more,
    /// the last ones are.
    pub history: usize,
    /// Who answers the questions of the program.
    pub role: Role,
}

impl Default for Options {
    fn default() -> Self {
        Self { frames_per_second: 60, history: 10_000, role: Role::Between }
    }
}

/// How the terminal is when we start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    /// Empty, with the cursor in the first cell. Nobody has to clean it.
    Blank,
    /// We do not know, so we clean it.
    Clean,
    /// It has something that is not ours, and the cursor is at the beginning of this line, from zero.
    Below(usize),
}

/// What it has done.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    /// Bytes of the program.
    pub bytes_in: u64,
    /// Bytes for the terminal.
    pub bytes_out: u64,
    /// How many times it drew something.
    pub frames: u64,
}

/// What the terminal has in one of its two screens, after what we sent.
struct Front {
    rows: Vec<Vec<Cell>>,
    /// We do not know what it has. It has to be cleaned before drawing in it.
    unknown: bool,
}

impl Front {
    fn blank(size: Size) -> Self {
        Self { rows: vec![vec![Cell::default(); size.cols.into()]; size.rows.into()], unknown: false }
    }
}

/// How the next letter looks in the terminal.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Pen {
    fg: Color,
    bg: Color,
    attrs: Attrs,
    underline: Color,
    link: Option<Arc<[u8]>>,
}

impl Pen {
    fn of(cell: &Cell) -> Self {
        Self {
            fg: cell.fg,
            bg: cell.bg,
            attrs: cell.attrs,
            underline: cell.underline_color(),
            link: cell.link().cloned(),
        }
    }
}

/// Writes sequences for the terminal, and remembers how it is after them.
struct Outside {
    size: Size,
    /// Where the cursor is. In the column after the last one, it has just written there. Nothing: we do not know.
    cursor: Option<(usize, usize)>,
    /// It is in that line, but maybe not in that column.
    unsure: bool,
    /// Nothing: we do not know.
    pen: Option<Pen>,
    visible: bool,
    style: u16,
}

/// See the [module](self).
pub struct Renderer {
    screen: Screen,
    usual: Front,
    alternate: Front,
    is_alternate: bool,
    outside: Outside,
    options: Options,
    counts: Counts,
    /// When there was something new that is not drawn yet, for the first and for the last time.
    news: Option<(Instant, Instant)>,
    drawn_at: Option<Instant>,
    hold_until: Option<Instant>,
    changed: Vec<bool>,
}

impl Renderer {
    /// Between a program that has not written anything yet and a terminal of this size.
    pub fn new(size: Size, start: Start, options: Options) -> Self {
        // What we send is for somebody.
        let role = if options.role == Role::Alone { Role::Instead } else { options.role };
        let options = Options { role, ..options };
        let mut screen = Screen::with(size, options.role, options.history);
        let mut usual = Front::blank(size);
        let mut cursor = Some((0, 0));
        match start {
            Start::Blank => {}
            Start::Clean => usual.unknown = true,
            Start::Below(row) => {
                screen.state().start_below(row);
                usual.rows.iter_mut().for_each(|row| row.fill(Cell { ch: FOREIGN, ..Cell::default() }));
                cursor = None;
            }
        }
        Self {
            screen,
            usual,
            alternate: Front::blank(size),
            is_alternate: false,
            outside: Outside { size, cursor, unsure: false, pen: None, visible: true, style: 0 },
            options,
            counts: Counts::default(),
            news: None,
            drawn_at: None,
            hold_until: None,
            changed: Vec::new(),
        }
    }

    /// The screen that the program has made until now, drawn or not.
    pub fn screen(&self) -> &Screen {
        &self.screen
    }

    /// What it has done.
    pub fn counts(&self) -> Counts {
        self.counts
    }

    /// How many lines did not go to the history of the terminal, because there were too many at once.
    pub fn lost_lines(&self) -> u64 {
        self.screen.seen().lost()
    }

    /// About how much memory its screens take.
    pub fn memory_bytes(&self) -> usize {
        let front = |front: &Front| front.rows.iter().map(Vec::capacity).sum::<usize>() * size_of::<Cell>();
        self.screen.memory_bytes() + front(&self.usual) + front(&self.alternate)
    }

    /// What it answers to the program, to give to it as if somebody typed it.
    pub fn take_answers(&mut self) -> Vec<u8> {
        self.screen.take_answers()
    }

    /// Reads what the program writes. What has to go to the terminal at once is added to `out`, and the rest when
    /// [`Self::due`] says.
    pub fn feed(&mut self, mut bytes: &[u8], now: Instant, out: &mut Vec<u8>) {
        if bytes.is_empty() {
            return;
        }
        self.counts.bytes_in += bytes.len() as u64;
        while !bytes.is_empty() {
            let first = self.news.map_or(now, |(first, _)| first);
            self.news = Some((first, now));
            let read = self.screen.feed_until_stop(bytes);
            bytes = &bytes[read..];
            match self.screen.state().take_stop() {
                // A picture ends where the next one begins. A program that is always inside of one is seen like this.
                Some(Stop::Hold) => {
                    if self.hold_until.is_none() && self.next_frame(now) <= now {
                        self.draw(now, out);
                    }
                    self.hold_until.get_or_insert(now + LONGEST_HOLD);
                }
                Some(Stop::Release) => {
                    self.hold_until = None;
                    if self.next_frame(now) <= now {
                        self.draw(now, out);
                    }
                }
                Some(Stop::Question) => self.draw(now, out),
                None => {}
            }
        }
    }

    /// The soonest that it can draw again.
    fn next_frame(&self, now: Instant) -> Instant {
        let frame = Duration::from_secs(1) / self.options.frames_per_second.max(1);
        self.drawn_at.map_or(now, |last| last + frame)
    }

    /// When [`Self::draw`] has to be called. Nothing: there is nothing new.
    pub fn due(&self) -> Option<Instant> {
        let (first, last) = self.news?;
        if self.screen.seen().is_urgent() {
            return Some(last);
        }
        let quiet = (last + QUIET).min(first + NOT_QUIET);
        Some(self.hold_until.unwrap_or(quiet).max(self.next_frame(first)))
    }

    /// The terminal is larger or smaller. What it did with what it had nobody knows, so all is drawn again.
    pub fn resize(&mut self, size: Size, now: Instant) {
        if size == self.outside.size {
            return;
        }
        self.screen.resize(size);
        self.outside.size = size;
        self.outside.cursor = None;
        (self.usual, self.alternate) = (Front::blank(size), Front::blank(size));
        (self.usual.unknown, self.alternate.unknown) = (true, true);
        self.news = Some((now, now));
    }

    /// Adds to `out` what makes the terminal look like the screen of the program.
    pub fn draw(&mut self, now: Instant, out: &mut Vec<u8>) {
        self.news = None;
        self.hold_until = None;
        let begin = out.len();
        // The terminal shows all of it at once, if it knows how to.
        out.extend(b"\x1b[?2026h");
        let empty = out.len();
        self.draw_all(out);
        if out.len() == empty {
            out.truncate(begin);
            return;
        }
        if out.len() - empty > SMALL {
            out.extend(b"\x1b[?2026l");
        } else {
            out.drain(begin..empty);
        }
        self.drawn_at = Some(now);
        self.counts.frames += 1;
        self.counts.bytes_out += (out.len() - begin) as u64;
    }

    /// Draws what is left and leaves the pen as it was, for whoever writes after us.
    pub fn finish(&mut self, now: Instant, out: &mut Vec<u8>) {
        self.draw(now, out);
        let begin = out.len();
        self.outside.set_pen(&Pen::default(), out);
        self.counts.bytes_out += (out.len() - begin) as u64;
    }

    fn draw_all(&mut self, out: &mut Vec<u8>) {
        for pass in self.screen.state().take_passes() {
            if !matches!(pass, Pass::Bytes(_)) {
                // What it cleans takes the colour of the pen.
                self.outside.set_pen(&Pen::default(), out);
            }
            out.extend(pass.bytes());
            match pass {
                Pass::Bytes(_) => {}
                Pass::Alternate(alternate) => {
                    self.is_alternate = alternate;
                    if alternate {
                        self.alternate = Front::blank(self.outside.size);
                    }
                    // It keeps a cursor and a pen for each screen.
                    (self.outside.cursor, self.outside.pen) = (None, None);
                }
                Pass::Reset => {
                    (self.usual, self.alternate) = (Front::blank(self.outside.size), Front::blank(self.outside.size));
                    self.is_alternate = false;
                    self.outside = Outside {
                        size: self.outside.size,
                        cursor: Some((0, 0)),
                        unsure: false,
                        pen: Some(Pen::default()),
                        visible: true,
                        style: 0,
                    };
                }
            }
        }
        let state = self.screen.state();
        debug_assert_eq!(state.is_alternate(), self.is_alternate);
        let front = if self.is_alternate { &mut self.alternate } else { &mut self.usual };
        let outside = &mut self.outside;
        if state.take_forget_history() {
            out.extend(b"\x1b[3J");
        }
        if front.unknown {
            outside.set_pen(&Pen::default(), out);
            out.extend(b"\x1b[H\x1b[2J");
            *front = Front::blank(outside.size);
            outside.cursor = Some((0, 0));
        }

        // What scrolled away: it is drawn in the first lines, where most of it already is, and the terminal scrolls.
        let rows = front.rows.len();
        let mut moved = 0;
        let mut gone = state.take_gone();
        while !gone.is_empty() {
            let count = gone.len().min(rows);
            for (at, mut cells) in gone.drain(..count).enumerate() {
                split_at(&mut cells, outside.size.cols.into());
                cells.resize(outside.size.cols.into(), Cell::default());
                outside.draw_row(at, &cells, &mut front.rows[at], &mut self.changed, out);
            }
            outside.scroll(count, out);
            front.rows.rotate_left(count);
            front.rows[rows - count..].iter_mut().for_each(|row| row.fill(Cell::default()));
            moved += count;
        }

        for (at, row) in state.rows().iter_mut().enumerate() {
            if row.drawn != Some(at + moved) || at + moved >= rows {
                outside.draw_row(at, &row.cells, &mut front.rows[at], &mut self.changed, out);
            }
            row.drawn = Some(at);
        }

        let (visible, style) = state.cursor_look();
        let (row, col) = state.cursor();
        // Not to leave a link open for whoever writes after us.
        if outside.pen.as_ref().is_some_and(|pen| pen.link.is_some()) {
            let pen = outside.pen.clone().map(|pen| Pen { link: None, ..pen }).unwrap_or_default();
            outside.set_pen(&pen, out);
        }
        outside.go(row, col, out);
        if visible != outside.visible {
            out.extend(if visible { b"\x1b[?25h" } else { b"\x1b[?25l" });
            outside.visible = visible;
        }
        if style != outside.style {
            add(out, format_args!("\x1b[{style} q"));
            outside.style = style;
        }
        out.extend(state.take_question());
    }
}

/// Whether the terminal has to draw this cell again.
fn differs(cell: &Cell, front: &Cell) -> bool {
    if cell == front {
        return false;
    }
    if front.ch == FOREIGN {
        return true;
    }
    if cell.ch == FOREIGN {
        return !front.is_untouched();
    }
    // Where there is no letter nobody sees its colour.
    !(cell.is_plain_space() && front.is_plain_space() && cell.bg == front.bg && cell.link() == front.link())
}

/// Whether terminals do not agree about how many cells this takes: flags, families and other letters made of several, and
/// those that came to Unicode after some terminals. Whatever comes behind has to say where it goes.
fn width_is_disputed(cell: &Cell) -> bool {
    matches!(cell.ch, '\u{1f1e6}'..='\u{1f1ff}' | '\u{1f3fb}'..='\u{1f3ff}' | '\u{1fa70}'..)
        || cell.marks().chars().any(|mark| !('\u{300}'..='\u{36f}').contains(&mark))
}

impl Outside {
    /// Makes one line of the terminal look like these cells, and says so in `front`.
    fn draw_row(&mut self, row: usize, cells: &[Cell], front: &mut [Cell], changed: &mut Vec<bool>, out: &mut Vec<u8>) {
        changed.clear();
        changed.extend(cells.iter().zip(&*front).map(|(cell, front)| differs(cell, front)));
        let Some(first) = changed.iter().position(|changed| *changed) else { return };
        let last = changed.iter().rposition(|changed| *changed).unwrap_or(first);

        // To go over two or three cells costs more than to write them again.
        let mut before = first;
        for at in first + 1..=last {
            if changed[at] {
                if at - before <= 3 && cells[before..at].iter().all(|cell| cell.ch.is_ascii()) {
                    changed[before..at].fill(true);
                }
                before = at;
            }
        }
        // To write over half of a wide letter erases the other half, so both are written: of the new one and of the old.
        loop {
            let mut more = false;
            for at in 0..cells.len() {
                if !changed[at] {
                    continue;
                }
                for wide in [cells[at].wide, front[at].wide] {
                    let other = match wide {
                        Wide::Single => continue,
                        Wide::Lead => at + 1,
                        Wide::Tail => at.wrapping_sub(1),
                    };
                    if let Some(other) = changed.get_mut(other).filter(|other| !**other) {
                        *other = true;
                        more = true;
                    }
                }
            }
            if !more {
                break;
            }
        }

        // The end of the line, if nobody has written there, is erased at once.
        let empty_from = (0..cells.len())
            .rev()
            .find(|at| !(cells[*at].is_untouched() || cells[*at].ch == FOREIGN && front[*at].ch != FOREIGN))
            .map_or(0, |last| last + 1);
        let erase = changed[empty_from..].iter().filter(|changed| **changed).count() > 4;
        let end = if erase { empty_from } else { cells.len() };

        for at in 0..end {
            // The second half goes with the first one.
            if !changed[at] || cells[at].wide == Wide::Tail {
                continue;
            }
            self.go(row, at, out);
            self.write(&cells[at], out);
        }
        if erase {
            // From the first one that changed: what is before is as it should be.
            let from = (empty_from..cells.len()).find(|at| changed[*at]).unwrap_or(empty_from);
            self.go(row, from, out);
            self.set_pen(&Pen::default(), out);
            out.extend(b"\x1b[K");
        }
        for ((front, cell), _) in front.iter_mut().zip(cells).zip(&*changed).filter(|(_, changed)| **changed) {
            if cell.ch == FOREIGN {
                *front = Cell::default();
            } else {
                front.clone_from(cell);
            }
        }
    }

    fn write(&mut self, cell: &Cell, out: &mut Vec<u8>) {
        if cell.ch == FOREIGN {
            return self.write(&Cell::default(), out);
        }
        // For a space only what is seen of it matters.
        let good_enough = cell.is_plain_space()
            && self.pen.as_ref().is_some_and(|pen| {
                let as_pen = Cell { attrs: pen.attrs, ..Cell::default() };
                as_pen.is_plain_space() && pen.bg == cell.bg && pen.link.as_ref() == cell.link()
            });
        if !good_enough {
            self.set_pen_of(cell, out);
        }
        let mut bytes = [0; 4];
        out.extend(cell.ch.encode_utf8(&mut bytes).as_bytes());
        out.extend(cell.marks().as_bytes());
        let width = if cell.wide == Wide::Lead { 2 } else { 1 };
        if let Some((_, col)) = &mut self.cursor {
            *col += width;
        }
        if width_is_disputed(cell) {
            self.unsure = true;
            // Near the end of the line it may be in the next one already.
            if self.cursor.is_some_and(|(_, col)| col + 2 >= usize::from(self.size.cols)) {
                self.cursor = None;
            }
        }
    }

    /// Goes to a cell in the shortest way that we know.
    fn go(&mut self, row: usize, col: usize, out: &mut Vec<u8>) {
        match self.cursor {
            Some(here) if here == (row, col) && !self.unsure => return,
            Some((now, _)) if now == row && col == 0 => out.push(b'\r'),
            Some((now, _)) if now + 1 == row && col == 0 => out.extend(b"\r\n"),
            Some((now, _)) if now == row && self.unsure => add(out, format_args!("\x1b[{}G", col + 1)),
            Some((now, at)) if now == row && at < col => match col - at {
                1 => out.extend(b"\x1b[C"),
                count => add(out, format_args!("\x1b[{count}C")),
            },
            _ if col == 0 => add(out, format_args!("\x1b[{}H", row + 1)),
            _ => add(out, format_args!("\x1b[{};{}H", row + 1, col + 1)),
        }
        self.cursor = Some((row, col));
        self.unsure = false;
    }

    /// Moves everything up. New lines are empty.
    fn scroll(&mut self, count: usize, out: &mut Vec<u8>) {
        let last = usize::from(self.size.rows) - 1;
        self.set_pen(&Pen::default(), out);
        self.go(last, 0, out);
        out.extend(std::iter::repeat_n(b'\n', count));
    }

    fn set_pen_of(&mut self, cell: &Cell, out: &mut Vec<u8>) {
        let same = self.pen.as_ref().is_some_and(|pen| {
            pen.fg == cell.fg
                && pen.bg == cell.bg
                && pen.attrs == cell.attrs
                && pen.underline == cell.underline_color()
                && pen.link.as_ref() == cell.link()
        });
        if !same {
            self.set_pen(&Pen::of(cell), out);
        }
    }

    fn set_pen(&mut self, new: &Pen, out: &mut Vec<u8>) {
        let old = self.pen.take();
        if old.as_ref().map(|old| &old.link) != Some(&new.link) {
            // If we do not know, there is none: we close them before anything that makes us forget.
            match &new.link {
                Some(link) => {
                    out.extend(b"\x1b]8;");
                    out.extend(&**link);
                    out.extend(b"\x1b\\");
                }
                None if old.is_some() => out.extend(b"\x1b]8;;\x1b\\"),
                None => {}
            }
        }
        // What is there and should not be cannot always be taken away alone, so then it starts from nothing.
        let from = old.filter(|old| {
            old.attrs.0 & !new.attrs.0 & !Attrs::UNDERLINE == 0
                && (old.attrs.underline() == 0 || new.attrs.underline() != 0)
        });
        let start = out.len();
        out.extend(b"\x1b[");
        let begin = out.len();
        let base = from.unwrap_or_else(|| {
            out.extend(b"0;");
            Pen::default()
        });
        let added = new.attrs.0 & !base.attrs.0;
        const NUMBERS: [(u16, u8); 9] = [
            (Attrs::BOLD, 1),
            (Attrs::DIM, 2),
            (Attrs::ITALIC, 3),
            (Attrs::BLINK, 5),
            (Attrs::FAST_BLINK, 6),
            (Attrs::INVERSE, 7),
            (Attrs::HIDDEN, 8),
            (Attrs::STRIKE, 9),
            (Attrs::OVERLINE, 53),
        ];
        for (_, number) in NUMBERS.iter().filter(|(bit, _)| added & bit != 0) {
            add(out, format_args!("{number};"));
        }
        if new.attrs.underline() != base.attrs.underline() {
            match new.attrs.underline() {
                1 => out.extend(b"4;"),
                kind => add(out, format_args!("4:{kind};")),
            }
        }
        if new.fg != base.fg {
            add(out, format_args!("{};", color_numbers(new.fg, 30)));
        }
        if new.bg != base.bg {
            add(out, format_args!("{};", color_numbers(new.bg, 40)));
        }
        if new.underline != base.underline {
            match new.underline {
                Color::Default => out.extend(b"59;"),
                Color::Named(n) | Color::Indexed(n) => add(out, format_args!("58:5:{n};")),
                Color::Rgb(r, g, b) => add(out, format_args!("58:2::{r}:{g}:{b};")),
            }
        }
        if out.len() == begin {
            out.truncate(start);
        } else {
            // The last one has nothing behind.
            out.pop();
            out.push(b'm');
        }
        self.pen = Some(new.clone());
    }
}

fn add(out: &mut Vec<u8>, text: std::fmt::Arguments<'_>) {
    // Writing to memory does not fail.
    let _ = out.write_fmt(text);
}

#[cfg(test)]
mod tests;
