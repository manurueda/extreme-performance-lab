//! Puts the change of an experiment in place, and brings back what there was.
//!
//! Before anything changes, what there is gets a copy in `private/adopted/EXP-0001/0006/`, that only its owner can
//! read, with a `state.json` that says where everything goes. So if somebody pulls the plug halfway, `rollback` still
//! knows what to do.

use crate::change::{ChangeSet, keep, kept, show};
use crate::files::{Content, NothingChanged, Swap, read, remove_empty, swap_all};
use crate::ledger::{Life, Stand, Step};
use crate::register::Registered;
use crate::touches::{self, Homes};
use crate::{Refused, change, unseen};
use anyhow::{Context, Result, bail, ensure};
use lab_core::folder::{Folder, Kind};
use lab_core::lab::Lab;
use lab_core::private::{scrub, sha256};
use lab_core::{ExperimentId, RunId};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const STATE: &str = "state.json";

/// What was done, to be able to undo it.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct State {
    v: u32,
    experiment: ExperimentId,
    /// The folder that changed.
    target: PathBuf,
    files: Vec<Kept>,
    /// Folders that were not there.
    made: Vec<PathBuf>,
    /// Whether what there was is there again.
    back: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Kept {
    path: PathBuf,
    /// What there was: the name of the copy, its SHA-256 and its permissions.
    before: Option<(String, String, u32)>,
    /// What we put there: its SHA-256 and its permissions.
    after: Option<(String, u32)>,
}

/// Whoever says yes or no: gets the words that a person has to write, after everything was shown.
pub type Asks<'a> = &'a dyn Fn(&str) -> Result<()>;

fn kept_in(lab: &Lab, id: &ExperimentId, make: bool) -> Result<Option<Folder>> {
    let root = Folder::open(lab.root())?;
    if make {
        let all = root.enter_or_make("private", 0o700)?.enter_or_make("adopted", 0o700)?;
        return Ok(Some(all.enter_or_make(id.as_str(), 0o700)?));
    }
    match root.enter("private").and_then(|all| all.enter("adopted")?.enter(id.as_str())) {
        Ok(folder) => Ok(Some(folder)),
        Err(problem) if problem.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(problem) => Err(problem.into()),
    }
}

/// The last thing that this computer did for an experiment and is not undone.
fn last_state(lab: &Lab, id: &ExperimentId) -> Result<Option<(Folder, State)>> {
    let Some(all) = kept_in(lab, id, false)? else { return Ok(None) };
    for (name, kind) in all.entries()?.into_iter().rev() {
        if kind != Kind::Folder {
            continue;
        }
        let folder = all.enter(&name)?;
        // Without a state nothing had begun to change.
        if folder.kind(STATE)? != Some(Kind::File) {
            continue;
        }
        let state: State = serde_json::from_slice(&kept(&folder, STATE)?)
            .with_context(|| folder.path().join(STATE).display().to_string())?;
        if !state.back {
            return Ok(Some((folder, state)));
        }
    }
    Ok(None)
}

/// Whether this computer has something of this experiment in place, or was putting it there.
pub fn in_place(lab: &Lab, id: &ExperimentId) -> Result<bool> {
    Ok(folder_of(lab, id)?.is_some())
}

/// The folder of this computer where it is, if it is in place here.
pub fn folder_of(lab: &Lab, id: &ExperimentId) -> Result<Option<PathBuf>> {
    Ok(last_state(lab, id)?.map(|(_, state)| state.target))
}

/// What changed the last time that this was adopted here, also if it went back since.
pub fn as_it_was(lab: &Lab, set: &ChangeSet, id: &ExperimentId) -> Result<Option<Vec<Swap>>> {
    let Some(all) = kept_in(lab, id, false)? else { return Ok(None) };
    let newest = all.entries()?.into_iter().rev().find(|(_, kind)| *kind == Kind::Folder);
    let Some((name, _)) = newest else { return Ok(None) };
    let place = all.enter(name)?;
    if place.kind(STATE)? != Some(Kind::File) {
        return Ok(None);
    }
    let state: State = serde_json::from_slice(&kept(&place, STATE)?)?;
    let mut swaps = Vec::new();
    for file in &state.files {
        let was = match &file.before {
            None => None,
            Some((name, _, mode)) => Some(Content { bytes: kept(&place, name)?, mode: *mode }),
        };
        let becomes = file.after.as_ref().and_then(|(print, mode)| {
            let bytes = set.after(&file.path).filter(|bytes| sha256(bytes) == *print)?;
            Some(Content { bytes: bytes.to_vec(), mode: *mode })
        });
        // The change set is not the one of then.
        if becomes.is_some() != file.after.is_some() {
            return Ok(None);
        }
        swaps.push(Swap { path: file.path.clone(), was, becomes });
    }
    Ok(Some(swaps))
}

fn write_state(folder: &Folder, state: &State) -> Result<()> {
    let mut text = serde_json::to_vec_pretty(state)?;
    text.push(b'\n');
    Ok(lab_core::jsonl::replace(&folder.path().join(STATE), &text)?)
}

/// Shows what changes, asks, and changes it. `say` gets what the person has to read.
pub fn adopt(
    lab: &Lab,
    one: &Registered,
    life: &mut Life,
    target: &Path,
    by: &str,
    say: &dyn Fn(&str),
    asks: Asks<'_>,
) -> Result<PathBuf> {
    let id = &one.experiment.id;
    let set = change::find(lab, id)?;
    let step = |set: &ChangeSet, target: &Path| Step::Adopted {
        // The register is for everybody, and does not have to say whose computer it was.
        target: scrub(&target.display().to_string()),
        change: set.sha256.clone(),
        files: set.files.iter().map(|file| file.path.clone()).collect(),
    };
    let mut missing = match &set {
        Some(set) => life.missing_for(&step(set, target), by, id, &one.fixed),
        None => {
            let nothing = Step::Adopted { target: String::new(), change: String::new(), files: Vec::new() };
            let mut missing = life.missing_for(&nothing, by, id, &one.fixed);
            missing.push(format!("it has no change set: `cc-lab change {id}`"));
            missing
        }
    };
    if in_place(lab, id)? && life.stand() != Stand::Adopted {
        missing.push(format!("somebody was putting it in place and did not end: `cc-lab rollback {id}` first"));
    }
    Refused::unless_empty(format!("{id} is not adopted"), missing)?;
    let set = set.context("there is a change set")?;

    // From here on, the target is this folder, whatever happens to its path.
    let real = std::fs::canonicalize(target).with_context(|| target.display().to_string())?;
    let folder = Folder::open(&real).with_context(|| real.display().to_string())?;
    let swaps = set.against(&folder)?;
    let (said_yes, known_apart) =
        match life.last_of(|step| matches!(step, Step::Approved { .. })).map(|entry| &entry.step) {
            Some(Step::Approved { touches, apart, .. }) => (touches.clone(), apart.clone()),
            _ => Default::default(),
        };
    let touched = touches::of(&swaps, Some(&real), &Homes::here());
    // Something else can have been put in place since somebody approved this.
    let apart = unseen::apart(lab, one, life)?;
    let alone = apart.iter().filter(|(other, _)| !known_apart.contains(other)).map(|(other, why)| {
        format!("{other} is in place, and not measured together with it ({why}): `cc-lab approve {id}` again")
    });
    let missing = touched.iter().filter(|(what, _)| !said_yes.contains(what)).map(|(what, why)| {
        let (what, why) = (what.words(), why.join("; "));
        format!("it touches {what} ({why}), and nobody has said yes to that: `cc-lab approve {id}` with this --target")
    });
    Refused::unless_empty(format!("{id} is not adopted"), missing.chain(alone).collect())?;
    say(&format!("{}\nThis changes in {}:\n{}", one.experiment.title, real.display(), show(&swaps)));
    // The yes was to what it touched where somebody looked at it, and here it can be more.
    for (what, why) in &touched {
        say(&format!("It touches {}, and there is a yes for that:\n  {}\n", what.words(), why.join("\n  ")));
    }
    asks(&format!("adopt {id}"))?;

    let number = format!("{:04}", life.entries.len() + 1);
    let all = kept_in(lab, id, true)?.context("it was just made")?;
    // What is there without a state is of a try that did not get to change anything.
    if all.kind(&number)?.is_some() {
        let old = all.enter(&number)?;
        if old.kind(STATE)?.is_some() {
            all.rename(&number, format!("{number}-{}", RunId::fresh()))?;
        } else {
            all.remove(&number)?;
        }
    }
    let place = all.enter_or_make(&number, 0o700)?;
    let mut state =
        State { v: 1, experiment: id.clone(), target: real.clone(), files: Vec::new(), made: Vec::new(), back: false };
    for (at, swap) in swaps.iter().enumerate() {
        let before = match &swap.was {
            None => None,
            Some(content) => {
                let name = format!("before-{at}");
                keep(&place, &name, &content.bytes)?;
                Some((name, sha256(&content.bytes), content.mode))
            }
        };
        let after = swap.becomes.as_ref().map(|content| (sha256(&content.bytes), content.mode));
        state.files.push(Kept { path: swap.path.clone(), before, after });
    }
    write_state(&place, &state)?;

    let made = match swap_all(&folder, &swaps) {
        Ok(made) => made,
        Err(problem) => {
            // If it could be undone there is nothing to bring back, and it can be tried again.
            if problem.is::<NothingChanged>() {
                state.back = true;
                write_state(&place, &state)?;
            }
            return Err(problem);
        }
    };
    state.made = made;
    let written =
        write_state(&place, &state).and_then(|()| life.add(lab, id, &one.fixed, step(&set, &real), by, "").map(|_| ()));
    if let Err(problem) = written {
        // Nobody would know that it is there, so it cannot stay.
        swap_all(&folder, &backwards(&swaps))
            .with_context(|| format!("it is in place and could not be written down ({problem:#})"))?;
        remove_empty(&folder, &state.made);
        state.back = true;
        write_state(&place, &state)?;
        return Err(problem.context(NothingChanged));
    }
    Ok(real)
}

fn backwards(swaps: &[Swap]) -> Vec<Swap> {
    let back = |swap: &Swap| Swap { path: swap.path.clone(), was: swap.becomes.clone(), becomes: swap.was.clone() };
    swaps.iter().map(back).collect()
}

/// What a rollback did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Back {
    /// The folder where everything is as it was.
    pub target: PathBuf,
    /// Copies of what somebody had changed since, if it was forced.
    pub kept: Vec<PathBuf>,
}

/// Shows what comes back, asks, and brings it back.
#[expect(clippy::too_many_arguments, reason = "each is something that the person said")]
pub fn rollback(
    lab: &Lab,
    id: &ExperimentId,
    one: Option<&Registered>,
    life: &mut Life,
    why: &str,
    by: &str,
    force: bool,
    say: &dyn Fn(&str),
    asks: Asks<'_>,
) -> Result<Back> {
    ensure!(life.problems.is_empty(), "the register is broken: {}", life.problems.join("; "));
    let adopted = life.stand() == Stand::Adopted;
    let Some((place, mut state)) = last_state(lab, id)? else {
        if adopted {
            bail!("{id} was adopted on another computer, or somebody deleted what was kept in private/adopted");
        }
        return Err(Refused::because(format!("{id} does not go back"), "it is not adopted").into());
    };
    let folder = Folder::open(&state.target).with_context(|| state.target.display().to_string())?;

    let mut swaps = Vec::new();
    let mut changed = Vec::new();
    for file in &state.files {
        let now = read(&folder, &file.path)?;
        let becomes = match &file.before {
            None => None,
            Some((name, print, mode)) => {
                let bytes = kept(&place, name).with_context(|| format!("the copy of {}", file.path.display()))?;
                ensure!(sha256(&bytes) == *print, "the copy of {} is not what it was", file.path.display());
                Some(Content { bytes, mode: *mode })
            }
        };
        if now == becomes {
            continue; // It never changed, or somebody has brought it back.
        }
        let is = now.as_ref().map(|now| (sha256(&now.bytes), now.mode));
        if is != file.after {
            changed.push(file.path.clone());
        }
        swaps.push(Swap { path: file.path.clone(), was: now, becomes });
    }
    if !changed.is_empty() && !force {
        let mut missing: Vec<_> = changed.iter().map(|path| format!("{} was changed since", path.display())).collect();
        missing.push("with --force it goes back all the same, and what is there now is kept".to_owned());
        return Err(Refused { refused: format!("{id} does not go back"), missing }.into());
    }
    say(&format!("This changes in {}:\n{}", state.target.display(), show(&swaps)));
    asks(&format!("rollback {id}"))?;

    let mut copies = Vec::new();
    for (at, path) in changed.iter().enumerate() {
        let now = swaps.iter().find(|swap| swap.path == *path).and_then(|swap| swap.was.as_ref());
        if let Some(now) = now {
            let name = format!("forced-{at}-{}", RunId::fresh());
            keep(&place, &name, &now.bytes)?;
            copies.push(place.path().join(name));
        }
    }
    swap_all(&folder, &swaps)?;
    remove_empty(&folder, &state.made);
    if adopted {
        let step = Step::RolledBack { why: why.to_owned(), forced: !changed.is_empty() };
        let fixed = one.map(|one| one.fixed.clone()).unwrap_or_default();
        life.add(lab, id, &fixed, step, by, "")
            .context("everything is as it was, and that could not be written down")?;
    }
    state.back = true;
    write_state(&place, &state)?;
    Ok(Back { target: state.target, kept: copies })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::change::Make;
    use crate::ledger::tests::whole;
    use crate::register::Register;
    use std::cell::RefCell;
    use std::os::unix::fs::PermissionsExt;

    struct Place {
        folder: tempfile::TempDir,
        lab: Lab,
        one: Registered,
        life: Life,
        target: PathBuf,
    }

    /// An approved experiment that changes a file, makes one in a folder that is not there, and deletes one.
    fn place() -> Place {
        let folder = tempfile::tempdir().unwrap();
        let write = |path: &str, text: &str| {
            let path = folder.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write("lab/lab.toml", "");
        let experiment = r#"
            id = "EXP-0001"
            title = "t"
            line = "prompts"
            hypothesis = "h"
            impact = "low"
            owner = "ada"
            rollback = "r"
            workload = { kind = "command", command = ["true"] }
            metrics = { primary = "wall_ms" }
            arm = [{ name = "A", role = "baseline" }, { name = "C" }]
        "#;
        write("lab/experiments/EXP-0001.toml", experiment);
        write("target/settings.json", r#"{"env": {"A_TOKEN": "hunter2"}, "effort": "low"}"#);
        write("target/old.md", "old");
        write("new/settings.json", r#"{"env": {"A_TOKEN": "hunter2"}, "effort": "high"}"#);
        write("new/rules/deep/new.md", "Be brief.");
        let target = folder.path().join("target");
        std::fs::set_permissions(target.join("settings.json"), PermissionsExt::from_mode(0o640)).unwrap();

        let lab = Lab::open(folder.path().join("lab")).unwrap();
        let one = Register::read(&lab).unwrap().get("EXP-0001").unwrap().clone();
        let make = Make {
            target: target.clone(),
            from: folder.path().join("new"),
            delete: vec!["old.md".into()],
            private: true,
        };
        let set = change::make(&lab, &"EXP-0001".into(), &make).unwrap();
        let mut life = Life::default();
        for (step, by) in whole() {
            let step = match step {
                Step::Proposed { .. } => Step::Proposed { parts: one.fixed.clone() },
                Step::Approved { arm, touches, unchecked, apart, .. } => {
                    Step::Approved { arm, change: set.sha256.clone(), touches, unchecked, apart }
                }
                other => other,
            };
            life.add(&lab, &"EXP-0001".into(), &one.fixed, step, by, "").unwrap();
        }
        Place { folder, lab, one, life, target }
    }

    fn files(target: &Path) -> Vec<(String, String, u32)> {
        let mut all = Vec::new();
        for entry in std::fs::read_dir(target).unwrap() {
            let entry = entry.unwrap();
            let mode = entry.metadata().unwrap().permissions().mode() & 0o777;
            let text = std::fs::read_to_string(entry.path()).unwrap_or_else(|_| "folder".into());
            all.push((entry.file_name().into_string().unwrap(), text, mode));
        }
        all.sort();
        all
    }

    fn yes(_: &str) -> Result<()> {
        Ok(())
    }

    impl Place {
        fn adopt(&mut self, asks: Asks<'_>) -> Result<String> {
            let said = RefCell::new(String::new());
            let say = |text: &str| said.borrow_mut().push_str(text);
            adopt(&self.lab, &self.one, &mut self.life, &self.target, "grace", &say, asks)?;
            Ok(said.into_inner())
        }

        fn rollback(&mut self, force: bool) -> Result<Back> {
            let id = self.one.experiment.id.clone();
            rollback(&self.lab, &id, Some(&self.one), &mut self.life, "slow", "grace", force, &|_| (), &yes)
        }
    }

    #[test]
    fn there_and_back() {
        let mut place = place();
        let before = files(&place.target);
        let said = place.adopt(&yes).unwrap();
        assert!(said.contains("+  \"effort\": \"high\"") && !said.contains("hunter2"), "{said}");
        assert_eq!(place.life.stand(), Stand::Adopted);
        let after = files(&place.target);
        assert_eq!(after.iter().map(|one| one.0.as_str()).collect::<Vec<_>>(), ["rules", "settings.json"]);
        assert_eq!(after[1].2, 0o640, "it keeps its permissions");
        assert!(place.adopt(&yes).is_err());

        place.rollback(false).unwrap();
        assert_eq!(files(&place.target), before);
        assert_eq!(Life::read(&place.lab, &"EXP-0001".into()).unwrap().stand(), Stand::RolledBack);
        assert!(place.rollback(false).is_err());
        // Whatever is kept of the files is only for their owner.
        let private = place.folder.path().join("lab/private");
        assert_eq!(std::fs::metadata(private).unwrap().permissions().mode() & 0o777, 0o700);
    }

    #[test]
    fn if_the_person_says_no_nothing_happens() {
        let mut place = place();
        let before = files(&place.target);
        let no = |_: &str| -> Result<()> { bail!("no") };
        assert!(place.adopt(&no).is_err());
        assert_eq!(files(&place.target), before);
        assert_eq!(place.life.stand(), Stand::Approved);
        place.adopt(&yes).unwrap();
    }

    #[test]
    fn a_file_that_changes_while_the_person_thinks_stops_it() {
        let mut place = place();
        let settings = place.target.join("settings.json");
        let slow = |_: &str| -> Result<()> { Ok(std::fs::write(&settings, "{}")?) };
        let problem = format!("{:#}", place.adopt(&slow).unwrap_err());
        assert!(problem.contains("somebody changed it meanwhile"), "{problem}");
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), "{}");
        assert!(place.target.join("old.md").exists() && !place.target.join("rules").exists());
        assert_eq!(place.life.stand(), Stand::Approved);
        // It is not left halfway: it can be tried again, and says what is wrong with the file.
        let problem = format!("{:#}", place.adopt(&yes).unwrap_err());
        assert!(problem.contains("settings.json is not the file that the change was made for"), "{problem}");
    }

    #[test]
    fn what_cannot_be_written_down_does_not_stay() {
        let mut place = place();
        let before = files(&place.target);
        // Somebody else gets there first.
        let taken = place.lab.decisions().join("EXP-0001/0006.json");
        let slow = |_: &str| -> Result<()> { Ok(std::fs::write(&taken, "{}")?) };
        assert!(place.adopt(&slow).is_err());
        assert_eq!(files(&place.target), before);
        assert!(!in_place(&place.lab, &"EXP-0001".into()).unwrap());
    }

    #[test]
    fn what_somebody_changed_since_is_not_lost() {
        let mut place = place();
        let before = files(&place.target);
        place.adopt(&yes).unwrap();
        std::fs::write(place.target.join("settings.json"), "{\"mine\": 1}").unwrap();
        let refused = place.rollback(false).unwrap_err().downcast::<Refused>().unwrap();
        assert_eq!(refused.missing[0], "settings.json was changed since");
        assert_eq!(std::fs::read_to_string(place.target.join("settings.json")).unwrap(), "{\"mine\": 1}");
        let back = place.rollback(true).unwrap();
        assert_eq!(std::fs::read_to_string(&back.kept[0]).unwrap(), "{\"mine\": 1}");
        assert_eq!(files(&place.target), before);
        assert!(matches!(place.life.entries.last().unwrap().step, Step::RolledBack { forced: true, .. }));
    }

    #[test]
    fn somebody_pulled_the_plug_halfway() {
        let mut place = place();
        let before = files(&place.target);
        place.adopt(&yes).unwrap();
        // As if it had stopped after the first file, before anything was written down.
        std::fs::remove_file(place.lab.decisions().join("EXP-0001/0006.json")).unwrap();
        std::fs::write(place.target.join("old.md"), "old").unwrap();
        std::fs::set_permissions(place.target.join("old.md"), PermissionsExt::from_mode(before[0].2)).unwrap();
        place.life = Life::read(&place.lab, &"EXP-0001".into()).unwrap();
        assert_eq!(place.life.stand(), Stand::Approved);
        let refused = place.adopt(&yes).unwrap_err().downcast::<Refused>().unwrap();
        assert!(refused.missing[0].contains("did not end"), "{refused}");
        place.rollback(false).unwrap();
        assert_eq!(files(&place.target), before);
        assert_eq!(place.life.stand(), Stand::Approved, "nothing was adopted, so nothing went back");
    }
}
