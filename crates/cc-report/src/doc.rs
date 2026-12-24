//! An answer as people read it: in a terminal, or as Markdown for a pull request.
//!
//! What is in it comes from names, versions and errors that somebody else wrote, so nothing gets out as it came: a
//! terminal gets no control characters, and Markdown gets no links, no HTML and nobody's `@name`.

use std::fmt::Write as _;

/// A whole answer, from the top to the bottom.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Doc {
    /// Its parts.
    pub blocks: Vec<Block>,
}

/// A part of an answer.
#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    /// What the whole answer is about.
    Title(String),
    /// What the next parts are about.
    Section(String),
    /// Something that nobody may miss.
    Warning(String),
    /// Words.
    Text(String),
    /// Several things, one after another.
    List(Vec<String>),
    /// Numbers.
    Table(Table),
    /// Lines where every character has its place.
    Drawing(Vec<String>),
}

/// Rows and columns.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Table {
    /// The names of the columns, and whether they have numbers, which go to the right.
    pub columns: Vec<(String, bool)>,
    /// The cells. Each row has as many as there are columns.
    pub rows: Vec<Vec<String>>,
}

impl Table {
    /// Nothing yet. A column whose name begins with `>` has numbers.
    pub fn new(columns: &[&str]) -> Self {
        let column = |name: &&str| name.strip_prefix('>').map_or((name.to_string(), false), |rest| (rest.into(), true));
        Self { columns: columns.iter().map(column).collect(), rows: Vec::new() }
    }

    /// Adds a row.
    pub fn row(&mut self, cells: Vec<String>) {
        debug_assert_eq!(cells.len(), self.columns.len());
        self.rows.push(cells);
    }
}

/// How to write an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// For a terminal.
    Terminal,
    /// For a pull request on GitHub.
    Markdown,
}

impl Doc {
    /// Nothing yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a part.
    pub fn push(&mut self, block: Block) -> &mut Self {
        self.blocks.push(block);
        self
    }

    /// What the whole answer is about.
    pub fn title(&mut self, text: impl Into<String>) -> &mut Self {
        self.push(Block::Title(text.into()))
    }

    /// What the next parts are about.
    pub fn section(&mut self, text: impl Into<String>) -> &mut Self {
        self.push(Block::Section(text.into()))
    }

    /// Something that nobody may miss.
    pub fn warning(&mut self, text: impl Into<String>) -> &mut Self {
        self.push(Block::Warning(text.into()))
    }

    /// Words.
    pub fn text(&mut self, text: impl Into<String>) -> &mut Self {
        self.push(Block::Text(text.into()))
    }

    /// Several things. Nothing if there are none.
    pub fn list(&mut self, all: Vec<String>) -> &mut Self {
        if all.is_empty() { self } else { self.push(Block::List(all)) }
    }

    /// A table under its name. Nothing if it has no rows.
    pub fn table(&mut self, name: &str, table: Table) -> &mut Self {
        if table.rows.is_empty() {
            return self;
        }
        if !name.is_empty() {
            self.section(name);
        }
        self.push(Block::Table(table))
    }

    /// Puts another answer after this one.
    pub fn append(&mut self, other: Self) -> &mut Self {
        self.blocks.extend(other.blocks);
        self
    }

    /// Writes it.
    pub fn write(&self, style: Style) -> String {
        let mut out = String::new();
        for (place, block) in self.blocks.iter().enumerate() {
            // In a terminal, what is below a heading belongs to it.
            let below_a_heading = place > 0 && matches!(self.blocks[place - 1], Block::Title(_) | Block::Section(_));
            if place > 0 && !(style == Style::Terminal && below_a_heading) {
                out.push('\n');
            }
            match style {
                Style::Terminal => terminal(&mut out, block),
                Style::Markdown => markdown(&mut out, block),
            }
        }
        out
    }
}

fn terminal(out: &mut String, block: &Block) {
    match block {
        Block::Title(text) => {
            let text = plain(text);
            let _ = writeln!(out, "{text}\n{}", "=".repeat(width(&text)));
        }
        Block::Section(text) => {
            let text = plain(text);
            let _ = writeln!(out, "{text}\n{}", "-".repeat(width(&text)));
        }
        Block::Warning(text) => {
            let _ = writeln!(out, "!! {}", plain(text));
        }
        Block::Text(text) => {
            let _ = writeln!(out, "{}", plain(text));
        }
        Block::List(all) => all.iter().for_each(|one| {
            let _ = writeln!(out, "- {}", plain(one));
        }),
        Block::Drawing(lines) => lines.iter().for_each(|line| {
            let _ = writeln!(out, "{}", plain(line).trim_end());
        }),
        Block::Table(table) => {
            let rows: Vec<Vec<String>> =
                table.rows.iter().map(|row| row.iter().map(|cell| plain(cell)).collect()).collect();
            let widest = |at: usize| {
                let cells = rows.iter().filter_map(|row| row.get(at)).map(|cell| width(cell));
                cells.max().unwrap_or(0).max(width(&table.columns[at].0))
            };
            let widths: Vec<usize> = (0..table.columns.len()).map(widest).collect();
            let mut line = |cells: &mut dyn Iterator<Item = &str>| {
                let mut text = String::new();
                for (at, cell) in cells.enumerate().take(widths.len()) {
                    let space = " ".repeat(widths[at] - width(cell));
                    let gap = if at == 0 { "" } else { "  " };
                    let _ = match table.columns[at].1 {
                        true => write!(text, "{gap}{space}{cell}"),
                        false => write!(text, "{gap}{cell}{space}"),
                    };
                }
                let _ = writeln!(out, "{}", text.trim_end());
            };
            line(&mut table.columns.iter().map(|(name, _)| name.as_str()));
            for row in &rows {
                line(&mut row.iter().map(String::as_str));
            }
        }
    }
}

fn markdown(out: &mut String, block: &Block) {
    match block {
        Block::Title(text) => {
            let _ = writeln!(out, "## {}", inert(text));
        }
        Block::Section(text) => {
            let _ = writeln!(out, "### {}", inert(text));
        }
        Block::Warning(text) => {
            let _ = writeln!(out, "> [!WARNING]\n> {}", inert(text));
        }
        Block::Text(text) => {
            let _ = writeln!(out, "{}", inert(text));
        }
        Block::List(all) => all.iter().for_each(|one| {
            let _ = writeln!(out, "- {}", inert(one));
        }),
        Block::Drawing(lines) => {
            // Nothing inside of a block of code means anything, apart from what ends it.
            out.push_str("```text\n");
            for line in lines {
                let _ = writeln!(out, "{}", plain(line).replace('`', "'").trim_end());
            }
            out.push_str("```\n");
        }
        Block::Table(table) => {
            let names: Vec<String> = table.columns.iter().map(|(name, _)| inert(name)).collect();
            let _ = writeln!(out, "| {} |", names.join(" | "));
            let lines: Vec<&str> = table.columns.iter().map(|(_, right)| if *right { "---:" } else { "---" }).collect();
            let _ = writeln!(out, "|{}|", lines.join("|"));
            for row in &table.rows {
                let cells: Vec<String> = row.iter().map(|cell| inert(cell)).collect();
                let _ = writeln!(out, "| {} |", cells.join(" | "));
            }
        }
    }
}

/// How many places it takes. A letter of Chinese takes two and nobody here counts that: the columns move a little.
fn width(text: &str) -> usize {
    text.chars().count()
}

/// One line without anything that a terminal would obey, or that turns the words around.
pub fn plain(text: &str) -> String {
    let hidden = |one: char| {
        one.is_control()
            || matches!(one, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
    };
    text.chars().map(|one| if hidden(one) { ' ' } else { one }).collect()
}

/// The same words, that mean nothing in Markdown or in HTML, and call nobody.
fn inert(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let text = plain(text);
    let mut rest = text.trim();
    while let Some(one) = rest.chars().next() {
        rest = &rest[one.len_utf8()..];
        match one {
            '&' | '<' | '>' | '@' | '#' => {
                let _ = write!(out, "&#{};", u32::from(one));
            }
            '\\' | '`' | '*' | '_' | '[' | ']' | '|' | '~' | '$' | '!' => {
                out.push('\\');
                out.push(one);
            }
            // Without it, GitHub makes no link of an address.
            ':' if rest.starts_with("//") => out.push_str("&#58;"),
            _ => out.push(one),
        }
    }
    // At the beginning of a line some more would make a list or a heading.
    let digits = out.len() - out.trim_start_matches(|one: char| one.is_ascii_digit()).len();
    let mark = out[digits..].strip_prefix(['.', ')']).is_some_and(|rest| rest.is_empty() || rest.starts_with(' '));
    if out.starts_with(['-', '+', '=']) || (digits > 0 && mark) {
        out.insert(digits, '\\');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> Doc {
        let mut table = Table::new(&["arm", ">runs"]);
        table.row(vec!["a|b".into(), "9".into()]);
        table.row(vec!["long name".into(), "10".into()]);
        let mut doc = Doc::new();
        doc.title("T").table("Arms", table);
        doc
    }

    #[test]
    fn numbers_go_to_the_right() {
        assert_eq!(
            table().write(Style::Terminal),
            "T\n=\nArms\n----\narm        runs\na|b           9\nlong name    10\n"
        );
    }

    #[test]
    fn a_name_cannot_break_a_table_of_markdown() {
        assert_eq!(
            table().write(Style::Markdown),
            "## T\n\n### Arms\n\n| arm | runs |\n|---|---:|\n| a\\|b | 9 |\n| long name | 10 |\n"
        );
    }

    #[test]
    fn nothing_of_somebody_else_means_anything() {
        let mut doc = Doc::new();
        doc.text("hey @octocat <img src=x> [a](https://e.com) `x`\n\u{1b}[31m# no \u{202e}");
        let markdown = doc.write(Style::Markdown);
        for bad in ["@", "<", "[a](", "https:", "\u{1b}", "\n#", "\u{202e}"] {
            assert!(!markdown.contains(bad), "{bad:?} in {markdown}");
        }
        let terminal = doc.write(Style::Terminal);
        assert!(!terminal.contains('\u{1b}') && terminal.lines().count() == 1);
        assert_eq!(inert("- a"), "\\- a");
        assert_eq!(inert("12. a"), "12\\. a");
        assert_eq!(inert("12 of 13"), "12 of 13");
        assert_eq!(inert("2.45x at 10:30"), "2.45x at 10:30");
    }

    #[test]
    fn a_drawing_cannot_get_out_of_its_block() {
        let mut doc = Doc::new();
        doc.push(Block::Drawing(vec!["```".into(), "# out".into()]));
        assert_eq!(doc.write(Style::Markdown).matches("```").count(), 2);
    }
}
