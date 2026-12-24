//! The files that an experiment wants to change, as they have to be before and as they will be after.
//!
//! ```text
//! experiments/EXP-0001/        or private/changes/EXP-0001/, if there is something in it that is not for everybody
//!   changes.toml               which files, and the SHA-256 of each before and after
//!   after/settings.json        what will be there
//! ```
//!
//! ```toml
//! [[file]]
//! path = "settings.json"       # in the target, that somebody says when they adopt it
//! before = "9f86d0…"           # without it, there must not be such a file
//! after = "60303a…"            # without it, the file goes
//! mode = "600"                 # only for a file that is new. Those that are there keep their permissions
//! ```

use crate::files::{Content, Swap, read, read_open};
use crate::{Refused, diff, redact};
use anyhow::{Context, Result, bail, ensure};
use lab_core::ExperimentId;
use lab_core::folder::{DEEPEST, Folder, Kind, names};
use lab_core::lab::Lab;
use lab_core::private::sha256;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

const MANIFEST: &str = "changes.toml";
const AFTER: &str = "after";
/// How many files one experiment may change.
const MOST: usize = 200;

/// What `changes.toml` says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    #[serde(rename = "file")]
    files: Vec<FileChange>,
}

/// A file that changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileChange {
    /// Where it is in the target.
    pub path: PathBuf,
    /// The SHA-256 of what has to be there. Nothing: there must not be anything.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    /// The SHA-256 of what will be there. Nothing: it goes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    /// The permissions of a new file, in octal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
}

/// Everything that an experiment changes.
#[derive(Debug, Clone)]
pub struct ChangeSet {
    /// Where it is.
    pub folder: PathBuf,
    /// The SHA-256 of `changes.toml`, which has those of all the files. This is what a person approves.
    pub sha256: String,
    /// The files.
    pub files: Vec<FileChange>,
    after: BTreeMap<PathBuf, Vec<u8>>,
}

fn places(lab: &Lab, id: &ExperimentId) -> [PathBuf; 2] {
    [lab.experiments().join(id.as_str()), lab.private().join("changes").join(id.as_str())]
}

/// The change set of an experiment. Nothing if nobody has made one.
pub fn find(lab: &Lab, id: &ExperimentId) -> Result<Option<ChangeSet>> {
    let mut there: Vec<_> = places(lab, id).into_iter().filter(|place| place.join(MANIFEST).exists()).collect();
    ensure!(there.len() < 2, "{id} has two change sets: {} and {}", there[0].display(), there[1].display());
    there.pop().map(|place| load(&place).with_context(|| place.display().to_string())).transpose()
}

fn load(place: &Path) -> Result<ChangeSet> {
    let folder = Folder::open(place)?;
    let manifest = read(&folder, Path::new(MANIFEST))?.context("it has no changes.toml")?;
    let Manifest { files } = toml::from_str(std::str::from_utf8(&manifest.bytes)?).context(MANIFEST)?;
    ensure!(!files.is_empty(), "{MANIFEST} changes nothing");
    ensure!(files.len() <= MOST, "{MANIFEST} changes more than {MOST} files");
    let mut after = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for file in &files {
        let said = || file.path.display().to_string();
        let path: PathBuf = names(&file.path)?.into_iter().collect();
        ensure!(path == file.path, "{}: write it without `.` and without `/` at the end", said());
        // On most Macs `Settings.json` and `settings.json` are the same file.
        ensure!(seen.insert(said().to_lowercase()), "{} is there twice", said());
        ensure!(file.before != file.after, "{} stays as it is", said());
        mode(file)?;
        let Some(expected) = &file.after else { continue };
        let content = read(&folder, &Path::new(AFTER).join(&file.path))?;
        let bytes = content.with_context(|| format!("{AFTER}/{} is not there", said()))?.bytes;
        ensure!(sha256(&bytes) == *expected, "{AFTER}/{} is not the file that {MANIFEST} says", said());
        if file.path.extension().is_some_and(|end| end == "json") {
            serde_json::from_slice::<serde_json::Value>(&bytes)
                .with_context(|| format!("{AFTER}/{} is not JSON, and Claude Code would not read it", said()))?;
        }
        after.insert(file.path.clone(), bytes);
    }
    Ok(ChangeSet { folder: place.to_owned(), sha256: sha256(&manifest.bytes), files, after })
}

/// The permissions that a new file gets. Only for its owner if nobody says.
fn mode(file: &FileChange) -> Result<u32> {
    let Some(text) = &file.mode else { return Ok(0o600) };
    let mode = u32::from_str_radix(text, 8).ok().filter(|mode| mode & !0o777 == 0 && mode & 0o400 != 0);
    mode.with_context(|| format!("{}: `{text}` are not the permissions of a file, such as 644", file.path.display()))
}

impl ChangeSet {
    /// What will be in this file. Nothing if it goes, or if it does not change.
    pub fn after(&self, path: &Path) -> Option<&[u8]> {
        self.after.get(path).map(Vec::as_slice)
    }

    /// What will be there, for whoever does not say where: nobody knows what there was.
    pub fn alone(&self) -> Result<Vec<Swap>> {
        let swap = |file: &FileChange| {
            let mode = mode(file)?;
            let becomes = self.after.get(&file.path).map(|bytes| Content { bytes: bytes.clone(), mode });
            Ok(Swap { path: file.path.clone(), was: None, becomes })
        };
        self.files.iter().map(swap).collect()
    }

    /// What would change in this target now. Refuses if something there is not as it was when somebody measured.
    pub fn against(&self, target: &Folder) -> Result<Vec<Swap>> {
        let mut swaps = Vec::with_capacity(self.files.len());
        let mut wrong = Vec::new();
        for file in &self.files {
            let said = file.path.display();
            let was = read(target, &file.path)?;
            match (&file.before, &was) {
                (None, Some(_)) => wrong.push(format!("{said} is there, and it should be new")),
                (Some(_), None) => wrong.push(format!("{said} is not there")),
                (Some(before), Some(content)) if sha256(&content.bytes) != *before => {
                    wrong.push(format!("{said} is not the file that the change was made for"));
                }
                _ => {}
            }
            let mode = was.as_ref().map_or_else(|| mode(file), |was| Ok(was.mode))?;
            let becomes = self.after.get(&file.path).map(|bytes| Content { bytes: bytes.clone(), mode });
            swaps.push(Swap { path: file.path.clone(), was, becomes });
        }
        Refused::unless_empty(format!("{} is not as it has to be", target.path().display()), wrong)?;
        Ok(swaps)
    }
}

/// The changes as a person reads them, without secrets.
pub fn show(swaps: &[Swap]) -> String {
    let mut text = String::new();
    for Swap { path, was, becomes } in swaps {
        let bytes = |content: &Option<Content>| content.as_ref().map(|content| content.bytes.clone());
        let shown = redact::shown(path, bytes(was).as_deref(), bytes(becomes).as_deref());
        let name = redact::visible(&path.display().to_string()).replace('\n', "<U+000A>");
        let side = |there: bool, side: &str| if there { format!("{side}/{name}") } else { "/dev/null".to_owned() };
        text += &format!("--- {}\n+++ {}\n", side(was.is_some(), "before"), side(becomes.is_some(), "after"));
        let changes = diff::unified(shown.before.as_deref().unwrap_or(""), shown.after.as_deref().unwrap_or(""));
        if changes.is_empty() && was.is_some() && becomes.is_some() {
            text += "(only spaces and order, or something that looks like a secret)\n";
        }
        text += &changes;
        if shown.hidden > 0 {
            text += &format!(
                "({} things in the new one look like secrets or are personal, and are hidden)\n",
                shown.hidden
            );
        }
    }
    text
}

/// What a change set is made from.
#[derive(Debug, Clone, clap::Args)]
pub struct Make {
    /// The folder that will change, as it is now, such as `~/.claude`.
    #[arg(long, value_name = "FOLDER")]
    pub target: PathBuf,
    /// A folder with the files as they should be. Only those that are different get in.
    #[arg(long, value_name = "FOLDER")]
    pub from: PathBuf,
    /// A file of the target that has to go.
    #[arg(long, value_name = "FILE")]
    pub delete: Vec<PathBuf>,
    /// Keep it in `private/`, which never gets into Git: for files with something that is not for everybody.
    #[arg(long)]
    pub private: bool,
}

/// Makes the change set of an experiment. The target stays as it is.
pub fn make(lab: &Lab, id: &ExperimentId, make: &Make) -> Result<ChangeSet> {
    let said = |path: &Path| path.display().to_string();
    if let Some(there) = places(lab, id).iter().find(|place| place.join(MANIFEST).exists()) {
        bail!("{id} has a change set already, in {}. If it is not good, delete it first", said(there));
    }
    let target = Folder::open(&make.target).with_context(|| said(&make.target))?;
    let from = Folder::open(&make.from).with_context(|| said(&make.from))?;
    let mut found = Vec::new();
    walk(&from, Path::new(""), DEEPEST, &mut found)?;

    let mut files = Vec::new();
    let mut contents = Vec::new();
    let mut not_public = Vec::new();
    for path in found {
        let new = read(&from, &path)?.with_context(|| said(&path))?;
        let old = read(&target, &path)?;
        if old.as_ref().is_some_and(|old| old.bytes == new.bytes) {
            continue;
        }
        if redact::shown(&path, None, Some(&new.bytes)).hidden > 0 {
            not_public
                .push(format!("{} has something that looks like a secret, or that says who you are", said(&path)));
        }
        files.push(FileChange {
            before: old.as_ref().map(|old| sha256(&old.bytes)),
            after: Some(sha256(&new.bytes)),
            mode: old.is_none().then(|| format!("{:o}", new.mode & 0o777)),
            path: path.clone(),
        });
        contents.push((path, new.bytes));
    }
    for path in &make.delete {
        let old = read(&target, path)?.with_context(|| format!("{} is not in the target", said(path)))?;
        files.push(FileChange { path: path.clone(), before: Some(sha256(&old.bytes)), after: None, mode: None });
    }
    ensure!(!files.is_empty(), "both folders have the same: there is nothing to change");
    if !make.private {
        Refused::unless_empty("this would get into Git. With --private it stays on this computer", not_public)?;
    }

    let root = Folder::open(lab.root())?;
    let place = if make.private {
        root.enter_or_make("private", 0o700)?.enter_or_make("changes", 0o700)?.enter_or_make(id.as_str(), 0o700)?
    } else {
        root.enter_or_make("experiments", 0o755)?.enter_or_make(id.as_str(), 0o755)?
    };
    let bits = if make.private { 0o600 } else { 0o644 };
    // Whatever is left of a try that did not end well. Without the manifest, which comes last, it is nothing.
    place.remove(AFTER)?;
    for (path, bytes) in &contents {
        let (folder, name) =
            place.towards(&Path::new(AFTER).join(path), Some(if make.private { 0o700 } else { 0o755 }))?;
        let mut file = folder.create(name, bits)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    let text = toml::to_string(&Manifest { files })?;
    let path = place.path().join(MANIFEST);
    lab_core::jsonl::replace(&path, text.as_bytes())?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(bits))?;
    load(place.path())
}

/// The files of a folder, by their path in it.
fn walk(folder: &Folder, at: &Path, deeper: usize, found: &mut Vec<PathBuf>) -> Result<()> {
    for (name, kind) in folder.entries()? {
        let path = at.join(&name);
        match kind {
            Kind::File if name != ".DS_Store" => found.push(path),
            Kind::File => {}
            Kind::Folder => {
                let deeper = deeper.checked_sub(1).with_context(|| format!("{} is too deep", path.display()))?;
                walk(&folder.enter(&name)?, &path, deeper, found)?;
            }
            Kind::Link | Kind::Other => bail!("{} is not a file", path.display()),
        }
        ensure!(found.len() <= MOST, "there are more than {MOST} files");
    }
    Ok(())
}

/// A file that is kept with a change: what there was before. Only its owner can read it.
pub(crate) fn keep(folder: &Folder, name: &str, bytes: &[u8]) -> Result<()> {
    let mut file = folder.create(name, 0o600)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}

/// Reads what [`keep`] kept.
pub(crate) fn kept(folder: &Folder, name: &str) -> Result<Vec<u8>> {
    Ok(read_open(folder.read(name)?)?.bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(folder: &Path, files: &[(&str, &str)]) {
        for (path, text) in files {
            let path = folder.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
    }

    fn place() -> (tempfile::TempDir, Lab, Make) {
        let folder = tempfile::tempdir().unwrap();
        write(
            folder.path(),
            &[
                ("lab/lab.toml", ""),
                ("target/settings.json", r#"{"model": "a"}"#),
                ("target/same.md", "same"),
                ("target/old.md", "old"),
                ("new/settings.json", r#"{"model": "b"}"#),
                ("new/same.md", "same"),
                ("new/rules/short.md", "Be brief."),
            ],
        );
        let lab = Lab::open(folder.path().join("lab")).unwrap();
        let make = Make {
            target: folder.path().join("target"),
            from: folder.path().join("new"),
            delete: vec!["old.md".into()],
            private: false,
        };
        (folder, lab, make)
    }

    #[test]
    fn only_what_is_different_gets_in() {
        let (_folder, lab, how) = place();
        let id = ExperimentId::from("EXP-0001");
        assert!(find(&lab, &id).unwrap().is_none());
        let made = make(&lab, &id, &how).unwrap();
        let paths: Vec<_> = made.files.iter().map(|file| file.path.to_str().unwrap()).collect();
        assert_eq!(paths, ["rules/short.md", "settings.json", "old.md"]);
        assert_eq!(find(&lab, &id).unwrap().unwrap().sha256, made.sha256);
        assert!(make(&lab, &id, &how).unwrap_err().to_string().contains("already"));

        let target = Folder::open(&how.target).unwrap();
        let text = show(&made.against(&target).unwrap());
        for line in ["-  \"model\": \"a\"", "+  \"model\": \"b\"", "+Be brief.", "+++ /dev/null", "--- /dev/null"] {
            assert!(text.contains(line), "{line} not in {text}");
        }
        std::fs::write(how.target.join("settings.json"), "{}").unwrap();
        std::fs::remove_file(how.target.join("old.md")).unwrap();
        write(&how.target, &[("rules/short.md", "mine")]);
        let refused = made.against(&target).unwrap_err().downcast::<Refused>().unwrap();
        assert_eq!(refused.missing.len(), 3, "{refused}");
    }

    #[test]
    fn a_secret_does_not_get_into_git() {
        let (_folder, lab, mut how) = place();
        write(&how.from, &[("settings.json", r#"{"env": {"THING": "hunter2"}}"#)]);
        let id = ExperimentId::from("EXP-0001");
        let refused = make(&lab, &id, &how).unwrap_err().downcast::<Refused>().unwrap();
        assert!(refused.missing[0].starts_with("settings.json has something"), "{refused}");
        assert!(!lab.experiments().join("EXP-0001").exists());
        how.private = true;
        let made = make(&lab, &id, &how).unwrap();
        assert!(made.folder.starts_with(lab.private()));
        assert!(!show(&made.against(&Folder::open(&how.target).unwrap()).unwrap()).contains("hunter2"));
    }

    #[test]
    fn a_change_set_that_somebody_touched_is_not_used() {
        let (_folder, lab, how) = place();
        let id = ExperimentId::from("EXP-0001");
        let folder = make(&lab, &id, &how).unwrap().folder;
        let manifest = std::fs::read_to_string(folder.join(MANIFEST)).unwrap();
        for (from, to, why) in [
            ("\"old.md\"", "\"../old.md\"", "does not stay inside"),
            ("\"old.md\"", "\"Settings.JSON\"", "twice"),
            ("\"old.md\"", "\"./old.md\"", "without `.`"),
            ("mode = \"", "mode = \"4", "permissions"),
        ] {
            assert!(manifest.contains(from), "{manifest}");
            std::fs::write(folder.join(MANIFEST), manifest.replace(from, to)).unwrap();
            let problem = format!("{:#}", find(&lab, &id).unwrap_err());
            assert!(problem.contains(why), "{problem}");
        }
        std::fs::write(folder.join(MANIFEST), &manifest).unwrap();
        std::fs::write(folder.join("after/settings.json"), "{").unwrap();
        assert!(format!("{:#}", find(&lab, &id).unwrap_err()).contains("is not the file that"));
    }
}
