//! A variant for each part of the instructions, and the experiment that compares them with the whole.
//!
//! One thing changes in each arm, so whatever happens has one cause. What looks critical stays, unless somebody asks
//! for it by its name: that a rule about security costs time is no reason to try without it.

use crate::units::{Document, Kind, Unit};
use crate::{files, tokens};
use anyhow::{Context, Result, bail, ensure};
use lab_core::experiment::{Arm, Claude, Decision, Experiment, Level, Line, Metrics, Role, Schedule, Workload};
use serde::Serialize;
use std::ops::Range;
use std::path::{Path, PathBuf};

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
/// look critical are taken too.
pub fn variants(document: &Document, by: By, change: Change, only: &[String]) -> Result<(Vec<Variant>, Vec<Kept>)> {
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
        };
        let words = |text: &str| text.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
        let why = why.or_else(|| (words(&text) == words(&document.text)).then(|| "it is there already".to_owned()));
        match why {
            Some(why) => kept.push(Kept { id, excerpt, why }),
            None => variants.push(Variant { name, id, excerpt, tokens: tokens(document.of(&bytes)), text }),
        }
    }
    Ok((variants, kept))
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
    /// How many blocks.
    pub blocks: u32,
    /// What the order is drawn from.
    pub seed: u64,
    /// Checks that no variant may fail if the whole file passes them.
    pub critical_checks: Vec<String>,
    /// What the file is called in the copy of the task. Nothing: its text is added to the instructions of the system.
    pub target: Option<String>,
}

/// Where a variant is written, from the folder of the experiment.
fn place(variant: &Variant, change: Change) -> PathBuf {
    let how = match change {
        Change::Remove => "removed",
        Change::ToStart => "first",
        Change::ToEnd => "last",
    };
    PathBuf::from(format!("variants/{}-{how}.md", variant.id))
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
        claude: claude(&document.text, "whole.md".into()),
        ..Arm::default()
    }];
    arms.extend(variants.iter().map(|variant| Arm {
        name: variant.name.clone(),
        claude: claude(&variant.text, place(variant, change)),
        ..Arm::default()
    }));
    let what = match change {
        Change::Remove => "Without one of its parts",
        Change::ToStart => "With one of its parts at the beginning",
        Change::ToEnd => "With one of its parts at the end",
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
            "Put the whole file back: whole.md, with SHA-256 {}",
            lab_core::private::sha256(document.text.as_bytes())
        ),
        workload: Workload::Claude {
            tasks: plan.tasks.iter().map(|task| task.as_str().into()).collect(),
            claude: Claude { model: Some(plan.model.clone()), effort: Some(plan.effort.clone()), ..Claude::default() },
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
    };
    let mut problems = experiment.problems();
    if let Some(target) = plan.target.as_deref().filter(|target| !files::stays_inside(Path::new(target))) {
        problems.push(format!("`{target}` is outside of the copy of the task"));
    }
    if !problems.is_empty() {
        bail!("this experiment cannot run: {}", problems.join("; "));
    }
    Ok(experiment)
}

/// Writes the whole file, its variants and the experiment in a folder that is new or empty.
pub fn write(folder: &Path, document: &Document, variants: &[Variant], change: Change, plan: &Plan) -> Result<PathBuf> {
    let experiment = experiment(document, variants, change, plan)?;
    let text = toml::to_string_pretty(&experiment).context("the experiment cannot be written as TOML")?;
    files::fresh_folder(folder)?;
    files::write_new(&folder.join("whole.md"), document.text.as_bytes())?;
    for variant in variants {
        files::write_new(&folder.join(place(variant, change)), variant.text.as_bytes())?;
    }
    let path = folder.join("experiment.toml");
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
        let (made, kept) = variants(&document, By::Unit, Change::Remove, &[]).unwrap();
        assert_eq!(ids(made.iter().map(|one| &one.id)), ["u2", "u3", "u6"]);
        assert_eq!(ids(kept.iter().map(|one| &one.id)), ["u1", "u4", "u5"]);
        assert!(kept[1].why.contains("never"));
        assert_eq!(made[1].text, FILE.replace("- Use tabs.\n", ""));
        assert!(made.iter().all(|one| one.text.contains("Never print a secret")));

        let named = variants(&document, By::Unit, Change::Remove, &["u4".into(), "u4".into()]).unwrap().0;
        assert_eq!(named.len(), 1);
        assert!(!named[0].text.contains("Never"));
        assert!(variants(&document, By::Unit, Change::Remove, &["u99".into()]).is_err());
        // The first section has the secret in it, and the second one has not.
        let sections = variants(&document, By::Section, Change::Remove, &[]).unwrap();
        assert_eq!((ids(sections.0.iter().map(|one| &one.id)), sections.1.len()), (vec!["s2"], 1));
    }

    #[test]
    fn moving_to_where_it_is_changes_nothing() {
        let document = Document::new(FILE);
        let (made, kept) = variants(&document, By::Unit, Change::ToEnd, &[]).unwrap();
        assert_eq!(ids(made.iter().map(|one| &one.name)), ["u2 last", "u3 last"]);
        assert!(kept.iter().any(|one| one.id == "u6" && one.why.contains("already")));
        assert!(made[0].text.ends_with("Run them.\n\nBe brief.\n"));
    }

    #[test]
    fn the_experiment_can_run_and_points_to_the_variants() {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join("new");
        let document = Document::new(FILE);
        let made = variants(&document, By::Unit, Change::Remove, &[]).unwrap().0;
        let path = write(&folder, &document, &made, Change::Remove, &plan()).unwrap();
        let read: Experiment = lab_core::read_toml(&path).unwrap();
        assert_eq!(read, experiment(&document, &made, Change::Remove, &plan()).unwrap());
        assert_eq!(read.problems(), Vec::<String>::new());
        assert_eq!(read.arms.len(), 4);
        assert_eq!(std::fs::read_to_string(folder.join(&read.arms[0].claude.files["CLAUDE.md"])).unwrap(), FILE);
        for (arm, variant) in read.arms[1..].iter().zip(&made) {
            let written = std::fs::read_to_string(folder.join(&arm.claude.files["CLAUDE.md"])).unwrap();
            assert_eq!(written, variant.text);
        }
        // Nothing is written over.
        assert!(write(&folder, &document, &made, Change::Remove, &plan()).is_err());
    }

    #[test]
    fn it_can_go_in_the_instructions_of_the_system() {
        let document = Document::new(FILE);
        let made = variants(&document, By::Section, Change::Remove, &[]).unwrap().0;
        let made = experiment(&document, &made, Change::Remove, &Plan { target: None, ..plan() }).unwrap();
        assert_eq!(made.arms[0].claude.append_system_prompt.as_deref(), Some(FILE));
        let text = toml::to_string_pretty(&made).unwrap();
        assert_eq!(toml::from_str::<Experiment>(&text).unwrap(), made);
    }

    #[test]
    fn an_experiment_that_cannot_run_is_not_written() {
        let document = Document::new(FILE);
        let made = variants(&document, By::Unit, Change::Remove, &[]).unwrap().0;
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
