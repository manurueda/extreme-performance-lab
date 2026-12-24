//! Whether the index says the same as reading all the files.

use crate::filter::Filter;
use crate::index::{Page, View};
use crate::pattern::{Options, Pattern};
use crate::pieces::{Maker, PieceId};
use anyhow::Result;
use serde::Serialize;
use std::cell::RefCell;

/// What came out.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Report {
    /// Which code it was.
    pub revision: crate::Revision,
    /// How many patterns were looked for in both ways.
    pub patterns: usize,
    /// How many lines those patterns matched.
    pub lines: usize,
    /// How many files were read and compared with their piece.
    pub files: usize,
    /// What was not the same. If there is nothing here, the index is right.
    pub differences: Vec<String>,
}

/// Looks for each pattern in both ways, and makes every piece again to compare it with the one that we have.
pub fn verify(view: &View, patterns: &[(String, Options)]) -> Result<Report> {
    thread_local! {
        static MAKER: RefCell<Maker> = RefCell::default();
    }
    let read = |entry: &crate::files::Entry| entry.left_out.is_none();
    let all: Vec<usize> = view.files().iter().enumerate().filter(|(_, entry)| read(entry)).map(|(at, _)| at).collect();
    let mut differences = Vec::new();
    let kept = view.pieces()?;
    let made = view.read(&all, |at, content| {
        let id: PieceId = view.files()[at].piece;
        MAKER.with_borrow_mut(|maker| Some(&maker.make(id, content)) == kept.get(&id))
    })?;
    for (at, same) in all.iter().zip(made) {
        if !same {
            differences.push(format!("the piece of {} is not what the file says", view.files()[*at].path));
        }
    }
    let mut total = 0;
    for (text, options) in patterns {
        let pattern = Pattern::new(text, options)?;
        let by_hand = view.read(&all, |at, content| {
            let mut lines = Vec::new();
            pattern.lines(content, |line| {
                lines.push((at, line.number, line.column as u64 + 1));
                true
            });
            lines
        })?;
        let by_hand: Vec<(&str, u64, u64)> = by_hand
            .into_iter()
            .flatten()
            .map(|(at, line, column)| (view.files()[at].path.as_str(), line, column))
            .collect();
        let mut page = Page { limit: crate::index::LARGEST_PAGE, offset: 0 };
        let mut at = 0;
        // Every page, because pages can be wrong too. After some thousands of lines, only how many there are.
        loop {
            let answer = view.search(&pattern, &Filter::default(), page)?;
            let ours: Vec<_> = answer.found.iter().map(|one| (one.path.as_str(), one.line, one.column)).collect();
            let theirs = by_hand.get(at..at + ours.len()).unwrap_or_default();
            if ours != theirs || answer.total != by_hand.len() {
                differences.push(format!("{text:?}: {} lines, and {} by hand", answer.total, by_hand.len()));
                break;
            }
            at += ours.len();
            match answer.next.filter(|next| *next < 10_000) {
                Some(next) => page.offset = next,
                None => break,
            }
        }
        total += by_hand.len();
    }
    Ok(Report {
        revision: view.revision().clone(),
        patterns: patterns.len(),
        lines: total,
        files: all.len(),
        differences,
    })
}

/// Some patterns that make sense for this code: words, parts of words, whole lines and expressions from it, and some
/// that match everywhere and nowhere. They are always the same for the same files.
pub fn sample(view: &View, files: usize) -> Result<Vec<(String, Options)>> {
    let all: Vec<usize> =
        view.files().iter().enumerate().filter(|(_, entry)| entry.left_out.is_none()).map(|(at, _)| at).collect();
    let some: Vec<usize> = all.iter().copied().step_by(all.len().div_ceil(files.max(1)).max(1)).collect();
    let plain = Options::default;
    let literal = || Options { literal: true, ..plain() };
    let mut patterns = view.read(&some, |_, content| {
        let text = String::from_utf8_lossy(content);
        let lines: Vec<&str> = text.lines().filter(|line| line.trim().len() > 8 && line.len() < 200).collect();
        let Some(line) = lines.get(lines.len() / 2).copied().filter(|line| !line.contains('\u{fffd}')) else {
            return Vec::new();
        };
        let words: Vec<&str> =
            line.split(|char: char| !char.is_alphanumeric() && char != '_').filter(|word| word.len() > 2).collect();
        let mut patterns = vec![(line.trim().to_owned(), literal())];
        if let (Some(first), Some(last)) = (words.first(), words.last()) {
            patterns.push(((*first).to_owned(), Options { word: true, ..plain() }));
            patterns.push(((*last).to_uppercase(), Options { ignore_case: true, ..literal() }));
            patterns.push((format!("{}.*{}", regex::escape(first), regex::escape(last)), plain()));
            patterns.push((format!("^\\s*{}|{}$", regex::escape(first), regex::escape(last)), plain()));
        }
        patterns
    })?;
    patterns.push(vec![
        (r"\bfn\b|\bdef\b|\bfunc\b|\bfunction\b".to_owned(), plain()),
        (r"[0-9]{4,}".to_owned(), plain()),
        ("^$".to_owned(), plain()),
        ("nobody has ever written this in a file of theirs, or have they".to_owned(), literal()),
    ]);
    let mut patterns: Vec<_> = patterns.into_iter().flatten().collect();
    patterns.dedup();
    Ok(patterns)
}
