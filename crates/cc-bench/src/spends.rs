//! Programs of an experiment that start Claude Code by themselves, and so spend money that nobody sees from outside.
//!
//! `workload.kind = "claude"` knows what it starts. A command such as `sh -c "claude -p …"` does not look different from
//! any other one, and yet somebody pays for it. So we look for the name in the words. It can be wrong in one direction
//! only: it may ask for `--spend` where nobody would pay.

use crate::experiments::Loaded;
use lab_core::experiment::{Arm, Workload, fill};
use lab_core::{Observed, jsonl};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

/// Programs whose arguments are programs.
const SHELLS: [&str; 6] = ["sh", "bash", "zsh", "dash", "fish", "nu"];
/// With one of these after its name, Claude Code asks nobody.
const FREE: [&str; 4] = ["--version", "-v", "--help", "-h"];

fn is_claude(word: &str) -> bool {
    word.rsplit('/').next() == Some("claude")
}

/// The words of a command, also those inside of a script for a shell.
fn tokens(words: &[String]) -> Vec<&str> {
    let shell = words.iter().any(|word| word.rsplit('/').next().is_some_and(|name| SHELLS.contains(&name)));
    let apart = |one: char| shell && (one.is_whitespace() || ";&|()<>'\"`$\\".contains(one));
    words.iter().flat_map(|word| word.split(apart)).filter(|word| !word.is_empty()).collect()
}

/// Whether these words start Claude Code to ask it something.
pub fn starts_claude(words: &[String]) -> bool {
    let all = tokens(words);
    all.iter().enumerate().any(|(at, word)| is_claude(word) && all.get(at + 1).is_none_or(|next| !FREE.contains(next)))
}

/// Everything that an experiment starts for this arm, if it is not of kind `claude`.
pub(crate) fn commands_of(loaded: &Loaded, arm: &Arm) -> Vec<Vec<String>> {
    let (command, prepare) = match &loaded.experiment.workload {
        Workload::Command { command, prepare, .. } | Workload::Probe { command, prepare, .. } => {
            (command, prepare.as_slice())
        }
        Workload::Load { command, .. } => (command, [].as_slice()),
        Workload::Claude { .. } | Workload::Long { .. } => return Vec::new(),
    };
    [command, prepare].map(|words| fill(words, &arm.vars)).into()
}

/// The same for each arm, with its name.
fn commands(loaded: &Loaded) -> Vec<(&str, Vec<String>)> {
    let arms = loaded.arms.iter().map(|one| &one.arm);
    arms.flat_map(|arm| commands_of(loaded, arm).into_iter().map(|words| (arm.name.as_str(), words))).collect()
}

/// Whether some arm of an experiment that is not of kind `claude` starts it all the same.
pub fn hidden(loaded: &Loaded) -> bool {
    commands(loaded).iter().any(|(_, words)| starts_claude(words))
}

/// Why nobody could hold a limit of money, if somebody could not: what Claude Code costs is only in its JSON.
pub fn silent(loaded: &Loaded) -> Option<String> {
    if matches!(loaded.experiment.workload, Workload::Load { .. }) && hidden(loaded) {
        return Some(
            "it starts Claude Code under load, where nobody can count what it costs: use a workload of kind `claude` \
             with `copies`"
                .to_owned(),
        );
    }
    let says = |words: &[String]| {
        let formats = ["json", "stream-json", "--output-format=json", "--output-format=stream-json"];
        tokens(words).iter().any(|word| formats.contains(word))
    };
    let (arm, _) = commands(loaded).into_iter().find(|(_, words)| starts_claude(words) && !says(words))?;
    Some(format!(
        "the arm `{arm}` starts Claude Code without `--output-format json`, so nobody would know what it cost and no \
         limit would hold"
    ))
}

/// What whoever reads the plan should know of the arms that start it.
pub fn warnings(loaded: &Loaded) -> Vec<String> {
    let mut all: Vec<String> = silent(loaded).into_iter().collect();
    for name in ["--model", "--effort"] {
        let says = |words: &[String]| {
            tokens(words)
                .iter()
                .any(|word| *word == name || word.strip_prefix(name).is_some_and(|rest| rest.starts_with('=')))
        };
        if let Some((arm, _)) = commands(loaded).iter().find(|(_, words)| starts_claude(words) && !says(words)) {
            all.push(format!("the arm `{arm}` starts Claude Code without {name}, and it can be another one tomorrow"));
        }
    }
    all
}

/// What the program cost, by the last word of each session of Claude Code in what it printed.
pub fn cost(printed: &Path) -> Observed<f64> {
    let Ok((lines, _)) = jsonl::read_all::<Value>(printed) else {
        return Observed::unknown("what the program printed cannot be read");
    };
    let mut sessions = BTreeMap::new();
    for line in lines {
        let all = match line {
            Value::Array(all) => all,
            one => vec![one],
        };
        for one in all.iter().filter(|one| one["type"] == "result") {
            if let Some(cost) = one["total_cost_usd"].as_f64().filter(|cost| cost.is_finite() && *cost >= 0.0) {
                sessions.insert(one["session_id"].as_str().unwrap_or_default().to_owned(), cost);
            }
        }
    }
    let known = !sessions.is_empty();
    Observed::from_option(known.then(|| sessions.values().sum()), "Claude Code did not say what it cost")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(all: &[&str]) -> Vec<String> {
        all.iter().map(|word| (*word).to_owned()).collect()
    }

    #[test]
    fn whoever_starts_it_is_found_also_behind_others() {
        for one in [
            &["claude", "-p", "Hello."][..],
            &["/opt/bin/claude", "-p", "Hello."],
            &["cc-profiler", "run", "--", "claude", "-p", "Hello."],
            &["sh", "-c", "cd x && exec claude -p \"$(cat a)\""],
            &["bash", "-c", "out=$(claude -p hi)"],
            &["env", "A=1", "claude"],
        ] {
            assert!(starts_claude(&words(one)), "{one:?}");
        }
        for one in [
            &["claude", "--version"][..],
            &["sh", "-c", "claude --version > /dev/null"],
            &["cc-audit", "claude-files"],
            &["rg", "who starts claude here"],
            &["true"],
        ] {
            assert!(!starts_claude(&words(one)), "{one:?}");
        }
    }

    #[test]
    fn the_last_word_of_each_session_says_what_it_cost() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("stdout.txt");
        let result = |session: &str, cost: f64| {
            serde_json::json!({ "type": "result", "session_id": session, "total_cost_usd": cost }).to_string()
        };
        std::fs::write(&file, "Hello.\n").unwrap();
        assert_eq!(cost(&file).value(), None);
        let lines = ["not json".to_owned(), result("a", 0.25), result("a", 0.5), format!("[{}]", result("b", 1.0))];
        std::fs::write(&file, lines.join("\n") + "\n").unwrap();
        assert_eq!(cost(&file), Observed::Known(1.5));
        assert_eq!(cost(&folder.path().join("nothing")).value(), None);
    }
}
