//! What a terminal shows, worked out from what a program writes to it.
//!
//! It knows what xterm and those that came after it have in common: colours and attributes, wide letters and accents,
//! scrolling regions, insert and origin mode, tabs, line drawing, links and the alternate screen. Where terminals do not
//! agree (what is erased when a line is exactly full, for example) it does as Alacritty and Rio do.

mod cell;
mod sequences;

pub use cell::{Attrs, Cell, Color, Extra, Wide};
pub(crate) use cell::{FOREIGN, split_at};
pub(crate) use sequences::color_numbers;

use crate::Size;
use std::collections::{BTreeMap, VecDeque};
use unicode_width::UnicodeWidthChar;

/// After this much of one string without an end, such as a title, it is not a title.
const LONGEST_STRING: usize = 8 << 20;

/// Who answers when a program asks the terminal something.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// There is no other terminal. We answer everything that we can, and what we do not draw is forgotten.
    Alone,
    /// What is outside takes what we send and cannot answer, as a file. We answer everything that we can.
    Instead,
    /// There is a terminal outside, and a way back to the program. We answer what we know and it answers the rest.
    Between,
    /// There is a terminal outside, and it answers by itself. We only pass the questions on.
    Filter,
}

impl Role {
    fn has_outside(self) -> bool {
        self != Self::Alone
    }

    fn answers_all(self) -> bool {
        matches!(self, Self::Alone | Self::Instead)
    }
}

/// Something for the terminal outside that is not in the cells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Pass {
    /// As it is.
    Bytes(Vec<u8>),
    /// Goes to the alternate screen, or comes back from it.
    Alternate(bool),
    /// Forgets everything.
    Reset,
}

/// Why it stopped before the end of what it was given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stop {
    /// The program asks to see nothing until it says so.
    Hold,
    /// Now it can be seen.
    Release,
    /// It asks something whose answer depends on what is drawn until here.
    Question,
}

/// A line of a screen.
#[derive(Debug, Clone)]
pub(crate) struct Row {
    pub cells: Vec<Cell>,
    /// The terminal outside has exactly this in the line with this number. Nothing if it changed since.
    pub drawn: Option<usize>,
}

impl Row {
    fn blank(cols: usize, bg: Color) -> Self {
        Self { cells: vec![Cell::blank(bg); cols], drawn: None }
    }

    fn clear(&mut self, bg: Color) {
        self.cells.fill(Cell::blank(bg));
        self.drawn = None;
    }
}

/// Where the program writes, and how.
#[derive(Debug, Clone, Default)]
struct Cursor {
    row: usize,
    col: usize,
    /// It wrote in the last column, and the next letter goes to the next line.
    wrap: bool,
    /// How the next letter looks.
    pen: Cell,
    /// Which of the four sets of letters are of line drawing.
    drawing: [bool; 4],
}

#[derive(Debug, Clone)]
struct Grid {
    rows: Vec<Row>,
    cursor: Cursor,
    saved: Cursor,
}

impl Grid {
    fn new(size: Size) -> Self {
        let row = Row::blank(size.cols.into(), Color::Default);
        Self { rows: vec![row; size.rows.into()], cursor: Cursor::default(), saved: Cursor::default() }
    }

    fn resize(&mut self, size: Size) -> Vec<Row> {
        let (cols, rows) = (usize::from(size.cols), usize::from(size.rows));
        // If the cursor does not fit any more, the lines above make room for it.
        let above = (self.cursor.row + 1).saturating_sub(rows);
        let gone = self.rows.drain(..above).collect();
        self.rows.resize(rows, Row::blank(cols, Color::Default));
        for row in &mut self.rows {
            split_at(&mut row.cells, cols);
            row.cells.resize(cols, Cell::default());
            row.drawn = None;
        }
        self.cursor.row -= above;
        for cursor in [&mut self.cursor, &mut self.saved] {
            cursor.row = cursor.row.min(rows - 1);
            cursor.col = cursor.col.min(cols - 1);
            cursor.wrap = false;
        }
        gone
    }
}

/// What a terminal shows. Give it what a program writes, cut anywhere.
pub struct Screen {
    parser: vte::Parser,
    state: State,
    /// The beginning of a letter whose other bytes have not come.
    half: Vec<u8>,
    /// How much it has read since something happened.
    silent: usize,
}

/// Everything but the parser, which needs it while it works.
pub(crate) struct State {
    size: Size,
    role: Role,
    /// The one that is seen, and the other one.
    grid: Grid,
    other: Grid,
    alternate: bool,
    /// The lines that scroll: from the first one to before the last one.
    top: usize,
    bottom: usize,
    tabs: Vec<bool>,
    set: usize,
    origin: bool,
    autowrap: bool,
    insert: bool,
    newline: bool,
    visible: bool,
    style: u16,
    last: Option<char>,
    hold: bool,
    /// How many lines that scrolled away are kept until somebody draws them.
    keep: usize,
    gone: VecDeque<Vec<Cell>>,
    lost: u64,
    forget_history: bool,
    passes: Vec<Pass>,
    passing: usize,
    urgent: bool,
    /// A question about what is drawn until here, for the terminal outside.
    question: Vec<u8>,
    /// The last title of the window and of its icon, by the number of their sequence: 0 is both.
    titles: [Option<Vec<u8>>; 3],
    answers: Vec<u8>,
    dropped: BTreeMap<String, u64>,
    string: Option<sequences::Dcs>,
    stop: Option<Stop>,
    events: u64,
}

/// Not what is written in it, that can be of somebody.
impl std::fmt::Debug for Screen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Screen").field("size", &self.size()).finish_non_exhaustive()
    }
}

impl Screen {
    /// An empty screen without anybody outside.
    pub fn new(size: Size) -> Self {
        Self::with(size, Role::Alone, 0)
    }

    /// An empty screen that keeps up to so many lines that scroll away, until somebody draws them.
    pub(crate) fn with(size: Size, role: Role, keep: usize) -> Self {
        Self { parser: vte::Parser::new(), state: State::new(size, role, keep), half: Vec::new(), silent: 0 }
    }

    /// Reads what a program writes.
    pub fn feed(&mut self, mut bytes: &[u8]) {
        while !bytes.is_empty() {
            let read = self.feed_until_stop(bytes);
            self.state.stop = None;
            bytes = &bytes[read..];
        }
    }

    /// Reads until something has to be done before going on, and says how much it was.
    pub(crate) fn feed_until_stop(&mut self, bytes: &[u8]) -> usize {
        // vte 0.15 loses the letter that comes after one that was cut, if a third one is cut again. So it never sees half
        // of a letter: that waits here for the other half.
        if !self.half.is_empty() {
            let held = self.half.len();
            let taken = bytes.len().min(8);
            self.half.extend_from_slice(&bytes[..taken]);
            let whole = self.half.len() - unfinished(&self.half);
            if whole <= held {
                return taken;
            }
            let both = std::mem::take(&mut self.half);
            return self.parse(&both[..whole]) - held;
        }
        let piece = &bytes[..bytes.len().min(1 << 16)];
        let whole = piece.len() - unfinished(piece);
        if whole == 0 {
            self.half.extend_from_slice(piece);
            return piece.len();
        }
        self.parse(&piece[..whole])
    }

    fn parse(&mut self, bytes: &[u8]) -> usize {
        let before = self.state.events;
        let read = self.parser.advance_until_terminated(&mut self.state, bytes);
        if self.state.events != before {
            self.silent = 0;
        } else {
            self.silent += read;
            if self.silent > LONGEST_STRING {
                self.silent = 0;
                self.parser = vte::Parser::new();
                self.state.drop_it("a string without an end");
            }
        }
        read
    }

    /// How large it is.
    pub fn size(&self) -> Size {
        self.state.size
    }

    /// Makes it larger or smaller. Lines are cut and not wrapped again, because programs draw again when this happens.
    pub fn resize(&mut self, size: Size) {
        self.state.resize(size);
    }

    /// The row and the column of the cursor, from zero.
    pub fn cursor(&self) -> (usize, usize) {
        (self.state.grid.cursor.row, self.state.grid.cursor.col)
    }

    /// Whether the cursor is seen.
    pub fn cursor_is_visible(&self) -> bool {
        self.state.visible
    }

    /// Whether it is the alternate screen, the one of editors and pagers.
    pub fn is_alternate(&self) -> bool {
        self.state.alternate
    }

    /// The cells of a line, from zero.
    pub fn line(&self, row: usize) -> &[Cell] {
        &self.state.grid.rows[row].cells
    }

    /// What is written in it, without spaces at the end of the lines nor empty lines at the end.
    pub fn text(&self) -> String {
        let mut text = String::with_capacity(self.state.size.cells());
        for row in &self.state.grid.rows {
            for cell in row.cells.iter().filter(|cell| cell.wide != Wide::Tail) {
                text.push(if cell.ch == FOREIGN { ' ' } else { cell.ch });
                text.push_str(cell.marks());
            }
            text.truncate(text.trim_end_matches(' ').len());
            text.push('\n');
        }
        text.truncate(text.trim_end_matches('\n').len());
        text
    }

    /// What it answers to what the program asked, to give to the program as if somebody typed it.
    pub fn take_answers(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.state.answers)
    }

    /// What it was asked for and does not do, and how many times.
    pub fn dropped(&self) -> &BTreeMap<String, u64> {
        &self.state.dropped
    }

    /// About how much memory it takes: its cells, without what few of them have more.
    pub fn memory_bytes(&self) -> usize {
        let rows = self.state.grid.rows.iter().chain(&self.state.other.rows);
        let cells: usize = rows.map(|row| row.cells.capacity()).sum();
        let gone: usize = self.state.gone.iter().map(Vec::capacity).sum();
        (cells + gone) * size_of::<Cell>() + size_of::<Self>()
    }

    pub(crate) fn state(&mut self) -> &mut State {
        &mut self.state
    }

    pub(crate) fn seen(&self) -> &State {
        &self.state
    }
}

impl State {
    fn new(size: Size, role: Role, keep: usize) -> Self {
        Self {
            size,
            role,
            grid: Grid::new(size),
            other: Grid::new(size),
            alternate: false,
            top: 0,
            bottom: size.rows.into(),
            tabs: usual_tabs(size),
            set: 0,
            origin: false,
            autowrap: true,
            insert: false,
            newline: false,
            visible: true,
            style: 0,
            last: None,
            hold: false,
            keep,
            gone: VecDeque::new(),
            lost: 0,
            forget_history: false,
            passes: Vec::new(),
            passing: 0,
            urgent: false,
            question: Vec::new(),
            titles: [None, None, None],
            answers: Vec::new(),
            dropped: BTreeMap::new(),
            string: None,
            stop: None,
            events: 0,
        }
    }

    // What whoever draws it asks.

    pub fn rows(&mut self) -> &mut [Row] {
        &mut self.grid.rows
    }

    pub fn is_alternate(&self) -> bool {
        self.alternate
    }

    pub fn cursor(&self) -> (usize, usize) {
        (self.grid.cursor.row, self.grid.cursor.col)
    }

    pub fn cursor_look(&self) -> (bool, u16) {
        (self.visible, self.style)
    }

    pub fn take_stop(&mut self) -> Option<Stop> {
        self.stop.take()
    }

    /// Whether something waits that should not wait for the next frame.
    pub fn is_urgent(&self) -> bool {
        self.urgent
    }

    /// What goes to the terminal outside before the cells, in order.
    pub fn take_passes(&mut self) -> Vec<Pass> {
        self.pass_titles();
        self.passing = 0;
        self.urgent = false;
        std::mem::take(&mut self.passes)
    }

    /// The lines that scrolled away since the last time, if this is the screen that has a history.
    pub fn take_gone(&mut self) -> VecDeque<Vec<Cell>> {
        if self.alternate { VecDeque::new() } else { std::mem::take(&mut self.gone) }
    }

    /// What goes to the terminal outside after everything else, because its answer depends on it.
    pub fn take_question(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.question)
    }

    pub fn take_forget_history(&mut self) -> bool {
        std::mem::take(&mut self.forget_history)
    }

    /// How many lines scrolled away and were not kept, because there were too many at once.
    pub fn lost(&self) -> u64 {
        self.lost
    }

    /// Says that what is on the screen now was there before us, and that the cursor is in this line.
    pub fn start_below(&mut self, row: usize) {
        let row = row.min(self.grid.rows.len() - 1);
        for (at, line) in self.grid.rows.iter_mut().enumerate() {
            line.cells.fill(Cell { ch: FOREIGN, ..Cell::default() });
            line.drawn = Some(at);
        }
        self.grid.cursor.row = row;
    }

    fn resize(&mut self, size: Size) {
        if size == self.size {
            return;
        }
        let (seen, other) = (self.grid.resize(size), self.other.resize(size));
        // Only the usual screen has a history.
        let gone = if self.alternate { other } else { seen };
        gone.into_iter().for_each(|row| self.archive(row.cells));
        let old = std::mem::replace(&mut self.tabs, usual_tabs(size));
        for (new, old) in self.tabs.iter_mut().zip(old) {
            *new = old;
        }
        self.size = size;
        (self.top, self.bottom) = (0, size.rows.into());
    }

    fn cols(&self) -> usize {
        self.size.cols.into()
    }

    fn bg(&self) -> Color {
        self.grid.cursor.pen.bg
    }

    /// The line of the cursor, that is about to change.
    fn here(&mut self) -> (&mut [Cell], usize) {
        let row = &mut self.grid.rows[self.grid.cursor.row];
        row.drawn = None;
        (&mut row.cells, self.grid.cursor.col)
    }

    // Letters.

    fn put(&mut self, ch: char) {
        let ch = if ch == FOREIGN { char::REPLACEMENT_CHARACTER } else { ch };
        let width = if (' '..'\x7f').contains(&ch) { Some(1) } else { ch.width() };
        match width {
            None => {}
            Some(0) => self.mark(ch),
            Some(1) => {
                self.make_room(1);
                self.write(ch, Wide::Single);
                self.advance();
            }
            Some(_) => self.put_wide(ch),
        }
    }

    /// Goes to the next line if this one is full, and moves what comes behind in insert mode.
    fn make_room(&mut self, width: usize) {
        if self.grid.cursor.wrap {
            self.wrap();
        }
        let cols = self.cols();
        if self.insert && self.grid.cursor.col + width < cols {
            self.insert_blanks(width);
        }
    }

    fn put_wide(&mut self, ch: char) {
        self.make_room(2);
        if self.grid.cursor.col + 1 >= self.cols() {
            if !self.autowrap {
                self.grid.cursor.wrap = true;
                return;
            }
            // There is only one cell left, so it stays empty.
            self.write(' ', Wide::Single);
            self.wrap();
            if self.cols() < 2 {
                return;
            }
        }
        self.write(ch, Wide::Lead);
        self.grid.cursor.col += 1;
        self.write(' ', Wide::Tail);
        self.advance();
    }

    fn write(&mut self, ch: char, wide: Wide) {
        let ch = if self.grid.cursor.drawing[self.set] { line_drawing(ch) } else { ch };
        let Cursor { row, col, ref pen, .. } = self.grid.cursor;
        let row = &mut self.grid.rows[row];
        row.drawn = None;
        match row.cells[col].wide {
            Wide::Single => {}
            Wide::Lead => split_at(&mut row.cells, col + 1),
            Wide::Tail => split_at(&mut row.cells, col),
        }
        let cell = &mut row.cells[col];
        cell.ch = ch;
        cell.fg = pen.fg;
        cell.bg = pen.bg;
        cell.attrs = pen.attrs;
        cell.wide = wide;
        if cell.extra.is_some() || pen.extra.is_some() {
            cell.extra.clone_from(&pen.extra);
        }
    }

    fn advance(&mut self) {
        if self.grid.cursor.col + 1 < self.cols() {
            self.grid.cursor.col += 1;
        } else {
            self.grid.cursor.wrap = true;
        }
    }

    fn wrap(&mut self) {
        if self.autowrap {
            self.line_feed();
            self.grid.cursor.col = 0;
            self.grid.cursor.wrap = false;
        }
    }

    /// Puts something over the letter before the cursor.
    fn mark(&mut self, mark: char) {
        let before = usize::from(!self.grid.cursor.wrap);
        let (cells, col) = self.here();
        let mut col = col.saturating_sub(before);
        if cells[col].wide == Wide::Tail {
            col = col.saturating_sub(1);
        }
        if cells[col].ch == FOREIGN {
            cells[col] = Cell::default();
        }
        cells[col].mark(mark);
    }

    // Moving.

    fn go(&mut self, row: usize, col: usize) {
        let rows = self.grid.rows.len();
        let cols = self.cols();
        let cursor = &mut self.grid.cursor;
        cursor.row = row.min(rows - 1);
        cursor.col = col.min(cols - 1);
        cursor.wrap = false;
    }

    /// To a line as programs count them: from the top of the region, if they asked for that.
    fn go_from_origin(&mut self, row: usize, col: usize) {
        if self.origin {
            self.go((self.top + row).min(self.bottom - 1), col);
        } else {
            self.go(row, col);
        }
    }

    /// Up, but not out of the region if it is inside of it.
    fn up(&mut self, count: usize) {
        let Cursor { row, col, .. } = self.grid.cursor;
        let limit = if row >= self.top { self.top } else { 0 };
        self.go(row.saturating_sub(count).max(limit), col);
    }

    fn down(&mut self, count: usize) {
        let Cursor { row, col, .. } = self.grid.cursor;
        let limit = if row < self.bottom { self.bottom - 1 } else { self.grid.rows.len() - 1 };
        self.go((row + count).min(limit), col);
    }

    fn line_feed(&mut self) {
        let row = self.grid.cursor.row;
        if row + 1 == self.bottom {
            self.scroll_up(self.top, 1, true);
        } else if row + 1 < self.grid.rows.len() {
            self.grid.cursor.row += 1;
        }
    }

    fn reverse_line_feed(&mut self) {
        if self.grid.cursor.row == self.top {
            self.scroll_down(self.top, 1);
        } else {
            self.grid.cursor.row = self.grid.cursor.row.saturating_sub(1);
        }
    }

    fn tab(&mut self) {
        if self.grid.cursor.wrap {
            self.wrap();
        } else {
            self.tabs_forward(1);
        }
    }

    fn tabs_forward(&mut self, count: usize) {
        let last = self.cols() - 1;
        for _ in 0..count.min(last) {
            let next = self.grid.cursor.col + 1;
            self.grid.cursor.col = (next..last).find(|col| self.tabs[*col]).unwrap_or(last);
        }
    }

    fn tabs_back(&mut self, count: usize) {
        for _ in 0..count.min(self.cols()) {
            let col = self.grid.cursor.col;
            // Without any tab before, it stays where it is.
            self.grid.cursor.col = (0..col).rev().find(|col| self.tabs[*col]).unwrap_or(col);
        }
    }

    // Lines.

    /// Moves the lines from `first` to the end of the region up. Those that leave from the top of the screen because
    /// it scrolls are history.
    fn scroll_up(&mut self, first: usize, count: usize, history: bool) {
        let count = count.min(self.bottom - first);
        let bg = self.bg();
        if history && first == 0 && !self.alternate {
            for at in 0..count {
                let cells = &self.grid.rows[at].cells;
                let used = cells.iter().rposition(|cell| !cell.is_untouched()).map_or(0, |last| last + 1);
                let cells = if self.keep > 0 { cells[..used].to_vec() } else { Vec::new() };
                self.archive(cells);
            }
        }
        let lines = &mut self.grid.rows[first..self.bottom];
        lines.rotate_left(count);
        let kept = lines.len() - count;
        lines[kept..].iter_mut().for_each(|row| row.clear(bg));
    }

    fn scroll_down(&mut self, first: usize, count: usize) {
        let count = count.min(self.bottom - first);
        let bg = self.bg();
        let lines = &mut self.grid.rows[first..self.bottom];
        lines.rotate_right(count);
        lines[..count].iter_mut().for_each(|row| row.clear(bg));
    }

    fn archive(&mut self, cells: Vec<Cell>) {
        if self.keep == 0 {
            return;
        }
        if self.gone.len() >= self.keep {
            self.gone.pop_front();
            self.lost += 1;
        }
        self.gone.push_back(cells);
    }

    fn insert_lines(&mut self, count: usize) {
        let row = self.grid.cursor.row;
        if (self.top..self.bottom).contains(&row) {
            self.scroll_down(row, count);
        }
    }

    fn delete_lines(&mut self, count: usize) {
        let row = self.grid.cursor.row;
        if (self.top..self.bottom).contains(&row) {
            self.scroll_up(row, count, false);
        }
    }

    // Parts of a line.

    fn insert_blanks(&mut self, count: usize) {
        let bg = self.bg();
        let (cells, col) = self.here();
        let count = count.min(cells.len() - col);
        split_at(cells, col);
        let kept = cells.len() - count;
        split_at(cells, kept);
        cells[col..].rotate_right(count);
        cells[col..col + count].fill(Cell::blank(bg));
    }

    fn delete_cells(&mut self, count: usize) {
        let bg = self.bg();
        let (cells, col) = self.here();
        let count = count.min(cells.len() - col);
        split_at(cells, col);
        split_at(cells, col + count);
        cells[col..].rotate_left(count);
        let kept = cells.len() - count;
        cells[kept..].fill(Cell::blank(bg));
    }

    /// Erases from one column to before another one, in the line of the cursor.
    fn erase(&mut self, from: usize, to: usize) {
        let bg = self.bg();
        let (cells, _) = self.here();
        let to = to.min(cells.len());
        split_at(cells, from);
        split_at(cells, to);
        cells[from..to].fill(Cell::blank(bg));
    }

    fn erase_in_line(&mut self, how: u16) {
        let Cursor { col, wrap, .. } = self.grid.cursor;
        match how {
            // The line is exactly full, and the cursor is behind it.
            0 if wrap => {}
            0 => self.erase(col, usize::MAX),
            1 => self.erase(0, col + 1),
            2 => self.erase(0, usize::MAX),
            _ => {}
        }
    }

    fn erase_in_screen(&mut self, how: u16) {
        let Cursor { row, col, .. } = self.grid.cursor;
        let bg = self.bg();
        match how {
            0 => {
                self.erase(col, usize::MAX);
                self.grid.rows[row + 1..].iter_mut().for_each(|row| row.clear(bg));
            }
            1 => {
                self.erase(0, col + 1);
                self.grid.rows[..row].iter_mut().for_each(|row| row.clear(bg));
            }
            2 => self.grid.rows.iter_mut().for_each(|row| row.clear(bg)),
            3 => {
                self.gone.clear();
                self.forget_history = self.role.has_outside();
            }
            _ => {}
        }
    }

    // The whole.

    fn go_alternate(&mut self, alternate: bool) {
        if alternate == self.alternate {
            return;
        }
        if alternate {
            self.other.cursor = self.grid.cursor.clone();
            self.grid.saved = self.grid.cursor.clone();
            let bg = self.bg();
            self.other.rows.iter_mut().for_each(|row| row.clear(bg));
        }
        std::mem::swap(&mut self.grid, &mut self.other);
        self.alternate = alternate;
        if self.role.has_outside() {
            self.pass_titles();
            // There and back without anything in between is nothing.
            if self.passes.last() == Some(&Pass::Alternate(!alternate)) {
                self.passes.pop();
            } else {
                self.passes.push(Pass::Alternate(alternate));
            }
        }
    }

    fn reset(&mut self) {
        let mut fresh = Self::new(self.size, self.role, self.keep);
        fresh.lost = self.lost;
        fresh.events = self.events;
        fresh.answers = std::mem::take(&mut self.answers);
        fresh.dropped = std::mem::take(&mut self.dropped);
        fresh.passes = std::mem::take(&mut self.passes);
        fresh.passing = self.passing;
        fresh.urgent = self.urgent;
        fresh.stop = self.hold.then_some(Stop::Release);
        if self.role.has_outside() {
            fresh.passes.push(Pass::Reset);
        }
        *self = fresh;
    }

    fn fill_with_e(&mut self) {
        for row in &mut self.grid.rows {
            row.cells.fill(Cell { ch: 'E', ..Cell::default() });
            row.drawn = None;
        }
    }

    // What is not for us.

    fn pass(&mut self, bytes: &[u8]) {
        if !self.role.has_outside() {
            return;
        }
        self.passing += bytes.len();
        // It must not grow for ever while nobody draws.
        self.urgent |= self.passing > 1 << 20;
        match self.passes.last_mut() {
            Some(Pass::Bytes(before)) => before.extend_from_slice(bytes),
            _ => self.passes.push(Pass::Bytes(bytes.to_vec())),
        }
    }

    /// Only the last title is seen, so the ones before are not sent.
    fn pass_titles(&mut self) {
        for title in std::mem::take(&mut self.titles).into_iter().flatten() {
            self.pass(b"\x1b]");
            self.pass(&title);
            self.pass(b"\x1b\\");
        }
    }

    fn answer(&mut self, text: &str) {
        // A program that asks and never reads does not fill our memory.
        if self.answers.len() < 1 << 16 {
            self.answers.extend_from_slice(text.as_bytes());
        }
    }

    pub(crate) fn drop_it(&mut self, what: &str) {
        if let Some(count) = self.dropped.get_mut(what) {
            *count += 1;
        } else if self.dropped.len() < 100 {
            self.dropped.insert(what.to_owned(), 1);
        }
    }
}

/// How many bytes at the end are the beginning of a letter in UTF-8 that is not whole.
fn unfinished(bytes: &[u8]) -> usize {
    for (at, byte) in bytes.iter().rev().take(3).enumerate() {
        let length = match byte {
            0x80..=0xbf => continue,
            0xc2..=0xdf => 2,
            0xe0..=0xef => 3,
            0xf0..=0xf4 => 4,
            _ => 0,
        };
        return if length > at + 1 { at + 1 } else { 0 };
    }
    0
}

fn usual_tabs(size: Size) -> Vec<bool> {
    (0..usize::from(size.cols)).map(|col| col % 8 == 0).collect()
}

/// The letters of the set of line drawing of the VT100.
fn line_drawing(ch: char) -> char {
    const FROM_UNDERSCORE: [char; 32] = [
        ' ', '◆', '▒', '␉', '␌', '␍', '␊', '°', '±', '␤', '␋', '┘', '┐', '┌', '└', '┼', '⎺', '⎻', '─', '⎼', '⎽', '├',
        '┤', '┴', '┬', '│', '≤', '≥', 'π', '≠', '£', '·',
    ];
    if ('_'..='~').contains(&ch) { FROM_UNDERSCORE[ch as usize - '_' as usize] } else { ch }
}

#[cfg(test)]
mod tests;
