//! A file of instructions, in parts that can be taken out or moved.
//!
//! This is not a whole reader of Markdown. It finds headings, items of lists, paragraphs, blocks of code and comments,
//! and where each one begins and ends. Everything else of the file stays as it is, to the last byte.

use regex::Regex;
use serde::Serialize;
use std::ops::Range;
use std::sync::LazyLock;

/// What a unit is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// What is between `---` at the beginning of the file.
    FrontMatter,
    /// A title.
    Heading,
    /// An item of a list, with everything that hangs from it.
    Item,
    /// Lines of text one after another. A table is one too.
    Paragraph,
    /// A block of code.
    Code,
    /// A comment that nobody sees.
    Comment,
}

/// A part of the file.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Unit {
    /// Its name: `u1`, `u2`…, from the beginning of the file.
    pub id: String,
    /// What it is.
    pub kind: Kind,
    /// In which line it begins, from 1.
    pub line: usize,
    /// Its bytes in the file. For an item, with the items below it.
    pub bytes: Range<usize>,
    /// The item that it hangs from, by its place in the list of units.
    pub parent: Option<usize>,
    /// How deep a heading is, from 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<usize>,
    /// The word that makes it look critical, if there is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub critical: Option<String>,
}

/// A heading with everything until the next one that is as high.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Section {
    /// Its name: `s1`, `s2`…, from the beginning of the file.
    pub id: String,
    /// Its heading, by its place in the list of units.
    pub heading: usize,
    /// Its bytes in the file.
    pub bytes: Range<usize>,
    /// The word that makes it look critical, if there is one anywhere in it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub critical: Option<String>,
}

/// A file in parts.
#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    /// All of it.
    pub text: String,
    /// Its units, in order.
    pub units: Vec<Unit>,
    /// Its sections, in order. One can be inside of another.
    pub sections: Vec<Section>,
}

/// Words of what nobody takes out without saying so by name. Instructions are not always in English.
static CRITICAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(secur\w*|never|must\s+not|mustn['’]t|secrets?|credentials?|passwords?|api\s+keys?|approv\w*|permissions?|segur\w*|nunca|jamás|secretos?|credencial\w*|contraseñas?|aprob\w*|permisos?|no\s+debes?)\b",
    )
    .expect("our pattern is right")
});

static ITEM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([ \t]*)(?:[-*+]|\d{1,9}[.)])(?:[ \t]|\r?\n?$)").expect("our pattern is right"));

/// The word that makes a text look critical, if there is one.
pub fn critical(text: &str) -> Option<String> {
    CRITICAL.find(text).map(|found| found.as_str().to_lowercase())
}

/// How far to the right a line begins. A tab goes up to the next multiple of 4.
fn indent(line: &str) -> usize {
    let mut width = 0;
    for one in line.chars() {
        match one {
            ' ' => width += 1,
            '\t' => width += 4 - width % 4,
            _ => break,
        }
    }
    width
}

/// The mark that opens a block of code, if the line does.
fn fence(line: &str) -> Option<(char, usize)> {
    let line = line.trim();
    let mark = line.chars().next().filter(|one| *one == '`' || *one == '~')?;
    let long = line.chars().take_while(|one| *one == mark).count();
    // `` ```code``` `` in one line is not a block.
    (long >= 3 && !(mark == '`' && line[long..].contains('`'))).then_some((mark, long))
}

fn closes(line: &str, (mark, long): (char, usize)) -> bool {
    let line = line.trim();
    line.chars().count() >= long && line.chars().all(|one| one == mark)
}

fn heading(line: &str) -> Option<usize> {
    let text = line.trim_start();
    let level = text.bytes().take_while(|one| *one == b'#').count();
    let rest = &text[level..];
    let fine =
        (1..=6).contains(&level) && indent(line) < 4 && (rest.trim().is_empty() || rest.starts_with([' ', '\t']));
    fine.then_some(level)
}

/// A line across the page: `---`, `* * *`.
fn is_rule(line: &str) -> bool {
    let marks: Vec<_> = line.chars().filter(|one| !one.is_whitespace()).collect();
    marks.len() >= 3 && "-*_".contains(marks[0]) && marks.iter().all(|one| *one == marks[0])
}

/// A line that turns the one above into a heading.
fn underline(line: &str) -> Option<usize> {
    let line = line.trim();
    if line.len() >= 2 && line.bytes().all(|one| one == b'=') {
        Some(1)
    } else if line.len() >= 2 && line.bytes().all(|one| one == b'-') {
        Some(2)
    } else {
        None
    }
}

impl Document {
    /// Finds the parts of a text.
    pub fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        let units = units(&text);
        let sections = sections(&text, &units);
        Self { text, units, sections }
    }

    /// The text of some bytes, such as those of a unit.
    pub fn of(&self, bytes: &Range<usize>) -> &str {
        &self.text[bytes.clone()]
    }

    /// The bytes and the critical word of a unit or a section, by its name.
    pub fn find(&self, id: &str) -> Option<(Range<usize>, Option<&str>)> {
        let unit = self.units.iter().find(|one| one.id == id).map(|one| (one.bytes.clone(), one.critical.as_deref()));
        unit.or_else(|| {
            let section = self.sections.iter().find(|one| one.id == id)?;
            Some((section.bytes.clone(), section.critical.as_deref()))
        })
    }

    /// The text without some of its bytes.
    pub fn without(&self, bytes: &Range<usize>) -> String {
        format!("{}{}", &self.text[..bytes.start], &self.text[bytes.end..])
    }

    /// The text with some of its bytes at the end, or at the beginning, after the front matter.
    pub fn moved(&self, bytes: &Range<usize>, to_start: bool) -> String {
        let piece = self.of(bytes).trim_end();
        let rest = self.without(bytes);
        if !to_start {
            return format!("{}\n\n{piece}\n", rest.trim_end());
        }
        let front = self.units.first().filter(|one| one.kind == Kind::FrontMatter).map_or(0, |one| one.bytes.end);
        let front = if bytes.start < front { 0 } else { front };
        format!("{}{piece}\n\n{}", &rest[..front], rest[front..].trim_start_matches(['\n', '\r']))
    }

    /// The first words of some bytes, for people to know which part it is.
    pub fn excerpt(&self, bytes: &Range<usize>) -> String {
        shorten(self.of(bytes), 60)
    }
}

/// The first line that says something, cut to so many characters, without what looks like a secret.
pub fn shorten(text: &str, most: usize) -> String {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default();
    let line = lab_core::private::scrub(line);
    if line.chars().count() <= most {
        return line;
    }
    line.chars().take(most.saturating_sub(1)).chain(['…']).collect()
}

fn units(text: &str) -> Vec<Unit> {
    let mut start = 0;
    let lines: Vec<(usize, &str)> = text
        .split_inclusive('\n')
        .map(|line| {
            let here = start;
            start += line.len();
            (here, line)
        })
        .collect();
    let mut units: Vec<Unit> = Vec::new();
    // The items that are open, with how far to the right each one begins.
    let mut open: Vec<(usize, usize)> = Vec::new();
    let mut after_blank = true;
    let mut at = 0;
    while at < lines.len() {
        let (offset, line) = lines[at];
        let first = at;
        at += 1;
        if line.trim().is_empty() {
            after_blank = true;
            continue;
        }
        let was_blank = std::mem::replace(&mut after_blank, false);
        let mut level = None;
        let hangs = |open: &[(usize, usize)]| open.iter().any(|(_, column)| indent(line) > *column);
        let kind = if first == 0 && line.trim_end() == "---" && lines[1..].iter().any(|one| one.1.trim_end() == "---") {
            while lines[at].1.trim_end() != "---" {
                at += 1;
            }
            at += 1;
            Kind::FrontMatter
        } else if let Some(mark) = fence(line) {
            while at < lines.len() && !closes(lines[at].1, mark) {
                at += 1;
            }
            at = (at + 1).min(lines.len());
            if hangs(&open) {
                continue;
            }
            Kind::Code
        } else if line.trim_start().starts_with("<!--") {
            let mut last = first;
            while !lines[last].1.contains("-->") && last + 1 < lines.len() {
                last += 1;
            }
            at = last + 1;
            if hangs(&open) {
                continue;
            }
            Kind::Comment
        } else if let Some(found) = heading(line) {
            level = Some(found);
            Kind::Heading
        } else if let Some(found) = ITEM.captures(line).filter(|_| !is_rule(line)) {
            let column = indent(&found[1]);
            open.retain(|(_, other)| *other < column);
            let parent = open.last().map(|(unit, _)| *unit);
            open.push((units.len(), column));
            units.push(unit(&units, Kind::Item, first, offset, parent, None));
            continue;
        } else if hangs(&open) || (!open.is_empty() && !was_blank && !is_rule(line)) {
            // It goes on with an item: right below it, or further to the right.
            open.retain(|(_, column)| !was_blank || indent(line) > *column);
            continue;
        } else {
            let mut kind = Kind::Paragraph;
            while at < lines.len() && !is_rule(line) {
                let next = lines[at].1;
                if let Some(found) = underline(next) {
                    level = Some(found);
                    kind = Kind::Heading;
                    at += 1;
                    break;
                }
                let other = next.trim().is_empty()
                    || fence(next).is_some()
                    || heading(next).is_some()
                    || is_rule(next)
                    || ITEM.is_match(next);
                if other {
                    break;
                }
                at += 1;
            }
            kind
        };
        open.clear();
        units.push(unit(&units, kind, first, offset, None, level));
    }

    // Each one goes until the next one that does not hang from it.
    for place in 0..units.len() {
        let hangs = |mut other: usize| {
            while let Some(parent) = units[other].parent {
                if parent == place {
                    return true;
                }
                other = parent;
            }
            false
        };
        let next = (place + 1..units.len()).find(|&other| !hangs(other));
        let end = next.map_or(text.len(), |next| units[next].bytes.start);
        units[place].bytes.end = end;
        units[place].critical = match units[place].kind {
            Kind::FrontMatter => Some("front matter".to_owned()),
            _ => critical(&text[units[place].bytes.clone()]),
        };
    }
    units
}

fn unit(before: &[Unit], kind: Kind, line: usize, start: usize, parent: Option<usize>, level: Option<usize>) -> Unit {
    let id = format!("u{}", before.len() + 1);
    Unit { id, kind, line: line + 1, bytes: start..start, parent, level, critical: None }
}

fn sections(text: &str, units: &[Unit]) -> Vec<Section> {
    let headings: Vec<(usize, usize)> =
        units.iter().enumerate().filter_map(|(place, unit)| Some((place, unit.level?))).collect();
    headings
        .iter()
        .enumerate()
        .map(|(number, &(heading, level))| {
            let next = headings[number + 1..].iter().find(|(_, other)| *other <= level);
            let bytes = units[heading].bytes.start..next.map_or(text.len(), |(place, _)| units[*place].bytes.start);
            Section { id: format!("s{}", number + 1), heading, critical: critical(&text[bytes.clone()]), bytes }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const FILE: &str = "\
---
paths: src/**
---
# Rules

Be brief.
Say what you did.

## Style
- Use tabs.
  - Not in YAML.
- Write tests,
as many as it takes.

  ```sh
  # this is no heading
  - nor an item
  ```
1. Never push to main.

```
# code
```
Setext
------
<!-- a comment

# with a heading -->
* * *
Last.
";

    #[test]
    fn every_part_is_found() {
        let document = Document::new(FILE);
        let found: Vec<_> = document.units.iter().map(|one| (one.kind, one.line, one.parent)).collect();
        assert_eq!(
            found,
            [
                (Kind::FrontMatter, 1, None),
                (Kind::Heading, 4, None),
                (Kind::Paragraph, 6, None),
                (Kind::Heading, 9, None),
                (Kind::Item, 10, None),
                (Kind::Item, 11, Some(4)),
                (Kind::Item, 12, None),
                (Kind::Item, 19, None),
                (Kind::Code, 21, None),
                (Kind::Heading, 24, None),
                (Kind::Comment, 26, None),
                (Kind::Paragraph, 29, None),
                (Kind::Paragraph, 30, None),
            ]
        );
        assert_eq!(document.of(&document.units[4].bytes), "- Use tabs.\n  - Not in YAML.\n");
        assert!(document.of(&document.units[6].bytes).ends_with("  ```\n"));
        let sections: Vec<_> = document.sections.iter().map(|one| document.excerpt(&one.bytes)).collect();
        assert_eq!(sections, ["# Rules", "## Style", "Setext"]);
        assert!(document.of(&document.sections[0].bytes).ends_with("Last.\n"));
        assert!(document.of(&document.sections[1].bytes).ends_with("# code\n```\n"));
    }

    #[test]
    fn what_looks_critical_says_why() {
        let document = Document::new(FILE);
        assert_eq!(document.units[7].critical.as_deref(), Some("never"));
        assert_eq!(document.units[2].critical, None);
        assert_eq!(document.sections[1].critical.as_deref(), Some("never"));
        assert_eq!(document.sections[2].critical, None);
        for text in ["You must not guess", "Ask for approval", "La seguridad primero", "keep SECRETS out"] {
            assert!(critical(text).is_some(), "{text}");
        }
        assert_eq!(critical("Use tabs, nevertheless"), None);
    }

    #[test]
    fn taking_out_and_moving() {
        let document = Document::new("---\na: 1\n---\n# T\n\n- one\n- two\n- three");
        let (two, _) = document.find("u4").unwrap();
        assert_eq!(document.without(&two), "---\na: 1\n---\n# T\n\n- one\n- three");
        assert_eq!(document.moved(&two, false), "---\na: 1\n---\n# T\n\n- one\n- three\n\n- two\n");
        assert_eq!(document.moved(&two, true), "---\na: 1\n---\n- two\n\n# T\n\n- one\n- three");
        assert!(document.find("u9").is_none() && document.find("s1").is_some());
    }

    #[test]
    fn a_secret_is_not_in_an_excerpt() {
        let text = format!("\n\n  use ghp_{} here", "x9".repeat(18));
        assert_eq!(shorten(&text, 60), "use <github token> here");
        assert_eq!(shorten("abcdef", 4), "abc…");
    }

    proptest! {
        #[test]
        fn nothing_is_lost(lines in prop::collection::vec(prop::sample::select(vec![
            "", "# a", "## b", "- c", "  - d", "    e", "f", "```", "~~~", "1. g", "---", "===", "<!--", "-->", "\ti", "é ñ", "* * *",
        ]), 0..40), ends in any::<bool>()) {
            let text = lines.join("\n") + if ends { "\n" } else { "" };
            let document = Document::new(text.clone());
            // Those that hang from nobody, one after another, are the file.
            let whole: String =
                document.units.iter().filter(|one| one.parent.is_none()).map(|one| document.of(&one.bytes)).collect();
            prop_assert_eq!(whole.trim_start(), text.trim_start());
            for unit in &document.units {
                prop_assert_eq!(document.without(&unit.bytes).len() + unit.bytes.len(), text.len());
                document.moved(&unit.bytes, true);
                document.moved(&unit.bytes, false);
            }
        }
    }
}
