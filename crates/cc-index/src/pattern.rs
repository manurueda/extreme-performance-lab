//! What a file has to have for a regular expression to match in it.
//!
//! From the syntax of the expression comes a [`Need`] about groups of three bytes. It can let through a file where
//! nothing matches, because somebody looks at it with the real expression afterwards. What it can never do is to leave
//! out a file where something does.

use crate::pieces::Trigram;
use anyhow::Context;
use regex_syntax::hir::{Hir, HirKind};
use std::collections::BTreeSet;

/// How somebody wants to look for text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    /// The pattern is the text itself and not an expression.
    pub literal: bool,
    /// Upper and lower case are the same.
    pub ignore_case: bool,
    /// Only whole words.
    pub word: bool,
}

/// An expression that looks for something inside of a line, as grep does.
#[derive(Debug, Clone)]
pub struct Pattern {
    regex: regex::bytes::Regex,
    need: Need,
    /// It has a `\A` or a `\z`, which mean something else for a whole file than for a line.
    by_line: bool,
}

/// One line where something matches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Line<'a> {
    /// Its number, from 1.
    pub number: u64,
    /// The byte in the line where the first match begins, from 0.
    pub column: usize,
    /// The line, without its end.
    pub text: &'a [u8],
}

impl Pattern {
    /// Reads a pattern.
    pub fn new(pattern: &str, options: &Options) -> anyhow::Result<Self> {
        anyhow::ensure!(!pattern.is_empty(), "there is nothing to look for");
        anyhow::ensure!(pattern.len() <= 64 * 1024, "a pattern of more than 64 KiB");
        let mut source = if options.literal { regex::escape(pattern) } else { pattern.to_owned() };
        if options.word {
            source = format!(r"\b{{start-half}}(?:{source})\b{{end-half}}");
        }
        let hir = regex_syntax::ParserBuilder::new()
            .utf8(false)
            .multi_line(true)
            .case_insensitive(options.ignore_case)
            .build()
            .parse(&source)
            .with_context(|| format!("{pattern:?} is no regular expression"))?;
        let regex = regex::bytes::RegexBuilder::new(&source)
            .multi_line(true)
            .case_insensitive(options.ignore_case)
            .size_limit(32 << 20)
            .dfa_size_limit(32 << 20)
            .build()
            .with_context(|| format!("{pattern:?} is too much"))?;
        let looks = hir.properties().look_set();
        let by_line = looks.contains(regex_syntax::hir::Look::Start) || looks.contains(regex_syntax::hir::Look::End);
        Ok(Self { regex, need: read(&hir).need().simple(), by_line })
    }

    /// What a file has to have.
    pub fn need(&self) -> &Need {
        &self.need
    }

    /// Goes through the lines where it matches, until `each` says to stop.
    pub fn lines<'a>(&self, content: &'a [u8], mut each: impl FnMut(Line<'a>) -> bool) {
        let mut number = 1;
        let mut from = 0;
        while from < content.len() {
            // The first match in what is left says which lines need no look: if a line has one, then something matches
            // at that place in the whole text too, or before it.
            let start = if self.by_line {
                from
            } else {
                let Some(found) = self.regex.find_at(content, from) else { return };
                content[from..found.start()].iter().rposition(|byte| *byte == b'\n').map_or(from, |at| from + at + 1)
            };
            if start >= content.len() {
                return;
            }
            number += content[from..start].iter().filter(|byte| **byte == b'\n').count() as u64;
            let end = content[start..].iter().position(|byte| *byte == b'\n').map_or(content.len(), |at| start + at);
            let text = &content[start..end];
            if let Some(found) = self.regex.find(text)
                && !each(Line { number, column: found.start(), text })
            {
                return;
            }
            number += 1;
            from = end + 1;
        }
    }
}

/// What a file has to have so that something can match in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Need {
    /// Nothing: any file can have it.
    Nothing,
    /// These three bytes in a row.
    Three(Trigram),
    /// All of this.
    All(Vec<Need>),
    /// One of these. If there are none, no file can.
    Any(Vec<Need>),
}

impl Need {
    /// Whether something with these groups of three has it.
    pub fn met(&self, has: &impl Fn(Trigram) -> bool) -> bool {
        match self {
            Self::Nothing => true,
            Self::Three(three) => has(*three),
            Self::All(all) => all.iter().all(|one| one.met(has)),
            Self::Any(any) => any.iter().any(|one| one.met(has)),
        }
    }

    /// All the bytes of this text, three by three. Of a very long one, some: they are enough to tell files apart.
    fn text(text: &[u8]) -> Self {
        let mut all: Vec<Trigram> = text.windows(3).map(|three| [three[0], three[1], three[2]]).collect();
        all.sort_unstable();
        all.dedup();
        let step = all.len().div_ceil(LONG).max(1);
        let all: Vec<Trigram> = all.into_iter().step_by(step).collect();
        if all.is_empty() { Self::Nothing } else { Self::All(all.into_iter().map(Self::Three).collect()) }
    }

    /// The same with fewer words.
    fn simple(self) -> Self {
        match self {
            Self::All(all) => {
                let mut flat = Vec::new();
                for one in all {
                    match one.simple() {
                        Self::Nothing => {}
                        Self::All(more) => flat.extend(more),
                        one => flat.push(one),
                    }
                }
                let mut once: Vec<Self> = Vec::new();
                for one in flat {
                    if !once.contains(&one) {
                        once.push(one);
                    }
                }
                match once.len() {
                    0 => Self::Nothing,
                    1 => once.remove(0),
                    _ => Self::All(once),
                }
            }
            Self::Any(any) => {
                let mut any: Vec<Self> = any.into_iter().map(Self::simple).collect();
                if any.contains(&Self::Nothing) {
                    return Self::Nothing;
                }
                if any.len() == 1 { any.remove(0) } else { Self::Any(any) }
            }
            other => other,
        }
    }
}

/// The most different texts that we follow at once, and how long each can be. Above it they turn into a need.
const TEXTS: usize = 64;
const LONG: usize = 256;

type Texts = BTreeSet<Vec<u8>>;

/// What a part of an expression can match.
enum Part {
    /// Exactly one of these texts.
    Texts(Texts),
    /// Something that needs this.
    Else(Need),
}

impl Part {
    fn need(self) -> Need {
        match self {
            Self::Texts(texts) => any(&texts),
            Self::Else(need) => need,
        }
    }
}

fn any(texts: &Texts) -> Need {
    Need::Any(texts.iter().map(|text| Need::text(text)).collect())
}

fn read(hir: &Hir) -> Part {
    let one = |text: Vec<u8>| Part::Texts(BTreeSet::from([text]));
    match hir.kind() {
        // Neither takes any byte. Where they match is for the real expression.
        HirKind::Empty | HirKind::Look(_) => one(Vec::new()),
        HirKind::Literal(literal) => one(literal.0.to_vec()),
        HirKind::Class(class) => {
            // A class that is small is as many texts. If it has none, nothing can match.
            let mut texts = Texts::new();
            match class {
                regex_syntax::hir::Class::Unicode(class) => {
                    for range in class.iter() {
                        for char in range.start()..=range.end() {
                            texts.insert(char.to_string().into_bytes());
                            if texts.len() > TEXTS {
                                return Part::Else(Need::Nothing);
                            }
                        }
                    }
                }
                regex_syntax::hir::Class::Bytes(class) => {
                    for range in class.iter() {
                        for byte in range.start()..=range.end() {
                            texts.insert(vec![byte]);
                            if texts.len() > TEXTS {
                                return Part::Else(Need::Nothing);
                            }
                        }
                    }
                }
            }
            Part::Texts(texts)
        }
        HirKind::Capture(capture) => read(&capture.sub),
        HirKind::Repetition(repetition) => match (repetition.min, repetition.max) {
            (0, Some(0)) => one(Vec::new()),
            (0, Some(1)) => match read(&repetition.sub) {
                Part::Texts(mut texts) => {
                    texts.insert(Vec::new());
                    Part::Texts(texts)
                }
                Part::Else(_) => Part::Else(Need::Nothing),
            },
            (0, _) => Part::Else(Need::Nothing),
            (least, most) => {
                // So many times one behind the other, and then perhaps more, about which we say nothing.
                let times = least.min(8);
                let mut row = Row::new();
                for _ in 0..times {
                    row.add(read(&repetition.sub));
                }
                if most != Some(times) {
                    row.add(Part::Else(Need::Nothing));
                }
                row.end()
            }
        },
        HirKind::Concat(parts) => {
            let mut row = Row::new();
            for part in parts {
                row.add(read(part));
            }
            row.end()
        }
        HirKind::Alternation(parts) => {
            let mut together = Texts::new();
            let mut needs = Vec::new();
            for part in parts {
                match read(part) {
                    Part::Texts(texts) => together.extend(texts),
                    Part::Else(need) => needs.push(need),
                }
            }
            if needs.is_empty() && together.len() <= TEXTS {
                return Part::Texts(together);
            }
            if !together.is_empty() {
                needs.push(any(&together));
            }
            Part::Else(Need::Any(needs))
        }
    }
}

/// Parts one behind the other.
struct Row {
    /// What has come until now can end in any of these texts.
    texts: Texts,
    /// Whether `texts` is all that has come, and not only its end.
    whole: bool,
    needs: Vec<Need>,
}

impl Row {
    fn new() -> Self {
        Self { texts: BTreeSet::from([Vec::new()]), whole: true, needs: Vec::new() }
    }

    fn add(&mut self, part: Part) {
        match part {
            Part::Texts(more) => {
                if self.texts.len() * more.len() > TEXTS {
                    // Their needs are written down, and only their ends go on. If they are still too many, nothing does.
                    self.needs.push(any(&self.texts));
                    self.texts = self.texts.iter().map(|text| text[text.len().saturating_sub(2)..].to_vec()).collect();
                    self.whole = false;
                    if self.texts.len() * more.len() > TEXTS {
                        self.needs.push(any(&more));
                        self.texts = more;
                        return;
                    }
                }
                self.texts = self.texts.iter().flat_map(|a| more.iter().map(move |b| [&a[..], b].concat())).collect();
                if self.texts.iter().any(|text| text.len() > LONG) {
                    self.needs.push(any(&self.texts));
                    self.texts = self.texts.iter().map(|text| text[text.len().saturating_sub(2)..].to_vec()).collect();
                    self.whole = false;
                }
            }
            Part::Else(need) => {
                self.needs.push(any(&self.texts));
                self.needs.push(need);
                self.texts = BTreeSet::from([Vec::new()]);
                self.whole = false;
            }
        }
    }

    fn end(mut self) -> Part {
        if self.whole {
            return Part::Texts(self.texts);
        }
        self.needs.push(any(&self.texts));
        Part::Else(Need::All(self.needs))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn need(pattern: &str) -> Need {
        Pattern::new(pattern, &Options::default()).unwrap().need().clone()
    }

    fn three(text: &str) -> Need {
        Need::Three(text.as_bytes().try_into().unwrap())
    }

    fn lines(pattern: &str, options: &Options, text: &str) -> Vec<(u64, usize)> {
        let mut all = Vec::new();
        Pattern::new(pattern, options).unwrap().lines(text.as_bytes(), |line| {
            all.push((line.number, line.column));
            true
        });
        all
    }

    /// What grep does, said in the simplest way.
    fn by_hand(pattern: &str, options: &Options, text: &str) -> Vec<(u64, usize)> {
        let pattern = Pattern::new(pattern, options).unwrap();
        if text.is_empty() {
            return Vec::new();
        }
        let text = text.strip_suffix('\n').unwrap_or(text);
        let found = text.split('\n').enumerate();
        found.filter_map(|(at, line)| Some((at as u64 + 1, pattern.regex.find(line.as_bytes())?.start()))).collect()
    }

    #[test]
    fn known_needs() {
        assert_eq!(need("abc"), three("abc"));
        assert_eq!(need("abcd"), Need::All(vec![three("abc"), three("bcd")]));
        assert_eq!(need("ab"), Need::Nothing);
        assert_eq!(need("abc|xyz"), Need::Any(vec![three("abc"), three("xyz")]));
        assert_eq!(need("abc|x"), Need::Nothing);
        assert_eq!(need("abc.*xyz"), Need::All(vec![three("abc"), three("xyz")]));
        assert_eq!(need("ab[cd]"), Need::Any(vec![three("abc"), three("abd")]));
        assert_eq!(need("^(abc)$"), three("abc"));
        assert_eq!(need("(abc)+"), three("abc"));
        assert_eq!(need("(abc)*"), Need::Nothing);
        assert_eq!(need(r"\babc\b"), three("abc"));
        assert_eq!(need(r"[a&&b]"), Need::Any(vec![]));
        assert!(matches!(
            Pattern::new("abc", &Options { ignore_case: true, ..Options::default() }).unwrap().need(),
            Need::Any(some) if some.len() == 8
        ));
    }

    #[test]
    fn lines_are_those_of_grep() {
        let plain = Options::default();
        assert_eq!(lines("b", &plain, "abc\nxyz\nb\n"), [(1, 1), (3, 0)]);
        // What would go from one line to the next does not match, and does not hide what is behind it.
        assert_eq!(lines(r"a\sb", &plain, "a\nb\na b"), [(3, 0)]);
        assert_eq!(lines(r"a\s*b?", &plain, "xa\nb"), [(1, 1)]);
        assert_eq!(lines("^b$", &plain, "ab\nb\n"), [(2, 0)]);
        assert_eq!(lines(r"\Ab\z", &plain, "ab\nb\nb"), [(2, 0), (3, 0)]);
        assert_eq!(lines("^", &plain, "a\n\nb\n"), [(1, 0), (2, 0), (3, 0)]);
        assert_eq!(lines("a.c", &Options { literal: true, ..plain.clone() }, "abc\na.c"), [(2, 0)]);
        assert_eq!(lines("ab", &Options { word: true, ..plain.clone() }, "xab\nab.\nab_"), [(2, 0)]);
        assert_eq!(lines("AB", &Options { ignore_case: true, ..plain }, "xab\nb"), [(1, 1)]);
        assert!(Pattern::new("(", &Options::default()).is_err());
        assert!(Pattern::new("", &Options::default()).is_err());
    }

    /// Expressions over few letters, so that they match often.
    fn expression() -> impl Strategy<Value = String> {
        let leaf = prop_oneof![
            6 => "[ab]{1,5}",
            1 => Just(".".to_owned()),
            1 => Just("[ab]".to_owned()),
            1 => Just("[^a]".to_owned()),
            1 => Just(r"\s".to_owned()),
            1 => Just("^".to_owned()),
            1 => Just("$".to_owned()),
            1 => Just(r"\b".to_owned()),
            1 => Just(r"\A".to_owned()),
            1 => Just(r"\z".to_owned()),
        ];
        leaf.prop_recursive(4, 24, 4, |inner| {
            prop_oneof![
                4 => prop::collection::vec(inner.clone(), 2..5).prop_map(|parts| parts.concat()),
                2 => prop::collection::vec(inner.clone(), 2..4).prop_map(|parts| format!("(?:{})", parts.join("|"))),
                1 => (inner.clone(), prop_oneof!["\\?", "\\*", "\\+", "\\{2\\}", "\\{1,3\\}", "\\{2,\\}"])
                    .prop_map(|(part, times)| format!("(?:{part}){times}")),
            ]
        })
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(2000))]

        #[test]
        fn no_file_is_left_out_and_no_line_is_missing(
            pattern in expression(),
            text in "[abB \n]{0,60}",
            ignore_case: bool,
            word: bool,
        ) {
            let options = Options { ignore_case, word, literal: false };
            let expected = by_hand(&pattern, &options, &text);
            prop_assert_eq!(&lines(&pattern, &options, &text), &expected);
            if !expected.is_empty() {
                let need = Pattern::new(&pattern, &options).unwrap().need().clone();
                let bytes = text.as_bytes();
                prop_assert!(need.met(&|three| bytes.windows(3).any(|some| some == three)), "{:?}", need);
            }
        }
    }
}
