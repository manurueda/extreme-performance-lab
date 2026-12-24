//! Which files somebody wants to hear about.

use crate::symbols::Language;
use anyhow::{Context, Result};
use regex::Regex;

/// Which files somebody wants to hear about. Without anything, all of them.
#[derive(Debug, Clone, Default)]
pub struct Filter {
    yes: Vec<Regex>,
    no: Vec<Regex>,
    language: Option<Language>,
}

impl Filter {
    /// From paths and globs, as `src/`, `*.rs`, `crates/*/src/**` or `!tests/`. One without a `/` is for any folder. A
    /// `!` in front leaves out. What is not a glob is a file or a whole folder.
    pub fn new(globs: &[String], language: Option<Language>) -> Result<Self> {
        let mut filter = Self { language, ..Self::default() };
        for glob in globs {
            let (list, glob) = match glob.strip_prefix('!') {
                Some(glob) => (&mut filter.no, glob),
                None => (&mut filter.yes, glob.as_str()),
            };
            let regex = regex(glob);
            list.push(Regex::new(&regex).with_context(|| format!("{glob:?} is no path and no glob"))?);
        }
        Ok(filter)
    }

    /// Whether this file is one of them.
    pub fn takes(&self, path: &str) -> bool {
        self.language.is_none_or(|language| {
            let is = Language::of(path);
            // Whoever says TypeScript means the files with JSX too.
            is == Some(language) || (language == Language::TypeScript && is == Some(Language::Tsx))
        }) && (self.yes.is_empty() || self.yes.iter().any(|glob| glob.is_match(path)))
            && !self.no.iter().any(|glob| glob.is_match(path))
    }
}

fn regex(glob: &str) -> String {
    let glob = glob.strip_prefix("./").unwrap_or(glob);
    let glob = if glob == "." { "" } else { glob };
    let (glob, anchored) = match glob.strip_prefix('/') {
        Some(glob) => (glob, true),
        None => (glob, glob.trim_end_matches('/').contains('/')),
    };
    let glob = glob.trim_end_matches('/');
    let mut out = String::from(if anchored || glob.is_empty() { "^" } else { "^(?:.*/)?" });
    let mut chars = glob.chars().peekable();
    let mut braces = 0;
    while let Some(char) = chars.next() {
        match char {
            '*' if chars.next_if_eq(&'*').is_some() => {
                // `**/` can be no folder at all.
                if chars.next_if_eq(&'/').is_some() { out.push_str("(?:.*/)?") } else { out.push_str(".*") }
            }
            '*' => out.push_str("[^/]*"),
            '?' => out.push_str("[^/]"),
            '{' => {
                braces += 1;
                out.push_str("(?:");
            }
            '}' if braces > 0 => {
                braces -= 1;
                out.push(')');
            }
            ',' if braces > 0 => out.push('|'),
            char => out.push_str(&regex::escape(char.encode_utf8(&mut [0; 4]))),
        }
    }
    // A folder is everything inside of it.
    out.push_str(if glob.is_empty() { "" } else { "(?:/.*)?$" });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn takes(globs: &[&str], path: &str) -> bool {
        Filter::new(&globs.iter().map(ToString::to_string).collect::<Vec<_>>(), None).unwrap().takes(path)
    }

    #[test]
    fn globs_are_those_that_people_write() {
        for (glob, path, expected) in [
            ("*.rs", "src/a.rs", true),
            ("*.rs", "src/a.rst", false),
            ("src", "src/a.rs", true),
            ("src/", "lib/src/a.rs", true),
            ("/src", "lib/src/a.rs", false),
            ("./src/a.rs", "src/a.rs", true),
            ("src/*.rs", "src/b/a.rs", false),
            ("src/**/*.rs", "src/b/c/a.rs", true),
            ("src/**/*.rs", "src/a.rs", true),
            ("src/**", "src/b/c", true),
            ("*.{ts,tsx}", "a/b.tsx", true),
            ("a?c", "abc", true),
            ("a?c", "a/c", false),
            ("a+b", "a+b", true),
            ("[id].ts", "app/[id].ts", true),
            (".", "anything/at.all", true),
        ] {
            assert_eq!(takes(&[glob], path), expected, "{glob} {path}");
        }
        assert!(takes(&["src", "!*.md"], "src/a.rs"));
        assert!(!takes(&["src", "!*.md"], "src/a.md"));
        assert!(takes(&["!*.md"], "b"));
        assert!(Filter::new(&["{a".to_owned()], None).is_err());
        assert!(Filter::new(&[], Some(Language::TypeScript)).unwrap().takes("a.tsx"));
        assert!(!Filter::new(&[], Some(Language::Rust)).unwrap().takes("a.py"));
    }
}
