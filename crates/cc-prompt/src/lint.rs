//! What is said twice, what contradicts itself, and what points to nothing.
//!
//! These are simple rules that read words and not meaning, so each finding is something to look at and not a verdict.
//! No command that a file names is ever run.

use crate::units::{Document, Kind, shorten};
use crate::{files, tokens};
use anyhow::Result;
use regex::Regex;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// More parts than this are not compared with each other.
const MOST_PARTS: usize = 4000;

/// How many files and folders are looked at to find one by its name.
const MOST_ENTRIES: usize = 50_000;

/// From here on Claude Code itself warns, with a window of 200,000 tokens.
const LARGE_CHARACTERS: usize = 40_000;

/// The documentation of Claude Code asks for fewer lines than this.
const MANY_LINES: usize = 200;

/// What kind of finding it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum What {
    /// It says the same as another part.
    Duplicate,
    /// It says nearly the same as another part.
    NearDuplicate,
    /// One part says always, and another one never.
    Contradiction,
    /// It names a file that is not there.
    MissingFile,
    /// It names a command that is not here.
    MissingCommand,
    /// It is larger than what Claude Code recommends.
    Large,
}

/// Something to look at.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Finding {
    /// What kind it is.
    pub what: What,
    /// In which file.
    pub file: PathBuf,
    /// In which line.
    pub line: usize,
    /// In words.
    pub say: String,
    /// The other place, if there are two.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other: Option<(PathBuf, usize)>,
}

/// How large a file is.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Sized {
    /// The file.
    pub file: PathBuf,
    /// Its bytes.
    pub bytes: usize,
    /// Its lines.
    pub lines: usize,
    /// About how many tokens it has: see [`crate::tokens`].
    pub estimated_tokens: u64,
}

/// What was found in some files.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Report {
    /// How large each file is.
    pub sizes: Vec<Sized>,
    /// What to look at, by file and line.
    pub findings: Vec<Finding>,
    /// What could not be looked at.
    pub notes: Vec<String>,
}

/// A piece of text with where it is.
struct Part<'a> {
    file: &'a Path,
    line: usize,
    text: String,
    words: Vec<String>,
}

fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("our patterns are right")
}

/// Looks at these files. `path` is the `PATH` where commands are looked for, and `home` is what `~` means.
pub fn lint(paths: &[PathBuf], path: Option<&std::ffi::OsStr>, home: Option<&Path>) -> Result<Report> {
    let mut report = Report { sizes: Vec::new(), findings: Vec::new(), notes: Vec::new() };
    let mut documents = Vec::new();
    for file in paths {
        let document = Document::new(files::read_text(file)?);
        size(file, &document.text, &mut report);
        documents.push((file.as_path(), document));
    }
    repeated(&documents, &mut report);
    contradictions(&documents, &mut report);
    for (file, document) in &documents {
        references(file, document, path, home, &mut report);
    }
    report.findings.sort_by(|one, other| (&one.file, one.line, one.what).cmp(&(&other.file, other.line, other.what)));
    report.findings.dedup();
    Ok(report)
}

fn size(file: &Path, text: &str, report: &mut Report) {
    let (lines, characters) = (text.lines().count(), text.chars().count());
    let mut large = |say: String| {
        report.findings.push(Finding { what: What::Large, file: file.to_owned(), line: 1, say, other: None });
    };
    if characters >= LARGE_CHARACTERS {
        large(format!("{characters} characters: Claude Code warns from {LARGE_CHARACTERS}"));
    } else if lines > MANY_LINES {
        large(format!("{lines} lines: Claude Code recommends fewer than {MANY_LINES}"));
    }
    report.sizes.push(Sized { file: file.to_owned(), bytes: text.len(), lines, estimated_tokens: tokens(text) });
}

/// The words of a text, without marks and in small letters.
fn words(text: &str) -> Vec<String> {
    text.split(|one: char| !one.is_alphanumeric() && one != '\'' && one != '’')
        .map(|word| word.trim_matches(['\'', '’']).replace('’', "'").to_lowercase())
        .filter(|word| !word.is_empty())
        .collect()
}

/// The parts of all the files that say something: paragraphs, blocks of code, and items without those below them.
fn parts<'a>(documents: &'a [(&'a Path, Document)]) -> Vec<Part<'a>> {
    let mut parts = Vec::new();
    for (file, document) in documents {
        for (place, unit) in document.units.iter().enumerate() {
            if matches!(unit.kind, Kind::FrontMatter | Kind::Heading | Kind::Comment) {
                continue;
            }
            let child = document.units[place + 1..].iter().find(|other| other.parent == Some(place));
            let end = child.map_or(unit.bytes.end, |child| child.bytes.start);
            let text = document.of(&(unit.bytes.start..end)).to_owned();
            parts.push(Part { file, line: unit.line, words: words(&text), text });
        }
    }
    parts
}

/// How much two sets have in common, from 0 to 1.
fn alike<T: Eq + std::hash::Hash>(one: &HashSet<T>, other: &HashSet<T>) -> f64 {
    let both = one.intersection(other).count();
    let all = one.len() + other.len() - both;
    if all == 0 { 0.0 } else { both as f64 / all as f64 }
}

fn repeated(documents: &[(&Path, Document)], report: &mut Report) {
    // Short ones repeat without meaning anything: "Yes.", "For example:".
    let mut parts: Vec<_> = parts(documents).into_iter().filter(|part| part.words.len() >= 4).collect();
    if parts.len() > MOST_PARTS {
        report.notes.push(format!("only the first {MOST_PARTS} parts were compared, of {}", parts.len()));
        parts.truncate(MOST_PARTS);
    }
    // Its words, and its pairs of words.
    type Sets<'a> = (HashSet<&'a str>, HashSet<(&'a str, &'a str)>);
    let sets: Vec<Sets> = parts
        .iter()
        .map(|part| {
            let words: Vec<&str> = part.words.iter().map(String::as_str).collect();
            (words.iter().copied().collect(), words.windows(2).map(|two| (two[0], two[1])).collect())
        })
        .collect();
    for (place, part) in parts.iter().enumerate() {
        // Each one is said once, with the first one that it is like.
        let found = parts[..place].iter().enumerate().find_map(|(other, first)| {
            if first.words == part.words {
                return Some((first, What::Duplicate));
            }
            let (short, long) = (first.words.len().min(part.words.len()), first.words.len().max(part.words.len()));
            if short < 6 || short * 3 < long * 2 {
                return None;
            }
            // The same words, and mostly one after another in the same way.
            let near = alike(&sets[other].0, &sets[place].0) >= 0.7 && alike(&sets[other].1, &sets[place].1) >= 0.5;
            // If one says yes and the other says no, they are not the same: that is for the contradictions.
            let turned = polarity(&first.text) != polarity(&part.text);
            (near && !turned).then_some((first, What::NearDuplicate))
        });
        if let Some((first, what)) = found {
            let how = if what == What::Duplicate { "the same" } else { "nearly the same" };
            report.findings.push(Finding {
                what,
                file: part.file.to_owned(),
                line: part.line,
                say: format!("says {how}: “{}”", shorten(&part.text, 60)),
                other: Some((first.file.to_owned(), first.line)),
            });
        }
    }
}

static NO: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?i)\b(never|must\s+not|mustn['’]t|do\s+not|don['’]t|should\s+not|shouldn['’]t|avoid|nunca|jamás|no\s+debes)\b",
    )
});
static YES: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)\b(always|must|should|siempre|debes)\b"));

/// Whether a sentence says no.
fn polarity(sentence: &str) -> bool {
    NO.is_match(sentence)
}

/// Words that do not say what a rule is about.
const EMPTY: [&str; 24] = [
    "a", "an", "the", "to", "of", "it", "is", "be", "you", "your", "any", "all", "ever", "please", "and", "in", "el",
    "la", "los", "las", "un", "una", "de", "que",
];

fn contradictions(documents: &[(&Path, Document)], report: &mut Report) {
    static ENDS: LazyLock<Regex> = LazyLock::new(|| pattern(r"[.!?;:]\s+|[.!?;:]$|\n\s*\n"));
    static TURNS: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"(?i),\s+(?:and\s+|but\s+|y\s+|pero\s+)?(always|never|siempre|nunca)\b"));
    struct Rule<'a> {
        file: &'a Path,
        line: usize,
        text: String,
        no: bool,
        strong: bool,
        about: BTreeSet<String>,
    }
    let mut rules: Vec<Rule> = Vec::new();
    // Only the words that a rule turns on are worth comparing, and each word brings those that have it.
    let mut with = BTreeMap::<String, Vec<usize>>::new();
    for part in parts(documents) {
        let text = TURNS.replace_all(&part.text, "\n\n$1");
        for sentence in ENDS.split(&text) {
            let no = polarity(sentence);
            let rest = YES.replace_all(&NO.replace_all(sentence, " "), " ").into_owned();
            let about: BTreeSet<String> =
                words(&rest).into_iter().filter(|word| !EMPTY.contains(&word.as_str())).collect();
            if about.is_empty() || about.len() > 24 || rules.len() >= MOST_PARTS {
                continue;
            }
            let strong = no || YES.is_match(sentence);
            // Two rules turn around each other if they are about the same: all the words, or nearly all if both say
            // it with a strong word.
            let mut seen = BTreeSet::new();
            for other in about.iter().filter_map(|word| with.get(word)).flatten().copied() {
                let first = &rules[other];
                if first.no == no || !seen.insert(other) {
                    continue;
                }
                let both = first.about.intersection(&about).count();
                let all = first.about.len() + about.len() - both;
                let enough = if first.strong && strong { both * 10 >= all * 7 } else { both == all };
                if enough {
                    report.findings.push(Finding {
                        what: What::Contradiction,
                        file: part.file.to_owned(),
                        line: part.line,
                        say: format!("“{}” against “{}”", shorten(sentence, 50), shorten(&first.text, 50)),
                        other: Some((first.file.to_owned(), first.line)),
                    });
                }
            }
            for word in &about {
                with.entry(word.clone()).or_default().push(rules.len());
            }
            rules.push(Rule { file: part.file, line: part.line, text: sentence.to_owned(), no, strong, about });
        }
    }
    if rules.len() >= MOST_PARTS {
        report.notes.push(format!("contradictions were only looked for in the first {MOST_PARTS} sentences"));
    }
}

/// Endings of files that people name in instructions. Without a folder, `.js` is nearly always the name of a library.
const ENDINGS: [&str; 26] = [
    "rs", "toml", "md", "json", "jsonl", "yml", "yaml", "ts", "tsx", "mjs", "py", "sh", "zsh", "sql", "txt", "lock",
    "css", "html", "go", "swift", "rb", "c", "h", "cpp", "xml", "plist",
];

/// What a shell knows by itself.
const SHELL: [&str; 42] = [
    "if", "then", "else", "elif", "fi", "for", "while", "until", "do", "done", "case", "esac", "function", "select",
    "cd", "echo", "export", "set", "unset", "source", "alias", "exit", "return", "read", "test", "true", "false",
    "eval", "exec", "local", "shift", "trap", "wait", "type", "printf", "pushd", "popd", "command", "builtin", "time",
    "ulimit", "umask",
];

/// The files around the ones that are looked at.
struct Around<'a> {
    /// The folder of the file.
    folder: PathBuf,
    /// The folder of the repository, or the same one.
    root: PathBuf,
    home: Option<&'a Path>,
    path: Option<&'a std::ffi::OsStr>,
    /// The names of all the files in the repository, when somebody asked. Nothing if there are too many.
    names: std::cell::OnceCell<Option<HashSet<std::ffi::OsString>>>,
}

impl Around<'_> {
    /// Where a path could be: from the folder of the file, or from the root.
    fn has(&self, name: &str) -> bool {
        if let Some(rest) = name.strip_prefix("~/") {
            // If nobody says where that is, nobody can say that it is not there.
            return self.home.is_none_or(|home| home.join(rest).exists());
        }
        self.folder.join(name).exists() || self.root.join(name).exists()
    }

    /// Whether some file in the repository has this name. If there are too many to know, it has.
    fn has_name(&self, name: &str) -> bool {
        let names = self.names.get_or_init(|| {
            let mut names = HashSet::new();
            let mut waiting = vec![self.root.clone()];
            let mut looked = 0;
            while let Some(folder) = waiting.pop() {
                for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
                    looked += 1;
                    if looked > MOST_ENTRIES {
                        return None;
                    }
                    let name = entry.file_name();
                    let folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
                    if folder && ![".git", "target", "node_modules"].iter().any(|skip| name == *skip) {
                        waiting.push(entry.path());
                    }
                    names.insert(name);
                }
            }
            Some(names)
        });
        names.as_ref().is_none_or(|names| names.contains(std::ffi::OsStr::new(name)))
    }

    fn has_command(&self, name: &str) -> bool {
        if name.contains('/') {
            return self.has(name);
        }
        let Some(path) = self.path else { return true };
        SHELL.contains(&name) || std::env::split_paths(path).any(|folder| folder.join(name).is_file())
    }

    /// Whether a `package.json` has this script. If there is none, or it cannot be read, nobody knows.
    fn lacks_script(&self, name: &str) -> bool {
        let read = |folder: &Path| files::read_text(&folder.join("package.json")).ok();
        let Some(text) = read(&self.folder).or_else(|| read(&self.root)) else { return false };
        serde_json::from_str::<serde_json::Value>(&text).is_ok_and(|package| package["scripts"].get(name).is_none())
    }

    /// Whether the `Makefile` says how to make everything that it can make, and this is not there.
    fn lacks_target(&self, name: &str) -> bool {
        let read = |folder: &Path| files::read_text(&folder.join("Makefile")).ok();
        let Some(text) = read(&self.folder).or_else(|| read(&self.root)) else { return false };
        // With these it makes things that are not written there.
        let open = text.lines().any(|line| line.starts_with("include") || line.contains('%') || line.contains("$("));
        !open
            && !text.lines().any(|line| {
                line.split_once(':').is_some_and(|(names, _)| names.split_whitespace().any(|one| one == name))
            })
    }
}

fn references(
    file: &Path,
    document: &Document,
    path: Option<&std::ffi::OsStr>,
    home: Option<&Path>,
    report: &mut Report,
) {
    static SPAN: LazyLock<Regex> = LazyLock::new(|| pattern(r"`([^`\n]+)`"));
    static IMPORT: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"(?m)(?:^|\s)@((?:~|\.{1,2})?/?(?:\\ |[A-Za-z0-9_./\-])+)"));
    let folder = file.parent().filter(|folder| !folder.as_os_str().is_empty()).unwrap_or(Path::new(".")).to_owned();
    let folder = folder.canonicalize().unwrap_or(folder);
    let root = folder.ancestors().find(|above| above.join(".git").exists()).unwrap_or(&folder).to_owned();
    let around = Around { folder, root, home, path, names: std::cell::OnceCell::new() };
    let mut say = |what, at: usize, say: String| {
        let line = document.text[..at].matches('\n').count() + 1;
        report.findings.push(Finding { what, file: file.to_owned(), line, say, other: None });
    };

    for unit in document.units.iter().filter(|unit| unit.parent.is_none()) {
        if matches!(unit.kind, Kind::FrontMatter | Kind::Comment) {
            continue;
        }
        let text = document.of(&unit.bytes);
        // First the blocks of code, also those in a list, and what is left is prose.
        let mut prose = String::with_capacity(text.len());
        let mut block: Option<bool> = None;
        let mut start = unit.bytes.start;
        for line in text.split_inclusive('\n') {
            let mark = line.trim().starts_with("```") || line.trim().starts_with("~~~");
            match (mark, block) {
                (true, None) => {
                    let language = line.trim().trim_start_matches(['`', '~']).trim().to_lowercase();
                    block = Some(["sh", "bash", "zsh", "shell", "console"].contains(&language.as_str()));
                }
                (true, Some(_)) => block = None,
                (false, Some(true)) => {
                    if let Some(problem) = command(line, &around) {
                        say(What::MissingCommand, start, problem);
                    }
                }
                _ => {}
            }
            if mark || block.is_some() {
                // As many bytes as there were, so that places stay right.
                prose.extend(
                    line.chars().map(|one| if one == '\n' { "\n".to_owned() } else { " ".repeat(one.len_utf8()) }),
                );
            } else {
                prose.push_str(line);
            }
            start += line.len();
        }
        for span in SPAN.captures_iter(&prose) {
            let (span, at) = (span[1].trim(), unit.bytes.start + span.get(0).map_or(0, |all| all.start()));
            if span.contains(char::is_whitespace) {
                // Words with an option, or a script by its path, are a command. The rest can be anything.
                let first = span.split_whitespace().next().unwrap_or_default();
                let sure = span.split_whitespace().skip(1).any(|word| word.starts_with("--") && word.len() > 3);
                let known = ["npm", "pnpm", "yarn", "bun", "make"].contains(&first);
                if (sure || known || first.starts_with("./"))
                    && let Some(problem) = command(span, &around)
                {
                    say(What::MissingCommand, at, problem);
                }
            } else if missing_file(span, &around) {
                say(What::MissingFile, at, format!("`{span}` is not there"));
            }
        }
        // An import in a span is text, and is not read.
        let bare = SPAN.replace_all(&prose, |span: &regex::Captures| " ".repeat(span[0].len()));
        for import in IMPORT.captures_iter(&bare) {
            let Some(found) = import.get(1) else { continue };
            let name = found.as_str().trim_end_matches('.').replace("\\ ", " ");
            // `@name` alone is a person or a package. With a folder or an ending it is a file.
            let is_file = Path::new(&name).extension().is_some() || name.starts_with(['~', '/', '.']);
            if is_file && !around.has(&name) {
                say(
                    What::MissingFile,
                    unit.bytes.start + found.start(),
                    format!("imports `@{name}`, which is not there"),
                );
            }
        }
    }
}

/// Whether a word looks like a file and is not there.
fn missing_file(word: &str, around: &Around) -> bool {
    let word = word.trim_end_matches(['.', ',', ':', ';']);
    // With a number of line behind, it is the file that counts.
    let word = word.split_once(':').map_or(word, |(name, _)| name);
    if word.is_empty()
        || word.contains("//")
        || word.contains(['*', '<', '>', '{', '}', '$', '(', '[', '=', '…', '@', '\\', '|', '%', '"', '\'', ','])
    {
        return false;
    }
    let ending = Path::new(word).extension().and_then(|ending| ending.to_str()).unwrap_or_default();
    let stem = Path::new(word).file_stem().is_some_and(|stem| !stem.is_empty());
    if let Some((first, _)) = word.trim_end_matches('/').split_once('/') {
        // `origin/main` and `text/html` are no files. If the first folder is there, or it ends as a file, it is one.
        let sure = matches!(first, "." | ".." | "~")
            || (!first.is_empty() && around.has(first))
            || ENDINGS.contains(&ending)
            || ending == "js";
        return sure && !around.has(word);
    }
    stem && ENDINGS.contains(&ending) && !around.has(word) && !around.has_name(word)
}

/// What is wrong with a line for a shell, if something is. Only its first command is looked at.
fn command(line: &str, around: &Around) -> Option<String> {
    let line = line.trim().trim_start_matches("$ ");
    if line.starts_with(['#', '<', '>', '-', '|', '&', '}', '{', '(', ')', '"', '\'']) {
        return None;
    }
    let is_variable = |word: &str| {
        word.split_once('=').is_some_and(|(name, _)| name.chars().all(|one| one.is_ascii_alphanumeric() || one == '_'))
    };
    let mut words = line.split_whitespace().skip_while(|word| is_variable(word) || *word == "sudo" || *word == "env");
    let first = words.next()?;
    let plain = first.chars().all(|one| one.is_ascii_alphanumeric() || "._-/~+".contains(one));
    if !plain || first.ends_with("()") {
        return None;
    }
    if !around.has_command(first) {
        return Some(format!("the command `{first}` is not here"));
    }
    let next: Vec<&str> = words.take(2).collect();
    match (first, next.as_slice()) {
        ("npm" | "pnpm" | "yarn" | "bun", ["run", script])
            if !script.starts_with('-') && around.lacks_script(script) =>
        {
            Some(format!("`package.json` has no script `{script}`"))
        }
        ("make", [target, ..]) if !target.contains(['-', '=', '`']) && around.lacks_target(target) => {
            Some(format!("the `Makefile` has no `{target}`"))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Findings in these files, which are in a repository with some more. The commands `cargo` and `npm` are there.
    fn look(texts: &[(&str, &str)]) -> Report {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().join("repo");
        for (name, text) in [
            (".git/HEAD", ""),
            ("src/main.rs", ""),
            ("deep/er/lonely.rs", ""),
            ("package.json", r#"{"scripts": {"build": "x"}}"#),
            ("Makefile", "all: one\none two:\n\ttrue\n"),
            ("../bin/cargo", ""),
            ("../bin/npm", ""),
            ("../bin/make", ""),
            ("../notes.md", ""),
        ]
        .iter()
        .chain(texts)
        {
            files::write_new(&root.join(name), text.as_bytes()).unwrap();
        }
        let paths: Vec<_> = texts.iter().map(|(name, _)| root.join(name)).collect();
        lint(&paths, Some(home.path().join("bin").as_os_str()), Some(home.path())).unwrap()
    }

    fn found(texts: &[(&str, &str)]) -> Vec<(What, usize)> {
        look(texts).findings.iter().map(|one| (one.what, one.line)).collect()
    }

    #[test]
    fn what_is_said_twice_is_found_across_files() {
        let one = "# A\n\n- Run the tests before each commit.\n- Yes.\n- Yes.\n";
        let two = "**Run** the tests, before each commit!\n\nKeep every function short and give each one a plain name.\n\nKeep every function short, and give each one a very plain name.\n";
        let report = look(&[("CLAUDE.md", one), ("docs/more.md", two)]);
        let what: Vec<_> =
            report.findings.iter().map(|one| (one.what, one.line, one.other.as_ref().unwrap().1)).collect();
        assert_eq!(what, [(What::Duplicate, 1, 3), (What::NearDuplicate, 5, 3)]);
        assert!(report.findings[0].other.as_ref().unwrap().0.ends_with("CLAUDE.md"));
    }

    #[test]
    fn always_and_never_of_the_same_is_a_contradiction() {
        for text in [
            "- Always use tabs.\n- Never use tabs.\n",
            "- Use tabs.\n- Don't use tabs.\n",
            "Always squash your commits before you push, never squash commits before you push.\n",
            "- Siempre usa tabuladores\n- Nunca usa tabuladores\n",
        ] {
            let what = found(&[("CLAUDE.md", text)]);
            assert!(what.len() == 1 && what[0].0 == What::Contradiction, "{text}: {what:?}");
        }
        for text in [
            "- Always commit with tests.\n- Never commit without tests.\n",
            "- Always use tabs.\n- Never use spaces.\n",
            "- Never use tabs.\n- Never use tabs in YAML.\n",
        ] {
            assert_eq!(found(&[("CLAUDE.md", text)]), [], "{text}");
        }
    }

    #[test]
    fn files_that_are_not_there_are_found() {
        let text = "\
See `src/main.rs`, `src/main.rs:12`, `lonely.rs`, `package.json` and `~/notes.md`.
See `src/gone.rs`.
See `gone.toml`.
See `~/gone.md`.
Not files: `origin/main`, `text/html`, `Next.js`, `a.b()`, `src/*.rs`, `https://a.b/c.md`, `.md`, `$HOME/x.md`, `and/or`.
";
        let report = look(&[("docs/CLAUDE.md", text)]);
        let lines: Vec<_> = report.findings.iter().map(|one| (one.what, one.line)).collect();
        assert_eq!(
            lines,
            [(What::MissingFile, 2), (What::MissingFile, 3), (What::MissingFile, 4)],
            "{:#?}",
            report.findings
        );
    }

    #[test]
    fn imports_are_followed_as_claude_code_does() {
        let text = "@package.json\n@~/notes.md and @gone.md\n`@gone.md` is text, and @somebody or ada@example.com is nobody.\n\n```\n@gone.md\n```\n";
        assert_eq!(found(&[("CLAUDE.md", text)]), [(What::MissingFile, 2)]);
    }

    #[test]
    fn commands_that_are_not_here_are_found_and_never_run() {
        let text = "\
```sh
# a comment
RUST_LOG=x cargo test
cd src && cargo build
frobnicate --all
npm run build
npm run gone
```

- As in `make two`, and not `make three`, nor `frobnicate --hard`, but `let x = 1` is nothing.

```rust
frobnicate --all
```
";
        let report = look(&[("CLAUDE.md", text)]);
        let say: Vec<_> = report.findings.iter().map(|one| (one.line, one.say.as_str())).collect();
        assert_eq!(
            say,
            [
                (5, "the command `frobnicate` is not here"),
                (7, "`package.json` has no script `gone`"),
                (10, "the `Makefile` has no `three`"),
                (10, "the command `frobnicate` is not here"),
            ]
        );
    }

    #[test]
    fn the_size_is_an_estimate_and_too_much_is_said() {
        let report = look(&[("CLAUDE.md", &"word\n".repeat(201))]);
        assert_eq!(report.sizes[0].lines, 201);
        assert_eq!(report.sizes[0].estimated_tokens, 288);
        assert_eq!(report.findings.iter().map(|one| one.what).collect::<Vec<_>>(), [What::Large]);
        assert_eq!(found(&[("CLAUDE.md", "")]), []);
    }
}
