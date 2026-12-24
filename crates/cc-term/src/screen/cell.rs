//! One cell of a screen: what is written in it and how it looks.

use std::sync::Arc;

/// What a cell holds that nobody knows: it was in the terminal before us. It is drawn only if something moves it.
/// It is not a character for text, and if a program writes it, it is taken as one that cannot be shown.
pub(crate) const FOREIGN: char = '\u{10FFFF}';

/// The most marks, such as accents, that one letter keeps. A terminal has to stop somewhere.
const MOST_MARKS: usize = 9;

/// A colour, as the program said it. The terminal decides how it looks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Color {
    /// The one that text or background has when nobody says anything.
    #[default]
    Default,
    /// One of the 16 that have a name. Many terminals change these with bold.
    Named(u8),
    /// One of the table of 256.
    Indexed(u8),
    /// Red, green and blue.
    Rgb(u8, u8, u8),
}

/// How a cell looks, apart from its colours. The three lowest bits are the kind of underline.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Attrs(pub(crate) u16);

impl Attrs {
    pub(crate) const UNDERLINE: u16 = 0b111;
    pub(crate) const BOLD: u16 = 1 << 3;
    pub(crate) const DIM: u16 = 1 << 4;
    pub(crate) const ITALIC: u16 = 1 << 5;
    pub(crate) const BLINK: u16 = 1 << 6;
    pub(crate) const FAST_BLINK: u16 = 1 << 7;
    pub(crate) const INVERSE: u16 = 1 << 8;
    pub(crate) const HIDDEN: u16 = 1 << 9;
    pub(crate) const STRIKE: u16 = 1 << 10;
    pub(crate) const OVERLINE: u16 = 1 << 11;
    /// What shows even where there is no letter.
    const SHOWS_ON_SPACE: u16 = Self::UNDERLINE | Self::INVERSE | Self::STRIKE | Self::OVERLINE;

    pub(crate) fn add(&mut self, bits: u16) {
        self.0 |= bits;
    }

    pub(crate) fn remove(&mut self, bits: u16) {
        self.0 &= !bits;
    }

    /// The kind of underline: 0 none, 1 single, 2 double, 3 curly, 4 dotted, 5 dashed.
    pub fn underline(self) -> u16 {
        self.0 & Self::UNDERLINE
    }

    pub(crate) fn set_underline(&mut self, kind: u16) {
        self.0 = (self.0 & !Self::UNDERLINE) | (kind & Self::UNDERLINE);
    }

    pub(crate) fn has(self, bits: u16) -> bool {
        self.0 & bits != 0
    }
}

/// Whether a letter takes one cell or two.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Wide {
    /// It is in this cell alone.
    #[default]
    Single,
    /// It is in this cell and in the next one.
    Lead,
    /// The letter is in the cell before.
    Tail,
}

/// What few cells have, so it is not in all of them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Extra {
    /// What goes over the letter, such as accents.
    pub marks: String,
    /// The colour of the underline, if it is not the one of the text.
    pub underline: Color,
    /// Where it links to, as OSC 8 says it: parameters, a semicolon and the address.
    pub link: Option<Arc<[u8]>>,
}

/// One cell of a screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    /// The letter. A space if there is none.
    pub ch: char,
    /// The colour of the letter.
    pub fg: Color,
    /// The colour behind.
    pub bg: Color,
    /// How it looks.
    pub attrs: Attrs,
    /// How many cells it takes.
    pub wide: Wide,
    /// The rest, if there is any.
    pub extra: Option<Arc<Extra>>,
}

impl Default for Cell {
    fn default() -> Self {
        Self::blank(Color::Default)
    }
}

impl Cell {
    /// Nothing, over this colour.
    pub(crate) fn blank(bg: Color) -> Self {
        Self { ch: ' ', fg: Color::Default, bg, attrs: Attrs(0), wide: Wide::Single, extra: None }
    }

    /// What goes over the letter.
    pub fn marks(&self) -> &str {
        self.extra.as_ref().map_or("", |extra| &extra.marks)
    }

    /// Where it links to.
    pub fn link(&self) -> Option<&Arc<[u8]>> {
        self.extra.as_ref()?.link.as_ref()
    }

    /// The colour of the underline, if it has one of its own.
    pub fn underline_color(&self) -> Color {
        self.extra.as_ref().map_or(Color::Default, |extra| extra.underline)
    }

    /// Changes the rest, and lets go of it if nothing is left, so that two cells that look the same are equal.
    pub(crate) fn change_extra(&mut self, change: impl FnOnce(&mut Extra)) {
        let mut extra = self.extra.take().unwrap_or_default();
        change(Arc::make_mut(&mut extra));
        self.extra = (*extra != Extra::default()).then_some(extra);
    }

    /// Puts something over the letter.
    pub(crate) fn mark(&mut self, mark: char) {
        if self.marks().chars().count() < MOST_MARKS {
            self.change_extra(|extra| extra.marks.push(mark));
        }
    }

    /// Takes the letter away and leaves how it looked. For half of a wide letter, when the other half goes.
    pub(crate) fn lose_letter(&mut self) {
        self.ch = ' ';
        self.wide = Wide::Single;
        if !self.marks().is_empty() {
            self.change_extra(|extra| extra.marks.clear());
        }
    }

    /// Whether only the background is seen, and maybe a link.
    pub(crate) fn is_plain_space(&self) -> bool {
        self.ch == ' ' && self.wide == Wide::Single && !self.attrs.has(Attrs::SHOWS_ON_SPACE) && self.marks().is_empty()
    }

    /// Whether it looks as if nobody had ever written there.
    pub(crate) fn is_untouched(&self) -> bool {
        self.is_plain_space() && self.bg == Color::Default && self.link().is_none()
    }
}

/// If two halves of a wide letter are on both sides of this place, both lose it. To do before changing one side only.
pub(crate) fn split_at(cells: &mut [Cell], at: usize) {
    if at > 0 && at < cells.len() && cells[at].wide == Wide::Tail {
        cells[at - 1].lose_letter();
        cells[at].lose_letter();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_is_small_because_there_are_many() {
        assert_eq!(size_of::<Cell>(), 24);
    }

    #[test]
    fn a_cell_without_anything_more_is_equal_to_one_that_never_had_it() {
        let mut cell = Cell { ch: 'e', ..Cell::default() };
        let plain = cell.clone();
        (0..20).for_each(|_| cell.mark('\u{301}'));
        assert_eq!(cell.marks().chars().count(), MOST_MARKS);
        cell.lose_letter();
        assert_eq!(cell, Cell::default());
        assert_ne!(cell, plain);
    }
}
