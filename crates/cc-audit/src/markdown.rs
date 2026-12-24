//! What we need from Markdown: what is text and what is code, sentences with their line, and what a file mentions.

use crate::clean::pattern;
use crate::heading::Heading;
use regex::Regex;
use std::sync::LazyLock;

/// A line of a file.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Line<'a> {
    /// Its number, from 1.
    pub number: usize,
    pub text: &'a str,
    pub kind: Kind<'a>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind<'a> {
    Text,
    /// Inside of a block of code, in this language if it says it.
    Code(&'a str),
    /// A line with ``` or ~~~.
    Fence,
    /// Inside of `<!-- -->`, which Claude Code takes out.
    Comment,
    Heading,
}

/// The lines of a file, each with what it is.
pub(crate) fn lines(text: &str) -> Vec<Line<'_>> {
    let skipped = Heading::of(text).lines;
    let mut fence: Option<(&str, &str)> = None;
    let mut comment = false;
    let mut all = Vec::new();
    for (at, text) in text.lines().enumerate() {
        let trimmed = text.trim_start();
        let mark = ["```", "~~~"].into_iter().find(|mark| trimmed.starts_with(mark));
        let kind = if at < skipped {
            Kind::Heading
        } else if let Some((open, language)) = fence {
            if mark == Some(open) && trimmed.trim_end().chars().all(|one| open.starts_with(one)) {
                fence = None;
                Kind::Fence
            } else {
                Kind::Code(language)
            }
        } else if comment || trimmed.starts_with("<!--") {
            comment = !trimmed.contains("-->");
            Kind::Comment
        } else if let Some(mark) = mark {
            fence = Some((mark, trimmed.trim_start_matches(['`', '~']).split_whitespace().next().unwrap_or_default()));
            Kind::Fence
        } else {
            Kind::Text
        };
        all.push(Line { number: at + 1, text, kind });
    }
    all
}

/// How many bytes Claude gets of a file: without its heading and its comments.
pub(crate) fn sent_bytes(text: &str) -> u64 {
    let counts = |line: &&Line<'_>| !matches!(line.kind, Kind::Heading | Kind::Comment);
    lines(text).iter().filter(counts).map(|line| line.text.len() as u64 + 1).sum()
}

/// The same line with what is between backticks as spaces.
fn without_code(text: &str) -> String {
    static CODE: LazyLock<Regex> = LazyLock::new(|| pattern(r"`[^`]*`"));
    CODE.replace_all(text, |found: &regex::Captures<'_>| " ".repeat(found[0].len())).into_owned()
}

/// What a file imports with `@path`, and in which line.
pub(crate) fn imports(text: &str) -> Vec<(usize, String)> {
    static IMPORT: LazyLock<Regex> = LazyLock::new(|| pattern(r#"(?:^|\s)@((?:[^\s\\"'`]|\\ )+)"#));
    let mut all = Vec::new();
    for line in lines(text).iter().filter(|line| line.kind == Kind::Text) {
        for found in IMPORT.captures_iter(&without_code(line.text)) {
            all.push((line.number, found[1].replace("\\ ", " ")));
        }
    }
    all
}

/// What is between backticks, and in which line.
pub(crate) fn spans(text: &str) -> Vec<(usize, String)> {
    static CODE: LazyLock<Regex> = LazyLock::new(|| pattern(r"`([^`]+)`"));
    let texts = lines(text).into_iter().filter(|line| line.kind == Kind::Text);
    texts
        .flat_map(|line| CODE.captures_iter(line.text).map(move |one| (line.number, one[1].trim().to_owned())))
        .collect()
}

/// Where the links to files go, and in which line.
pub(crate) fn links(text: &str) -> Vec<(usize, String)> {
    static LINK: LazyLock<Regex> = LazyLock::new(|| pattern(r"\]\(([^)\s]+)\)"));
    let mut all = Vec::new();
    for line in lines(text).iter().filter(|line| line.kind == Kind::Text) {
        for found in LINK.captures_iter(&without_code(line.text)) {
            let target = found[1].split('#').next().unwrap_or_default();
            if !target.is_empty() && !target.contains(':') {
                all.push((line.number, target.to_owned()));
            }
        }
    }
    all
}

/// The commands in the blocks of code for a shell, and in which line.
pub(crate) fn commands(text: &str) -> Vec<(usize, String)> {
    let shell = |line: &Line<'_>| matches!(line.kind, Kind::Code("sh" | "bash" | "shell" | "zsh" | "console"));
    let clean = |line: Line<'_>| (line.number, line.text.trim().trim_start_matches("$ ").to_owned());
    lines(text)
        .into_iter()
        .filter(shell)
        .map(clean)
        .filter(|(_, one)| !one.is_empty() && !one.starts_with('#'))
        .collect()
}

/// A sentence of a file, and the line where it begins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Statement {
    pub line: usize,
    pub text: String,
}

/// The sentences of a file. Titles, tables and code are not sentences.
pub(crate) fn statements(text: &str) -> Vec<Statement> {
    static ITEM: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s*(?:[-*+]|\d+[.)])\s+(?:\[[ xX]\]\s+)?"));
    let mut all = Vec::new();
    // A paragraph, and where each of its lines begins in it.
    let mut block = String::new();
    let mut starts: Vec<(usize, usize)> = Vec::new();
    let mut close = |block: &mut String, starts: &mut Vec<(usize, usize)>| {
        for (from, sentence) in sentences(block) {
            let line = starts.iter().rev().find(|(at, _)| *at <= from).map_or(0, |(_, line)| *line);
            all.push(Statement { line, text: sentence.to_owned() });
        }
        block.clear();
        starts.clear();
    };
    for line in lines(text) {
        let trimmed = line.text.trim();
        let plain = line.kind == Kind::Text && !trimmed.is_empty() && !trimmed.starts_with(['#', '|']);
        let item = ITEM.find(line.text).map(|found| found.end());
        if !plain || item.is_some() {
            close(&mut block, &mut starts);
        }
        if plain {
            if !block.is_empty() {
                block.push(' ');
            }
            starts.push((block.len(), line.number));
            block.push_str(line.text[item.unwrap_or(0)..].trim().trim_start_matches("> "));
        }
    }
    close(&mut block, &mut starts);
    all
}

/// Where each sentence begins, and what it says. A point inside of a name does not end one.
fn sentences(block: &str) -> Vec<(usize, &str)> {
    static END: LazyLock<Regex> = LazyLock::new(|| pattern(r"[.!?;]\s+"));
    let mut all = Vec::new();
    let mut from = 0;
    for end in END.find_iter(block).map(|end| end.end()).chain([block.len()]) {
        let one = &block[from..end];
        if one.chars().any(char::is_alphanumeric) {
            all.push((from, one.trim()));
        }
        from = end;
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "---\npaths: x\n---\n# Title\n\nUse tabs. Never\nuse spaces!\n<!-- @no.md\nhidden -->\n- See @docs/a\\ b.md and `@not.md`\n- mail me@x.org\n```bash\n# no\n$ make all\n@no.md\n```\n[x](docs/b.md#part) [y](https://a.b)\n";

    #[test]
    fn code_and_comments_are_not_text() {
        assert_eq!(imports(FILE), [(10, "docs/a b.md".to_owned())]);
        assert_eq!(links(FILE), [(17, "docs/b.md".to_owned())]);
        assert_eq!(commands(FILE), [(14, "make all".to_owned()), (15, "@no.md".to_owned())]);
        assert_eq!(spans(FILE), [(10, "@not.md".to_owned())]);
        let hidden = "---\npaths: x\n---\n<!-- @no.md\nhidden -->\n".len() as u64;
        assert_eq!(sent_bytes(FILE), FILE.len() as u64 - hidden);
    }

    #[test]
    fn a_sentence_knows_its_line() {
        let all = statements(FILE);
        let find = |text: &str| all.iter().find(|one| one.text.starts_with(text)).unwrap().line;
        assert_eq!(find("Use tabs"), 6);
        assert_eq!(find("Never use spaces"), 6);
        assert_eq!(find("See @docs"), 10);
        assert!(all.iter().all(|one| !one.text.contains("hidden") && !one.text.contains("Title")));
    }

    #[test]
    fn a_fence_closes_only_with_its_own_mark() {
        let text = "~~~md\n```\nin\n~~~\nout\n````\nx";
        let kinds: Vec<_> = lines(text).iter().map(|line| line.kind).collect();
        use Kind::*;
        assert_eq!(kinds, [Fence, Code("md"), Code("md"), Fence, Text, Fence, Code("")]);
    }
}
