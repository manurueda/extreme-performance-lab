//! Versions of prompts and configuration, and how to go back.
//!
//! A version is a folder that nobody changes any more: the files as they were, a `version.toml` with their
//! fingerprints, the changes since the version before (`changes.patch`), and the same the other way round
//! (`go-back.patch`). Putting a version in place is not done here, because that changes how Claude Code works for
//! somebody: this writes it in a new folder, and a person or `cc-lab` does the rest.

use crate::{diff, files};
use anyhow::{Context, Result, bail, ensure};
use lab_core::private::sha256;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// One file of a version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    /// Its SHA-256.
    pub sha256: String,
    /// Whether it can be run, as a hook can.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub runs: bool,
}

/// What a version is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Version {
    /// Its name, such as `v0003`.
    pub name: String,
    /// The fingerprint of all of it: names, contents, and what can be run.
    pub sha256: String,
    /// The version that was there before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    /// When it was kept.
    pub kept: jiff::Timestamp,
    /// What it is about.
    #[serde(default)]
    pub note: String,
    /// Its files, by their path.
    pub files: BTreeMap<String, Entry>,
}

/// What some files say, by their path.
type Contents = BTreeMap<String, (Entry, Vec<u8>)>;

/// A folder with versions in it.
#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
}

/// What signs of a secret look like after taking them out.
const SECRETS: [&str; 12] = [
    "<private key>",
    "<login>",
    "<key>",
    "<github token>",
    "<slack token>",
    "<aws key>",
    "<google key>",
    "<stripe key>",
    "<jwt>",
    "<age key>",
    "<secret>",
    "Bearer <token>",
];

impl Store {
    /// The one in this folder, which does not have to be there yet.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// The names of its versions, from the oldest to the newest.
    pub fn names(&self) -> Result<Vec<String>> {
        let entries = match std::fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(problem) if problem.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(problem) => return Err(problem).with_context(|| self.root.display().to_string()),
        };
        let mut names = Vec::new();
        for entry in entries {
            let name = entry?.file_name().to_string_lossy().into_owned();
            let is_version = name
                .strip_prefix('v')
                .is_some_and(|rest| rest.len() >= 4 && rest.bytes().all(|one| one.is_ascii_digit()));
            if is_version && self.root.join(&name).join("version.toml").is_file() {
                names.push(name);
            }
        }
        names.sort_by_key(|name| (name.len(), name.clone()));
        Ok(names)
    }

    /// What a version says of itself.
    pub fn version(&self, name: &str) -> Result<Version> {
        ensure!(self.names()?.iter().any(|one| one == name), "there is no version `{name}` in {}", self.root.display());
        let version: Version = lab_core::read_toml(&self.root.join(name).join("version.toml"))?;
        for path in version.files.keys() {
            ensure!(files::stays_inside(Path::new(path)), "`{path}` is outside of the version `{name}`");
        }
        Ok(version)
    }

    /// The files of a version, if they are still as they were kept.
    fn contents(&self, version: &Version) -> Result<Contents> {
        let folder = self.root.join(&version.name).join("files");
        let mut contents = Contents::new();
        for (path, entry) in &version.files {
            let bytes = files::read(&folder.join(path), files::LARGEST)?;
            ensure!(
                sha256(&bytes) == entry.sha256,
                "`{path}` of `{}` is not what was kept: somebody changed it",
                version.name
            );
            contents.insert(path.clone(), (entry.clone(), bytes));
        }
        ensure!(
            fingerprint(&contents) == version.sha256,
            "`{}` is not what was kept: its list of files changed",
            version.name
        );
        Ok(contents)
    }

    /// Keeps a folder, or one file, as the next version. If it is equal to the last one there is nothing to keep.
    ///
    /// What looks like a secret is not kept, because a version ends up in Git: whoever is sure says `with_secrets`.
    pub fn keep(&self, from: &Path, note: &str, with_secrets: bool) -> Result<Option<Version>> {
        let contents = read(from)?;
        ensure!(!contents.is_empty(), "there is nothing in {}", from.display());
        if !with_secrets {
            let found: Vec<_> = contents
                .iter()
                .filter_map(|(path, (_, bytes))| Some(format!("{path}:{}", secret_in(bytes)?)))
                .collect();
            ensure!(
                found.is_empty(),
                "these look like secrets, and a version is no place for them: {}",
                found.join(", ")
            );
        }
        let before = self.names()?.pop();
        let old =
            before.as_ref().map(|name| self.version(name).and_then(|version| self.contents(&version))).transpose()?;
        let hash = fingerprint(&contents);
        if old.as_ref().is_some_and(|old| fingerprint(old) == hash) {
            return Ok(None);
        }
        let next = before.as_ref().and_then(|name| name[1..].parse::<u64>().ok()).unwrap_or(0) + 1;
        let version = Version {
            name: format!("v{next:04}"),
            sha256: hash,
            before,
            kept: jiff::Timestamp::now(),
            note: note.to_owned(),
            files: contents.iter().map(|(path, (entry, _))| (path.clone(), entry.clone())).collect(),
        };
        // It is a version once it has its name, and until then it is nothing.
        let fresh = self.root.join(format!(".{}.{}", version.name, lab_core::RunId::fresh()));
        let written = (|| {
            write(&fresh.join("files"), &contents)?;
            let old = old.unwrap_or_default();
            files::write_new(&fresh.join("changes.patch"), patch(&old, &contents).as_bytes())?;
            files::write_new(&fresh.join("go-back.patch"), patch(&contents, &old).as_bytes())?;
            files::write_new(&fresh.join("version.toml"), toml::to_string(&version)?.as_bytes())?;
            let place = self.root.join(&version.name);
            std::fs::rename(&fresh, &place).with_context(|| format!("somebody else has just kept {}", place.display()))
        })();
        if written.is_err() {
            let _ = std::fs::remove_dir_all(&fresh);
        }
        written.map(|()| Some(version))
    }

    /// The changes from one version to another, for `git apply`.
    pub fn changes(&self, from: &str, to: &str) -> Result<String> {
        let read = |name: &str| self.version(name).and_then(|version| self.contents(&version));
        Ok(patch(&read(from)?, &read(to)?))
    }

    /// Writes a version in a folder that is new or empty, after looking that it is as it was kept.
    pub fn write(&self, name: &str, to: &Path) -> Result<Version> {
        let version = self.version(name)?;
        let contents = self.contents(&version)?;
        files::fresh_folder(to)?;
        write(to, &contents)?;
        Ok(version)
    }

    /// What is not the same in a folder that somebody uses and in a version: the changes that would bring the folder to
    /// it. Files that the version does not have are not looked at.
    pub fn against(&self, name: &str, folder: &Path) -> Result<String> {
        let contents = self.contents(&self.version(name)?)?;
        let mut there = Contents::new();
        for path in contents.keys() {
            let place = folder.join(path);
            if place.symlink_metadata().is_ok() {
                there.insert(path.clone(), one(&place)?);
            }
        }
        Ok(patch(&there, &contents))
    }
}

/// In which line something looks like a secret, if there is one.
fn secret_in(bytes: &[u8]) -> Option<usize> {
    let text = String::from_utf8_lossy(bytes);
    let clean = lab_core::private::scrub(&text);
    let sign = SECRETS.iter().find(|sign| clean.matches(*sign).count() > text.matches(*sign).count())?;
    // Until there nothing has more lines than it had, except a key of many lines.
    clean
        .lines()
        .zip(text.lines())
        .position(|(clean, text)| clean.contains(sign) && !text.contains(sign))
        .map(|line| line + 1)
        .or(Some(1))
}

fn one(path: &Path) -> Result<(Entry, Vec<u8>)> {
    let bytes = files::read(path, files::LARGEST)?;
    let mode = std::fs::metadata(path).with_context(|| path.display().to_string())?.permissions().mode();
    Ok((Entry { sha256: sha256(&bytes), runs: mode & 0o111 != 0 }, bytes))
}

fn read(from: &Path) -> Result<Contents> {
    let kind = std::fs::metadata(from).with_context(|| from.display().to_string())?;
    if !kind.is_dir() {
        let name = from.file_name().context("a file without a name")?;
        return Ok([(text(Path::new(name))?, one(from)?)].into());
    }
    files::all_in(from)?.iter().map(|path| Ok((text(path)?, one(&from.join(path))?))).collect()
}

/// A path as text. In a patch and in TOML it cannot be anything else.
fn text(path: &Path) -> Result<String> {
    let name = path.to_str().filter(|name| !name.contains(['\n', '\t', '"', '\\']));
    name.map(str::to_owned).with_context(|| format!("{} has a name that cannot be written in a patch", path.display()))
}

fn write(folder: &Path, contents: &Contents) -> Result<()> {
    for (path, (entry, bytes)) in contents {
        let path = folder.join(path);
        files::write_new(&path, bytes)?;
        if entry.runs {
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
                .with_context(|| path.display().to_string())?;
        }
    }
    Ok(())
}

fn fingerprint(contents: &Contents) -> String {
    let lines: String = contents
        .iter()
        .map(|(path, (entry, _))| format!("{} {} {path}\n", entry.sha256, if entry.runs { "x" } else { "-" }))
        .collect();
    sha256(lines.as_bytes())
}

/// What changes from some files to others, as Git writes it.
fn patch(old: &Contents, new: &Contents) -> String {
    let mut all = String::new();
    let mode = |entry: &Entry| if entry.runs { "100755" } else { "100644" };
    for path in old.keys().chain(new.keys()).collect::<BTreeSet<_>>() {
        let (before, after) = (old.get(path), new.get(path));
        if before == after {
            continue;
        }
        all += &format!("diff --git a/{path} b/{path}\n");
        match (before, after) {
            (Some((entry, _)), None) => all += &format!("deleted file mode {}\n", mode(entry)),
            (None, Some((entry, _))) => all += &format!("new file mode {}\n", mode(entry)),
            (Some((old, _)), Some((new, _))) if old.runs != new.runs => {
                all += &format!("old mode {}\nnew mode {}\n", mode(old), mode(new));
            }
            _ => {}
        }
        let bytes = |side: Option<&(Entry, Vec<u8>)>| side.map(|(_, bytes)| bytes.clone()).unwrap_or_default();
        let (Ok(one), Ok(other)) = (String::from_utf8(bytes(before)), String::from_utf8(bytes(after))) else {
            all += &format!("Binary files a/{path} and b/{path} differ\n");
            continue;
        };
        let hunks = diff::hunks(&one, &other);
        if !hunks.is_empty() {
            let name = |side: Option<&(Entry, Vec<u8>)>, letter| match side {
                // Git wants something behind a name with spaces, to know where it ends.
                Some(_) if path.contains(' ') => format!("{letter}/{path}\t"),
                Some(_) => format!("{letter}/{path}"),
                None => "/dev/null".to_owned(),
            };
            all += &format!("--- {}\n+++ {}\n{hunks}", name(before, 'a'), name(after, 'b'));
        }
    }
    all
}

/// Applies nothing by itself: says whether a patch can be applied with `git apply`, because it has no binary files.
pub fn can_be_applied(patch: &str) -> Result<()> {
    if patch.lines().any(|line| line.starts_with("Binary files ")) {
        bail!("it has binary files, and those are only in the folder of the version");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use std::process::Command;

    fn git(folder: &Path, patch: &str) {
        let place = folder.join("../the.patch");
        std::fs::write(&place, patch).unwrap();
        let done = Command::new("git")
            .args(["apply", "--whitespace=nowarn", "../the.patch"])
            .current_dir(folder)
            .env("GIT_CEILING_DIRECTORIES", folder.parent().unwrap())
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .output()
            .unwrap();
        assert!(done.status.success(), "{}\n{patch}", String::from_utf8_lossy(&done.stderr));
        std::fs::remove_file(place).unwrap();
    }

    fn put(folder: &Path, some: &[(&str, &str)]) {
        for (name, text) in some {
            let path = folder.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
    }

    #[test]
    fn a_version_goes_there_and_back() {
        let home = tempfile::tempdir().unwrap();
        let (live, store) = (home.path().join("live"), Store::new(home.path().join("versions")));
        put(&live, &[("CLAUDE.md", "one\ntwo\nthree"), ("hooks/a.sh", "true\n"), ("old rule.md", "x\n")]);
        let first = store.keep(&live, "as it was", false).unwrap().unwrap();
        assert_eq!((first.name.as_str(), first.before.as_deref()), ("v0001", None));
        assert_eq!(store.keep(&live, "again", false).unwrap(), None);

        put(&live, &[("CLAUDE.md", "one\n2\nthree\n"), ("new.md", "n\n")]);
        std::fs::remove_file(live.join("old rule.md")).unwrap();
        std::fs::set_permissions(live.join("hooks/a.sh"), std::fs::Permissions::from_mode(0o755)).unwrap();
        let second = store.keep(&live, "shorter", false).unwrap().unwrap();
        assert_eq!((second.name.as_str(), second.before.as_deref()), ("v0002", Some("v0001")));
        assert_ne!(first.sha256, second.sha256);
        assert_eq!(store.names().unwrap(), ["v0001", "v0002"]);

        // What Git does with the patches is what the versions say.
        let there = home.path().join("there");
        store.write("v0001", &there).unwrap();
        assert_eq!(fingerprint(&read(&there).unwrap()), first.sha256);
        let kept = |name: &str| std::fs::read_to_string(home.path().join("versions/v0002").join(name)).unwrap();
        assert_eq!(kept("changes.patch"), store.changes("v0001", "v0002").unwrap());
        git(&there, &kept("changes.patch"));
        assert_eq!(fingerprint(&read(&there).unwrap()), second.sha256);
        git(&there, &kept("go-back.patch"));
        assert_eq!(fingerprint(&read(&there).unwrap()), first.sha256);

        // And what a folder needs to be as before, whatever else is in it.
        put(&live, &[("mine.txt", "not of any version")]);
        git(&live, &store.against("v0001", &live).unwrap());
        assert_eq!(std::fs::read_to_string(live.join("CLAUDE.md")).unwrap(), "one\ntwo\nthree");
        assert_eq!(store.against("v0001", &live).unwrap(), "");
        assert!(live.join("mine.txt").exists());
    }

    #[test]
    fn a_version_that_somebody_changed_is_not_used() {
        let home = tempfile::tempdir().unwrap();
        let store = Store::new(home.path().join("versions"));
        put(&home.path().join("live"), &[("a.md", "one")]);
        store.keep(&home.path().join("live"), "", false).unwrap();
        put(&home.path().join("versions/v0001/files"), &[("a.md", "two")]);
        assert!(store.write("v0001", &home.path().join("out")).unwrap_err().to_string().contains("somebody changed"));
        assert!(!home.path().join("out").exists());
        assert!(store.version("v0009").is_err() && store.version("../live").is_err());
        let file = home.path().join("versions/v0001/version.toml");
        let text = std::fs::read_to_string(&file).unwrap().replace("a.md", "../../../a.md");
        std::fs::write(&file, text).unwrap();
        assert!(store.version("v0001").unwrap_err().to_string().contains("outside"));
    }

    #[test]
    fn secrets_are_not_kept() {
        let home = tempfile::tempdir().unwrap();
        let store = Store::new(home.path().join("versions"));
        let live = home.path().join("live");
        let token = format!("ghp_{}", "x9".repeat(18));
        put(&live, &[("settings.json", &format!("{{\n\"env\": \"{token}\"}}")), ("a.md", "mail ada@example.com")]);
        let problem = store.keep(&live, "", false).unwrap_err().to_string();
        assert!(
            problem.contains("settings.json:2") && !problem.contains(&token) && !problem.contains("a.md"),
            "{problem}"
        );
        assert_eq!(store.names().unwrap().len(), 0);
        assert!(store.keep(&live, "", true).unwrap().is_some());
    }

    #[test]
    fn one_file_is_a_version_too_and_a_binary_one_is_said() {
        let home = tempfile::tempdir().unwrap();
        let store = Store::new(home.path().join("versions"));
        let file = home.path().join("CLAUDE.md");
        std::fs::write(&file, "one").unwrap();
        assert_eq!(store.keep(&file, "", false).unwrap().unwrap().files.len(), 1);
        std::fs::write(&file, [0xff, 0x00]).unwrap();
        store.keep(&file, "", false).unwrap();
        assert!(can_be_applied(&store.changes("v0001", "v0002").unwrap()).is_err());
        assert!(can_be_applied("").is_ok());
        store.write("v0002", &home.path().join("out")).unwrap();
        assert_eq!(std::fs::read(home.path().join("out/CLAUDE.md")).unwrap(), [0xff, 0x00]);
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(24))]
        #[test]
        fn git_agrees_with_any_change(
            old in prop::collection::vec("[ab]{0,2}", 0..30), new in prop::collection::vec("[ab]{0,2}", 0..30), ends: (bool, bool),
        ) {
            let text = |lines: &[String], ends: bool| lines.join("\n") + if ends { "\n" } else { "" };
            let (old, new) = (text(&old, ends.0), text(&new, ends.1));
            prop_assume!(old != new && !old.is_empty() && !new.is_empty());
            let home = tempfile::tempdir().unwrap();
            let folder = home.path().join("x");
            put(&folder, &[("f", &old)]);
            let entry = |text: &str| -> Contents {
                [("f".to_owned(), (Entry { sha256: sha256(text.as_bytes()), runs: false }, text.as_bytes().to_vec()))].into()
            };
            git(&folder, &patch(&entry(&old), &entry(&new)));
            prop_assert_eq!(std::fs::read_to_string(folder.join("f")).unwrap(), new);
        }
    }
}
