//! How large a terminal is, in cells.

use rustix::termios::Winsize;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// How large a terminal is, in cells. Written as `120x40`: columns and rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub struct Size {
    /// How many cells there are in a line.
    pub cols: u16,
    /// How many lines there are.
    pub rows: u16,
}

impl Size {
    /// What we use when nobody says otherwise.
    pub const USUAL: Self = Self { cols: 120, rows: 40 };

    /// The most columns or rows that we work with. Larger ones are only memory.
    pub const MOST: u16 = 2000;

    /// So many columns and rows, from 1 to [`Self::MOST`].
    pub fn new(cols: u16, rows: u16) -> Self {
        Self { cols: cols.clamp(1, Self::MOST), rows: rows.clamp(1, Self::MOST) }
    }

    /// How many cells there are.
    pub fn cells(self) -> usize {
        usize::from(self.cols) * usize::from(self.rows)
    }

    pub(crate) fn winsize(self) -> Winsize {
        Winsize { ws_row: self.rows, ws_col: self.cols, ws_xpixel: 0, ws_ypixel: 0 }
    }

    /// What the system says. A terminal that says zero does not know.
    pub(crate) fn from_winsize(size: Winsize) -> Option<Self> {
        (size.ws_col > 0 && size.ws_row > 0).then(|| Self::new(size.ws_col, size.ws_row))
    }
}

impl fmt::Display for Size {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}x{}", self.cols, self.rows)
    }
}

impl From<Size> for String {
    fn from(size: Size) -> Self {
        size.to_string()
    }
}

impl TryFrom<String> for Size {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        text.parse()
    }
}

impl FromStr for Size {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let wrong = || format!("a size is COLUMNSxROWS, from 1x1 to {0}x{0}, and not {text:?}", Self::MOST);
        let (cols, rows) = text.split_once('x').ok_or_else(wrong)?;
        let number = |text: &str| text.parse().ok().filter(|n| (1..=Self::MOST).contains(n)).ok_or_else(wrong);
        Ok(Self { cols: number(cols)?, rows: number(rows)? })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_read_as_it_is_written() {
        assert_eq!("120x40".parse(), Ok(Size::USUAL));
        assert_eq!(Size::USUAL.to_string(), "120x40");
        for wrong in ["", "120", "0x40", "120x", "x", "120x99999", "-1x4", "120x40x2"] {
            assert!(wrong.parse::<Size>().is_err(), "{wrong}");
        }
    }
}
