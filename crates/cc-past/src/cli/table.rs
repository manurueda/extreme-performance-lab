//! Columns that are as wide as they have to be, and no more.

/// As many letters of a name as a line has room for. The whole one is in `--json` and in the page.
const LONGEST: usize = 40;

/// On which side of its column something is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// Words.
    Left,
    /// Numbers, so that their digits are below each other.
    Right,
}

/// Some rows below their heads.
#[derive(Debug, Clone)]
pub struct Table {
    sides: Vec<Side>,
    rows: Vec<Vec<String>>,
}

impl Table {
    /// One with these heads, and the side of what is below each one.
    pub fn new(heads: &[(&str, Side)]) -> Self {
        let names = heads.iter().map(|(name, _)| (*name).to_owned()).collect();
        Self { sides: heads.iter().map(|(_, side)| *side).collect(), rows: vec![names] }
    }

    /// One without heads.
    pub fn plain(sides: &[Side]) -> Self {
        Self { sides: sides.to_vec(), rows: Vec::new() }
    }

    /// Adds a row with something for each column.
    pub fn row(&mut self, cells: impl IntoIterator<Item = String>) {
        self.rows.push(cells.into_iter().collect());
    }

    /// One line for each row, with this in front, and nothing behind that nobody sees.
    pub fn text(&self, before: &str) -> String {
        let width = |column: usize| {
            self.rows.iter().filter_map(|row| row.get(column)).map(|cell| cell.chars().count()).max().unwrap_or(0)
        };
        let widths: Vec<usize> = (0..self.sides.len()).map(width).collect();
        let mut all = String::new();
        for row in &self.rows {
            let cells = row.iter().zip(&self.sides).zip(&widths).map(|((cell, side), width)| match side {
                Side::Left => format!("{cell:<width$}"),
                Side::Right => format!("{cell:>width$}"),
            });
            all.push_str(format!("{before}{}", cells.collect::<Vec<_>>().join("  ")).trim_end());
            all.push('\n');
        }
        all
    }
}

/// A name that fits in a column.
pub fn short(name: &str) -> String {
    match name.char_indices().nth(LONGEST) {
        Some((end, _)) => format!("{}…", name[..end].trim_end()),
        None => name.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_on_the_left_and_numbers_on_the_right() {
        let mut table = Table::new(&[("what", Side::Left), ("ms", Side::Right), ("why", Side::Left)]);
        table.row(["año".into(), "5".into(), String::new()]);
        table.row(["a".into(), "1,250".into(), "slow".into()]);
        assert_eq!(table.text("  "), "  what     ms  why\n  año       5\n  a     1,250  slow\n");
    }

    #[test]
    fn a_long_name_is_cut_where_it_fits() {
        assert_eq!(short(&"ñ".repeat(40)), "ñ".repeat(40));
        assert_eq!(short(&"ñ".repeat(41)), format!("{}…", "ñ".repeat(40)));
    }
}
