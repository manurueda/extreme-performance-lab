//! What goes to whoever watches, and not into the answer: what could not be read and what is missing, once for all the
//! sessions together.

use crate::answer::{Cost, Numbers};
use crate::facts::STRANGE;
use crate::problem::Problem;
use cc_report::doc::plain;
use lab_core::say::many;
use std::collections::BTreeSet;
use std::io::Write;
use std::path::Path;

/// How many problems are said one by one.
const PROBLEMS: usize = 10;
/// How many models are.
const MODELS: usize = 5;

/// One line for whoever watches. If nobody does, that is no problem.
pub fn say(line: &str) {
    let _ = writeln!(std::io::stderr(), "cc-past: {}", plain(line));
}

/// If something breaks in here, only where is said. What Rust says can have a piece of what was being read.
pub fn hush() {
    std::panic::set_hook(Box::new(|panic| {
        let place = panic.location().map(|place| (place.file(), place.line()));
        say(&broke(place));
        std::process::exit(2);
    }));
}

fn broke(place: Option<(&str, u32)>) -> String {
    let place = place.and_then(|(file, line)| Some((Path::new(file).file_name()?.to_str()?, line)));
    let place = place.map(|(file, line)| format!(", in {file}, line {line}")).unwrap_or_default();
    format!("something broke inside of cc-past{place}. It is a mistake of the program")
}

/// What is missing in what was read.
#[derive(Debug, Default)]
pub struct Notes {
    problems: Vec<Problem>,
    broken: i64,
    untimed: i64,
}

impl Notes {
    /// Something could not be read.
    pub fn problem(&mut self, problem: Problem) {
        self.problems.push(problem);
    }

    /// Whether everything could be read.
    pub fn whole(&self) -> bool {
        self.problems.is_empty()
    }

    /// The numbers of a session of the answer, and what of it could not be read.
    pub fn session(&mut self, numbers: &Numbers, problems: Vec<Problem>) {
        self.problems.extend(problems);
        self.broken += numbers.broken_lines;
        self.untimed += numbers.untimed_requests;
    }

    /// Says all of it, and which models of the answer have no price.
    pub fn tell<'a>(&self, costs: impl IntoIterator<Item = &'a Cost>, priced: bool) {
        let models = costs.into_iter().flat_map(|cost| &cost.no_price).map(String::as_str).collect();
        self.lines(&models, priced).iter().for_each(|line| say(line));
    }

    fn lines(&self, models: &BTreeSet<&str>, priced: bool) -> Vec<String> {
        let mut lines = Vec::new();
        if !models.is_empty() && !priced {
            lines.push(NO_PRICES.to_owned());
        }
        if priced {
            let named = models.iter().copied().filter(|&model| model != STRANGE).collect::<Vec<_>>();
            lines.extend((!named.is_empty()).then(|| no_price(&named)));
            // Nobody can write down a price for it.
            lines.extend(models.contains(STRANGE).then(|| NO_NAME.to_owned()));
        }
        lines.extend(self.problems.iter().take(PROBLEMS).map(Problem::to_string));
        if self.problems.len() > PROBLEMS {
            lines.push(format!("and {} more", self.problems.len() - PROBLEMS));
        }
        if !self.problems.is_empty() {
            let (many, it) = (many(self.problems.len(), "file"), it(self.problems.len() as i64));
            lines.push(format!("{many} could not be read, and what {it} had is not counted"));
        }
        if self.broken > 0 {
            let (many, are, it) = (many(self.broken as usize, "line"), are(self.broken), it(self.broken));
            lines.push(format!("{many} {are} broken, and what {it} had is not counted"));
        }
        if self.untimed > 0 {
            let (many, it) = (many(self.untimed as usize, "request"), it(self.untimed));
            let (have, answer) = if self.untimed == 1 { ("has", "answers") } else { ("have", "answer") };
            lines.push(format!(
                "{many} {have} no time, because nobody knows which message {it} {answer}: {it} {} in the cost and not in \
                 the time",
                are(self.untimed)
            ));
        }
        lines
    }
}

const NO_PRICES: &str =
    "there are no prices, so no cost is known. Put them in prices.toml of the lab, or use --prices FILE";

const NO_NAME: &str = "a model is not called like one, so nobody knows which it was: its cost is unknown";

fn no_price(models: &[&str]) -> String {
    let said = &models[..models.len().min(MODELS)];
    let more = if models.len() > MODELS { format!(" and {} more", models.len() - MODELS) } else { String::new() };
    let (its, it) = if models.len() == 1 { ("its cost is", "it") } else { ("their cost is", "them") };
    format!("no price for {}{more}: {its} unknown. Put {it} in prices.toml", said.join(", "))
}

fn are(many: i64) -> &'static str {
    if many == 1 { "is" } else { "are" }
}

fn it(many: i64) -> &'static str {
    if many == 1 { "it" } else { "they" }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::ErrorKind;
    use std::process::Command;

    fn agents(many: usize) -> Vec<Problem> {
        let one =
            |at| Problem::Agent { session: "5f3c".into(), agent: format!("c{at}"), why: ErrorKind::PermissionDenied };
        (0..many).map(one).collect()
    }

    #[test]
    fn what_is_missing_is_said_once_for_all() {
        let notes = Notes { problems: agents(1), broken: 2, untimed: 3 };
        let wanted = [
            "the agent c0 of the session 5f3c: permission denied",
            "1 file could not be read, and what it had is not counted",
            "2 lines are broken, and what they had is not counted",
            "3 requests have no time, because nobody knows which message they answer: they are in the cost and not in the \
             time",
        ];
        assert_eq!(notes.lines(&BTreeSet::new(), true), wanted);

        let lines = Notes { problems: agents(22), broken: 1, untimed: 1 }.lines(&BTreeSet::new(), true);
        let wanted = [
            "the agent c9 of the session 5f3c: permission denied",
            "and 12 more",
            "22 files could not be read, and what they had is not counted",
            "1 line is broken, and what it had is not counted",
            "1 request has no time, because nobody knows which message it answers: it is in the cost and not in the time",
        ];
        assert_eq!(lines[9..], wanted);
        assert!(Notes::default().lines(&BTreeSet::new(), false).is_empty());
    }

    #[test]
    fn models_without_a_price_are_said_and_not_all_of_them() {
        let say = |models: &[&'static str], priced| Notes::default().lines(&models.iter().copied().collect(), priced);
        assert_eq!(say(&["b", "a"], true), ["no price for a, b: their cost is unknown. Put them in prices.toml"]);
        let many = say(&["a", "b", "c", "d", "e", "f", "g", "h"], true);
        assert_eq!(many, ["no price for a, b, c, d, e and 3 more: their cost is unknown. Put them in prices.toml"]);
        assert_eq!(say(&["b", "a"], false), [NO_PRICES]);
        assert_eq!(say(&["?"], true), [NO_NAME]);
        assert_eq!(say(&["?", "a"], true), ["no price for a: its cost is unknown. Put it in prices.toml", NO_NAME]);
        assert_eq!(say(&["?"], false), [NO_PRICES]);
    }

    #[test]
    fn what_breaks_inside_says_where_and_nothing_else() {
        const CHILD: &str = "CC_PAST_TEST_BREAKS";
        if std::env::var_os(CHILD).is_some() {
            hush();
            panic!("xyzzy-said");
        }
        let name = "cli::notes::tests::what_breaks_inside_says_where_and_nothing_else";
        let child = Command::new(std::env::current_exe().unwrap()).args(["--exact", name]).env(CHILD, "1").output();
        let child = child.unwrap();
        let said = String::from_utf8(child.stderr).unwrap();
        assert_eq!(child.status.code(), Some(2), "{said}");
        assert!(said.starts_with("cc-past: something broke inside of cc-past, in notes.rs, line "), "{said}");
        assert!(!said.contains("xyzzy") && !String::from_utf8_lossy(&child.stdout).contains("xyzzy"), "{said}");
        assert_eq!(broke(None), "something broke inside of cc-past. It is a mistake of the program");
    }
}
