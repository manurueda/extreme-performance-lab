//! Whether the rules of an experiment were kept. A program of ours says it when the work has ended, and that changes
//! nothing of whether the work is accepted or how long it took.

use crate::copy::{self, Copy};
use crate::experiments::Loaded;
use crate::program::{self, How};
use crate::stop::Stop;
use crate::verify::plain;
use anyhow::Result;
use lab_core::experiment::{Mode, Rule, fill};
use lab_core::run::RuleWas;
use lab_core::{Observed, jsonl};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

/// How long one may take to look.
const LIMIT: Duration = Duration::from_secs(300);

/// What there is of each rule, by its name.
pub(super) type Rules = BTreeMap<String, Observed<RuleWas>>;

/// The last answer of a turn that printed to this file, or why nobody knows it.
pub(super) fn last_answer(printed: &Path, mode: Mode) -> Result<String, &'static str> {
    let answer = match mode {
        Mode::Headless | Mode::Sdk => Some(super::answer(printed)).filter(|answer| !answer.is_empty()),
        Mode::Text => std::fs::read_to_string(printed).ok(),
        Mode::Json => std::fs::read(printed).ok().and_then(|text| {
            let said: serde_json::Value = serde_json::from_slice(&text).ok()?;
            said["result"].as_str().map(str::to_owned)
        }),
        Mode::Interactive => return Err("in a terminal nobody knows what the last answer was"),
    };
    answer.ok_or("there is no last answer")
}

/// Runs the command of each rule. Without an answer or a reason, Claude Code did not end its work, and nobody looks.
pub(super) fn look(
    loaded: &Loaded,
    copy: &Copy,
    folder: &Path,
    answer: Option<Result<String, &str>>,
    stop: &Stop,
) -> Result<Rules> {
    let rules = &loaded.experiment.rules;
    if rules.is_empty() {
        return Ok(Rules::new());
    }
    let Some(answer) = answer else {
        let why = "Claude Code did not end its work";
        return Ok(rules.iter().map(|rule| (rule.name.clone(), Observed::unknown(why))).collect());
    };
    let mut vars = BTreeMap::new();
    let mut lacks = BTreeMap::new();
    vars.insert(Rule::EXPERIMENT.to_owned(), loaded.folder.canonicalize()?.to_string_lossy().into_owned());
    match copy.repositories.iter().next() {
        Some((place, commit)) if place.as_os_str().is_empty() => {
            vars.insert(Rule::START.to_owned(), commit.clone());
        }
        _ => drop(lacks.insert(Rule::START, "the working directory of this task is not a repository")),
    }
    match answer {
        Ok(answer) => {
            // Next to the copy, so that it goes with it.
            let file = copy.next_to_it("last-answer.txt");
            jsonl::replace(&file, answer.as_bytes())?;
            vars.insert(Rule::ANSWER.to_owned(), file.to_string_lossy().into_owned());
        }
        Err(why) => drop(lacks.insert(Rule::ANSWER, why)),
    }
    // Git without the configuration of whoever is here, and nothing of the arm.
    let env = [("GIT_CONFIG_GLOBAL", "/dev/null"), ("GIT_CONFIG_NOSYSTEM", "1"), ("LC_ALL", "C")];
    let env = env.into_iter().map(|(name, value)| (name.to_owned(), value.to_owned())).collect();
    let mut found = Rules::new();
    for (at, rule) in rules.iter().enumerate() {
        let needs = |name: &str| rule.command.iter().any(|word| word.contains(&format!("{{{name}}}")));
        let is = if let Some((_, why)) = lacks.iter().find(|(name, _)| needs(name)) {
            Observed::unknown(*why)
        } else {
            let words = fill(&rule.command, &vars);
            let command = copy::command(&words, &copy.work, Path::new(""), &env);
            let said = copy::open_log(&folder.join(format!("rule-{at:02}-{}.txt", plain(&rule.name))))?;
            match program::run(command, said.try_clone()?, said, LIMIT, stop) {
                Ok(ended) => judge(&ended.how),
                Err(problem) => Observed::unknown(format!("its command cannot be started: {}", problem.kind())),
            }
        };
        found.insert(rule.name.clone(), is);
    }
    Ok(found)
}

/// Only 0 and 1 are answers. `grep`, `test` and `git diff --quiet` end with more when something is wrong with the
/// question, a shell with 127 when a program is not there, and that is a mistake of ours and not of whoever worked.
fn judge(how: &How) -> Observed<RuleWas> {
    match how {
        How::Exited(0) => Observed::Known(RuleWas::Kept),
        How::Exited(1) => Observed::Known(RuleWas::Broken),
        How::Exited(Rule::DOES_NOT_APPLY) => Observed::Known(RuleWas::DoesNotApply),
        other => Observed::unknown(format!("its command {other}")),
    }
}

/// How many were kept and how many broken. Nothing if the experiment has no rules.
pub(super) fn metrics(rules: &Rules) -> Vec<(String, Observed<f64>)> {
    let unknown = rules.values().filter(|one| !one.is_known()).count();
    let count = |was: RuleWas| {
        let count = rules.values().filter(|one| one.value() == Some(&was)).count() as f64;
        if unknown == 0 {
            Observed::Known(count)
        } else if unknown == rules.len() {
            Observed::unknown("nobody could look at any rule")
        } else {
            Observed::estimated(count, format!("nobody could look at {unknown} of {} rules", rules.len()))
        }
    };
    if rules.is_empty() {
        return Vec::new();
    }
    // By their whole names, for the list of metrics to have them.
    let mut metrics = BTreeMap::new();
    metrics.insert("rules_kept".to_owned(), count(RuleWas::Kept));
    metrics.insert("rules_broken".to_owned(), count(RuleWas::Broken));
    metrics.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mistake_of_ours_is_not_a_broken_rule() {
        assert_eq!(judge(&How::Exited(0)), Observed::Known(RuleWas::Kept));
        assert_eq!(judge(&How::Exited(1)), Observed::Known(RuleWas::Broken));
        assert_eq!(judge(&How::Exited(77)), Observed::Known(RuleWas::DoesNotApply));
        for how in [How::Exited(2), How::Exited(127), How::Signalled(9), How::TimedOut, How::Stopped] {
            assert!(matches!(judge(&how), Observed::Unknown(_)), "{how}");
        }
    }

    #[test]
    fn what_nobody_could_look_at_is_no_zero() {
        let of = |all: &[Observed<RuleWas>]| {
            let rules = all.iter().enumerate().map(|(at, one)| (at.to_string(), one.clone())).collect();
            metrics(&rules).into_iter().collect::<BTreeMap<_, _>>()
        };
        let (kept, unknown) = (Observed::Known(RuleWas::Kept), Observed::unknown("no"));
        assert!(of(&[]).is_empty());
        assert_eq!(of(&[kept.clone(), Observed::Known(RuleWas::DoesNotApply)])["rules_broken"], Observed::Known(0.0));
        assert_eq!(of(std::slice::from_ref(&kept))["rules_kept"], Observed::Known(1.0));
        let some = &of(&[kept, unknown.clone()])["rules_broken"];
        assert_eq!((some.value(), some.is_known()), (Some(&0.0), false));
        assert_eq!(of(&[unknown])["rules_broken"].value(), None);
    }
}
