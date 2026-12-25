//! Which baselines have to be measured again, because what they ran on is not the same any more.

use crate::ledger::{Life, Stand, Step};
use crate::register::{Register, Registered};
use crate::siblings;
use anyhow::{Context, Result};
use jiff::Timestamp;
use lab_core::ExperimentId;
use lab_core::environment::Environment;
use lab_core::experiment::{Arm, Claude, Role};
use lab_core::lab::Lab;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::time::Duration;

/// What does not make a baseline old by itself. Where one is and how one reaches the network can change every day, and
/// the configuration is what the experiments are about.
const NOT_ASKED: [&str; 8] =
    ["lab", "site", "network", "isp", "power_mode", "claude.mode", "claude.permission_mode", "claude.configuration"];

/// How a baseline is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Age {
    /// Nothing has changed.
    Good,
    /// It has to be measured again.
    Stale,
    /// Nobody can tell from here.
    Unknown,
}

/// A baseline, and how it is.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Aged {
    /// Of which experiment.
    pub experiment: ExperimentId,
    /// How far that has come.
    pub stand: Stand,
    /// When the baseline was written down.
    pub measured: Timestamp,
    /// How it is.
    pub age: Age,
    /// What has changed, or why nobody can tell.
    pub why: Vec<String>,
}

/// The tools whose version matters for these lives.
fn tools(lives: &BTreeMap<ExperimentId, Life>) -> BTreeSet<String> {
    // Somebody else can have written these names, and `cc-host` starts what it is told: only plain names.
    let plain = |name: &&String| {
        let mut bytes = name.bytes();
        bytes.next().is_some_and(|one| one.is_ascii_alphanumeric())
            && bytes.all(|one| one.is_ascii_alphanumeric() || b"._+-".contains(&one))
    };
    let baselines = lives.values().filter_map(baseline).map(|(_, environment)| environment);
    let named = baselines.flat_map(|environment| environment.tools.keys().filter(plain).cloned().collect::<Vec<_>>());
    named.chain(["claude".to_owned()]).collect()
}

/// How this computer is now, as `cc-host` says it.
pub fn today(lab: &Lab, lives: &BTreeMap<ExperimentId, Life>) -> Result<Environment> {
    let tools: Vec<_> = tools(lives).into_iter().collect();
    let tools = tools.join(",");
    let arguments: [&OsStr; 6] = [
        "--lab".as_ref(),
        lab.root().as_os_str(),
        "--json".as_ref(),
        "environment".as_ref(),
        "--tools".as_ref(),
        tools.as_ref(),
    ];
    let text = siblings::ask("cc-host", &arguments, Duration::from_secs(60))?;
    serde_json::from_str(&text).context("what cc-host says about this computer")
}

fn baseline(life: &Life) -> Option<(Timestamp, &Environment)> {
    let entry = life.last_of(|step| matches!(step, Step::Baseline { .. }))?;
    Some((entry.at, &entry.step.evidence()?.environment))
}

/// Compares every baseline with today. Those of rejected experiments only if somebody asks for them.
pub fn stale(
    register: &Register,
    lives: &BTreeMap<ExperimentId, Life>,
    today: &Environment,
    rejected: bool,
) -> Vec<Aged> {
    let mut all = Vec::new();
    for (id, life) in lives {
        let stand = life.stand();
        let Some((measured, then)) = baseline(life).filter(|_| rejected || stand != Stand::Rejected) else { continue };
        let (age, why) = compare(register.all.get(id), then, today);
        all.push(Aged { experiment: id.clone(), stand, measured, age, why });
    }
    all
}

fn compare(one: Option<&Registered>, then: &Environment, today: &Environment) -> (Age, Vec<String>) {
    let Some(one) = one else { return (Age::Unknown, vec!["its experiment is not there any more".to_owned()]) };
    if then.host.is_none() || then.host != today.host {
        return (Age::Unknown, vec!["it was measured on another computer: ask there".to_owned()]);
    }
    let mut now = today.clone();
    let version = now.tools.get("claude").cloned();
    now.tools.retain(|name, _| then.tools.contains_key(name));
    now.claude = then.claude.clone().map(|mut setup| {
        setup.version = version;
        // The model is the one that the experiment asks for today.
        let asks = setup_of(one, |arm| arm.role == Role::Baseline);
        setup.model = asks.model.or(setup.model);
        setup.effort = asks.effort.or(setup.effort);
        setup
    });
    let mut allowed = one.experiment.may_differ();
    allowed.extend(NOT_ASKED);
    let (mut changed, mut unknown) = (Vec::new(), Vec::new());
    for found in then.differences(&now, &allowed) {
        if found.other == "unknown" {
            unknown.push(format!("`{}` was {}, and nobody knows what it is now", found.what, found.one));
        } else {
            changed.push(format!("`{}` was {} and is {}", found.what, found.one, found.other));
        }
    }
    match (changed.is_empty(), unknown.is_empty()) {
        (true, true) => (Age::Good, Vec::new()),
        (true, false) => (Age::Unknown, unknown),
        (false, _) => {
            changed.extend(unknown);
            (Age::Stale, changed)
        }
    }
}

/// How an arm sets Claude Code up: the first one that is this one.
pub(crate) fn setup_of(one: &Registered, is: impl Fn(&Arm) -> bool) -> Claude {
    let Some(claude) = one.experiment.workload.claude() else { return Claude::default() };
    let arms = lab_stats::design::arms(&one.experiment).unwrap_or_default();
    let arm = arms.iter().find(|one| is(&one.arm));
    arm.map_or_else(|| claude.clone(), |one| claude.with(&one.arm.claude))
}

#[cfg(test)]
mod tests {
    use super::*;
    use lab_core::environment::ClaudeSetup;

    fn one(varies: &str) -> Registered {
        let text = format!(
            r#"
            id = "EXP-0001"
            title = "t"
            line = "prompts"
            hypothesis = "h"
            impact = "low"
            owner = "ada"
            rollback = "r"
            varies = [{varies}]
            metrics = {{ primary = "tvc_ms" }}
            arm = [{{ name = "A", role = "baseline" }}, {{ name = "C" }}]
            [workload]
            kind = "claude"
            tasks = ["EP-01"]
            claude = {{ model = "claude-opus-5-6", effort = "high" }}
            "#
        );
        Registered { experiment: toml::from_str(&text).unwrap(), path: "x".into(), fixed: BTreeMap::new() }
    }

    fn then() -> Environment {
        Environment {
            host: Some("h-1".into()),
            os: Some("macOS 27.0".into()),
            network: Some("wifi".into()),
            claude: Some(ClaudeSetup {
                version: Some("2.1.358".into()),
                model: Some("claude-opus-5-6".into()),
                effort: Some("high".into()),
                configuration: Some("abc".into()),
                ..ClaudeSetup::default()
            }),
            tools: [("git".to_owned(), "2.54.0".to_owned())].into(),
            ..Environment::default()
        }
    }

    fn today() -> Environment {
        let tools = [("git", "2.54.0"), ("claude", "2.1.358"), ("rustc", "1.100.1")];
        Environment {
            claude: None,
            network: Some("ethernet".into()),
            tools: tools.map(|(name, version)| (name.to_owned(), version.to_owned())).into(),
            ..then()
        }
    }

    #[test]
    fn only_what_matters_makes_it_old() {
        assert_eq!(compare(Some(&one("")), &then(), &today()), (Age::Good, vec![]));
        let mut now = today();
        now.os = Some("macOS 27.1".into());
        now.tools.insert("claude".into(), "2.1.400".into());
        let (age, why) = compare(Some(&one("")), &then(), &now);
        assert_eq!(age, Age::Stale);
        assert_eq!(why, ["`claude.version` was 2.1.358 and is 2.1.400", "`os` was macOS 27.0 and is macOS 27.1"]);
        assert_eq!(compare(Some(&one("\"claude.version\", \"os\"")), &then(), &now).0, Age::Good);
    }

    #[test]
    fn another_model_in_the_experiment_is_another_baseline() {
        let mut old = then();
        old.claude.as_mut().unwrap().model = Some("claude-opus-5-5".into());
        let (age, why) = compare(Some(&one("")), &old, &today());
        assert_eq!((age, why.len()), (Age::Stale, 1));
    }

    #[test]
    fn what_nobody_knows_is_not_good_nor_old() {
        let mut now = today();
        now.tools.remove("git");
        assert_eq!(compare(Some(&one("")), &then(), &now).0, Age::Unknown);
        now.host = Some("h-2".into());
        assert!(compare(Some(&one("")), &then(), &now).1[0].contains("another computer"));
        assert_eq!(compare(None, &then(), &today()).0, Age::Unknown);
    }

    #[test]
    fn a_name_from_outside_does_not_become_a_program() {
        use crate::ledger::tests::evidence;
        use crate::ledger::{Entry, fingerprint};
        let mut found = evidence("h-1", &["r-1"]);
        for name in ["git", "/tmp/evil", "-x", "a,b", "../x", ""] {
            found.environment.tools.insert(name.into(), "1".into());
        }
        let entry = Entry {
            v: 1,
            experiment: "EXP-0001".into(),
            number: 1,
            before: None,
            at: Timestamp::now(),
            by: "ada".into(),
            fixed: fingerprint(&BTreeMap::new()),
            note: String::new(),
            step: Step::Baseline { evidence: found },
        };
        let mut life = Life::default();
        life.entries.push(entry);
        let lives = [(ExperimentId::from("EXP-0001"), life)].into();
        assert_eq!(tools(&lives).into_iter().collect::<Vec<_>>(), ["claude", "git"]);
    }
}
