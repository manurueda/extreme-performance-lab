//! What went wrong, from the lines of compilers and tests.

use regex::Regex;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashSet;
use std::fmt::Write;
use std::sync::LazyLock;

/// How many failures we keep.
const MOST: usize = 1000;

/// How many lines of what a test said we keep.
const DETAIL: usize = 12;

/// Something that went wrong.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct Failure {
    /// What it is.
    pub kind: Kind,
    /// The code of the error, such as `E0308`, or the name of the test.
    pub name: Option<String>,
    /// The first line of what is said.
    pub message: String,
    /// Where: a file, a line and a column.
    pub place: Option<String>,
    /// The rest of what is said.
    pub detail: Vec<String>,
}

/// What went wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Something that a compiler, or another program, calls an error.
    Error,
    /// A test that failed.
    Test,
}

impl Failure {
    /// For people.
    pub(super) fn text(&self) -> String {
        let mut out = match self.kind {
            Kind::Error => "error".to_owned(),
            Kind::Test => "test".to_owned(),
        };
        match (self.kind, &self.name) {
            (Kind::Error, Some(code)) => _ = write!(out, "[{code}]"),
            (Kind::Test, Some(name)) => _ = write!(out, " {name}"),
            _ => {}
        }
        _ = write!(out, ": {}", cut(&self.message));
        if let Some(place) = &self.place {
            _ = write!(out, "\n  at {place}");
        }
        for line in &self.detail {
            _ = write!(out, "\n  {}", cut(line));
        }
        out.push('\n');
        out
    }
}

/// A line that fits in an answer.
fn cut(line: &str) -> String {
    let short: String = line.chars().take(300).collect();
    if short.len() < line.len() { format!("{short}…") } else { short }
}

/// A line without the colours of a terminal.
pub(super) fn plain(line: &str) -> String {
    static ESCAPES: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"\x1b(?:\[[0-?]*[ -/]*[@-~]|\][^\x07\x1b]*(?:\x07|\x1b\\)|[@-Z\\^_])"));
    ESCAPES.replace_all(line, "").into_owned()
}

fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("our patterns are right")
}

/// What was found.
#[derive(Debug, Default)]
pub(super) struct Found {
    pub failures: Vec<Failure>,
    pub failures_total: u64,
    pub warnings: u64,
    pub tests_passed: Option<u64>,
    pub tests_failed: Option<u64>,
}

/// Looks at one line after another.
#[derive(Debug, Default)]
pub(super) struct Parser {
    found: Found,
    /// Errors and warnings that were already there: a library is compiled for itself and for its tests.
    seen: HashSet<Failure>,
    warnings: HashSet<(String, Option<String>)>,
    /// What the lines that come are about.
    open: Open,
    /// `error: could not compile` and the like, that only repeat what somebody has said before.
    summaries: Vec<Failure>,
}

#[derive(Debug, Default)]
enum Open {
    #[default]
    Nothing,
    /// An error of rustc in text, whose place comes in the next lines.
    Rustc { failure: Failure, warning: bool, lines: usize },
    /// What a test said.
    Test { name: String, lines: Vec<String>, place: Option<String> },
}

impl Parser {
    /// If the line is a message of Cargo, what people would have seen of it, which can be nothing.
    pub(super) fn cargo(&mut self, line: &str) -> Option<String> {
        if !line.starts_with(r#"{"reason":"#) {
            return None;
        }
        let whole: Value = serde_json::from_str(line).ok()?;
        if whole["reason"] != "compiler-message" {
            return Some(String::new());
        }
        let message = &whole["message"];
        let text = |value: &Value| value.as_str().map(str::to_owned);
        let rendered = text(&message["rendered"]).unwrap_or_default();
        let said = text(&message["message"]).unwrap_or_default();
        let spans = message["spans"].as_array().map(Vec::as_slice).unwrap_or_default();
        let first = spans.iter().find(|span| span["is_primary"] == true);
        let place = first.map(|span| {
            format!("{}:{}:{}", span["file_name"].as_str().unwrap_or("?"), span["line_start"], span["column_start"])
        });
        let level = message["level"].as_str().unwrap_or_default();
        if level == "warning" {
            // "3 warnings emitted" is not one more.
            if place.is_some() || text(&message["code"]["code"]).is_some() {
                self.warnings.insert((said, place));
            }
        } else if level.starts_with("error") {
            let mut detail: Vec<String> = first.iter().filter_map(|span| text(&span["label"])).collect();
            let children = message["children"].as_array().map(Vec::as_slice).unwrap_or_default();
            detail.extend(children.iter().take(3).filter_map(|child| {
                let said = child["message"].as_str().filter(|said| !said.is_empty())?;
                Some(format!("{}: {}", child["level"].as_str().unwrap_or("note"), said.lines().next().unwrap_or("")))
            }));
            let failure = Failure {
                kind: Kind::Error,
                name: text(&message["code"]["code"]),
                message: said.lines().next().unwrap_or_default().to_owned(),
                place,
                detail,
            };
            self.error(failure);
        }
        Some(rendered)
    }

    /// Any other line, without colours.
    pub(super) fn line(&mut self, line: &str) {
        static RUSTC: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(error|warning)(?:\[([A-Za-z0-9:_]+)\])?: (.+)$"));
        static ARROW: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s*--> (.+:\d+:\d+)$"));
        static LIBTEST: LazyLock<Regex> = LazyLock::new(|| pattern(r"^test (.+?)(?: - should panic)? \.\.\. FAILED"));
        static OUTPUT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^---- (.+) stdout ----$"));
        static RESULT: LazyLock<Regex> = LazyLock::new(|| pattern(r"^test result: \w+\. (\d+) passed; (\d+) failed;"));
        static NEXTEST: LazyLock<Regex> = LazyLock::new(|| {
            pattern(
                r"^\s*(?:TRY \d+ )?(FAIL|TIMEOUT|ABORT|LEAK-FAIL|SIG[A-Z]+|EXECFAIL)(?: FAIL)? \[[^\]]*\] (?:\([^)]*\) )?(\S+) (\S.*)$",
            )
        });
        static SUMMARY: LazyLock<Regex> =
            LazyLock::new(|| pattern(r"^\s*Summary \[[^\]]*\]\s+\d+(?:/\d+)? tests? run: (.*)$"));
        static PANIC: LazyLock<Regex> =
            LazyLock::new(|| pattern(r"^\s*thread '(.*)'(?: \(\d+\))? panicked at (.+:\d+:\d+):$"));
        static PLACED: LazyLock<Regex> = LazyLock::new(|| {
            pattern(
                r"^(?P<place>[^\s:()]*[A-Za-z_][^\s:()]*(?::\d+(?::\d+)?|\(\d+,\d+\))):?\s+(?:-\s+)?(?P<level>fatal error|error|warning)\b[: ]*(?P<said>.*)$",
            )
        });
        static PYTEST: LazyLock<Regex> =
            LazyLock::new(|| pattern(r"^(?:FAILED|ERROR) (\S+(?:::|\.py)\S*)(?: - (.*))?$"));
        static GO: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s*--- FAIL: (\S+)"));

        if self.goes_on(line, &ARROW) {
            return;
        }
        if let Some(found) = RUSTC.captures(line) {
            let failure = error(found.get(2).map(|code| code.as_str()), &found[3], None);
            if is_summary(&failure.message) {
                if &found[1] == "error" {
                    self.summaries.push(failure);
                }
                return;
            }
            self.open = Open::Rustc { failure, warning: &found[1] == "warning", lines: 0 };
        } else if let Some(found) = OUTPUT.captures(line) {
            self.open = Open::Test { name: found[1].to_owned(), lines: Vec::new(), place: None };
        } else if let Some(found) = LIBTEST.captures(line) {
            self.test(&found[1], "failed", None, Vec::new());
        } else if let Some(found) = NEXTEST.captures(line) {
            let how = match &found[1] {
                "FAIL" => "failed".to_owned(),
                "TIMEOUT" => "took too long".to_owned(),
                other => format!("ended by {other}"),
            };
            self.test(&found[3], &how, None, Vec::new());
        } else if let Some(found) = RESULT.captures(line) {
            add(&mut self.found.tests_passed, &found[1]);
            add(&mut self.found.tests_failed, &found[2]);
        } else if let Some(found) = SUMMARY.captures(line) {
            // Whoever says a number of one kind and not of the other has none of the other.
            let of = |names: &[&str]| -> u64 {
                let parts = found[1].split(", ").filter_map(|part| part.split_once(' '));
                parts
                    .filter(|(_, what)| names.iter().any(|name| what.starts_with(name)))
                    .filter_map(|(count, _)| count.parse::<u64>().ok())
                    .sum()
            };
            self.found.tests_passed = Some(of(&["passed"]));
            self.found.tests_failed = Some(of(&["failed", "timed out", "exec failed"]));
        } else if let Some(found) = PANIC.captures(line) {
            // Outside of what a test said: a program, or a test that prints as it goes.
            let (name, place) = (found[1].to_owned(), Some(found[2].to_owned()));
            self.open = Open::Test { name, lines: Vec::new(), place };
        } else if let Some(found) = PLACED.captures(line) {
            let (place, said) = (found["place"].to_owned(), found["said"].to_owned());
            if &found["level"] == "warning" {
                self.warnings.insert((said, Some(place)));
            } else {
                self.error(error(None, &said, Some(place)));
            }
        } else if let Some(found) = PYTEST.captures(line) {
            self.test(&found[1], found.get(2).map_or("failed", |said| said.as_str()), None, Vec::new());
        } else if let Some(found) = GO.captures(line) {
            self.test(&found[1], "failed", None, Vec::new());
        } else if let Some(said) = ["Error: ", "ERROR: ", "fatal: ", "ERR! "].iter().find_map(|s| line.strip_prefix(s))
        {
            self.error(error(None, said, None));
        }
    }

    /// Whether the line belongs to what is open.
    fn goes_on(&mut self, line: &str, arrow: &Regex) -> bool {
        static PANIC: LazyLock<Regex> =
            LazyLock::new(|| pattern(r"^\s*thread '.*'(?: \(\d+\))? panicked at (.+:\d+:\d+):$"));
        match &mut self.open {
            Open::Nothing => false,
            Open::Rustc { failure, lines, .. } => {
                *lines += 1;
                if failure.place.is_none()
                    && let Some(found) = arrow.captures(line)
                {
                    failure.place = Some(found[1].to_owned());
                    return true;
                }
                // The drawing of the code, its notes, and what comes before the arrow. A blank line is the end.
                let inside = line.starts_with([' ', '\t']) || line.starts_with("...") || starts_with_number(line);
                if inside && *lines < 200 {
                    if let Some(note) = line.trim_start().strip_prefix("= ")
                        && failure.detail.len() < 3
                    {
                        failure.detail.push(note.to_owned());
                    }
                    return true;
                }
                self.close();
                false
            }
            Open::Test { lines, place, .. } => {
                if let Some(found) = PANIC.captures(line) {
                    // The first one is why, and what panics later does because of it.
                    if place.is_none() {
                        *place = Some(found[1].to_owned());
                        lines.clear();
                    }
                    return true;
                }
                let over = line.trim_start().starts_with("note: run with `RUST_BACKTRACE")
                    || line.trim_start().starts_with("stack backtrace:")
                    || line.starts_with("──")
                    || (place.is_some() && line.is_empty())
                    || line.starts_with("---- ")
                    || line.starts_with("failures:")
                    || line.starts_with("test ");
                if over {
                    self.close();
                    let line = line.trim_start();
                    return line.is_empty() || line.starts_with("note: ") || line.starts_with("stack ");
                }
                if lines.len() < DETAIL && !line.trim().is_empty() {
                    lines.push(line.to_owned());
                }
                true
            }
        }
    }

    /// What was open is complete.
    fn close(&mut self) {
        match std::mem::take(&mut self.open) {
            Open::Nothing => {}
            Open::Rustc { failure, warning: true, .. } => {
                self.warnings.insert((failure.message, failure.place));
            }
            Open::Rustc { failure, .. } => self.error(failure),
            Open::Test { name, mut lines, place } => {
                let message = if lines.is_empty() { "failed".to_owned() } else { lines.remove(0).trim().to_owned() };
                self.test(&name, &message, place, lines);
            }
        }
    }

    fn error(&mut self, failure: Failure) {
        if is_summary(&failure.message) {
            self.summaries.push(failure);
        } else if self.seen.len() < 100_000 && self.seen.insert(failure.clone()) {
            self.keep(failure);
        }
    }

    /// A test is told several times: that it failed, and why. It is one failure, with all that is known.
    fn test(&mut self, name: &str, message: &str, place: Option<String>, detail: Vec<String>) {
        // Nextest says the binary before the name in one place, and only the name in another.
        let same = |one: &&mut Failure| one.kind == Kind::Test && one.name.as_deref() == Some(name);
        if let Some(known) = self.found.failures.iter_mut().find(same) {
            if known.place.is_none() && place.is_some() {
                known.place = place;
                known.message = message.to_owned();
                known.detail = detail;
            } else if known.message == "failed" {
                known.message = message.to_owned();
            }
            return;
        }
        self.keep(Failure {
            kind: Kind::Test,
            name: Some(name.to_owned()),
            message: message.to_owned(),
            place,
            detail,
        });
    }

    fn keep(&mut self, failure: Failure) {
        self.found.failures_total += 1;
        if self.found.failures.len() < MOST {
            self.found.failures.push(failure);
        }
    }

    /// Everything that was found.
    pub(super) fn finish(mut self) -> Found {
        self.close();
        if self.found.failures.is_empty() {
            // Nobody said it better.
            for failure in std::mem::take(&mut self.summaries) {
                self.keep(failure);
            }
        }
        self.found.warnings = self.warnings.len() as u64;
        self.found
    }
}

fn error(code: Option<&str>, message: &str, place: Option<String>) -> Failure {
    let name = code.map(str::to_owned);
    Failure { kind: Kind::Error, name, message: message.to_owned(), place, detail: Vec::new() }
}

/// Whether it only says that there was something before.
fn is_summary(message: &str) -> bool {
    ["aborting due to", "could not compile", "test failed, to rerun", "test run failed", "build failed"]
        .iter()
        .any(|start| message.starts_with(start))
        || message.contains("warnings emitted")
        || message.contains("warning emitted")
        || message.contains(") generated ")
        || message.contains("target failed:")
        || message.contains("targets failed:")
}

fn starts_with_number(line: &str) -> bool {
    line.split_once(' ').is_some_and(|(first, rest)| {
        !first.is_empty() && first.bytes().all(|b| b.is_ascii_digit()) && rest.trim_start().starts_with('|')
    })
}

fn add(sum: &mut Option<u64>, more: &str) {
    *sum = Some(sum.unwrap_or(0) + more.parse::<u64>().unwrap_or(0));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Found {
        let mut parser = Parser::default();
        for line in text.lines() {
            if parser.cargo(line).is_none() {
                parser.line(&plain(line));
            }
        }
        parser.finish()
    }

    fn test<'a>(found: &'a Found, name: &str) -> &'a Failure {
        found.failures.iter().find(|one| one.name.as_deref() == Some(name)).unwrap_or_else(|| panic!("{found:?}"))
    }

    #[test]
    fn messages_of_cargo() {
        let error = r#"{"reason":"compiler-message","message":{"rendered":"error[E0308]: mismatched\n","level":"error","message":"mismatched types","code":{"code":"E0308"},"spans":[{"is_primary":false,"file_name":"b.rs","line_start":1,"column_start":1,"label":null},{"is_primary":true,"file_name":"src/a.rs","line_start":12,"column_start":5,"label":"expected `u32`, found `&str`"}],"children":[{"level":"help","message":"try this\nand that"}]}}"#;
        let warning = r#"{"reason":"compiler-message","message":{"rendered":"w\n","level":"warning","message":"unused","code":{"code":"unused"},"spans":[{"is_primary":true,"file_name":"src/a.rs","line_start":1,"column_start":5}],"children":[]}}"#;
        let summary = r#"{"reason":"compiler-message","message":{"rendered":"","level":"error","message":"aborting due to 1 previous error","code":null,"spans":[],"children":[]}}"#;
        let mut parser = Parser::default();
        assert_eq!(parser.cargo(error).as_deref(), Some("error[E0308]: mismatched\n"));
        assert_eq!(parser.cargo(r#"{"reason":"build-finished","success":false}"#).as_deref(), Some(""));
        assert_eq!(parser.cargo("{\"reason\":"), None);
        // The same again, for the tests of the library, and what comes in the other stream.
        let found =
            parse(&format!("{error}\n{warning}\n{error}\n{warning}\n{summary}\nerror: could not compile `a` (lib)"));
        assert_eq!((found.failures_total, found.warnings), (1, 1));
        let one = &found.failures[0];
        assert_eq!((one.name.as_deref(), one.place.as_deref()), (Some("E0308"), Some("src/a.rs:12:5")));
        assert_eq!(one.detail, ["expected `u32`, found `&str`", "help: try this"]);
    }

    #[test]
    fn rustc_as_people_see_it() {
        let found = parse(
            "\x1b[1m\x1b[31merror[E0425]\x1b[0m: cannot find value `x`\n  --> src/main.rs:3:9\n   |\n3  |     x\n   |     ^\n   = help: a thing\n\nwarning: unused\n --> src/b.rs:1:1\n\nerror: could not compile `a`\n",
        );
        assert_eq!((found.failures_total, found.warnings), (1, 1), "{found:?}");
        assert_eq!(found.failures[0].place.as_deref(), Some("src/main.rs:3:9"));
        assert_eq!(found.failures[0].detail, ["help: a thing"]);
        // When it is all that there is, it is said.
        assert_eq!(parse("error: could not compile `a`\n").failures.len(), 1);
    }

    #[test]
    fn tests_of_rust() {
        let text = "running 3 tests\ntest a::good ... ok\ntest a::bad ... FAILED\ntest a::worse ... FAILED\n\nfailures:\n\n---- a::bad stdout ----\nprinted before\n\nthread 'a::bad' (4242) panicked at src/a.rs:10:5:\nassertion `left == right` failed\n  left: 1\n right: 2\nnote: run with `RUST_BACKTRACE=1` environment variable to display a backtrace\n\n---- a::worse stdout ----\nError: \"no\"\n\n\nfailures:\n    a::bad\n    a::worse\n\ntest result: FAILED. 1 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n\nerror: test failed, to rerun pass `--lib`\n";
        let found = parse(text);
        assert_eq!((found.tests_passed, found.tests_failed, found.failures_total), (Some(1), Some(2), 2), "{found:?}");
        let bad = test(&found, "a::bad");
        assert_eq!(bad.message, "assertion `left == right` failed");
        assert_eq!((bad.place.as_deref(), bad.detail.len()), (Some("src/a.rs:10:5"), 2));
        assert_eq!(test(&found, "a::worse").message, "Error: \"no\"");
    }

    #[test]
    fn tests_of_nextest() {
        let text = "        PASS [   0.004s] (1/3) lab-core clock::x\n        FAIL [   0.010s] (2/3) lab-core id::y\n     TIMEOUT [  60.010s] (3/3) lab-core::it slow z\n  stderr ───\n    thread 'id::y' (1) panicked at crates/a.rs:1:2:\n    boom\n────────────\n     Summary [   0.100s] 3 tests run: 1 passed, 1 failed, 1 timed out, 4 skipped\n        FAIL [   0.010s] (2/3) lab-core id::y\nerror: test run failed\n";
        let found = parse(text);
        assert_eq!((found.tests_passed, found.tests_failed, found.failures_total), (Some(1), Some(2), 2), "{found:?}");
        assert_eq!(test(&found, "slow z").message, "took too long");
        // Nextest moves what a test said a little to the right.
        assert_eq!(test(&found, "id::y").message, "boom");
    }

    #[test]
    fn other_programs() {
        let found = parse(
            "src/a.c:3:7: error: use of undeclared identifier 'x'\nsrc/b.ts(12,5): error TS2322: Type 'x'\nlib/c.ts:4:2 - error TS1: y\na.c:1:1: warning: w\nFAILED tests/test_a.py::test_x - assert 1 == 2\n--- FAIL: TestGo (0.00s)\nfatal: not a git repository\n12:30:01 error rate is 0\n",
        );
        let places: Vec<_> = found.failures.iter().filter_map(|one| one.place.as_deref()).collect();
        assert_eq!(places, ["src/a.c:3:7", "src/b.ts(12,5)", "lib/c.ts:4:2"], "{found:?}");
        assert_eq!(test(&found, "tests/test_a.py::test_x").message, "assert 1 == 2");
        assert_eq!(test(&found, "TestGo").kind, Kind::Test);
        assert_eq!((found.failures_total, found.warnings), (6, 1), "{found:?}");
    }

    #[test]
    fn a_program_that_panics() {
        let found =
            parse("thread 'main' (7) panicked at src/main.rs:2:3:\nout of luck\nnote: run with `RUST_BACKTRACE=1`\n");
        assert_eq!(test(&found, "main").message, "out of luck");
    }

    #[test]
    fn there_can_be_many() {
        let text: String = (0..3000).map(|n| format!("a.c:{n}:1: error: number {n}\n")).collect();
        let found = parse(&text);
        assert_eq!((found.failures.len(), found.failures_total), (MOST, 3000));
    }
}
