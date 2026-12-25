//! A variant for each part of the instructions, and the experiment that compares them with the whole.
//!
//! One thing changes in each arm, so whatever happens has one cause. What looks critical stays, unless somebody asks
//! for it by its name: that a rule about security costs time is no reason to try without it.

use crate::units::{Document, Kind, Unit};
use crate::{files, tokens};
use anyhow::{Context, Result, bail, ensure};
use lab_core::experiment::{Arm, Claude, Decision, Experiment, Level, Line, Metrics, Role, Schedule, Workload};
use regex::Regex;
use serde::Serialize;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// Which parts get a variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum By {
    /// Items of lists, paragraphs and blocks of code, one by one.
    #[default]
    Unit,
    /// Headings with everything below them.
    Section,
}

/// What is done to each part.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, clap::ValueEnum)]
#[serde(rename_all = "kebab-case")]
pub enum Change {
    /// It goes away.
    #[default]
    Remove,
    /// It goes to the beginning of the file.
    ToStart,
    /// It goes to the end of the file.
    ToEnd,
    /// It goes to a rule of its own, that is only loaded when Claude touches some files.
    ToRule,
}

/// The file with one change.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Variant {
    /// The name of its arm, such as `without u3`.
    pub name: String,
    /// The part that changes.
    pub id: String,
    /// The first words of that part.
    pub excerpt: String,
    /// About how many tokens that part has.
    pub tokens: u64,
    /// The whole file with the change.
    #[serde(skip)]
    pub text: String,
    /// The whole rule, if the part has gone to one.
    #[serde(skip)]
    pub rule: Option<String>,
}

/// A part that gets no variant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Kept {
    /// The part.
    pub id: String,
    /// Its first words.
    pub excerpt: String,
    /// Why it stays.
    pub why: String,
}

/// The variants of a file, and what stays in all of them. `only` says which parts by their names, and then those that
/// look critical are taken too. `paths` are the files that a rule is for, and only [`Change::ToRule`] has them.
pub fn variants(
    document: &Document,
    by: By,
    change: Change,
    only: &[String],
    paths: &[String],
) -> Result<(Vec<Variant>, Vec<Kept>)> {
    let heading = if change == Change::ToRule {
        Some(heading_of_rule(paths)?)
    } else {
        ensure!(paths.is_empty(), "only a part that goes to a rule has paths");
        None
    };
    let mut parts: Vec<(String, Range<usize>, Option<String>)> = Vec::new();
    if only.is_empty() {
        match by {
            By::Unit => {
                parts.extend(document.units.iter().map(|one| (one.id.clone(), one.bytes.clone(), stays(document, one))))
            }
            By::Section => parts.extend(document.sections.iter().map(|one| {
                let why = one.critical.as_ref().map(|word| format!("it looks critical: `{word}`"));
                (one.id.clone(), one.bytes.clone(), why)
            })),
        }
    }
    for id in only {
        let (bytes, _) = document.find(id).with_context(|| format!("there is no part called `{id}`"))?;
        if !parts.iter().any(|one| one.0 == *id) {
            parts.push((id.clone(), bytes, None));
        }
    }

    let mut variants = Vec::new();
    let mut kept = Vec::new();
    for (id, bytes, why) in parts {
        let excerpt = document.excerpt(&bytes);
        let (name, text) = match change {
            Change::Remove => (format!("without {id}"), document.without(&bytes)),
            Change::ToStart => (format!("{id} first"), document.moved(&bytes, true)),
            Change::ToEnd => (format!("{id} last"), document.moved(&bytes, false)),
            Change::ToRule => (format!("{id} as a rule"), document.without(&bytes)),
        };
        let why = why.or_else(|| heading.as_ref().and_then(|_| no_rule(document, &id, &bytes)));
        let rule = heading.as_ref().map(|heading| format!("{heading}{}\n", document.of(&bytes).trim_matches('\n')));
        let words = |text: &str| text.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
        let why = why.or_else(|| (words(&text) == words(&document.text)).then(|| "it is there already".to_owned()));
        match why {
            Some(why) => kept.push(Kept { id, excerpt, why }),
            None => variants.push(Variant { name, id, excerpt, tokens: tokens(document.of(&bytes)), text, rule }),
        }
    }
    Ok((variants, kept))
}

/// What a rule begins with, for Claude Code to load it only with these files.
fn heading_of_rule(paths: &[String]) -> Result<String> {
    ensure!(!paths.is_empty(), "a rule needs to know for which files it is: --paths 'src/**'");
    let mut heading = "---\npaths:\n".to_owned();
    for path in paths {
        ensure!(
            !path.trim().is_empty() && files::stays_inside(Path::new(path)),
            "`{path}` is no pattern for files of the project, such as `src/**`"
        );
        // A text of JSON is one of YAML too, whatever it has inside.
        heading.push_str(&format!("  - {}\n", serde_json::to_string(path)?));
    }
    Ok(heading + "---\n\n")
}

/// Why a part cannot go to a rule, also if somebody names it.
fn no_rule(document: &Document, id: &str, bytes: &Range<usize>) -> Option<String> {
    static IMPORT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?m)(?:^|\s)@[\w.~/\-]*(?:/|\.md\b)").expect("our pattern is right"));
    if document.units.iter().any(|unit| unit.id == id && unit.kind == Kind::FrontMatter) {
        return Some("it says when the file is read".to_owned());
    }
    let imports = IMPORT.is_match(document.of(bytes));
    imports.then(|| "it brings a file with `@`, and a rule would look for that from another folder".to_owned())
}

/// Why a unit stays, if it does.
fn stays(document: &Document, unit: &Unit) -> Option<String> {
    if unit.kind == Kind::FrontMatter {
        return Some("it says when the file is read".to_owned());
    }
    if let Some(word) = &unit.critical {
        return Some(format!("it looks critical: `{word}`"));
    }
    if unit.kind == Kind::Heading {
        return Some("a heading goes with its section: --by section".to_owned());
    }
    (!document.of(&unit.bytes).contains(char::is_alphanumeric)).then(|| "it says nothing".to_owned())
}

/// What the experiment needs to know and the file does not say.
#[derive(Debug, Clone)]
pub struct Plan {
    /// Such as `EXP-0100`.
    pub id: String,
    /// Who answers for it.
    pub owner: String,
    /// Which tasks to run.
    pub tasks: Vec<String>,
    /// The model, by its whole name.
    pub model: String,
    /// The effort.
    pub effort: String,
    /// The mode of its permissions. Nobody is there to answer.
    pub permission_mode: String,
    /// How many blocks.
    pub blocks: u32,
    /// What the order is drawn from.
    pub seed: u64,
    /// Checks that no variant may fail if the whole file passes them.
    pub critical_checks: Vec<String>,
    /// What the file is called in the copy of the task. Nothing: its text is added to the instructions of the system.
    pub target: Option<String>,
}

/// The folder of the variants, from the one of the experiment.
fn folder_of(id: &str) -> PathBuf {
    Path::new("variants").join(id)
}

/// Where the rule of a variant is written, from the folder of the experiment.
fn place_of_rule(id: &str, variant: &Variant) -> PathBuf {
    folder_of(id).join(format!("{}-rule.md", variant.id))
}

/// What that rule is called in the copy of the task.
fn name_of_rule(variant: &Variant) -> String {
    format!(".claude/rules/{}.md", variant.id)
}

/// Where a variant is written, from the folder of the experiment.
fn place(id: &str, variant: &Variant, change: Change) -> PathBuf {
    let how = match change {
        Change::Remove | Change::ToRule => "removed",
        Change::ToStart => "first",
        Change::ToEnd => "last",
    };
    folder_of(id).join(format!("{}-{how}.md", variant.id))
}

/// The experiment that compares the whole file with its variants.
pub fn experiment(document: &Document, variants: &[Variant], change: Change, plan: &Plan) -> Result<Experiment> {
    ensure!(!variants.is_empty(), "no part is left to try: say which with --only");
    let claude = |text: &str, path: PathBuf| match &plan.target {
        Some(target) => Claude { files: [(target.clone(), path)].into(), ..Claude::default() },
        None => Claude { append_system_prompt: Some(text.to_owned()), ..Claude::default() },
    };
    let mut arms = vec![Arm {
        name: "whole".to_owned(),
        role: Role::Baseline,
        claude: claude(&document.text, folder_of(&plan.id).join("whole.md")),
        ..Arm::default()
    }];
    arms.extend(variants.iter().map(|variant| Arm {
        name: variant.name.clone(),
        claude: {
            let mut claude = claude(&variant.text, place(&plan.id, variant, change));
            let rule = variant.rule.iter().map(|_| (name_of_rule(variant), place_of_rule(&plan.id, variant)));
            claude.files.extend(rule);
            claude
        },
        ..Arm::default()
    }));
    let what = match change {
        Change::Remove => "Without one of its parts",
        Change::ToStart => "With one of its parts at the beginning",
        Change::ToEnd => "With one of its parts at the end",
        Change::ToRule => "With one of its parts in a rule that is only loaded for some files",
    };
    let many = variants.len();
    let experiment = Experiment {
        id: plan.id.as_str().into(),
        title: "What each part of the instructions is good for".to_owned(),
        line: Line::Prompts,
        hypothesis: format!("{what}, Claude Code delivers work that is as good, in less time"),
        impact: Level::Medium,
        owner: plan.owner.clone(),
        risks: vec![
            "A part can matter in work that is not among these tasks.".to_owned(),
            format!(
                "With {many} variants at once, some may look better by chance. Whatever wins is measured again, by \
                 itself, with the reserved tasks."
            ),
        ],
        rollback: format!(
            "Put the whole file back: variants/{}/whole.md, with SHA-256 {}",
            plan.id,
            lab_core::private::sha256(document.text.as_bytes())
        ),
        workload: Workload::Claude {
            tasks: plan.tasks.iter().map(|task| task.as_str().into()).collect(),
            claude: Claude {
                model: Some(plan.model.clone()),
                effort: Some(plan.effort.clone()),
                permission_mode: Some(plan.permission_mode.clone()),
                // If the file is the one that somebody has for everything, both arms would have it whole.
                setting_sources: Some(vec!["project".to_owned()]),
                ..Claude::default()
            },
            copies: vec![1],
            send_back: 0,
        },
        metrics: Metrics {
            primary: "tvc_ms".to_owned(),
            secondary: ["success_rate", "cost_usd", "input_tokens", "output_tokens", "cache_share"]
                .map(str::to_owned)
                .to_vec(),
            more_is_better: None,
        },
        decision: Decision { critical_checks: plan.critical_checks.clone(), ..Decision::default() },
        schedule: Schedule { blocks: plan.blocks, seed: plan.seed, ..Schedule::default() },
        arms,
        factors: Vec::new(),
        varies: Vec::new(),
        rules: Vec::new(),
    };
    let mut problems = experiment.problems();
    if let Some(target) = plan.target.as_deref().filter(|target| !files::stays_inside(Path::new(target))) {
        problems.push(format!("`{target}` is outside of the copy of the task"));
    }
    let taken = |target: &&str| variants.iter().any(|one| one.rule.is_some() && name_of_rule(one) == **target);
    if let Some(target) = plan.target.as_deref().filter(taken) {
        problems.push(format!("`{target}` is the file and also the rule of one of its parts"));
    }
    if !problems.is_empty() {
        bail!("this experiment cannot run: {}", problems.join("; "));
    }
    Ok(experiment)
}

/// Writes the experiment in a folder, such as `experiments/` of the lab, and the whole file and its variants in
/// `variants/` there. The folder can have other experiments. This one has to be new.
pub fn write(folder: &Path, document: &Document, variants: &[Variant], change: Change, plan: &Plan) -> Result<PathBuf> {
    let experiment = experiment(document, variants, change, plan)?;
    let text = toml::to_string_pretty(&experiment).context("the experiment cannot be written as TOML")?;
    // Everybody who looks for an experiment looks right in the folder, for a file with its name.
    let path = folder.join(format!("{}.toml", plan.id));
    if path.exists() {
        bail!("{} is there already, and nothing is written over", path.display());
    }
    let inside = folder_of(&plan.id);
    files::fresh_folder(&folder.join(&inside))?;
    files::write_new(&folder.join(&inside).join("whole.md"), document.text.as_bytes())?;
    for variant in variants {
        files::write_new(&folder.join(place(&plan.id, variant, change)), variant.text.as_bytes())?;
        if let Some(rule) = &variant.rule {
            files::write_new(&folder.join(place_of_rule(&plan.id, variant)), rule.as_bytes())?;
        }
    }
    files::write_new(&path, text.as_bytes())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "# Rules\n\nBe brief.\n\n- Use tabs.\n- Never print a secret.\n\n## Tests\n\nRun them.\n";

    fn plan() -> Plan {
        Plan {
            id: "EXP-0100".into(),
            owner: "ada".into(),
            tasks: vec!["EP-01".into(), "EP-02".into()],
            model: "claude-opus-5-6".into(),
            effort: "medium".into(),
            permission_mode: "bypassPermissions".into(),
            blocks: 5,
            seed: 7,
            critical_checks: vec!["no secrets".into()],
            target: Some("CLAUDE.md".into()),
        }
    }

    fn ids<'a>(ids: impl IntoIterator<Item = &'a String>) -> Vec<&'a str> {
        ids.into_iter().map(String::as_str).collect()
    }

    #[test]
    fn what_looks_critical_stays_unless_somebody_names_it() {
        let document = Document::new(FILE);
        let (made, kept) = variants(&document, By::Unit, Change::Remove, &[], &[]).unwrap();
        assert_eq!(ids(made.iter().map(|one| &one.id)), ["u2", "u3", "u6"]);
        assert_eq!(ids(kept.iter().map(|one| &one.id)), ["u1", "u4", "u5"]);
        assert!(kept[1].why.contains("never"));
        assert_eq!(made[1].text, FILE.replace("- Use tabs.\n", ""));
        assert!(made.iter().all(|one| one.text.contains("Never print a secret")));

        let named = variants(&document, By::Unit, Change::Remove, &["u4".into(), "u4".into()], &[]).unwrap().0;
        assert_eq!(named.len(), 1);
        assert!(!named[0].text.contains("Never"));
        assert!(variants(&document, By::Unit, Change::Remove, &["u99".into()], &[]).is_err());
        // The first section has the secret in it, and the second one has not.
        let sections = variants(&document, By::Section, Change::Remove, &[], &[]).unwrap();
        assert_eq!((ids(sections.0.iter().map(|one| &one.id)), sections.1.len()), (vec!["s2"], 1));
    }

    #[test]
    fn moving_to_where_it_is_changes_nothing() {
        let document = Document::new(FILE);
        let (made, kept) = variants(&document, By::Unit, Change::ToEnd, &[], &[]).unwrap();
        assert_eq!(ids(made.iter().map(|one| &one.name)), ["u2 last", "u3 last"]);
        assert!(kept.iter().any(|one| one.id == "u6" && one.why.contains("already")));
        assert!(made[0].text.ends_with("Run them.\n\nBe brief.\n"));
    }

    #[test]
    fn the_experiment_can_run_and_points_to_the_variants() {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join("new");
        let document = Document::new(FILE);
        let made = variants(&document, By::Unit, Change::Remove, &[], &[]).unwrap().0;
        let path = write(&folder, &document, &made, Change::Remove, &plan()).unwrap();
        let read: Experiment = lab_core::read_toml(&path).unwrap();
        assert_eq!(read, experiment(&document, &made, Change::Remove, &plan()).unwrap());
        assert_eq!(read.problems(), Vec::<String>::new());
        let Workload::Claude { claude, .. } = &read.workload else { panic!("{read:?}") };
        // Without it nothing that needs a permission is allowed, and every run fails.
        assert_eq!(claude.permission_mode.as_deref(), Some("bypassPermissions"));
        assert_eq!(claude.setting_sources, Some(vec!["project".to_owned()]));
        assert_eq!(read.arms.len(), 4);
        assert_eq!(std::fs::read_to_string(folder.join(&read.arms[0].claude.files["CLAUDE.md"])).unwrap(), FILE);
        for (arm, variant) in read.arms[1..].iter().zip(&made) {
            let written = std::fs::read_to_string(folder.join(&arm.claude.files["CLAUDE.md"])).unwrap();
            assert_eq!(written, variant.text);
        }
        assert_eq!(path, folder.join("EXP-0100.toml"));
        // Another one goes next to it, and nothing is written over.
        write(&folder, &document, &made, Change::Remove, &Plan { id: "EXP-0101".into(), ..plan() }).unwrap();
        assert!(write(&folder, &document, &made, Change::Remove, &plan()).is_err());
    }

    #[test]
    fn a_part_can_go_to_a_rule_for_some_files() {
        let document = Document::new(format!("{FILE}\nSee @docs/tests.md too.\n"));
        let paths = ["src/**/*.{rs,\"odd\"}".to_owned(), "tests/**".to_owned()];
        let (made, kept) = variants(&document, By::Unit, Change::ToRule, &[], &paths).unwrap();
        assert_eq!(ids(made.iter().map(|one| &one.name)), ["u2 as a rule", "u3 as a rule", "u6 as a rule"]);
        // What must always be there stays there, and so does what would not find its file.
        assert!(kept.iter().any(|one| one.id == "u4" && one.why.contains("critical")));
        assert!(kept.iter().any(|one| one.id == "u7" && one.why.contains("`@`")), "{kept:?}");
        let home = tempfile::tempdir().unwrap();
        let path = write(home.path(), &document, &made, Change::ToRule, &plan()).unwrap();
        let read: Experiment = lab_core::read_toml(&path).unwrap();
        assert!(read.arms[0].claude.files.len() == 1);
        let arm = &read.arms[2].claude.files;
        let file = |name: &str| std::fs::read_to_string(home.path().join(&arm[name])).unwrap();
        assert_eq!(file("CLAUDE.md"), document.text.replace("- Use tabs.\n", ""));
        assert_eq!(
            file(".claude/rules/u3.md"),
            "---\npaths:\n  - \"src/**/*.{rs,\\\"odd\\\"}\"\n  - \"tests/**\"\n---\n\n- Use tabs.\n"
        );
        // It works with the instructions of the system too, and not if the file is where the rule goes.
        let system = experiment(&document, &made, Change::ToRule, &Plan { target: None, ..plan() }).unwrap();
        assert_eq!(system.arms[1].claude.files.len(), 1);
        let same = Plan { target: Some(".claude/rules/u3.md".into()), ..plan() };
        assert!(experiment(&document, &made, Change::ToRule, &same).is_err());

        let rule = |paths: &[&str]| {
            let paths: Vec<String> = paths.iter().map(|path| (*path).to_owned()).collect();
            variants(&document, By::Unit, Change::ToRule, &[], &paths)
        };
        assert!(rule(&[]).is_err() && rule(&["../x"]).is_err() && rule(&["/x"]).is_err() && rule(&[" "]).is_err());
        assert!(variants(&document, By::Unit, Change::Remove, &[], &paths).is_err());
    }

    #[test]
    fn it_can_go_in_the_instructions_of_the_system() {
        let document = Document::new(FILE);
        let made = variants(&document, By::Section, Change::Remove, &[], &[]).unwrap().0;
        let made = experiment(&document, &made, Change::Remove, &Plan { target: None, ..plan() }).unwrap();
        assert_eq!(made.arms[0].claude.append_system_prompt.as_deref(), Some(FILE));
        let text = toml::to_string_pretty(&made).unwrap();
        assert_eq!(toml::from_str::<Experiment>(&text).unwrap(), made);
    }

    #[test]
    fn an_experiment_that_cannot_run_is_not_written() {
        let document = Document::new(FILE);
        let made = variants(&document, By::Unit, Change::Remove, &[], &[]).unwrap().0;
        for wrong in [
            Plan { model: "opus".into(), ..plan() },
            Plan { tasks: Vec::new(), ..plan() },
            Plan { id: "7".into(), ..plan() },
            Plan { target: Some("../CLAUDE.md".into()), ..plan() },
        ] {
            assert!(experiment(&document, &made, Change::Remove, &wrong).is_err(), "{wrong:?}");
        }
        assert!(experiment(&document, &[], Change::Remove, &plan()).is_err());
    }
}
